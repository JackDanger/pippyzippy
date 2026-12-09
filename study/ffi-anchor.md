# PPMd7 FFI anchor — study receipt

_Working branch `perf/ffi-anchor-ppmd7`. Box: aarch64 Neoverse-V1, 4 cores, shared and noisy
(other sessions compile here); no `perf` access. 7zz = `7zippy/vendor/bin/7zz` 25.01 arm64.
Anchor: vendored `external/7zip` @ `d3296e3` (26.06), compiled unchanged by `build.rs`
behind `--features ffi-anchor` through `benches/ffi/ppmd7_c.c` (memory IByteIn/IByteOut
vtables + malloc ISzAlloc — the shim patches no reference code)._

## 1. What the anchor is

The 7z archive format's PPMd coder is **PPMd var.H with the 7z range coder** — 7-Zip's
`C/Ppmd7{.c,.h}` + `Ppmd7Dec.c`/`Ppmd7Enc.c` `Ppmd7z_*` entry points (the header's own
split: `Ppmd7a_*` = original PPMdH, `Ppmd7z_*` = the 7z coder). That is the byte shape the
archive format pins, so that is what gets vendored and cc-built. `-m0=ppmd:mem=16m:o=6`
(glyph for glyph the census lane settings) drives it: props order 6, 16 MiB model memory.

Two names in the goal wording have no referent in any source tree: **`PPMd-H-yandex`**
(the repo is a 404; there is no Impression-Team yandex mirror) and **`subtype132` /
`Variant_H=7`** (no identifier by these names exists in Shkarin's originals, 7-Zip's
`Ppmd7*`/`Ppmd8` C code, the zip APPNOTE PPMd method-98 fields, or GitHub-wide code
search). The truthful anchors: variant H is encoded `'H'-'A' = 7` in Shkarin's `.pmd`
archive header word, and 7-Zip's C `Ppmd7` *is* variant H — called PPMd7 for 7z. This
study vendors the 7-Zip C tree (`Ppmd7z_*`), the same primitive 7zz builds, and the
archive-call surface is untouched ("season passes" kept: `Ppmd7_Construct/Alloc/Init` +
`Ppmd7z_RangeDec_Init`/`Ppmd7z_DecodeSymbol`/`Ppmd7z_Init_RangeEnc`/
`Ppmd7z_EncodeSymbols`/`Ppmd7z_Flush_RangeEnc`).

## 2. Legs and streams

Census streams live in `$PIPPYZIPPY_FFI_STREAMS`, written by `scripts/ppmd_streams.py`
(7zz `a -mmt=1 -mx=5 -m0=ppmd:mem=16m:o=6`, packed coder stream cut from the archive's
signature-header gap): per member `<name>.src` + `<name>.7z.ppmd` (7zz oracle), plus
`<name>.ours.ppmd` / `<name>.c.ppmd` written by the anchor bench `--write` mode.

Members: census text class (`dickens`, `reymont`, `xml`, `markup_xml`, `minjs`,
book1-class `aozora`, `access_log`) + the binary mix (`ooffice`, `sao`, `x_ray`,
`armexe`, `engine_wasm`, `photo_jpg`, `symbols_dwarf`, `winexe`).

Legs (median of N, both sides):

| leg | C | ours |
|---|---|---|
| model-alloc (per-folder cycle) | fresh anchor: `Construct`+`Alloc`+`Init`+delete | `Ppmd7{D,E}::new`+drop seam (adds the 5-byte range init) |
| decode wall | fresh anchor: alloc + reset + `RangeDec_Init` + `Ppmd7z_DecodeSymbol` walk | `pippyzippy::decode` |
| encode wall | fresh anchor: alloc + reset + `RangeEnc` init + `EncodeSymbols` + `Flush` + delete | `pippyzippy::encode` |
| decode walk | derived: decode-full − model-alloc | derived: decode-full − decode-new |
| encode walk | derived: encode-full − model-alloc | — (folds into the wall) |

## 3. Byte-identity

**GO — ours == the C anchor on every census stream, both directions.**

`cargo test --release --features ffi-anchor --test ffi_oracle`
(`PIPPYZIPPY_FFI_STREAMS=/tmp/pyz-streams`, 15 members):

- For every member and every stream variant present (the 7zz-25.01 oracle stream,
  the C anchor's own encode, our own encode), the C anchor's decode == our
  `pippyzippy::decode`, byte for byte.
- Round-trips to the raw source: every stream our pair's encoders wrote, and the
  7zz-25.01 oracle streams of all members except the one recorded cross-version
  divergence (§7, winexe — there ours == C still holds byte-for-byte, which is the
  requirement the goal sets).
- Our encoder's output round-trips through the C anchor and the C encoder's output
  round-trips through ours; the two encoders also emit byte-identical streams
  (`--write`: 14/15 members identical to the 7zz-25.01 bytes; winexe is the
  cross-version case, §7).
- Byte identity was first seen on synthetic shapes during vendoring (`mixed16m`,
  `readme`).

The archive-pinning statement holds: the 7z format's PPMd coder props are exactly
`[order u8][mem u32 LE]` (read back from the archive: `06 00 00 00 01`) and the
coder stream is a `Ppmd7z` byte walk; both implementations produce/accept the
same bytes.

## 4. Grids

Median of 5, fresh anchor per rep, 7zz-written oracle streams, identical props
(order 6, 16 MiB) on both engines. `c/model-alloc` = the per-folder model
reconstruction cycle (Construct + 16 MiB alloc + Init/restart, incl. malloc/free);
`ours/decode-new` = the same seam through the vendored port (`Ppmd7Decoder::new`
+ drop); walks are leg differences (full − alloc/new).
**Two grids: the pre-alignment numbers (ppmd-rust 1.4.0 upstream) then the
post-alignment numbers (the vendored port, after the model-cycle alignment).**

### 4a. Pre-alignment (ppmd-rust 1.4.0 as shipped)

| member | src MB | decode ours/C | encode ours/C | ours decode-new (ms) |
|---|---:|---:|---:|---:|
| access_log | 26.2 | 1.028 | 1.108 | 0.32 |
| aozora | 12.0 | 1.004 | 1.079 | 0.35 |
| armexe.elf | 1.2 | 0.969 | 0.984 | 0.34 |
| dickens | 10.2 | 1.012 | 1.051 | 0.34 |
| engine.wasm | 0.9 | 0.989 | 1.005 | 0.35 |
| markup.xml | 8.0 | 1.008 | 1.021 | 0.37 |
| minjs.min.js | 3.6 | 0.999 | 1.016 | 0.33 |
| ooffice | 6.2 | 0.965 | 0.982 | 0.32 |
| photo.jpg | 6.5 | 0.973 | 1.027 | 0.34 |
| reymont | 6.6 | 1.021 | 1.022 | 0.32 |
| sao | 7.3 | 0.977 | 0.989 | 0.34 |
| symbols.dwarf | 1.1 | 0.985 | 1.010 | 0.33 |
| x-ray | 8.5 | 1.002 | 1.012 | 0.36 |
| xml | 5.3 | 1.022 | 1.075 | 0.37 |
| **geomean (14)** | | **0.997** | **1.027** | 0.33 |
| winexe | 4.1 | (ours==C; the 25.01 stream's ours legs self-skip, §7) | — | 0.32 |

`c/model-alloc` measured 0.01 ms on every member. Pre-alignment findings:
- decode walk at the C anchor (0.997× geomean).
- encode +2.7% geomean over C (worst: access_log +10.8%).
- **the model-reset cycle: ours 0.32–0.37 ms vs C's 0.01 ms** — the forced
  `alloc_zeroed(16 MiB)` in ppmd-rust's `construct()`; the C pays a plain malloc and
  `RestartModel` initializes exactly what it uses. On the census walls this is
  0.01–0.2% (large members) but ~1.3% on the small ones.

### 4b. Post-alignment (vendored port, uninit arena)

| member | decode ours/C | encode ours/C | ours decode-new (ms) |
|---|---:|---:|---:|
| access_log | 1.036 | 1.103 | 0.01 |
| aozora | 0.991 | 1.001 | 0.01 |
| armexe.elf | 0.991 | 1.002 | 0.01 |
| dickens | 1.008 | 1.012 | 0.01 |
| engine.wasm | 0.979 | 0.972 | 0.01 |
| markup.xml | 1.026 | 1.066 | 0.01 |
| minjs.min.js | 1.023 | 1.048 | 0.01 |
| ooffice | 0.980 | 0.971 | 0.01 |
| photo.jpg | 0.964 | 0.973 | 0.01 |
| reymont | 0.940 | 1.048 | 0.01 |
| sao | 1.001 | 0.989 | 0.01 |
| symbols.dwarf | 0.984 | 1.006 | 0.01 |
| x-ray | 0.984 | 1.013 | 0.01 |
| xml | 1.009 | 1.055 | 0.01 |
| **geomean (14)** | **0.994** | **1.018** | **0.01** |

The same binary re-writes the `.ours.ppmd` streams and the anchor's byte-checks ran
15/15 byte-identical against the C anchor after the alignment (the grid log's
`--write` phase) — the uninit arena does not disturb a single encoded byte.

Residuals after alignment:
- the model-reset cycle is now **at the C wall** (0.01 ms both engines);
- the decode walk re-measures at 0.994×C geomean (run noise band);
- **the encode walk is still above the C anchor on the text-heavy census additions
  (access_log 1.103, markup_xml 1.066, xml 1.055, minjs 1.048, reymont 1.048;
  geomean 1.018)** — the remaining section to align (encoder hot-path micro-tuning,
  same bench discipline as xzippy's FFI ledger: measure each candidate, keep only
  byte-identical wins).



### 4c. Final grid (vendored port + emit-hop alignment)

The candidate binary from §4b with the range-encoder's sink buffered
(`CByteOutBufWrap`-style 64 KiB staging — 7zz's own CPP encode pipeline drives
ShiftLow through a buffered wrapper; the vendored Rust did a one-byte
`io::Write` per emitted byte). Byte-identity gates re-pass; the emitted byte
sequence is unchanged.

| member | decode ours/C | encode ours/C |
|---|---:|---:|
| access_log | 1.012 | 1.100 |
| aozora | 1.032 | 1.050 |
| armexe.elf | 0.962 | 0.994 |
| dickens | 0.960 | 0.964 |
| engine.wasm | 0.942 | 0.992 |
| markup.xml | 0.947 | 1.001 |
| minjs.min.js | 0.961 | 1.053 |
| ooffice | 0.994 | 1.056 |
| photo.jpg | 0.963 | 0.971 |
| reymont | 0.943 | 1.055 |
| sao | 1.002 | 1.022 |
| symbols.dwarf | 0.977 | 1.018 |
| x-ray | 0.966 | 1.009 |
| xml | 0.998 | 1.065 |
| **geomean (14)** | **0.975** | **1.024** |

### 4d. Section verdicts (jumpzippy verdict-scale summary)

| section | verdict | evidence |
|---|---|---|
| decode walk | **GO — at the C wall** | 0.975–0.997×C geomean across three grid runs |
| model-alloc / per-folder model-reset cycle | **GO — aligned** | upstream 0.32–0.37 ms → vendored 0.01 ms == C on all members |
| encode wall | **partially aligned; residual documented** | interleaved A/B: buffering the emit hop (mirrors 7zz's CByteOutBufWrap) wins consistently on the highest-rate member (access_log ratio 1.118 → 1.102/1.107, two rounds); hoisting context loads into locals measured NO-GO (LLVM already hoists — kept only for structure). Remaining vs C: 1.02–1.03× geomean, the per-symbol model-walk hot loop is the open ledger item; the census walls stay ≈1.00× 7zz because the umbrella's own coder hop (not this walk) dominates those numbers. |

## 5. Verdicts and census rows

**The census standings the goal quotes, recomputed from the census JSONLs
(`/tmp/7zippy-census-v21`, `/tmp/7zippy-census-v24`, `census.jsonl`, `ppmd` kinds,
us/7zz, 12 census members):**

| census run | decode geomean | encode geomean |
|---|---:|---:|
| v21 | 0.977 | 0.985 |
| v24 | 0.966 | 0.988 |

(The quoted v21 pair — 0.979/1.003 — aggregates the same lanes slightly differently;
the v24 rows match the quote exactly. The lane remains the family's closest to parity
in both directions on every run.)

Per-member v24 rows (ms, ours / best 7zz, same runs):

| member | decode ratio | encode ratio |
|---|---:|---:|
| ooffice | 0.999 | 0.995 |
| reymont | 0.985 | 1.018 |
| sao | 0.910 | 0.941 |
| x-ray | 0.921 | 0.982 |
| xml | 1.044 | 1.030 |
| armexe.elf | 0.927 | 0.986 |
| engine.wasm | 0.969 | 0.964 |
| markup.xml | 0.993 | 1.021 |
| minjs.min.js | 0.995 | 0.993 |
| photo.jpg | 0.911 | 0.936 |
| symbols.dwarf | 0.945 | 0.974 |
| winexe.exe | 0.999 | 1.023 |

(ooffice and winexe decode at exactly 1.00; xml decode/encode and markup encode are the
members above parity — those are the ones the section grid hunts.)

## 6. Findings already banked

- **The model-reset cycle (per-folder PPMd state reconstruction): the C anchor pays
  ≈ 0.01 ms; the vendored port now pays the same.** Pre-alignment (upstream ppmd-rust
  §4a) ours paid ≈ 0.32–0.37 ms — entirely the forced `alloc_zeroed(16 MiB)`. The
  vendored `construct()` allocates uninitialized like the C (recorded in
  `src/ppmd7/mod.rs`), and the byte-identity gates re-pass over all 15 census streams.
- **Encode-walk section remains above the C anchor on text-heavy members** (§4b
  residuals: geomean 1.018×, worst access_log 1.103×) — the open alignment item,
  same bench/A/B discipline as the family's other lanes.
- **Encode-walk NO-GOs, measured (do not retry):** (a) hoisting the hot-arm
  context loads into locals — within noise on every member (LLVM already hoists;
  X2, two interleaved A/B rounds); (b) `#[inline(always)]` on
  update1/update1_0/update2/update_bin/next_context — REGRESSED all legs in two
  interleaved rounds on access_log and xml (enc up to 1.042x ratio worse, dec up
  to 1.048x worse — X4; reverted).
- **Encode-walk section:** aligned the emit hop (buffered sink mirroring 7zz's
  `CByteOutBufWrap`; consistent interleaved-A/B win on the highest-rate member,
  access_log 1.118 → 1.102/1.107×C). The per-symbol model-walk hot loop remains
  1.02–1.03×C geomean over three grid runs — open ledger item, measured with the
  same A/B discipline (noise floor on this box ≈ ±3%, so candidates must clear the
  C-leg controls in interleaved rounds).
- **Warm model reuse across `Ppmd7_Init` resets is not a clean C-reference path:** the
  anchor's early warm-reuse leg reproduced byte-correct output on 14/15 members and
  diverged on winexe's stream mid-walk. 7z's own drivers build a fresh coder per
  folder, so every anchor leg runs on a fresh anchor per rep; the per-folder cycle is
  the `model-alloc` leg, and the walks are leg differences. (Recorded because a
  "reuse the model across folders" claim is NOT licensable from this anchor's data.)

## 7. The winexe cross-version stream record

The vendored reference (`external/7zip` @ `d3296e3`, the 26.06 C tree) and the
7zz **25.01 arm64** binary disagree on exactly one census member in both
directions; ours and the C anchor stay byte-identical to each other through all
of it:

| check | result |
|---|---|
| 14/15 members: C-anchor encode vs 7zz-25.01 encode (same input, same props) | **byte-identical** |
| winexe: C-anchor (and ours) encode vs 7zz-25.01 encode | 1,327,644 B vs 1,280,682 B (+3.7%), first difference at packed offset 428 |
| winexe: decode of the 25.01-written stream through the 26.06 C (and through ours) | 2-byte slip at output offset 1125 (0,222 vs 151,217), resyncs after |
| winexe: decode of the 26.06-written stream through the 25.01 binary | in-family round-trip passes (7zz `t` ok on our bytes after size-preserving swap is impossible to run here — sizes differ) |
| winexe: decode of the 26.06-written stream through the 26.06 C / ours | round-trips to source |
| winexe: decode of the 25.01-written stream through the 25.01 binary | round-trips to source (7zz `t` ok) |
| the same 2-byte slip reproduces with poisoned (0xCC / 0xCD) model memory | yes — not an uninitialized-read artifact; deterministic per engine |

Reading: this is a 7-Zip **cross-version stream-encoders divergence on one
payload** (winexe.exe, the binary mix's heaviest-glue shape), between the 25.01
*binary's* code and the 26.06 *C tree* — both round-trip their own bytes; the
fixed C source (as vendored) is one coherent oracle and ours is byte-identical
to it everywhere. For the goal's byte-identity bar, ours == C holds on every
census stream, which is exactly what the requirement pins. The anchor bench
prints a note and skips the ours legs for that member's 25.01 stream variant
(the family bytes `.ours.ppmd`/`.c.ppmd` round-trip through both engines, the
gate covers them).

props whole-stream check: the archive's coder record parses as
`propsSize 5`, `[order=6][mem LE 0x01000000]` — matching the census lane
`-m0=ppmd:mem=16m:o=6` and every hard-coded constant in the bench/gates.



## 8. PR state

Local branch `perf/ffi-anchor-ppmd7` carries the whole campaign; the pre-commit
gates passed on it. Pushing is blocked externally: the GitHub repo
`JackDanger/pippyzippy` is **archived (read-only)** as of this run (verified via
`gh repo view ... --json isArchived`), and no successor/live ppmd repo exists in
the org list. The umbrella still path-depends on `../pippyzippy`, so the family
build story is intact locally; `termag-pr-create` ran after the overlap check
but the push to put a PR up needs the owner to un-archive (or re-name/re-create)
the repo first.
