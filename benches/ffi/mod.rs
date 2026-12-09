//! PPMd7 competitor legs over FFI: the confidence grid's legs behind
//! `--features ffi-anchor` (compiled by `build.rs` from the vendored
//! submodules). Shared by `benches/competitors.rs` and
//! `tests/byte_identity.rs`.
//!
//! Legs, as shipped:
//! - `c` — 7-Zip 26.06 C (`Ppmd7z_*`), through the anchor bench's own bridge
//!   (`benches/ffi/ppmd7_c.c`, same vendor tree the 7zz binary builds);
//! - `h17` — the py7zr/pyppmd 2017 Pavlov snapshot of the PPMd var.H-lineage
//!   C (its own encode entry is per-symbol; bridge `benches/ffi/ppmd7_h17.c`);
//! - `turbo` — ppmd-turbo 0.2, buffer-based native Rust;
//! - `rust14` — ppmd-rust 1.4 (the Phase 1 backend, upstream form, before
//!   this crate vendored it);
//! - `rust15` — ppmd-rust 1.5.2 (upgrade-candidate A/B);
//! - `ours` — the shipped `pippyzippy::encode`/`decode` (the vendored port
//!   with the alignment applied);
//! - `oursU` (env `PIPPYZIPPY_AB_UNINIT=1`) — A/B arm: the same decode chain
//!   with an uninitialized output buffer, for the decode memset probe.
//!
//! Leg output shapes: `c`/`h17`/`turbo` write into caller-provided output
//! slices (their own shipped contract is slice-based), charged one fresh
//! zeroed Vec per call; `rust*`/`ours` build their own `Vec` as their APIs
//! demand. The C legs therefore carry no advantage over the Rust legs on
//! output-buffer semantics, and the oracle (`tests/byte_identity.rs`)
//! checks the bytes they all produce against each other.
#![allow(dead_code)]

use std::path::Path;

extern "C" {
    /// The anchor bench's bridge (`benches/ffi/ppmd7_c.c`): handle-per-call,
    /// allocation/reset inside `*_full` (the same cycle the archive glue
    /// pays per folder).
    fn ppmd7_c_new(mem_size: u32) -> *mut u8;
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
    fn ppmd7_c_delete(a: *mut u8);
    fn jz_h17_ppmd7_encode(
        src: *const u8,
        src_len: usize,
        order: u32,
        mem: u32,
        dst: *mut u8,
        dst_cap: usize,
        dst_len: *mut usize,
    ) -> i32;
    fn jz_h17_ppmd7_decode(
        src: *const u8,
        src_len: usize,
        order: u32,
        mem: u32,
        dst: *mut u8,
        out_len: usize,
    ) -> i32;
}

/// One PPMd7 bench/oracle case, as `scripts/ffi_streams.py` writes it:
/// file layout `[order u8][mem u32 LE][uncompressed u64 LE][stream u64 LE]
/// [stream …][plaintext …]`.
pub struct Case {
    pub name: String,
    pub order: u32,
    pub mem: u32,
    pub data: Vec<u8>,
    pub stream: Vec<u8>,
}

fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes(b.try_into().expect("u32"))
}

fn u64le(b: &[u8]) -> u64 {
    u64::from_le_bytes(b.try_into().expect("u64"))
}

fn load_case(path: &Path) -> Case {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let order = b[0] as u32;
    let mem = u32le(&b[1..5]);
    let size = u64le(&b[5..13]) as usize;
    let slen = u64le(&b[13..21]) as usize;
    let stream = &b[21..21 + slen];
    let data = &b[21 + slen..];
    assert_eq!(
        data.len(),
        size,
        "{}: plaintext {} != header {}",
        path.display(),
        data.len(),
        size
    );
    Case {
        name: path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .trim_end_matches(".case")
            .to_string(),
        order,
        mem,
        data: data.to_vec(),
        stream: stream.to_vec(),
    }
}

/// Every `*.case` under `$PIPPYZIPPY_FFI_STREAMS` (sorted), or none.
pub fn cases() -> Vec<Case> {
    let Ok(dir) = std::env::var("PIPPYZIPPY_FFI_STREAMS") else {
        return Vec::new();
    };
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "case"))
        .collect();
    paths.sort();
    paths.iter().map(|p| load_case(p)).collect()
}

const ENCODE_HEADROOM: usize = 1 << 16;

fn c_encode(data: &[u8], order: u32, mem: u32) -> Vec<u8> {
    let mut cap = data.len() + (data.len() >> 3) + ENCODE_HEADROOM;
    loop {
        let mut out = vec![0u8; cap];
        // Safety: `out` has `cap` bytes and the bridge writes at most that;
        // the handle is freed before every return path.
        let a = unsafe { ppmd7_c_new(mem) };
        assert!(!a.is_null(), "ppmd7_c_new failed");
        let rc = unsafe {
            ppmd7_c_encode_full(
                a,
                data.as_ptr(),
                data.len(),
                out.as_mut_ptr(),
                out.len(),
                order,
            )
        };
        unsafe { ppmd7_c_delete(a) };
        if rc >= 0 {
            out.truncate(rc as usize);
            return out;
        }
        if rc == -1 {
            // dst overflow: grow and redo (the anchor bridge's only error).
            cap *= 2;
            continue;
        }
        panic!("c encode failed: {rc}");
    }
}

fn c_decode(stream: &[u8], order: u32, mem: u32, size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size];
    // Safety: `out` has `size` ( == out_len) bytes; the decoder writes only
    // inside it. Handle freed on every path.
    let a = unsafe { ppmd7_c_new(mem) };
    assert!(!a.is_null(), "ppmd7_c_new failed");
    let rc = unsafe {
        ppmd7_c_decode_full(
            a,
            stream.as_ptr(),
            stream.len(),
            out.as_mut_ptr(),
            out.len(),
            order,
        )
    };
    unsafe { ppmd7_c_delete(a) };
    if rc < 0 {
        panic!("c decode failed: {rc}");
    }
    out
}

fn h17_encode(data: &[u8], order: u32, mem: u32) -> Vec<u8> {
    let mut cap = data.len() + (data.len() >> 3) + ENCODE_HEADROOM;
    loop {
        let mut out = vec![0u8; cap];
        let mut len = 0usize;
        let rc = unsafe {
            jz_h17_ppmd7_encode(
                data.as_ptr(),
                data.len(),
                order,
                mem,
                out.as_mut_ptr(),
                out.len(),
                &mut len,
            )
        };
        match rc {
            0 => {
                out.truncate(len);
                return out;
            }
            2 => cap *= 2,
            kind => panic!("h17 encode failed: {kind}"),
        }
    }
}

fn h17_decode(stream: &[u8], order: u32, mem: u32, size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size];
    let rc = unsafe {
        jz_h17_ppmd7_decode(
            stream.as_ptr(),
            stream.len(),
            order,
            mem,
            out.as_mut_ptr(),
            out.len(),
        )
    };
    if rc != 0 {
        panic!("h17 decode failed: {rc}");
    }
    out
}

use ppmd_turbo::{Params, SevenZDecoder, SevenZEncoder, SevenZStatus};

fn turbo_encode(data: &[u8], order: u32, mem: u32) -> Vec<u8> {
    let mut cap = data.len() + (data.len() >> 3) + ENCODE_HEADROOM;
    loop {
        let mut out = vec![0u8; cap];
        let mut enc =
            SevenZEncoder::new(Params::new(order, mem).expect("params")).expect("encoder");
        let mut len = 0usize;
        let mut src = 0usize;
        let mut full = false;
        while src < data.len() {
            let step = enc.encode(&data[src..], &mut out[len..]).expect("encode");
            if step.produced == 0 {
                assert_eq!(len, cap, "turbo encode made no progress with room left");
                full = true;
                break;
            }
            src += step.consumed;
            len += step.produced;
        }
        if !full {
            loop {
                let Some(room) = cap.checked_sub(len) else {
                    full = true;
                    break;
                };
                let fin = enc
                    .finish(&mut out[len..len + room], false)
                    .expect("finish");
                len += fin.produced;
                if fin.done {
                    break;
                }
            }
        }
        if full {
            cap *= 2;
            continue;
        }
        out.truncate(len);
        return out;
    }
}

fn turbo_decode(stream: &[u8], order: u32, mem: u32, size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size];
    let mut dec = SevenZDecoder::new(Params::new(order, mem).expect("params"), Some(size as u64))
        .expect("decoder");
    let step = dec.decode(stream, true, &mut out).expect("decode");
    assert_eq!(step.status, SevenZStatus::ReachedSize);
    out
}

use std::io::Write as _;

fn backend_encode(data: &[u8], order: u32, mem: u32, backend: Backend) -> Vec<u8> {
    let mut out = Vec::new();
    match backend {
        Backend::Rust14 => {
            let mut encoder = ppmd_rust_14::Ppmd7Encoder::new(&mut out, order, mem)
                .map_err(|e| e.to_string())
                .expect("encoder");
            encoder.write_all(data).expect("write_all");
            encoder.finish(false).expect("finish");
        }
        Backend::Rust15 => {
            let mut encoder = ppmd_rust_15::Ppmd7Encoder::new(&mut out, order, mem)
                .map_err(|e| e.to_string())
                .expect("encoder");
            encoder.write_all(data).expect("write_all");
            encoder.finish(false).expect("finish");
        }
    }
    out
}

use std::io::Read as _;

fn backend_decode(stream: &[u8], order: u32, mem: u32, size: usize, backend: Backend) -> Vec<u8> {
    let mut out = vec![0u8; size];
    match backend {
        Backend::Rust14 => {
            let mut decoder =
                ppmd_rust_14::Ppmd7Decoder::new(std::io::Cursor::new(stream), order, mem)
                    .map_err(|e| e.to_string())
                    .expect("decoder");
            decoder.read_exact(&mut out).expect("read_exact");
        }
        Backend::Rust15 => {
            let mut decoder =
                ppmd_rust_15::Ppmd7Decoder::new(std::io::Cursor::new(stream), order, mem)
                    .map_err(|e| e.to_string())
                    .expect("decoder");
            decoder.read_exact(&mut out).expect("read_exact");
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Rust14,
    Rust15,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    /// 7-Zip 26.06 `Ppmd7z` C (what 7zz builds).
    C,
    /// The 2017 var.H-lineage C snapshot (py7zr/pyppmd lineage).
    H17,
    /// ppmd-turbo 0.2 buffer API.
    Turbo,
    /// ppmd-rust 1.4 upstream (the Phase 1 backend this crate vendored from).
    Rust14,
    /// ppmd-rust 1.5.2 direct (upgrade candidate).
    Rust15,
    /// pippyzippy shipped API (the vendored port with the alignment).
    Ours,
    /// A/B arm, `PIPPYZIPPY_AB_UNINIT=1` only: pippyzippy decode with an
    /// uninitialized output buffer (skips the `vec![0u8; size]` memset a
    /// per-byte-rewritten output does not need).
    OursUninit,
}

impl Leg {
    pub fn all() -> Vec<Leg> {
        let mut v = vec![
            Leg::C,
            Leg::H17,
            Leg::Turbo,
            Leg::Rust14,
            Leg::Rust15,
            Leg::Ours,
        ];
        if std::env::var_os("PIPPYZIPPY_AB_UNINIT").is_some() {
            v.push(Leg::OursUninit);
        }
        v
    }

    pub fn name(self) -> &'static str {
        match self {
            Leg::C => "c",
            Leg::H17 => "h17",
            Leg::Turbo => "turbo",
            Leg::Rust14 => "rust14",
            Leg::Rust15 => "rust15",
            Leg::Ours => "ours",
            Leg::OursUninit => "oursU",
        }
    }

    /// Encode `data` with the leg's own shipped calling shape.
    pub fn encode(self, data: &[u8], order: u32, mem: u32) -> Vec<u8> {
        match self {
            Leg::C => c_encode(data, order, mem),
            Leg::H17 => h17_encode(data, order, mem),
            Leg::Turbo => turbo_encode(data, order, mem),
            Leg::Rust14 => backend_encode(data, order, mem, Backend::Rust14),
            Leg::Rust15 => backend_encode(data, order, mem, Backend::Rust15),
            Leg::Ours | Leg::OursUninit => {
                pippyzippy::encode(data, order, mem).expect("ours encode")
            }
        }
    }

    /// Decode `stream` (the leg asserts the stream is valid).
    pub fn decode(self, stream: &[u8], order: u32, mem: u32, size: usize) -> Vec<u8> {
        match self {
            Leg::C => c_decode(stream, order, mem, size),
            Leg::H17 => h17_decode(stream, order, mem, size),
            Leg::Turbo => turbo_decode(stream, order, mem, size),
            Leg::Rust14 => backend_decode(stream, order, mem, size, Backend::Rust14),
            Leg::Rust15 => backend_decode(stream, order, mem, size, Backend::Rust15),
            Leg::Ours => pippyzippy::decode(stream, size as u64, order, mem).expect("ours decode"),
            Leg::OursUninit => ours_uninit_decode(stream, order, mem, size),
        }
    }
}

/// The A/B arm: the shipped decode chain with an uninitialized output
/// buffer. Kept byte-identical by `tests/byte_identity.rs`'s decode gate
/// (every leg must return the plaintext).
// clippy::uninit_vec is the deliberate experiment here (that is the lever:
// skip the zero-fill for an output the decoder overwrites byte by byte).
// The buffer stays scoped: `read_exact` fills all `size` bytes before the
// Vec is returned, the error path drops it so no uninit byte escapes, and
// the regression gate pins every read path. Bench-only; `pippyzippy::decode`
// itself is unchanged unless the A/B lands.
#[allow(clippy::uninit_vec)]
fn ours_uninit_decode(stream: &[u8], order: u32, mem: u32, size: usize) -> Vec<u8> {
    use std::io::Read as _;
    let cursor = std::io::Cursor::new(stream);
    let mut decoder = pippyzippy::ppmd7::Ppmd7Decoder::new(cursor, order, mem).expect("decoder");
    // SAFETY: mirrors pippyzippy::decode, but skips the memset: capacity is
    // exactly `size`, held for a single `read_exact` that fills all `size`
    // bytes before the Vec is returned. u8 has no drop glue or invalid bit
    // patterns, and on the error path the Vec is dropped without being
    // returned, so no uninitialized byte escapes. `tests/byte_identity.rs`
    // asserts this arm's decode output equals the plaintext like every leg.
    let mut out: Vec<u8> = Vec::with_capacity(size);
    unsafe {
        out.set_len(size);
    }
    decoder.read_exact(&mut out).expect("read_exact");
    out
}
