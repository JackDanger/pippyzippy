//! Truncation sweep: for ≥ 5 fixtures × 3 settings, EVERY truncation prefix of
//! the encoded stream must decode-or-error EXACTLY as the pre-slice-cursor
//! implementation does — byte-identical output AND identical error.
//!
//! The old decoder read one byte per normalize step through
//! `Read::read_exact(&mut [u8; 1])` (so a truncated stream raised
//! `UnexpectedEof` at the first byte past EOF, mid-symbol, and
//! `Ppmd7Decoder::read` mapped that to a clean end-of-stream). The goldens in
//! `tests/truncation_golden_data.rs` pin the behavior at every prefix length
//! `p = 0..=stream_len` (inclusive: the full stream decodes) as one outcome
//! code per prefix index, for two requested sizes per cell:
//! - `full`: the drop-everything sweep; error identity per prefix;
//! - `half`: with the requested size cut in half, most prefixes decode `Ok`
//!   and the sweep asserts the output is byte-identical to
//!   `plaintext[..size]` (`O` codes), so wrong-bytes regressions on truncated
//!   input fail loudly;
//! - `band`: one large fixture sweeps a ±1 KiB band around the decode
//!   window's 64 KiB refill boundary, where the slice cursor's
//!   compact-and-refill path actually runs.
//!
//! Regenerate (only on a tree that still carries the per-byte read path) with
//! `PIPPYZIPPY_WRITE_TRUNCATION_GOLDENS=<path> cargo test --release --test
//! truncation_sweep`, then move the written file over
//! `tests/truncation_golden_data.rs`.

mod golden {
    // generated data lives outside tests/ top level so cargo does not pick
    // it up as its own (empty) test target
    include!("golden/truncation_golden_data.rs");
}

/// Outcome codes: one char per prefix length (index = bytes kept).
/// `E` clean-EOF truncation, `I` init-stage EOF, `D` invalid data,
/// `R` range-decoder init rejected, `O` decoded to exactly the requested size
/// (the sweep then asserts the output is byte-identical to
/// `plaintext[..size]` at generation time, so `O` never encodes wrong bytes).
fn outcome_code(err: &str) -> &'static str {
    match err {
        "PPMd backend error: failed to fill whole buffer" => "E",
        "PPMd backend error: Io error: failed to fill whole buffer" => "I",
        "PPMd backend error: Error during PPMd decoding" => "D",
        "PPMd backend error: Could not initialize the range decoder" => "R",
        _ => "O",
    }
}

/// Outcome char → its meaning, for gate failure messages.
fn code_name(code: u8) -> &'static str {
    match code {
        b'E' => "clean EOF (read_exact UnexpectedEof)",
        b'I' => "init-stage EOF (range decoder header)",
        b'D' => "invalid data (Error during PPMd decoding)",
        b'R' => "range decoder init rejected",
        _ => "decoded the requested size",
    }
}

fn gen_zeros_16k() -> Vec<u8> {
    vec![0u8; 16 * 1024]
}

fn gen_seq_16k() -> Vec<u8> {
    (0..16 * 1024).map(|i| (i & 0xFF) as u8).collect()
}

fn gen_mixed_4k() -> Vec<u8> {
    let n = 4 * 1024;
    let mut out = Vec::with_capacity(n);
    let mut rand_state: u64 = 0xDEAD_BEEF_CAFE_BABE;
    let mut i = 0usize;
    while out.len() < n {
        let run_len = 64.min(n - out.len());
        out.extend(std::iter::repeat_n(
            b'A'.wrapping_add((i & 0x1F) as u8),
            run_len,
        ));
        i += 1;
        for _ in 0..(32.min(n - out.len())) {
            rand_state = rand_state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            out.push((rand_state >> 33) as u8);
        }
    }
    out
}

fn gen_lit_2k() -> Vec<u8> {
    let mut state: u64 = 42;
    (0..2048)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as u8
        })
        .collect()
}

/// Invented prose: a fixed paragraph cycled with small counters, so the model
/// trains like on real text while the bytes stay reproducible.
fn gen_text_8k() -> Vec<u8> {
    const PARA: &str = "the quick model walks the suffix chain and finds a short \
match on every repeat, then takes an escape and learns the next byte; each \
pass trains one more context, the escape frequency rises and falls, and the \
stream stays ever so slightly better compressed than the pass before it. ";
    let n = 8 * 1024;
    let mut out = Vec::with_capacity(n);
    let mut i = 0u32;
    while out.len() < n {
        out.extend_from_slice(PARA.as_bytes());
        out.extend_from_slice(format!(" pass {i}> ").as_bytes());
        i += 1;
    }
    out.truncate(n);
    out
}

/// (fixture name, generator). Generators are the unit-test shapes resized.
type Fixture = (&'static str, fn() -> Vec<u8>);

static FIXTURES: &[Fixture] = &[
    ("zeros-16k", gen_zeros_16k),
    ("seq-16k", gen_seq_16k),
    ("mixed-4k", gen_mixed_4k),
    ("lit-2k", gen_lit_2k),
    ("text-8k", gen_text_8k),
];
static SETTINGS: &[(u32, u32)] = &[(6, 1 << 20), (2, 65536), (16, 524288)];

/// One sweep cell: the outcome char for every truncation prefix of one
/// fixture × settings at one requested output size. `lo`/`hi` bound the
/// swept prefix indices; indices past the stream collapse onto the full
/// stream (one outcome), so the loop caps there.
fn sweep_cell(data: &[u8], order: u32, mem: u32, size: usize, lo: usize, hi: usize) -> String {
    let full = pippyzippy::encode(data, order, mem).expect("encode");
    let mut codes = Vec::new();
    for p in lo..=hi.min(full.len()) {
        let prefix = &full[..p];
        let code = match pippyzippy::decode(prefix, size as u64, order, mem) {
            Ok(out) => {
                assert_eq!(out, &data[..size], "prefix {p} decoded to something else");
                "O"
            }
            Err(e) => outcome_code(&e.to_string()),
        };
        codes.push(code);
    }
    codes.concat()
}

#[test]
fn truncation_sweep_matches_old_decoder() {
    let mut rows: Vec<(String, u32, u32, String, String)> = Vec::new();
    for (name, gen) in FIXTURES {
        let data = gen();
        for (order, mem) in SETTINGS {
            let full_len = data.len();
            let half = full_len / 2;
            let t_cell = std::time::Instant::now();
            for (tag, size) in [("full", full_len), ("half", half)] {
                let codes = sweep_cell(&data, *order, *mem, size, 0, usize::MAX);
                rows.push((name.to_string(), *order, *mem, tag.to_string(), codes));
            }
            eprintln!("cell {name} o{order} m{mem}: {:?}", t_cell.elapsed());
        }
    }

    // window-refresh band: the stream is > 64 KiB so the cursor's
    // compact-and-refill runs inside it; the band borders the boundary
    // (±512 B is orders beyond the per-symbol input bound of ≤ 264 B).
    const BAND_LO: usize = (1 << 16) - 512;
    const BAND_HI: usize = (1 << 16) + 512;
    {
        let mut state: u64 = 42;
        let data: Vec<u8> = (0..64 * 1024)
            .map(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) as u8
            })
            .collect();
        let codes = sweep_cell(&data, 6, 1 << 20, data.len(), BAND_LO, BAND_HI);
        rows.push((
            "lit-64k-band".to_string(),
            6,
            1 << 20,
            "band".to_string(),
            codes,
        ));
    }

    if let Some(path) = std::env::var_os("PIPPYZIPPY_WRITE_TRUNCATION_GOLDENS") {
        let path = path.to_string_lossy().into_owned();
        let mut out = String::new();
        // plain comments: the file is include!()d, where inner doc comments
        // are invalid
        out.push_str(
            "// GENERATED by tests/truncation_sweep.rs (PIPPYZIPPY_WRITE_TRUNCATION_GOLDENS)\n",
        );
        out.push_str("// with the pre-slice-cursor decoder. Do not edit by hand; regenerate.\n\n");
        out.push_str("/// (fixture name, order, mem_size, size tag (full|half|band),\n");
        out.push_str("///  outcome per swept prefix len p (full/half: p = 0..=stream_len;\n");
        out.push_str("///  band: p in BAND_LO..=BAND_HI around the 64 KiB refresh):\n");
        out.push_str("///  E clean EOF, I init EOF, D invalid data, R range-init rejected,\n");
        out.push_str(
            "///  O decoded exactly `size` bytes (byte-identical to the checked plaintext slice)\n",
        );
        out.push_str("pub static GOLDEN: &[(&str, u32, u32, &str, &str)] = &[\n");
        for (name, order, mem, tag, codes) in &rows {
            out.push_str(&format!(
                "    (\"{name}\", {order}, {mem}, \"{tag}\",\n        {codes:?}),\n"
            ));
        }
        out.push_str("];\n");
        std::fs::write(&path, &out).unwrap_or_else(|e| panic!("write {path}: {e}"));
        eprintln!("wrote {} golden rows to {path}", rows.len());
        for (name, order, mem, tag, codes) in &rows {
            let o = codes.matches('O').count();
            eprintln!(
                "  {name}/order {order}/mem {mem}/{tag}: {} prefixes, {o} 'O'",
                codes.len()
            );
        }
        return;
    }

    // The gate: every cell must match the golden byte for byte, and the golden
    // row set must stay in lockstep with the sweep (catches generator drift).
    let golden = golden::GOLDEN;
    assert_eq!(
        rows.len(),
        golden.len(),
        "sweep cell count changed; some regressions would go unseen — regenerate the golden data (only while the per-byte read path still exists!)"
    );
    for ((name, order, mem, tag, codes), (gname, gorder, gmem, gtag, gcodes)) in
        rows.iter().zip(golden)
    {
        assert_eq!(
            (name.as_str(), *order, *mem, tag.as_str()),
            (*gname, *gorder, *gmem, *gtag),
            "sweep cell key drifted from golden"
        );
        assert_eq!(
            codes.len(),
            gcodes.len(),
            "{name} {tag}: swept prefix count changed"
        );
        for (p, (newc, oldc)) in codes.bytes().zip(gcodes.bytes()).enumerate() {
            assert_eq!(
                newc,
                oldc,
                "{name} {tag} prefix {p}: truncation outcome changed (old: {}, new: {}) — \
                 breaks the old decoder's byte/error identity",
                code_name(oldc),
                code_name(newc),
            );
        }
    }
}
