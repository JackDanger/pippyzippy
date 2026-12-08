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

**Phase 1 backend (superseded):** `ppmd-rust v1.4.0` (pure-Rust PPMd7 port,
CC0/MIT-0 license).
**Phase 2 (now):** the ppmd7 core is vendored into `src/ppmd7` (from ppmd-rust v1.4.0,
CC0/MIT-0; provenance + the one perf change recorded in `src/ppmd7/mod.rs`) with the
model-cycle alignment applied; decode/encode entry signatures are unchanged.
Acceptance bars from the FFI-anchor grids: decode ≤ C anchor (met, 0.994× geomean),
encode walk at the C anchor (open, 1.018× geomean).

Symbols: ⬜ not started, 🟡 in progress, ✅ done, ❌ blocked.
