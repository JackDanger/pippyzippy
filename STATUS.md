# pippyzippy STATUS

**Current focus:** Phase 2 native PPMd7 core (vendored, `src/ppmd7`). The FFI-anchor
campaign runs 7-Zip's C Ppmd7 reference (`external/7zip` @ d3296e3, the `Ppmd7z_*`
archive calls — PPMd var.H with the 7z range coder) as the bench oracle behind the
`ffi-anchor` feature: decode walks at the C anchor, the model-reset cycle is aligned,
the encode-walk section is the open alignment item.

| Piece | Status |
|---|---|
| encoder/decoder (entry points) | ✅ `src/lib.rs::decode/encode`, signatures unchanged (7zippy parity) |
| round-trip test | ✅ |
| oracle (7zz round-trip) | ✅ (via 7zippy layer5) |
| ffi-anchor vendoring (`external/7zip` @ d3296e3, `benches/ffi/ppmd7_c.c`, cc in `build.rs`) | ✅ |
| anchor byte-identity gates (`tests/ffi_oracle` over 15 census streams; ours==C both directions) | ✅ (winexe's 25.01-binary stream is a recorded 7zip cross-version case, study §7) |
| census oracle streams (`scripts/ppmd_streams.py`; 12 census members + dickens + book1-class) | ✅ |
| anchor grids (walls + model-alloc + derived walks, median-of-5) | ✅ (study §4a/§4b: decode 0.997×C pre / 0.994×C post) |
| model-reset cycle measurement | ✅ (C ≈ 0.01 ms vs upstream ours ≈ 0.32 ms — `alloc_zeroed(16 MiB)`) |
| align: model-cycle (drop the forced zeroing) | ✅ vendored port (`src/ppmd7`), per-folder 0.32→0.01 ms == C |
| align: encode walk (emit hop buffered, mirrored CByteOutBufWrap) | 🟡 emit hop done; hot-loop residual 1.02–1.03×C (ledger item) |
| streaming | ⬜ |
| fuzz | ⬜ |
| confidence-audit competitor grid (`benches/competitors`, study/confidence-audit-pippyzippy.md) | ✅ vendored ppmd-h / ppmd-turbo / ppmd-rust-1.5 legs; real-member decode ≤ C anchor (geomean ≈ 0.97), encode residual ≈ +2.5 %C (open ledger), run-shape rows receipted NO-GO |
| slice-guarded range decoder (`study/slice-guarded-decoder.md`, branch `perf/slice-guarded-decoder`) | ✅ decode window + per-symbol 264 B input guard in `src/ppmd7/internal/ppmd7/range_coding.rs`; zeros/seq decode ours/turbo 0.55–0.97, ours/c 0.77–0.96 (the audit §7 lever landed); truncation sweep pins per-prefix byte/error identity (`tests/truncation_sweep.rs` + golden data) |

**Confidence audit (2026-12-08, branch `perf/confidence-competitors`, stacked on this PR):** the competitor set (ppmd-turbo, ppmd-rust 1.4/1.5.2, the pyppmd 2017 var.H-lineage C) is vendored behind `--features ffi-anchor`; byte-identity gates pin ours == C == every competitor in both directions; per-section verdicts and the NO-GO ledger live in `study/confidence-audit-pippyzippy.md`.

**Phase 1 backend (superseded):** `ppmd-rust v1.4.0` (pure-Rust PPMd7 port,
CC0/MIT-0 license).
**Phase 2 (now):** the ppmd7 core is vendored into `src/ppmd7` (from ppmd-rust v1.4.0,
CC0/MIT-0; provenance + the one perf change recorded in `src/ppmd7/mod.rs`) with the
model-cycle alignment applied; decode/encode entry signatures are unchanged.
Acceptance bars from the FFI-anchor grids: decode ≤ C anchor (met, 0.994× geomean),
encode walk at the C anchor (open, 1.018× geomean).

Symbols: ⬜ not started, 🟡 in progress, ✅ done, ❌ blocked.
