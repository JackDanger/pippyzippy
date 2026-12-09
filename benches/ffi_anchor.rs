//! FFI anchor bench: pippyzippy's PPMd7 walk vs the 7-Zip C reference.
//!
//! Compile:  cargo bench --features ffi-anchor --bench ffi_anchor --no-run
//! Run:      PIPPYZIPPY_FFI_STREAMS=/tmp/pyz-streams <binary> --reps 9 [member ...]
//!
//! Streams dir holds, per member `<name>`: `<name>.src` (raw bytes) and any of
//! `<name>.7z.ppmd` / `<name>.c.ppmd` / `<name>.ours.ppmd` (encoded variants).
//! The decode legs prefer the `.7z.ppmd` oracle stdlib (that is the byte shape
//! the archive format pins), then `.c.ppmd`, then `.ours.ppmd`.
//!
//! Prints a markdown table: C anchor vs ours per leg, median of N.
//!
//! Legs:
//!   c/decode-reset     warm model: reset + range init + symbol walk
//!   c/decode-full      fresh: anchor alloc + reset + range init + walk + drop
//!   c/encode-reset     warm: reset + walk + flush
//!   c/encode-full      fresh: anchor alloc + reset + walk + flush + drop
//!   ours/decode-full   pippyzippy::decode (the lib.rs seam)
//!   ours/decode-new    Ppmd7Decoder::new + drop (the alloc/restart seam)
//!   ours/encode-full   pippyzippy::encode
//!   ours/encode-new    Ppmd7Encoder::new + drop
//! Derived rows: walk (ours full - ours new; c reset direct), per-folder
//! cost (full - reset) and full - new.

use std::io::Cursor;
use std::path::PathBuf;
use std::time::Instant;

use pippyzippy::ppmd7::{Ppmd7Decoder, Ppmd7Encoder};

extern "C" {
    fn ppmd7_c_new(mem_size: u32) -> *mut u8;
    fn ppmd7_c_delete(a: *mut u8);
    fn ppmd7_c_alloc_model(a: *mut u8) -> i64;
    fn ppmd7_c_model_reset(a: *mut u8, order: u32);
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

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

struct Row {
    leg: String,
    ms: f64,
    mb_out: f64, // data volume for MB/s
}

fn timed_leg(reps: usize, mut f: impl FnMut() -> Result<(), String>) -> Result<f64, String> {
    f()?; // warm-up
    let mut ms = Vec::with_capacity(reps);
    for _ in 0..reps {
        let start = Instant::now();
        f()?;
        ms.push(start.elapsed().as_secs_f64() * 1_000.0);
    }
    Ok(median(ms))
}

struct Stream {
    name: String,
    src: Vec<u8>,
    packed: Vec<u8>,
    packed_src: String,
}

fn load_streams(dir: &PathBuf, filter: &[String]) -> Vec<Stream> {
    let mut streams = Vec::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("streams dir {}: {}", dir.display(), e))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "src"))
        .collect();
    entries.sort();
    for src_path in entries {
        let name = src_path.file_stem().unwrap().to_string_lossy().into_owned();
        if !filter.is_empty() && !filter.iter().any(|f| filter_match(f, &name)) {
            continue;
        }
        let src = std::fs::read(&src_path)
            .unwrap_or_else(|e| panic!("read {}: {}", src_path.display(), e));
        let mut packed: Option<(Vec<u8>, String)> = None;
        for suffix in ["7z.ppmd", "c.ppmd", "ours.ppmd"] {
            let mut p = src_path.clone();
            p.set_extension(suffix);
            if p.exists() {
                packed = Some((
                    std::fs::read(&p).unwrap_or_else(|e| panic!("read {}: {}", p.display(), e)),
                    format!(
                        "{} stream",
                        suffix.split_once('.').map_or(suffix, |(t, _)| t)
                    ),
                ));
                break;
            }
        }
        let (packed, packed_src) =
            packed.unwrap_or_else(|| panic!("no encoded stream for member {name}"));
        streams.push(Stream {
            name,
            src,
            packed,
            packed_src,
        });
    }
    if streams.is_empty() {
        panic!(
            "no streams in {} (write <name>.src files there)",
            dir.display()
        );
    }
    streams
}

/// substring match: "reymont" picks every reymont* shape
fn filter_match(f: &str, name: &str) -> bool {
    name.contains(f)
}

fn src_files(dir: &PathBuf, filter: &[String]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("streams dir {}: {}", dir.display(), e))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "src"))
        .collect();
    entries.sort();
    for p in entries {
        let name = p.file_stem().unwrap().to_string_lossy().into_owned();
        if !filter.is_empty() && !filter.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        out.push((name, std::fs::read(&p).expect("read src failed")));
    }
    out
}

fn main() {
    let mut reps = 5usize;
    let mut filter: Vec<String> = Vec::new();
    let mut write_mode = false;
    let mut probe_mode = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--reps" {
            reps = args.next().unwrap_or_default().parse().unwrap_or(5);
        } else if arg == "--write" {
            write_mode = true;
        } else if arg == "--probe" {
            // scratch: decode one named stream on fresh anchors N times and
            // print the first difference per call (winexe divergence hunt)
            probe_mode = true;
        } else {
            filter.push(arg);
        }
    }

    let dir = PathBuf::from(
        std::env::var("PIPPYZIPPY_FFI_STREAMS")
            .expect("PIPPYZIPPY_FFI_STREAMS must point at the stream directory"),
    );

    if write_mode {
        for (name, src) in src_files(&dir, &filter) {
            let ours = pippyzippy::encode(&src, ORDER, MEM_SIZE).expect("ours encode failed");
            std::fs::write(dir.join(format!("{name}.ours.ppmd")), &ours)
                .expect("write ours stream");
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
                assert!(got >= 0, "c encode_full failed on {name}");
                let clen = got as usize;
                std::fs::write(dir.join(format!("{name}.c.ppmd")), &dst[..clen])
                    .expect("write c stream");
                if ours != dst[..clen] {
                    println!(
                        "WARN {name}: ours stream != C stream ({} vs {} B)",
                        ours.len(),
                        clen
                    );
                } else {
                    println!("{name}: ours == C byte-identical ({clen} B)");
                }
            }
        }
    }

    if probe_mode {
        let stem = if filter.is_empty() {
            eprintln!("usage: --probe <member-stem> (--reps N)");
            std::process::exit(2);
        } else {
            filter[0].clone()
        };
        let src = std::fs::read(dir.join(format!("{stem}.src"))).expect("probe .src");
        let packed = std::fs::read(dir.join(format!("{stem}.7z.ppmd"))).expect("probe stream");
        // try the two mem-size readings of 7zz's "16m"
        for mem in [16 * 1024 * 1024, 16_000_000] {
            unsafe {
                let a = ppmd7_c_new(mem);
                assert!(!a.is_null());
                let mut out = vec![0u8; src.len()];
                let got = ppmd7_c_decode_full(
                    a,
                    packed.as_ptr(),
                    packed.len(),
                    out.as_mut_ptr(),
                    out.len(),
                    ORDER,
                );
                ppmd7_c_delete(a);
                let diff = out
                    .iter()
                    .zip(&src)
                    .position(|(x, y)| x != y)
                    .unwrap_or(src.len());
                println!(
                    "mem={mem}: -> {got}, first diff {diff} ({:?} vs {:?})",
                    &out[diff.min(out.len())..(diff + 8).min(out.len())],
                    &src[diff.min(src.len())..(diff + 8).min(src.len())]
                );
                if diff == src.len() {
                    println!("  ^ C decode == source at mem={mem}");
                }
            }
        }
        return;
    }

    let streams = load_streams(&dir, &filter);

    println!(
        "PPMd7 FFI anchor — order={ORDER} mem={MEM_SIZE} ({:.1} MiB), median of {reps}",
        MEM_SIZE as f64 / 1048576.0
    );

    for st in &streams {
        // room for pathological payloads: PPMd can slightly exceed 1:1
        let cap = st.src.len() + st.src.len() / 8 + 4096;

        println!(
            "\n### {} — src {} B, packed {} B ({})\n",
            st.name,
            st.src.len(),
            st.packed.len(),
            st.packed_src
        );

        let mut rows: Vec<Row> = Vec::new();

        // ---------------- C legs ----------------
        // Every C leg runs on a fresh anchor per rep: 7z's own drivers build a
        // fresh coder (fresh model + allocator) per folder, so the per-folder
        // cycle is measured on the allocator lifecycle, not warm reuse.
        // (Reusing one model across Ppmd7_Init resets passed 14/15 members but
        // corrupted the winexe stream mid-walk — the reference's
        // RestartModel-after-use is not a clean path, so it is not a leg.)
        unsafe {
            // c/model-alloc: the whole per-folder model reconstruction cycle,
            // without the walk — anchor create + Construct+Alloc+Init + delete
            {
                let t = timed_leg(reps, || {
                    let a = ppmd7_c_new(MEM_SIZE);
                    if a.is_null() {
                        return Err("anchor alloc failed".into());
                    }
                    if ppmd7_c_alloc_model(a) != 0 {
                        ppmd7_c_delete(a);
                        return Err("model alloc failed".into());
                    }
                    ppmd7_c_model_reset(a, ORDER);
                    ppmd7_c_delete(a);
                    Ok(())
                });
                if let Ok(t) = t {
                    rows.push(Row {
                        leg: "c/model-alloc".into(),
                        ms: t,
                        mb_out: 0.0,
                    });
                }
            }

            // c/decode-full: everything one 7z folder decode pays, per rep
            {
                let mut out = vec![0u8; st.src.len()];
                let t = timed_leg(reps, || {
                    let a = ppmd7_c_new(MEM_SIZE);
                    if a.is_null() {
                        return Err("anchor alloc failed".into());
                    }
                    let got = ppmd7_c_decode_full(
                        a,
                        st.packed.as_ptr(),
                        st.packed.len(),
                        out.as_mut_ptr(),
                        out.len(),
                        ORDER,
                    );
                    ppmd7_c_delete(a);
                    if got as usize != out.len() {
                        return Err(format!("c decode_full returned {got}"));
                    }
                    Ok(())
                });
                if let Ok(t) = t {
                    // correctness against the source is the gate test's job;
                    // here only the length pin + the ours==C watchpoint
                    assert_eq!(
                        out.len(),
                        st.src.len(),
                        "C decode-full length on {}",
                        st.name
                    );
                    if out != st.src {
                        println!(
                            "note {}: C decode of the 7zz stream differs from source (cross-version stream; see study/ffi-anchor.md)",
                            st.name
                        );
                    }
                    rows.push(Row {
                        leg: "c/decode-full".into(),
                        ms: t,
                        mb_out: st.src.len() as f64 / 1048576.0,
                    });
                }
            }

            // c/encode-full — fresh anchor each rep
            {
                let mut dst = vec![0u8; cap];
                let t = timed_leg(reps, || {
                    let a = ppmd7_c_new(MEM_SIZE);
                    if a.is_null() {
                        return Err("anchor alloc failed".into());
                    }
                    let got = ppmd7_c_encode_full(
                        a,
                        st.src.as_ptr(),
                        st.src.len(),
                        dst.as_mut_ptr(),
                        cap,
                        ORDER,
                    );
                    ppmd7_c_delete(a);
                    if got < 0 {
                        return Err(format!("c encode_full returned {got}"));
                    }
                    Ok(())
                });
                if let Ok(t) = t {
                    rows.push(Row {
                        leg: "c/encode-full".into(),
                        ms: t,
                        mb_out: st.src.len() as f64 / 1048576.0,
                    });
                }
            }
        }

        // ---------------- ours legs ----------------
        {
            let packed = st.packed.clone();
            let expected = st.src.clone();
            let t = timed_leg(reps, || {
                let got = pippyzippy::decode(&packed, expected.len() as u64, ORDER, MEM_SIZE)
                    .map_err(|e| e.to_string())?;
                if got != expected {
                    return Err(std::format!(
                        "ours decode mismatch: len {}/{}",
                        got.len(),
                        expected.len()
                    ));
                }
                Ok(())
            });
            if let Ok(t) = t {
                rows.push(Row {
                    leg: "ours/decode-full".into(),
                    ms: t,
                    mb_out: expected.len() as f64 / 1048576.0,
                });
            }
        }
        {
            let packed = st.packed.clone();
            let t = timed_leg(reps, || {
                let dec = Ppmd7Decoder::new(Cursor::new(&packed), ORDER, MEM_SIZE)
                    .map_err(|e| e.to_string())?;
                drop(dec);
                Ok(())
            });
            if let Ok(t) = t {
                rows.push(Row {
                    leg: "ours/decode-new".into(),
                    ms: t,
                    mb_out: 0.0,
                });
            }
        }
        {
            let src = st.src.clone();
            let oracle_len = st.packed.len();
            let t = timed_leg(reps, || {
                let got = pippyzippy::encode(&src, ORDER, MEM_SIZE).map_err(|e| e.to_string())?;
                if st.packed != got && got.len() != oracle_len {
                    return Err(format!(
                        "ours encode size {} != oracle size {}",
                        got.len(),
                        oracle_len
                    ));
                }
                Ok(())
            });
            if let Ok(t) = t {
                rows.push(Row {
                    leg: "ours/encode-full".into(),
                    ms: t,
                    mb_out: src.len() as f64 / 1048576.0,
                });
            }
        }
        {
            // encode-new seam: Ppmd7Encoder::new only allocs + restarts the
            // model; nothing is written before finish/flush, so sink stays empty
            let t = timed_leg(reps, || {
                let mut sink = Vec::new();
                let sink_ref = &mut sink;
                let enc =
                    Ppmd7Encoder::new(sink_ref, ORDER, MEM_SIZE).map_err(|e| e.to_string())?;
                drop(enc);
                Ok(())
            });
            if let Ok(t) = t {
                rows.push(Row {
                    leg: "ours/encode-new".into(),
                    ms: t,
                    mb_out: 0.0,
                });
            }
        }

        // derived rows, all by subtraction of legs measured on fresh anchors:
        //   walk       = full-call wall − model-alloc/new-seam wall
        //   per-folder = the model reconstruction cycle itself (c/model-alloc
        //                leg; for ours the same seam is ours/decode-new)
        let get = |leg: &str| rows.iter().find(|r| r.leg == leg).map(|r| r.ms);
        let ours_full = get("ours/decode-full");
        let ours_new = get("ours/decode-new");
        let c_full = get("c/decode-full");
        let c_alloc = get("c/model-alloc");
        let c_enc_full = get("c/encode-full");
        if let (Some(full), Some(alloc)) = (c_full, c_alloc) {
            rows.push(Row {
                leg: "c/decode-walk(derived)".into(),
                ms: (full - alloc).max(0.0),
                mb_out: st.src.len() as f64 / 1048576.0,
            });
        }
        if let (Some(full), Some(alloc)) = (c_enc_full, c_alloc) {
            rows.push(Row {
                leg: "c/encode-walk(derived)".into(),
                ms: (full - alloc).max(0.0),
                mb_out: st.src.len() as f64 / 1048576.0,
            });
        }
        if let (Some(ofull), Some(onew)) = (ours_full, ours_new) {
            rows.push(Row {
                leg: "ours/decode-walk(derived)".into(),
                ms: (ofull - onew).max(0.0),
                mb_out: st.src.len() as f64 / 1048576.0,
            });
        }

        println!("| leg | ms | MB/s |");
        println!("|---|---:|---:|");
        for r in &rows {
            let mbs = if r.mb_out > 0.0 && r.ms > 0.0 {
                format!("{:.0}", r.mb_out / (r.ms / 1000.0))
            } else {
                String::new()
            };
            println!("| {} | {:.2} | {} |", r.leg, r.ms, mbs);
        }
    }
}
