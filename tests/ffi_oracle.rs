#![cfg(feature = "ffi-anchor")]
//! Byte-identity oracle gates against the vendored 7-Zip C Ppmd7 reference
//! (`Ppmd7z_*` archive calls — PPMd var.H with the 7z range coder).
//!
//! Runs over `$PIPPYZIPPY_FFI_STREAMS` (written by `scripts/ppmd_streams.py`
//! and the anchor bench `--write`): per member `<name>`, `<name>.src` plus any
//! of `<name>.7z.ppmd` (7zz-written oracle) / `<name>.c.ppmd` / `<name>.ours.ppmd`.
//!
//! Gates (the goal's byte-identity block):
//! - **ours == C on every stream** (byte-identical decodes across all stream
//!   variants — decode must match the C output on every census stream);
//! - streams authored by our side or by the C anchor decode back to the raw
//!   source through BOTH engines (encoder output round-trips through both);
//! - the 7zz-25.01-binary oracle streams decode to the source too — except
//!   `VERSION_DIVERGENT_25_01`, where the 25.01 binary and the 26.06 C source
//!   disagree with each other on both encode and decode (recorded in
//!   `study/ffi-anchor.md`); there the gate still holds ours == C, which is
//!   the exact requirement the goal sets.
//!
//! All streams share the census lane props: order 6, 16 MiB model memory (the
//! props travel in the 7z header, not in the stream). Skips silently when the
//! env var is missing (bare dev machines), like the 7zippy oracle's
//! `require_7zz!` discipline.

use std::collections::HashMap;
use std::path::PathBuf;

extern "C" {
    fn ppmd7_c_new(mem_size: u32) -> *mut u8;
    fn ppmd7_c_delete(a: *mut u8);
    fn ppmd7_c_decode_full(
        a: *mut u8,
        src: *const u8,
        src_len: usize,
        out: *mut u8,
        out_len: usize,
        order: u32,
    ) -> i64;
    fn ppmd7_c_encode_full(
        a: *mut u8,
        src: *const u8,
        src_len: usize,
        dst: *mut u8,
        dst_cap: usize,
        order: u32,
    ) -> i64;
}

const ORDER: u32 = 6;
const MEM_SIZE: u32 = 16 * 1024 * 1024;

/// 7zz-25.01 binary vs 7-Zip-26.06 C disagree on this member in BOTH encode
/// and decode (encode sizes 1,280,682 vs 1,327,644 bytes; the 25.01 binary's
/// stream walks with 2 differing bytes at offset 1125 through the 26.06 C —
/// ours matches the C byte for byte there, as on every other stream).
const VERSION_DIVERGENT_25_01: &[&str] = &["winexe"];

fn streams_dir() -> Option<PathBuf> {
    match std::env::var("PIPPYZIPPY_FFI_STREAMS") {
        Ok(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => None,
    }
}

/// `<name>.src` sources + `<name>.<who>.ppmd` encoded streams.
type MemberViews = Vec<(String, Vec<u8>, HashMap<String, Vec<u8>>)>;

fn load_members(dir: &PathBuf) -> MemberViews {
    let mut members: HashMap<String, Vec<u8>> = HashMap::new();
    let mut encoded: HashMap<String, HashMap<String, Vec<u8>>> = HashMap::new();
    let entries = std::fs::read_dir(dir).expect("read streams dir");
    for e in entries.filter_map(|e| e.ok()) {
        let path = e.path();
        let ext = path.extension().unwrap().to_string_lossy().into_owned();
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(_) => continue,
        };
        if ext == "src" {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            members.insert(name, bytes);
        } else if ext == "ppmd" {
            // <name>.<who>.ppmd
            let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
            let (name, who) = stem
                .split_once('.')
                .map(|(n, w)| (n.to_string(), w.to_string()))
                .unwrap_or((stem.clone(), stem));
            encoded.entry(name).or_default().insert(who, bytes);
        }
    }
    members
        .into_iter()
        .map(|(name, src)| {
            let streams = encoded.remove(&name).unwrap_or_default();
            (name, src, streams)
        })
        .collect()
}

fn c_decode(stream: &[u8], out_len: usize) -> Option<Vec<u8>> {
    unsafe {
        let a = ppmd7_c_new(MEM_SIZE);
        assert!(!a.is_null());
        let mut out = vec![0u8; out_len];
        let got = ppmd7_c_decode_full(
            a,
            stream.as_ptr(),
            stream.len(),
            out.as_mut_ptr(),
            out_len,
            ORDER,
        );
        ppmd7_c_delete(a);
        if got as usize == out_len {
            Some(out)
        } else {
            None
        }
    }
}

fn c_encode(src: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let a = ppmd7_c_new(MEM_SIZE);
        assert!(!a.is_null());
        let mut dst = vec![0u8; src.len() + src.len() / 8 + 4096];
        let got = ppmd7_c_encode_full(
            a,
            src.as_ptr(),
            src.len(),
            dst.as_mut_ptr(),
            dst.len(),
            ORDER,
        );
        ppmd7_c_delete(a);
        if got >= 0 {
            dst.truncate(got as usize);
            Some(dst)
        } else {
            None
        }
    }
}

fn ours_decode(stream: &[u8], out_len: usize) -> pippyzippy::PippyZippyResult<Vec<u8>> {
    pippyzippy::decode(stream, out_len as u64, ORDER, MEM_SIZE)
}

#[test]
fn ffi_oracle_byte_identity() {
    let Some(dir) = streams_dir() else {
        eprintln!("PIPPYZIPPY_FFI_STREAMS not set; skipping the ffi oracle gates");
        return;
    };

    let mut members = load_members(&dir);
    members.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        !members.is_empty(),
        "no census streams in {} (run scripts/ppmd_streams.py and the bench --write first)",
        dir.display()
    );

    for (name, src, streams) in members {
        // 1. ours == C on every stream variant present (the goal's identity)
        for (who, stream) in &streams {
            let c_out = c_decode(stream, src.len())
                .unwrap_or_else(|| panic!("{name}: C anchor failed to decode the {who} stream"));
            let o_out = ours_decode(stream, src.len())
                .unwrap_or_else(|e| panic!("{name}: ours decode failed on the {who} stream: {e}"));
            assert_eq!(
                o_out, c_out,
                "{name}: ours decode != C decode on the {who} stream"
            );
            // 2. round-trips: the source must come back from every stream the
            //    pair's own encoders wrote, and from the 25.01 binary's oracle
            //    stream except the recorded cross-version divergences.
            if who == "ours" || who == "c" || !VERSION_DIVERGENT_25_01.contains(&name.as_str()) {
                assert_eq!(
                    o_out, src,
                    "{name}: {who} stream does not decode back to the source bytes"
                );
            }
        }

        // 3. encoder cross round-trip, producing what is missing on disk
        let ours_stream = streams.get("ours").cloned().unwrap_or_else(|| {
            pippyzippy::encode(&src, ORDER, MEM_SIZE).expect("ours encode failed")
        });
        let c_of_ours = c_decode(&ours_stream, src.len())
            .unwrap_or_else(|| panic!("{name}: C anchor failed to decode ours-encoded bytes"));
        assert_eq!(
            c_of_ours, src,
            "{name}: ours-encoded stream does not round-trip through the C anchor"
        );

        let c_stream = streams
            .get("c")
            .cloned()
            .unwrap_or_else(|| c_encode(&src).expect("c encode failed"));
        let ours_of_c = ours_decode(&c_stream, src.len())
            .unwrap_or_else(|e| panic!("{name}: ours decode failed on C-encoded bytes: {e}"));
        assert_eq!(
            ours_of_c, src,
            "{name}: C-encoded stream does not round-trip through ours"
        );
    }

    // smoke: both encoders must also agree byte-for-byte on a fresh probe
    let probe = b"the ffi anchor probe: per-section grids ride the census members.";
    let ours = pippyzippy::encode(probe, ORDER, MEM_SIZE).expect("ours probe encode");
    let c = c_encode(probe).expect("c probe encode");
    assert_eq!(
        ours,
        c,
        "encoder outputs diverged on the probe stream (sizes {} vs {})",
        ours.len(),
        c.len()
    );
}
