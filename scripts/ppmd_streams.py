#!/usr/bin/env python3
"""Build the raw PPMd7 (variant H, 7z range coder) streams the ffi-anchor
bench and oracle test read.

usage: ppmd_streams.py <out_dir> [member ...]

Each member is an input file (census corpus), or `name=input` to override the
stream name (needed to keep two `dickens` corpora apart). The file is archived
by 7zz with exactly the census lane's ppmd settings (`-mmt=1 -mx=5
-m0=ppmd:mem=16m:o=6`) and the packed coder stream is cut out of the .7z
container into `<out_dir>/<name>.7z.ppmd`; the input bytes land in
`<out_dir>/<name>.src`. The cut follows the 7z signature header: the archive
holds one file in one single-coder folder, so the packed stream is the whole
region between the 32-byte signature header and the next-header blob.

Env ZZ names the 7zz binary (default `7zz`).
"""
import os, struct, subprocess, sys, tempfile

ZZ = os.environ.get("ZZ", "7zz")


def cut_packed(archive):
    with open(archive, "rb") as f:
        blob = f.read()
    assert blob[:6] == b"7z\xbc\xaf\x27\x1c", "not a .7z"
    next_off, next_size = struct.unpack("<QQ", blob[12:28])
    # one single-coder folder: the pack stream fills the gap before the header
    packed = blob[32 : 32 + next_off]
    assert len(packed) == next_off, "unexpected layout for a single-file archive"
    return packed


def compress(inp, out_name, out_dir):
    with tempfile.TemporaryDirectory() as td:
        ar = os.path.join(td, "o.7z")
        subprocess.run(
            [ZZ, "a", "-y", "-mmt=1", "-mx=5",
             "-m0=ppmd:mem=16m:o=6", "-w" + td, ar, inp],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        packed = cut_packed(ar)
    with open(os.path.join(out_dir, out_name + ".7z.ppmd"), "wb") as f:
        f.write(packed)
    with open(inp, "rb") as f:
        data = f.read()
    with open(os.path.join(out_dir, out_name + ".src"), "wb") as f:
        f.write(data)
    print(f"{out_name}: src {len(data)} B, packed {len(packed)} B")


def main():
    out_dir = sys.argv[1]
    os.makedirs(out_dir, exist_ok=True)
    for m in sys.argv[2:]:
        name, _, path = m.partition("=")
        name = os.path.basename(name)
        path = path or m
        compress(path, name, out_dir)


main()
