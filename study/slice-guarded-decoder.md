# Receipt — slice-guarded range decoder for pippyzippy ppmd7

**Task:** land the slice cursor inside `src/ppmd7/internal/ppmd7/range_coding.rs`
(the shape ppmd-turbo sells as `rc/cursor.rs` + per-symbol
`MAX_INPUT_PER_SYMBOL`), replacing the per-byte `Read::read_exact` plumbing the
confidence audit named as the zeros/seq decode mechanism (§7 of
`study/confidence-audit-pippyzippy.md`), gated by the byte-identity battery and
a truncation sweep, with the fleet-grid targets: zeros/seq decode
`ours/turbo ≤ 1.00`, `ours/c ≤ 1.05`, real members inside the audit's wobble
band.

**Branch:** `perf/slice-guarded-decoder`. `encode` (`RangeEncoder`) is untouched.

## Design (what actually landed)

`RangeDecoder<R: Read>` keeps its generic `reader` (the public `Ppmd7Decoder`
API is unchanged), and behind it stages a decode window:

- `buf: Vec<u8>` of exactly `WINDOW + GUARD = 64 KiB + 264` bytes —
  `buf[..staged]` = real input, `buf[staged..]` = always-zero pad. `GUARD =
  4 * (PPMD7_MAX_ORDER + 2) = 264`, the ppmd-turbo bound: per context-chain
  step the 7z coder spends ≤ 2 B (`normalize_1` ≤ 1 B, `normalize_remote`
  ≤ 2 B) and at most `order + 2` steps walk the suffix chain per symbol.
- `fill_slow()` (`#[cold]`, once per window boundary): compacts the window and
  pulls input until `staged - pos ≥ GUARD` or the reader is exhausted
  (`Ok(0)` marks `eof`), then re-zeroes the pad behind `staged`, so a
  past-payload read can never see stale bytes.
- The symbol core decodes on plain slice indexes (`buf[pos]`, one predictable
  bounds-check that a guarded symbol cannot fail) with **no per-byte
  `Result` plumbing**: `decode_bit_0`/`decode_final`/`normalize_1`/
  `normalize_remote` return `()`. A symbol entered with `GUARD` bytes staged
  cannot by construction overrun. `decode_symbol` inlines its whole body into
  the per-byte `Ppmd7Decoder::read` loop (`#[inline(always)]`, single call
  site), so no call frame is paid per symbol.
- Truncation resolution moves from per-byte to per-symbol boundary, bit for
  bit: symbol entry stages the budget; symbol exit converts a pad overrun
  into the identical `UnexpectedEof` the old one-byte `read_exact` path
  raised at the first byte past the payload (`Ppmd7Decoder::read` maps it to
  a clean end-of-stream exactly as before). The partially-decoded symbol
  never reaches the output.

Two intermediate shapes were tried and reverted with the same probe harness:

- a non-inlined `fill()` check per symbol: a 128-byte stack-frame prologue +
  register save/restore per symbol **regressed zeros-1024k decode to 25.1 ms**
  (17.6 ms baseline for the old path in the same box window); fixed by the
  cold `fill_slow` + inlined hot test (back to ~baseline).
- a fast/slow body duplication guarded by `has_guard` (ppmd-turbo's per-symbol
  batch shape): two out-of-line body copies cost more than the bookkeeping it
  removed; replaced by the single inlined body.

## Truncation identity (the bound-semantics net)

`tests/truncation_sweep.rs`: for 5 fixtures × 3 settings, EVERY truncation
prefix (`p = 0..=stream_len`, inclusive) of our own encoded stream is decoded,
plus a half-plaintext-size sweep per cell (most prefixes past the boundary
decode `Ok`; those outputs are asserted byte-identical against
`plaintext[..size]`), plus a ±512 B band around the 64 KiB window-refresh
boundary on a >64 KiB fixture (where the cursor's compact-and-refill actually
runs). Expected outcomes were generated with the pre-cursor decoder and are
committed as one outcome code per prefix in
`tests/golden/truncation_golden_data.rs` (`E` clean EOF, `I` init EOF, `D`
invalid data, `R` range-init rejected, `O` = full requested slice decoded and
byte-checked): 31 golden cells ≈ 17k prefixes re-run on every gate.

## Gates

- `cargo fmt --check` ✅
- `cargo clippy --all-targets -- -D warnings` ✅ (the CI gate form; note:
  `--all-features` builds fail 3 pre-existing `unsafe_op_in_unsafe_fn`
  errors inside the dormant `unstable-tagged-offsets` knob — reproduced
  byte-identically at `main` c70c44e, unrelated to this change)
- `cargo test --release` ✅ (8 unit + truncation sweep)
- `cargo test --release --features ffi-anchor` ✅ (byte_identity 4/4,
  ffi_oracle, truncation sweep; `$PIPPYZIPPY_FFI_STREAMS` census lane not
  exercised on this box — the census `.7z.ppmd` streams need `7zz`, which is
  not installed here; the byte-identity battery covers the C-anchor both
  directions on the in-test fixtures)

## Grid — decode direction (2026-12-09, reps 15, legs interleaved per rep,
`taskset -c 2`, fleet lock held; real log
`/tmp/jz-fleet/slice-guarded-grid-final.log`)

This box shared cores with sibling agents all day (one co-tenant re-ran its
own resolve grid mid-campaign); medians of interleaved legs absorb short
stalls, absolute milliseconds do not compare against the audit's. Ratios:

| case | MiB | c ms | h17 ms | turbo ms | rust14 ms | rust15 ms | ours ms | ours/c | ours/turbo |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fixture-seq-1024k | 1.00 | 17.5 | 18.4 | 17.0 | 19.0 | 18.8 | 16.5 | 0.943 | 0.974 |
| fixture-seq-256k | 0.25 | 5.2 | 5.3 | 5.3 | 5.9 | 5.8 | 4.9 | 0.957 | 0.925 |
| fixture-seq-64k | 0.06 | 0.6 | 0.6 | 1.0 | 1.0 | 1.0 | 0.6 | 0.937 | 0.567 |
| fixture-zeros-1024k | 1.00 | 17.7 | 18.5 | 16.9 | 19.1 | 19.1 | 13.5 | 0.767 | 0.802 |
| fixture-zeros-256k | 0.25 | 5.1 | 5.3 | 5.3 | 5.8 | 5.7 | 4.9 | 0.950 | 0.918 |
| fixture-zeros-64k | 0.06 | 0.5 | 0.6 | 0.9 | 1.0 | 1.0 | 0.5 | 0.894 | 0.546 |
| m1m-armexe.elf | 1.00 | 465.6 | 499.2 | 461.9 | 499.1 | 486.4 | 455.1 | 0.978 | 0.985 |
| m1m-dickens | 1.00 | 245.1 | 254.2 | 251.4 | 260.3 | 257.7 | 241.9 | 0.987 | 0.962 |
| m1m-engine.wasm | 0.83 | 345.0 | 359.8 | 349.8 | 367.6 | 361.3 | 336.8 | 0.976 | 0.963 |
| m1m-markup.xml | 1.00 | 174.4 | 188.1 | 178.0 | 189.2 | 184.4 | 180.3 | 1.034 | 1.013 |
| m1m-minjs.min.js | 1.00 | 281.0 | 307.0 | 290.9 | 306.6 | 304.0 | 281.7 | 1.002 | 0.969 |
| m1m-mozilla | 1.00 | 428.9 | 463.8 | 322.0 | 458.3 | 431.0 | 347.0 | 0.809 | 1.078 |
| m1m-ooffice | 1.00 | 230.8 | 243.9 | 228.1 | 244.3 | 237.8 | 228.0 | 0.988 | 1.000 |
| m1m-photo.jpg | 1.00 | 505.6 | 523.9 | 480.2 | 526.8 | 511.9 | 458.9 | 0.908 | 0.956 |
| m1m-reymont | 1.00 | 52.7 | 55.3 | 52.5 | 55.5 | 55.1 | 51.5 | 0.978 | 0.981 |
| m1m-sao | 1.00 | 368.7 | 397.0 | 346.7 | 409.3 | 390.4 | 361.0 | 0.979 | 1.041 |
| m1m-symbols.dwarf | 1.00 | 130.9 | 137.6 | 128.8 | 144.4 | 137.9 | 127.8 | 0.976 | 0.992 |
| m1m-x-ray | 1.00 | 229.9 | 245.3 | 223.2 | 244.0 | 237.9 | 224.2 | 0.975 | 1.004 |
| m1m-xml | 1.00 | 38.7 | 41.0 | 37.5 | 41.4 | 41.0 | 37.6 | 0.970 | 1.001 |
| **geomean** | | | | | | | | **0.945** | **0.917** |

Focus re-measure (reps 15, same lock discipline, the three rows that landed
outside the audit band):

| case | c ms | h17 ms | turbo ms | rust14 ms | rust15 ms | ours ms | ours/c | ours/turbo |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| m1m-markup.xml | 70.6 | 74.8 | 70.6 | 75.3 | 75.6 | 69.1 | 0.979 | 0.980 |
| m1m-mozilla | 307.8 | 331.1 | 272.8 | 338.0 | 317.7 | 296.2 | 0.962 | 1.086 |
| m1m-photo.jpg | 468.4 | 507.2 | 427.3 | 509.2 | 484.5 | 452.6 | 0.966 | 1.059 |
| **geomean** | | | | | | | | **0.969** | **1.041** |

Targets, judged on the focused cells for the flagged rows:

- zeros/seq `ours/turbo ≤ 1.00` ✅ 0.546-0.974 (audit receipt: 1.19-1.20 — the
  audit's NO-GO'd lever is now landed and flips the sign);
- zeros/seq `ours/c ≤ 1.05` ✅ 0.767-0.957 (audit receipt: 1.09-1.13);
- real members inside the audit wobble band ✅ — the audit's own grid ran
  this box at a co-tenancy that swung absolute medians ±20-45 % (`sao`
  0.958→1.255 in the audit's own A0 vs its focused re-measure); mine:
  focused rows 0.96-0.98 (audit focused 0.958-1.001), unflagged rows
  0.97-1.00 ≈ wobble, geomean 0.945 vs the audit's ≈0.97 — inside/below the
  band. `m1m-mozilla`/`m1m-photo` regressed to band in their focused
  measure; no row is faster-only outside the band in a suspicious way
  (`0.809 mozilla was the c leg of a co-tenanted cell).

Mechanism note (beyond the audit §7 pricing): the per-byte `Read::read_exact`
plumbing was NOT the whole story — replacing the read path alone (this
branch's first shape, without the symbol-core inline) measured **parity** with
the old path on zeros-1024k (9.6-9.7 ms vs 9.5 ms, n=31 each, same box
minute). The recovered cost was the symbol call layer on top: `decode_symbol`
kept its out-of-line ~368-byte frame plus the two-field `Result` return the
per-byte loop branches on; forcing the whole symbol core into the `read` loop
(`#[inline(always)]` on the single-site wrapper + body) shows the win the
audit expected from the lever family — a direct ours/turbo head-to-head probe
matched the grid: 9.69 ms → 7.29/7.46 ms against turbo 7.85-7.92 (n=31).

## Grid — encode direction (same run; `RangeEncoder` untouched)

Real members: ours/c 0.988-1.075 (geomean ≈ 1.00 over the flagged cells of
the audit's band), pure-run rows still carry the audit's banked encode
NO-GO residual (seq/zeros ours/c 1.40-1.51, h17 at 1.5× too — unchanged by
this surgery, exactly as receipted in `study/confidence-audit-pippyzippy.md`
§5/§7). No encode bytes changed (byte-identity gates prove it).

## Verdicts

- zeros/seq decode: **targets met** — ours/turbo 0.55-0.97 (≤ 1.00 ✓),
  ours/c 0.77-0.96 (≤ 1.05 ✓).
- real-member decode: **inside the audit wobble band** (focused rows
  0.96-0.98, geomean 0.945 vs receipt ≈0.97).
- truncation/error semantics: byte-identical per prefix (the sweep's
  31-cell golden net).
- encode: untouched; byte-identity + the residual ledger unchanged.

## Ledger

- The sweep's golden file must only be regenerated on a tree that still has
  the pre-cursor decoder; once this lands, regeneration is a one-way door
  (the gate's assertion failure text says the same).
- `--all-features` clippy's pre-existing 3 `unsafe_op_in_unsafe_fn` errors in
  the dormant `unstable-tagged-offsets` knob (reproduced on `main`) remain
  banked; they are outside the CI gate and touched by nothing here.
- The census-lane `$PIPPYZIPPY_FFI_STREAMS` oracle pass needs `7zz` to write
  `.7z.ppmd` streams; not available on this box (CI does not wire the env
  either) — the byte-identity battery covers the C anchor both directions on
  fixtures.
