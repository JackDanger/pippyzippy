# pippyzippy

Pure-Rust PPMd (var.H / the 7z archive format's PPMd7 coder) encoder/decoder, part of
the [7zippy](https://github.com/JackDanger/7zippy) umbrella of pure-Rust archive codecs.

See [STATUS.md](./STATUS.md) for the current implementation state and
[study/ffi-anchor.md](./study/ffi-anchor.md) for the FFI-anchor campaign receipt.

## Build & Test

```sh
cargo build
cargo test
cargo test -- --include-ignored   # run all tests including #[ignore] stubs
cargo bench --no-run               # verify bench targets compile
```
