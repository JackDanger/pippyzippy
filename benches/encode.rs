use criterion::{black_box, criterion_group, criterion_main, Criterion, Throughput};

use crate::fixtures::{mixed, random_seeded, sequential, zeros};

/// Criterion wall for the shipped encode API over the unit-test fixture
/// shapes. The competitor grid lives in `benches/ffi_anchor.rs`; see
/// `study/confidence-audit-pippyzippy.md`.
fn bench_encode(c: &mut Criterion) {
    let order = pippyzippy::DEFAULT_ORDER;
    let mem = pippyzippy::DEFAULT_MEM_SIZE.min(1 << 20);
    for (name, gen) in [
        ("zeros", zeros as fn(usize) -> Vec<u8>),
        ("sequential", sequential),
        ("mixed", mixed),
    ] {
        let data = gen(64 * 1024);
        let stream = pippyzippy::encode(&data, order, mem).expect("encode");
        let decoded = pippyzippy::decode(&stream, data.len() as u64, order, mem).expect("decode");
        assert_eq!(decoded, data, "bench fixture roundtrip");
        let mut group = c.benchmark_group(format!("encode/{name}"));
        group.throughput(Throughput::Bytes(data.len() as u64));
        group.bench_function("64k_order6_1m", |b| {
            b.iter(|| {
                let out = pippyzippy::encode(black_box(&data), order, mem).expect("encode");
                black_box(out);
            });
        });
        group.finish();
    }
}

fn bench_encode_random(c: &mut Criterion) {
    // near-incompressible: encode mostly walks the escape/model path.
    let data = random_seeded(64 * 1024);
    let order = pippyzippy::DEFAULT_ORDER;
    let mem = pippyzippy::DEFAULT_MEM_SIZE.min(1 << 20);
    let stream = pippyzippy::encode(&data, order, mem).expect("encode");
    let decoded = pippyzippy::decode(&stream, data.len() as u64, order, mem).expect("decode");
    assert_eq!(decoded, data);
    let mut group = c.benchmark_group("encode/literal-heavy");
    group.throughput(Throughput::Bytes(data.len() as u64));
    group.bench_function("64k_order6_1m", |b| {
        b.iter(|| {
            let out = pippyzippy::encode(black_box(&data), order, mem).expect("encode");
            black_box(out);
        });
    });
    group.finish();
}

#[cfg(test)]
mod fixtures {
    pub fn zeros(n: usize) -> Vec<u8> {
        vec![0u8; n]
    }
    pub fn sequential(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i & 0xFF) as u8).collect()
    }
    pub fn random_seeded(n: usize) -> Vec<u8> {
        let mut state: u64 = 42;
        (0..n)
            .map(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) as u8
            })
            .collect()
    }
    pub fn mixed(n: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(n);
        let mut state: u64 = 0xDEAD_BEEF_CAFE_BABE;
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
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                out.push((state >> 33) as u8);
            }
        }
        out.truncate(n);
        out
    }
}

criterion_group!(benches, bench_encode, bench_encode_random);
criterion_main!(benches);
