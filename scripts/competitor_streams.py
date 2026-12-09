#!/usr/bin/env python3
"""Prepare PPMd7 grid inputs: deterministic fixtures + squishy-member prefixes.

Usage: scripts/ffi_streams.py OUT_DIR [member...]

Writes, for the synthetic shapes (the same LCG constants as the unit-test
generators in src/tests/fixtures.rs):
    fixture-<shape>-<size>.bin
and, for every named member, fetches it from the squishy corpus and writes
    m1m-<member>.bin   (the member's first 1 MiB)

The bench then reads these in its `--make-case` mode (which encodes with the
7-Zip 26.06 C leg at matched settings) and writes the `*.case` files the
grid consumes.
"""

import sys
import urllib.request

# Same LCG constants as src/tests/fixtures.rs (and the old benches).
MUL = 6_364_136_223_846_793_005
INC = 1_442_695_040_888_963_407
BASE = "https://squishy.jackdanger.com/corpus/"
PREFIX = 1 << 20


def lcg_stream(n, seed):
    state = seed
    out = bytearray(n)
    for i in range(n):
        state = (state * MUL + INC) & 0xFFFFFFFFFFFFFFFF
        out[i] = (state >> 33) & 0xFF
    return bytes(out)


def zeros(n):
    return bytes(n)


def seq(n):
    return bytes(i & 0xFF for i in range(n))


def mixed(n):
    state = 0xDEADBEEFCAFEBABE & 0xFFFFFFFFFFFFFFFF
    out = bytearray()
    i = 0
    while len(out) < n:
        run = min(64, n - len(out))
        out += bytes([0x41 + (i & 0x1F)]) * run
        i += 1
        if len(out) >= n:
            break
        chunk = min(32, n - len(out))
        for _ in range(chunk):
            state = (state * MUL + INC) & 0xFFFFFFFFFFFFFFFF
            out.append((state >> 33) & 0xFF)
    return bytes(out)


FIXTURES = [
    ("lit", lcg_stream, 42),
    ("lit-seed2", lcg_stream, 7),
    ("zeros", lambda n, _: zeros(n), 0),
    ("seq", lambda n, _: seq(n), 0),
    ("mixed", lambda n, _: mixed(n), 0),
]
SIZES = [64 << 10, 256 << 10, 1 << 20]


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    out_dir, members = sys.argv[1], sys.argv[2:]
    import os

    os.makedirs(out_dir, exist_ok=True)
    for shape, gen, seed in FIXTURES:
        for size in SIZES:
            path = os.path.join(out_dir, f"fixture-{shape}-{size >> 10}k.bin")
            with open(path, "wb") as f:
                f.write(gen(size, seed))
            print(path)

    for member in members:
        data = urllib.request.urlopen(BASE + member).read()
        path = os.path.join(out_dir, f"m1m-{member}.bin")
        with open(path, "wb") as f:
            f.write(data[:PREFIX])
        print(path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
