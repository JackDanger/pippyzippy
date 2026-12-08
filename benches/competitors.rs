//! PPMd7 confidence grid: ours vs the vendored competitors, decode and
//! encode directions, matched settings (order + mem_size from the case
//! files).
//!
//! `PIPPYZIPPY_FFI_STREAMS=<dir> cargo bench --features ffi-anchor --bench
//! ffi_anchor -- [--reps N] [--make-case DIR] [--order N] [--mem N]
//! [--only dec|enc] [filter..]`
//!
//! `--make-case DIR`: for every `*.bin` under `$PIPPYZIPPY_FFI_STREAMS`,
//! encode with the `c` leg (7-Zip 26.06) at `--order`/`--mem` (defaults
//! order 6 / 16 MiB = pippyzippy's DEFAULT_ORDER / DEFAULT_MEM_SIZE) and
//! write `*.case` files into DIR. The grid itself then reads `*.case` from
//! `$PIPPYZIPPY_FFI_STREAMS`.
//!
//! Grid: legs interleave per rep; each cell is the median wall over the
//! reps. Prints two markdown tables (decode, encode): ms per leg, then
//! ours/c (the C floor) and ours/turbo (the fastest independent native
//! competitor), plus geomean rows.

#[path = "ffi/mod.rs"]
mod ffi;

use std::time::Instant;

use ffi::Leg;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Encode every `*.bin` under `$PIPPYZIPPY_FFI_STREAMS` into `out_dir` as
/// `.case` files with the `c` leg at matched settings.
fn make_cases(out_dir: &str, order: u32, mem: u32) {
    let dir = std::env::var("PIPPYZIPPY_FFI_STREAMS").expect("set PIPPYZIPPY_FFI_STREAMS");
    let dir = std::path::PathBuf::from(dir);
    let mut bins: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{dir:?}: {e}"))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "bin"))
        .collect();
    bins.sort();
    assert!(!bins.is_empty(), "no *.bin under {dir:?}");
    std::fs::create_dir_all(out_dir).expect("create out dir");
    for bin in &bins {
        let data = std::fs::read(bin).unwrap_or_else(|e| panic!("{bin:?}: {e}"));
        let stream = Leg::C.encode(&data, order, mem);
        let mut file = Vec::with_capacity(21 + stream.len() + data.len());
        file.push(order as u8);
        file.extend_from_slice(&mem.to_le_bytes());
        file.extend_from_slice(&(data.len() as u64).to_le_bytes());
        file.extend_from_slice(&(stream.len() as u64).to_le_bytes());
        file.extend_from_slice(&stream);
        file.extend_from_slice(&data);
        let name = bin
            .file_name()
            .unwrap()
            .to_string_lossy()
            .replace(".bin", ".case");
        let out = std::path::Path::new(out_dir).join(name);
        std::fs::write(&out, &file).unwrap_or_else(|e| panic!("{out:?}: {e}"));
        eprintln!("{}: {} raw bytes", out.display(), data.len());
    }
}

fn main() {
    let mut reps = 7usize;
    let mut order = pippyzippy::DEFAULT_ORDER;
    let mut mem = pippyzippy::DEFAULT_MEM_SIZE;
    let mut make_case: Option<String> = None;
    let mut only = String::from("dec+enc");
    let mut filters: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(mut a) = args.next() {
        match a.as_str() {
            "--reps" => reps = args.next().expect("--reps N").parse().unwrap(),
            "--make-case" => make_case = Some(args.next().expect("--make-case DIR")),
            "--order" => order = args.next().expect("--order N").parse().unwrap(),
            "--mem" => mem = args.next().expect("--mem N").parse().unwrap(),
            "--only" => only = args.next().expect("--only dec|enc|dec+enc").to_string(),
            "--bench" => {} // consumed by the harness
            _ => filters.push(std::mem::take(&mut a)),
        }
    }
    if let Some(out) = make_case {
        make_cases(&out, order, mem);
        return;
    }

    let streams: Vec<_> = ffi::cases()
        .into_iter()
        .filter(|c| filters.is_empty() || filters.iter().any(|f| c.name.contains(f.as_str())))
        .collect();
    assert!(!streams.is_empty(), "set PIPPYZIPPY_FFI_STREAMS");
    let legs = Leg::all();
    let ours_idx = legs.iter().position(|l| *l == Leg::Ours).unwrap();
    let c_idx = legs.iter().position(|l| *l == Leg::C).unwrap();
    let turbo_idx = legs.iter().position(|l| *l == Leg::Turbo).unwrap();

    for direction in ["dec", "enc"] {
        if !only.split('+').any(|d| d == direction) {
            continue;
        }
        println!("\n## {direction}\n");
        print!("| case | MiB |");
        for l in &legs {
            print!(" {} ms |", l.name());
        }
        println!(" ours/c | ours/turbo |");
        print!("|---|---:|");
        for _ in &legs {
            print!("---:|");
        }
        println!("---:|---:|");

        let mut geomean = (0f64, 0f64); // (sum ln ours/c, sum ln ours/turbo)
        let mut count = 0f64;
        for case in &streams {
            let mut t: Vec<Vec<f64>> = vec![Vec::new(); legs.len()];
            for _ in 0..reps {
                for (i, &l) in legs.iter().enumerate() {
                    let t0 = Instant::now();
                    let out = match direction {
                        "dec" => l.decode(&case.stream, case.order, case.mem, case.data.len()),
                        _ => l.encode(&case.data, case.order, case.mem),
                    };
                    t[i].push(t0.elapsed().as_secs_f64() * 1e3);
                    std::hint::black_box(out);
                }
            }
            let m: Vec<f64> = t.into_iter().map(median).collect();
            let ours = m[ours_idx];
            let r_c = ours / m[c_idx];
            let r_t = ours / m[turbo_idx];
            print!(
                "| {} | {:.2} |",
                case.name,
                case.data.len() as f64 / (1 << 20) as f64
            );
            for v in &m {
                print!(" {v:.1} |");
            }
            print!(" {r_c:.3} | {r_t:.3} |");
            geomean.0 += r_c.ln();
            geomean.1 += r_t.ln();
            count += 1.0;
            println!();
        }
        print!("| **geomean** | |");
        for _ in &legs {
            print!(" |");
        }
        println!(
            " **{:.3}** | **{:.3}** |",
            (geomean.0 / count).exp(),
            (geomean.1 / count).exp()
        );
    }
}
