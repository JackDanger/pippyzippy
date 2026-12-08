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

## 5 · Grid — encode direction

## 6 · Verdicts

## 7 · Mechanisms and levers

## 8 · Gates run

```text
cargo fmt --check … ok
cargo clippy --all-targets -- -D warnings … ok
cargo clippy --all-targets --features ffi-anchor -- -D warnings … ok
cargo test --release … 8 unit tests pass; census gate skips w/o env
cargo test --release --features ffi-anchor … unit + byte_identity (4) + ffi_oracle (1 offline) pass
cargo bench --no-run … all bench targets compile
```
