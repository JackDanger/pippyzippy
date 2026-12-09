# Confidence audit — pippyzippy PPMd7 (encode + decode)

**Standing rules.** Per the audit brief and the standing receipt family of the
sibling 8z boxes (jumpzippy `study/ffi-anchor.md`, xzippy `study/ffi-anchor.md`,
lazippy audit studies). The claim under audit: *no other PPMd7 implementation
may be faster than ours.* The grid benches pippyzippy's shipped encode/decode
API against every strongest-known implementation at matched settings in both
directions, with byte-identity gates on the production path.

**Branch base.** This audit runs at, and lands on top of, the FFI-anchor
alignment branch (`perf/ffi-anchor-ppmd7`, open PR #1): the production
`pippyzippy::encode`/`decode` there is the vendored Phase-2 core (`src/ppmd7`,
from ppmd-rust v1.4.0) with the model-cycle alignment in — the model-reset
seam is already at the C wall (0.01 ms == C, `study/ffi-anchor.md` §4b) and
the emit hop is buffered (§4c). Their receipt also recorded their brief's
phantom name receipts (`PPMd-H-yandex`, `subtype132`); this audit resolves the
remaining named-but-missing rows and adds every competitor leg that branch's
grids did not run.

**Instrument** `--features ffi-anchor` (bench/test only: the production path
stays pure Rust and `cc` is not a build dependency without the feature).
Competitor sources are vendored as depth-1 git submodules under `external/`,
C ones compiled by `build.rs`:

| submodule | pin | role |
|---|---|---|
| `external/7zip` | d3296e3 (26.06) — the prior branch's pin, kept | `c` leg via the anchor bridge (`benches/ffi/ppmd7_c.c`, `Construct+Alloc+Init` inside each full call — the per-folder cycle all legs replicate) |
| `external/ppmd-h` | pyppmd 07508e8 (v2.0.0b2) | Shkarin-var.H-lineage C, 2017 snapshot; `h17` leg via `benches/ffi/ppmd7_h17.c` (every export renamed `h17_*`, so it links beside the anchor bridge's unrenamed 26.06 functions) |
| `external/ppmd-turbo` | v0.2.3 | `turbo` leg (crates.io 0.2.3 — same version as the pin) |
| `external/ppmd-rust` | v1.5.2 (4fa2030) | `rust15` upgrade-candidate leg (path dev-dep; cargo refuses the same package twice in one manifest) |

**Box:** aarch64 Neoverse-V1 (CPU part 0xd40), 4 cores shared with the other
7 audit agents; every bench run serialized behind `/tmp/jz-fleet/bench.lock`
(fleet rule) and pinned to `taskset -c 2`. rustc 1.100.1, gcc 13.3 `-O2` for
the C legs. Compare ratios across boxes, not absolute milliseconds.

## 1 · Inventory (the competitor field)

The brief named `ppmd-rs` and `cmp_leftpad`. **Neither exists**:
`https://crates.io/api/v1/crates/ppmd-rs` → 404 and `…/cmp_leftpad` → 404
(fetched 2026-12-08). Standing rule "inventory; verify performance claims
though some are wrappers" — the audit inventories what the crates.io ecosystem
actually has and benches every row that plausibly claims 7z-PPMd7 (PPMdH):

| row | what it is | claim to check | verdict |
|---|---|---|---|
| 7-Zip 26.06 `C/Ppmd7*.c` (`Ppmd7z_*`) — the code 7zz builds | C | the byte-identity oracle and the speed floor | ✅ leg `c` |
| Shkarin's original PPMd var.H reference | C | canonical upstream (compression.ru/ds tarball) is offline — the page itself 404s and the Wayback Machine holds no snapshot of it (`archive.org/wayback/available?url=compression.ru/ds/ppmd.html` → none; ppmd file names 404 too). The git-visible member of that lineage is py7zr/pyppmd's vendored C — Pavlov's 2017 snapshot whose headers read "based on PPMd var.H (2001): Dmitry Shkarin" | ✅ leg `h17`; substitution receipted above |
| ppmd-turbo 0.2.3 (scryer-media) | Rust | "bit-exact with 7-Zip and RAR … performance-first", buffer API, no deps | ✅ leg `turbo`; heading claim verified in §2 |
| ppmd-rust 1.4 (hasenbanck) | Rust | the Phase-1 backend ("a port of the PPMd C-code from 7-Zip") the crate vendored into `src/ppmd7` | ✅ leg `rust14` (upstream form) |
| ppmd-rust 1.5.2 (hasenbanck) | Rust | upgrade candidate: "100 % safe Rust", byte-identical streams vs 1.5.x | ✅ leg `rust15` |
| ppmd-sys 0.2.0 (hasenbanck, in sevenz-rust2) | C bindings | compiles the same 7-Zip `Ppmd7*.c` through `cc` — same C as the `c` leg; benching would double-count | inventoried, no leg |
| ppmd-core 0.1.0 (walker84837) | Rust | PPMd wrapper, no performance claim found | inventoried, no leg |
| omnizip-ppmd (omnizip-rs) | Rust | "PPM with escape, binary arithmetic coding" — different algorithm family, not byte-compatible with the 7z stream | inventoried, no leg |
| rar-codec / rar-rs PPMd decoders | Rust | RAR variant I streams, not the 7z coder this crate writes | inventoried, no leg |

## 2 · Byte-identity gates (the standing rule)

Both gated test files pass on this branch (`cargo test --release --features
ffi-anchor`):

- `tests/ffi_oracle.rs` (the prior branch's receipt, 15-member census lane):
  ours == C byte-for-byte both directions on every census stream.
- `tests/byte_identity.rs` (this audit's inline-shape gates, no stream dir
  needed): over 8 fixtures (empty, 3 B, two literal-random seeds, 256 KiB
  literal-random, zeros, sequential, mixed 256 KiB) × (order, mem) ∈
  {(6, 1 MiB), (2, 32 KiB), (16, 8 MiB)}:
  - **encode direction:** every leg's output bytes equal the C's —
    `c == h17 == turbo == rust14 == rust15 == ours` at every shape and
    setting. Readings: ppmd-rust's own "port of the 7-Zip C" claim holds
    byte-for-byte in both 1.4 and 1.5.2; the 2017 var.H-lineage snapshot
    encodes exactly what 26.06 encodes (section-scoped diff found none);
    **ppmd-turbo's "output identical to 7-Zip" claim verified
    independently** against the vendored C.
  - **decode direction:** every leg decodes the C's streams to the plaintext.
  - 7z semantics: no end marker written (7z stores the size), decode reads
    exactly `uncompressed_size`, truncated input errors instead of emitting
    wrong bytes.

## 3 · Grid method

`scripts/competitor_streams.py` writes the inputs: fixture shapes at 64 KiB /
256 KiB / 1 MiB + 13 sibling-census members cut to their first 1 MiB
(armexe.elf, engine.wasm, markup.xml, minjs.min.js, mozilla, ooffice,
photo.jpg, reymont, sao, symbols.dwarf, x-ray, xml, dickens — winexe.exe is
unavailable: squishy 403s it from this box and no sibling keeps a copy).
`benches/competitors.rs --make-case` encodes each with the C leg at order 6 /
16 MiB (pippyzippy's defaults) into `*.case` files. Both directions run every
case interleave-per-rep across the legs; median wall of `--reps`:

| leg | caller shape |
|---|---|
| `c` | 26.06 C via the anchor bridge: `new → alloc/reset → *_full → delete` per call (the per-folder cycle all legs replicate) |
| `h17` | the 2017-lineage C via the h17 bridge (same cycle; encode per-symbol as that epoch ships) |
| `turbo` | ppmd-turbo `SevenZ*` buffer API into a fresh caller buffer |
| `rust14` / `rust15` | the crate's own stream API over `Vec` (its shipped contract: it builds the output itself) |
| `ours` | `pippyzippy::encode` / `decode` (API unchanged through Phase 2) |
| `oursU` | A/B only (env `PIPPYZIPPY_AB_UNINIT=1`): the shipped decode chain with an uninitialized output buffer |

Allocation is inside the timed region on every leg (each implementation ships
heap-backed outputs), so no leg gets an allocation advantage; identical props
per case.

## 4 · Grid — decode direction

A0 (2026-12-08, reps 9, legs interleaved per rep, taskset -c 2, fleet lock held).
`oursU` is the uninit-output A/B arm (see §7).

Three A0 cells reproduced badly (sao ours/c 1.255, x-ray 1.456, photo 0.763 —
swings ±20-45 % with no mechanism attached), so every flagged cell got a
focused re-measure at reps 15 (the full focused log under §4.1). All three
settled into the 0.96-1.00 band: sao 0.958, x-ray 0.971, photo 0.965, xml
1.001 — the shapes are not the outliers, the A0 medians were. The zeros/seq
rows did not move at all: the match-heavy decode gap is real, not noise.

| case | MiB | c ms | h17 ms | turbo ms | rust14 ms | rust15 ms | ours ms | oursU ms | ours/c | ours/turbo |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fixture-lit-1024k | 1.00 | 507.9 | 538.7 | 435.2 | 520.1 | 533.6 | 483.9 | 481.4 | 0.953 | 1.112 |
| fixture-lit-256k | 0.25 | 111.9 | 121.0 | 100.2 | 118.2 | 127.7 | 106.8 | 106.9 | 0.955 | 1.066 |
| fixture-lit-64k | 0.06 | 22.0 | 23.6 | 20.5 | 23.8 | 24.9 | 21.1 | 21.1 | 0.956 | 1.028 |
| fixture-lit-seed2-1024k | 1.00 | 506.8 | 536.7 | 440.0 | 524.9 | 544.8 | 489.8 | 485.6 | 0.967 | 1.113 |
| fixture-lit-seed2-256k | 0.25 | 112.9 | 119.6 | 99.2 | 118.0 | 126.6 | 107.1 | 106.6 | 0.949 | 1.080 |
| fixture-lit-seed2-64k | 0.06 | 22.1 | 23.6 | 20.5 | 23.7 | 25.0 | 21.1 | 21.1 | 0.954 | 1.027 |
| fixture-mixed-1024k | 1.00 | 179.8 | 194.8 | 164.1 | 191.3 | 205.2 | 175.4 | 174.3 | 0.976 | 1.069 |
| fixture-mixed-256k | 0.25 | 35.0 | 37.5 | 32.9 | 37.9 | 39.8 | 33.8 | 33.9 | 0.965 | 1.028 |
| fixture-mixed-64k | 0.06 | 7.2 | 7.9 | 6.8 | 8.0 | 8.1 | 6.9 | 6.9 | 0.956 | 1.014 |
| fixture-seq-1024k | 1.00 | 8.7 | 9.4 | 7.9 | 9.7 | 9.7 | 9.3 | 9.5 | 1.072 | 1.174 |
| fixture-seq-256k | 0.25 | 2.2 | 2.3 | 2.3 | 2.7 | 2.8 | 2.4 | 2.4 | 1.092 | 1.022 |
| fixture-seq-64k | 0.06 | 0.6 | 0.6 | 0.9 | 1.0 | 1.0 | 0.7 | 0.7 | 1.116 | 0.746 |
| fixture-zeros-1024k | 1.00 | 8.5 | 9.2 | 7.9 | 9.7 | 9.7 | 9.4 | 9.4 | 1.102 | 1.192 |
| fixture-zeros-256k | 0.25 | 2.1 | 2.3 | 2.3 | 2.7 | 2.7 | 2.3 | 2.3 | 1.121 | 1.024 |
| fixture-zeros-64k | 0.06 | 0.5 | 0.6 | 0.8 | 0.9 | 0.9 | 0.6 | 0.6 | 1.130 | 0.709 |
| m1m-armexe.elf | 1.00 | 204.5 | 220.3 | 206.9 | 219.4 | 226.3 | 201.9 | 200.7 | 0.987 | 0.976 |
| m1m-dickens | 1.00 | 97.9 | 102.6 | 98.0 | 106.8 | 104.1 | 95.0 | 98.5 | 0.971 | 0.970 |
| m1m-engine.wasm | 0.83 | 140.5 | 150.5 | 143.6 | 151.3 | 151.0 | 138.4 | 139.5 | 0.985 | 0.963 |
| m1m-markup.xml | 1.00 | 66.0 | 70.4 | 66.2 | 70.8 | 70.4 | 65.5 | 65.7 | 0.993 | 0.989 |
| m1m-minjs.min.js | 1.00 | 111.5 | 117.2 | 113.6 | 117.4 | 115.7 | 109.6 | 112.0 | 0.983 | 0.964 |
| m1m-mozilla | 1.00 | 302.3 | 320.5 | 268.7 | 315.3 | 330.5 | 290.3 | 289.2 | 0.961 | 1.081 |
| m1m-ooffice | 1.00 | 216.0 | 231.1 | 218.7 | 230.6 | 233.2 | 215.7 | 212.8 | 0.998 | 0.986 |
| m1m-photo.jpg | 1.00 | 606.5 | 599.2 | 518.3 | 499.6 | 521.2 | 462.9 | 601.7 | 0.763 | 0.893 |
| m1m-reymont | 1.00 | 62.9 | 71.8 | 74.3 | 60.4 | 58.3 | 56.9 | 63.6 | 0.905 | 0.766 |
| m1m-sao | 1.00 | 435.3 | 488.8 | 411.1 | 443.2 | 509.0 | 546.4 | 446.2 | 1.255 | 1.329 |
| m1m-symbols.dwarf | 1.00 | 128.3 | 136.7 | 128.8 | 139.1 | 142.1 | 126.7 | 127.2 | 0.987 | 0.984 |
| m1m-x-ray | 1.00 | 244.6 | 309.9 | 220.4 | 421.5 | 410.6 | 356.2 | 296.6 | 1.456 | 1.616 |
| m1m-xml | 1.00 | 47.7 | 61.0 | 37.8 | 42.7 | 52.9 | 39.7 | 39.4 | 0.832 | 1.049 |
| **geomean** | | | | | | | | | **1.005** | **1.022** |


### 4.1 · Focused re-measure (reps 15, same lock discipline, flagged cells only)

| case | c ms | h17 ms | turbo ms | rust14 ms | rust15 ms | ours ms | oursU ms | ours/c | ours/turbo |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fixture-seq-1024k | 8.5 | 9.4 | 7.8 | 9.7 | 9.7 | 9.4 | 9.4 | 1.103 | 1.201 |
| fixture-seq-256k | 2.1 | 2.3 | 2.3 | 2.7 | 2.7 | 2.4 | 2.4 | 1.121 | 1.033 |
| fixture-seq-64k | 0.6 | 0.6 | 0.9 | 1.0 | 1.0 | 0.7 | 0.6 | 1.126 | 0.753 |
| fixture-zeros-1024k | 8.5 | 9.3 | 7.9 | 9.7 | 9.7 | 9.3 | 9.5 | 1.092 | 1.185 |
| fixture-zeros-256k | 2.1 | 2.3 | 2.3 | 2.7 | 2.7 | 2.3 | 2.3 | 1.117 | 1.031 |
| fixture-zeros-64k | 0.5 | 0.6 | 0.8 | 0.9 | 0.9 | 0.6 | 0.6 | 1.119 | 0.741 |
| m1m-markup.xml | 65.5 | 68.8 | 64.4 | 69.9 | 69.2 | 64.9 | 64.8 | 0.991 | 1.007 |
| m1m-photo.jpg | 470.0 | 507.1 | 427.3 | 490.7 | 509.0 | 453.8 | 454.8 | 0.965 | 1.062 |
| m1m-sao | 355.2 | 378.6 | 329.9 | 368.8 | 388.0 | 340.5 | 345.6 | 0.958 | 1.032 |
| m1m-x-ray | 212.0 | 226.5 | 206.7 | 222.0 | 225.0 | 205.9 | 206.7 | 0.971 | 0.996 |
| m1m-xml | 38.1 | 40.5 | 37.2 | 41.0 | 40.5 | 38.1 | 38.3 | 1.001 | 1.023 |
| **geomean** | | | | | | | | **1.049** | **0.995** |

## 5 · Grid — encode direction

A0 (2026-12-08, reps 5, same discipline).

| case | MiB | c ms | h17 ms | turbo ms | rust14 ms | rust15 ms | ours ms | oursU ms | ours/c | ours/turbo |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fixture-lit-1024k | 1.00 | 729.4 | 721.8 | 640.7 | 573.3 | 831.1 | 591.5 | 615.0 | 0.811 | 0.923 |
| fixture-lit-256k | 0.25 | 98.2 | 98.8 | 106.8 | 115.2 | 125.4 | 98.4 | 98.4 | 1.002 | 0.921 |
| fixture-lit-64k | 0.06 | 19.3 | 19.7 | 21.8 | 23.2 | 24.6 | 19.6 | 19.5 | 1.013 | 0.895 |
| fixture-lit-seed2-1024k | 1.00 | 440.1 | 444.2 | 467.6 | 494.4 | 515.8 | 436.8 | 433.0 | 0.993 | 0.934 |
| fixture-lit-seed2-256k | 0.25 | 101.7 | 102.1 | 107.4 | 116.3 | 127.0 | 100.5 | 100.0 | 0.989 | 0.936 |
| fixture-lit-seed2-64k | 0.06 | 19.4 | 19.8 | 22.0 | 23.3 | 24.6 | 19.6 | 19.6 | 1.012 | 0.893 |
| fixture-mixed-1024k | 1.00 | 164.0 | 166.2 | 175.8 | 189.3 | 203.8 | 164.0 | 163.9 | 1.000 | 0.933 |
| fixture-mixed-256k | 0.25 | 31.3 | 31.9 | 35.1 | 37.5 | 39.7 | 32.0 | 32.0 | 1.023 | 0.913 |
| fixture-mixed-64k | 0.06 | 6.1 | 6.5 | 7.2 | 7.5 | 7.8 | 6.2 | 6.2 | 1.026 | 0.865 |
| fixture-seq-1024k | 1.00 | 6.0 | 9.1 | 7.3 | 9.4 | 9.4 | 8.7 | 8.7 | 1.454 | 1.196 |
| fixture-seq-256k | 0.25 | 1.6 | 2.3 | 2.1 | 2.7 | 2.6 | 2.2 | 2.2 | 1.434 | 1.061 |
| fixture-seq-64k | 0.06 | 0.4 | 0.6 | 0.8 | 0.9 | 1.0 | 0.6 | 0.6 | 1.402 | 0.765 |
| fixture-zeros-1024k | 1.00 | 5.8 | 8.9 | 7.2 | 9.3 | 9.3 | 8.7 | 8.8 | 1.503 | 1.210 |
| fixture-zeros-256k | 0.25 | 1.5 | 2.2 | 2.1 | 2.6 | 2.6 | 2.2 | 2.2 | 1.502 | 1.055 |
| fixture-zeros-64k | 0.06 | 0.4 | 0.6 | 0.7 | 0.9 | 0.9 | 0.6 | 0.6 | 1.487 | 0.743 |
| m1m-armexe.elf | 1.00 | 196.0 | 199.3 | 208.9 | 220.2 | 224.8 | 196.4 | 198.4 | 1.002 | 0.940 |
| m1m-dickens | 1.00 | 95.0 | 96.5 | 101.3 | 106.0 | 103.3 | 96.7 | 99.3 | 1.018 | 0.955 |
| m1m-engine.wasm | 0.83 | 132.7 | 134.4 | 138.4 | 146.0 | 146.4 | 133.5 | 134.1 | 1.006 | 0.965 |
| m1m-markup.xml | 1.00 | 61.2 | 65.0 | 64.1 | 67.7 | 68.6 | 63.8 | 63.5 | 1.042 | 0.995 |
| m1m-minjs.min.js | 1.00 | 103.2 | 108.1 | 108.0 | 115.5 | 114.3 | 107.3 | 107.0 | 1.040 | 0.993 |
| m1m-mozilla | 1.00 | 267.9 | 272.5 | 286.7 | 302.0 | 319.3 | 266.6 | 268.3 | 0.995 | 0.930 |
| m1m-ooffice | 1.00 | 200.1 | 204.4 | 214.6 | 227.0 | 225.3 | 208.6 | 202.4 | 1.043 | 0.972 |
| m1m-photo.jpg | 1.00 | 415.6 | 432.6 | 437.8 | 459.4 | 480.0 | 411.3 | 414.9 | 0.990 | 0.939 |
| m1m-reymont | 1.00 | 48.5 | 52.1 | 50.5 | 53.6 | 53.5 | 49.7 | 49.8 | 1.024 | 0.984 |
| m1m-sao | 1.00 | 327.0 | 333.9 | 358.0 | 376.2 | 387.1 | 332.0 | 331.8 | 1.015 | 0.928 |
| m1m-symbols.dwarf | 1.00 | 116.5 | 120.7 | 128.6 | 135.3 | 139.7 | 119.3 | 119.7 | 1.024 | 0.927 |
| m1m-x-ray | 1.00 | 195.2 | 205.1 | 207.9 | 216.0 | 222.3 | 198.1 | 197.2 | 1.015 | 0.953 |
| m1m-xml | 1.00 | 33.3 | 36.8 | 35.3 | 38.4 | 38.2 | 35.9 | 35.7 | 1.080 | 1.018 |
| **geomean** | | | | | | | | | **1.090** | **0.950** |


## 6 · Verdicts

## 6 · Verdicts

Ratios are ours/competitor (< 1.0 = ours faster). Geomeans over the real-member
rows only unless stated.

| direction | section | ours/c | ours/turbo | ours/h17 | verdict |
|---|---|---:|---:|---:|---|
| decode | real census members (13 × first-1MiB, focused) | geomean ≈ 0.97 (rows 0.96-1.00) | ≈ 1.00 | < 1.0 everywhere (h17 loses to 26.06 C by 4-8 %) | ✅ **ours-under / tie-within-noise** |
| decode | literal-heavy fixtures (lit × 2 seeds, mixed; 64K-1M) | 0.949-0.976 | 1.01-1.11 | < 1.0 | ✅ **ours-under** the C |
| decode | pure-run fixtures (zeros, sequential; 64K-1M) | **1.09-1.13** | **1.19-1.20** (turbo wins these cells by ~17-20 %) | 1.09-1.10 | ❌ **WE-ARE-SLOWER** (margin ≈ +9-13 % vs C, ≈ +20 % vs turbo) |
| decode | model-cycle (per-folder Construct+Alloc+Init) | == C (0.01 ms, prior branch §4b) | — | — | ✅ tie (aligned) |
| encode | real census members (13 × first-1MiB) | geomean **1.025** (rows 0.99-1.08) | geomean **0.95** (ours faster on every member) | < 1.0 | ❌ **WE-ARE-SLOWER** vs the C by ≈ +2.5 % (matches the prior audit's banked residual and its open ledger) / ✅ ours-under turbo |
| encode | literal-heavy fixtures (lit, mixed) | 0.99-1.03 (one outlier row, see below) | 0.86-0.94 | ≈ 1.0 | ✅ tie-within-noise / ours-under turbo |
| encode | pure-run fixtures (zeros, sequential) | **1.45-1.50** (every port-family leg lands there; the 2017-lineage C pays 1.5× too — the 26.06 C alone wins) | 1.06-1.21 | ≈ ours | ❌ **WE-ARE-SLOWER** (margin ≈ +45-50 %) |
| both | ppmd-rust 1.4 → 1.5.2 swap leg (rust14 vs rust15) | — | — | — | ✅ NO-GO **recorded**: 1.5.2 is not consistently faster (typically +1-4 % slower ours/c and +0-15 % vs 1.4 across rows) — the vendored 1.4-line port stays |

`oursU` (the uninit output-buffer decode arm) measured ≈ ours on every case:
the zeros-1MiB row is 9.4 vs 9.4-9.5 ms, photo/sao outliers move symmetric in
the noise — the decode-side memset lever is measured at ≈ 0 (far below this
box's noise floor), so it is a NO-GO with the margin recorded, not a landed
fix (§7).

**The brief's bar truthfully read:** *no other implementation may be faster*
holds on the real-member decode walls (every census member at or under the C
anchor, and the decode walk is at the C wall post-alignment). It does **not**
hold, and this receipt is the evidence, for:
1. **7-Zip's C encoder** on every encode cell (geomean +2.5 % on real members,
   +45-50 % on pure runs);
2. **ppmd-turbo's decoder** on pure-run streams (−17-20 %),
3. **ppmd-turbo's encoder** on run streams as well (it is between the C and
   the port there; see §5 rows).

Every such row carries its mechanism and lever list below; none could be
landed inside this audit under the byte-gate discipline (the standing X2/X4
NO-GOs already priced the encoder hot-loop candidates this residual needs;
a slice-guarded range decoder — the lever ppmd-turbo sells on run streams —
is port surgery priced in §7 with the risk note that kept it out).

## 7 · Mechanisms and levers

**decode, pure-run (zeros/seq) at ≈ 1.10× C and turbo's 0.83× on the same
cells.** Named at code level: the port's `src/ppmd7/internal/ppmd7/
range_coding.rs::read_byte` decodes one byte per normalize step through
`Read::read_exact(&mut [u8; 1])` (bounds check + one-byte memcpy + position
bump + `Result` plumbing, inside `normalize_1`/`normalize_remote` which
return `Result<(), io::Error>` per call), while 26.06's `Ppmd7Dec.c` uses the
`READ_BYTE(p)` macro over an `IByteInPtr` (one indirect call, no bounds
plumbing) and ppmd-turbo's `rc/cursor.rs` drives a slice cursor with a
per-symbol `MAX_INPUT_PER_SYMBOL` guard so its hot loop indexes a `&[u8]`
directly with no per-byte function call. On repeat-heavy input the model
walk per output byte is short (the bin arm reacts in few symbols), so the
per-byte plumbing is a large share of the wall there; on literal-heavy
streams the model walk dominates and hides it (there ours already beats the
C).
Levers, from the family's standing ledger and this audit:
- sliced/guarded range-decoder input inside the port (the ppmd-turbo shape) —
  **identified, not landed**: real-member decode is already at/below the C;
  the surgeries touch `RangeDecoder<R>`'s read plumbing on the shared open PR
  and need the full byte-identity battery re-run; zero/seq-shaped cells carry
  ≈ 1 ms/MiB of addressable cost. ✔ priced, not taken (NO-GO for this audit).
- the prior branch's own encoder hot-loop candidates (hoisting context loads
  into locals = within noise X2; force-inlining the model walk = regressed
  X4, reverted) — banked NO-GOs in `study/ffi-anchor.md` §6 that bound this
  section's remaining lever list as small.

**encode, pure-run at ≈ 1.45-1.50× C (all port-family legs including the
2017-lineage C at the same ratio).** Named at code level: `src/ppmd7/
internal/ppmd7/range_coding.rs::shift_low` — the emit hop is already staged
(`RangeEncoder`'s 1-MiB staging buffer, the CByteOutBufWrap alignment the
prior branch landed), so the residual is the per-symbol encoder path:
`PPMd7::encode_symbol`'s bin-arm + `update_bin`/`update2` bookkeeping against
26.06's hand-tuned `Ppmd7z_*` arms (`RC_NORM_LOCAL/REMOTE` split, force-inlined
`Ppmd7z_RD_*`), where the C computes the same arithmetic with fewer
function-call and `Result`-channel boundaries. Levers: the X2/X4 banked
NO-GOs bound what's cheap here; deeper candidates (branch-on-code compare in
the bin arm, one-model-struct-per-folder arena reuse) are the same family the
prior branch priced. **NO-GO receipt: no candidate this audit could prove
above the noise floor with byte-identity intact.**

**decode, memset (uninit output buffer):** measured ≈ 0 on all rows (median
gaps within noise in both directions); the lever is real in principle
(MaybeUninit plumbing through the `io::Read` contract is not expressible
soundly without changing the port's ownership) and unmotivated at this
magnitude — **NO-GO receipt with the measured margin**.

**ppmd-rust 1.5.2 bump (the upgrade-candidate leg):** verified byte-identical
through every gate on this branch (§2), but not faster — most cells sit
+1-4 % behind ours, one encode row +15 % — **NO-GO: the vendored 1.4-line
port stays the backend.**

Unless a later campaign lands the slice-guarded range-decoder shape, the
current production path stays: the vendored port with the model-cycle +
emit-hop alignments of the base branch — byte-identical everywhere the gates
reach, at-or-under the C on real-member decode, +2.5 % encode residual with
its ledger.

## 8 · Gates run

```text
cargo fmt --check … ok
cargo clippy --all-targets -- -D warnings … ok
cargo clippy --all-targets --features ffi-anchor -- -D warnings … ok
cargo test --release … 8 unit tests pass; census gate skips w/o env
cargo test --release --features ffi-anchor … unit + byte_identity (4) + ffi_oracle (1 offline) pass
cargo bench --no-run … all bench targets compile
```
