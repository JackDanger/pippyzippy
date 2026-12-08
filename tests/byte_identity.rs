//! Byte-identity oracle behind `--features ffi-anchor`: every leg's PPMd7
//! output equals 7-Zip 26.06's on matched settings, and both decode
//! directions agree. Uses in-test fixtures (same generators as the unit
//! tests), not an external stream dir, so `cargo test --release --features
//! ffi-anchor --test ffi_oracle` gates the production encode/decode bytes
//! against the vendored C wherever the submodules are checked out.
//!
//! Producers checked: `c` (7-Zip 26.06 `Ppmd7z_*`), `h17` (the 2017
//! var.H-lineage C — established byte-identical to 26.06 in the audit), and
//! the native Rust claims: ppmd-rust 1.4 (the backend `ours` wraps),
//! ppmd-rust 1.5 (upgrade candidate), ppmd-turbo 0.2, and `ours` itself.

#[path = "../benches/ffi/mod.rs"]
mod ffi;

use ffi::Leg;

fn lcg(state: &mut u64) -> u8 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) as u8
}

fn lit(n: usize, seed: u64) -> Vec<u8> {
    let mut st = seed;
    (0..n).map(|_| lcg(&mut st)).collect()
}

fn zeros(n: usize) -> Vec<u8> {
    vec![0u8; n]
}

fn seq(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i & 0xFF) as u8).collect()
}

fn mixed(n: usize) -> Vec<u8> {
    // 64-byte runs + 32-byte random chunks, the unit-test `mixed` shape.
    let mut out = Vec::with_capacity(n);
    let mut st = 0xDEAD_BEEF_CAFE_BABE;
    let mut i = 0usize;
    while out.len() < n {
        let run = 64.min(n - out.len());
        out.extend(std::iter::repeat_n(b'A' + (i & 0x1F) as u8, run));
        i += 1;
        if out.len() >= n {
            break;
        }
        let chunk = 32.min(n - out.len());
        for _ in 0..chunk {
            out.push(lcg(&mut st));
        }
    }
    out.truncate(n);
    out
}

const LEGS: [Leg; 6] = [
    Leg::C,
    Leg::H17,
    Leg::Turbo,
    Leg::Rust14,
    Leg::Rust15,
    Leg::Ours,
];

const SETTINGS: [(u32, u32); 3] = [(6, 1 << 20), (2, 1 << 15), (16, 1 << 23)];

fn shapes() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("empty", vec![]),
        ("tiny", b"abc".to_vec()),
        ("lit", lit(64 * 1024, 42)),
        ("lit-256k", lit(256 * 1024, 43)),
        ("lit-seed2", lit(64 * 1024, 7)),
        ("zeros", zeros(64 * 1024)),
        ("seq", seq(64 * 1024)),
        ("mixed", mixed(256 * 1024)),
    ]
}

#[test]
fn encode_dir_byte_identity() {
    for (name, data) in shapes() {
        for (order, mem) in SETTINGS {
            let streams: Vec<(String, Vec<u8>)> = LEGS
                .iter()
                .map(|l| (l.name().to_string(), l.encode(&data, order, mem)))
                .collect();
            let c = streams.iter().find(|(n, _)| n == "c").unwrap();
            for (leg_name, stream) in &streams {
                assert_eq!(
                    stream, &c.1,
                    "shape {name} order {order} mem {mem}: {leg_name} encode differs from c"
                );
            }
            // sizes stay sane: every producer emitted the same length.
            assert!(c.1.len() <= data.len() + (data.len() >> 3) + (1 << 16));
        }
    }
}

#[test]
fn decode_dir_byte_identity() {
    for (name, data) in shapes() {
        for (order, mem) in SETTINGS {
            let anchor = Leg::C.encode(&data, order, mem);
            for leg in LEGS {
                let out = leg.decode(&anchor, order, mem, data.len());
                assert_eq!(
                    out,
                    data,
                    "leg {} decode diverges on shape {name}",
                    leg.name()
                );
            }
        }
    }
}

#[test]
fn decode_skip_end_marker_semantics() {
    // pippyzippy encodes without an end marker (what 7z stores); the
    // decoder must stop at exactly `uncompressed_size` bytes
    // (read_exact), not treat the stream as needing more.
    let data = lit(64 * 1024, 91);
    let compressed = pippyzippy::encode(&data, 6, 1 << 20).expect("encode");
    let out = pippyzippy::decode(&compressed, data.len() as u64, 6, 1 << 20).expect("decode");
    assert_eq!(out, data);
}

#[test]
fn truncated_decode_is_rejected() {
    // ours must error on a truncated stream, not emit garbage.
    let data = lit(64 * 1024, 5);
    let compressed = pippyzippy::encode(&data, 6, 1 << 20).expect("encode");
    let short = &compressed[..compressed.len() * 2 / 3];
    assert!(pippyzippy::decode(short, data.len() as u64, 6, 1 << 20).is_err());
}
