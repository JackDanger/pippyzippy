//! pippyzippy's native PPMd7 core (Phase 2) — **vendored from `ppmd-rust`
//! v1.4.0** (https://github.com/hasenbanck/ppmd-rust — a Rust port of 7-Zip's
//! C `Ppmd7`/`Ppmd7z` code, which in turn is based on PPMd var.H (2001) by
//! Dmitry Shkarin; both original works are public domain).
//!
//! License: CC0-1.0 OR MIT-0 (the upstream crate's dual license).
//!
//! Vendoring note: the module tree mirrors upstream (`internal.rs` +
//! `internal/ppmd7*`), with the ppmd8-only pieces dropped and the wrapper
//! modules rebased onto `crate::ppmd7`. The one functional change against
//! upstream 1.4.0 lives in `internal/ppmd7.rs::construct`: the 16 MiB model
//! arena is allocated **uninitialized** (`alloc`) instead of zeroed
//! (`alloc_zeroed`) — matching 7-Zip's `Ppmd7_Alloc` (plain malloc; the C
//! `RestartModel` initializes exactly what it uses). This removes the ~0.3 ms
//! per-folder model-reconstruction tax the FFI-anchor grid found (see
//! `study/ffi-anchor.md` §4/§6). Byte identity with the C anchor is re-proved
//! by `tests/ffi_oracle.rs` on every census stream after the change.
//!
//! This module is `#[doc(hidden)]`: it exists so the anchor benches/tests can
//! reach the wrapper seams (`Ppmd7Decoder`/`Ppmd7Encoder` constructors). The
//! production entry points stay `crate::decode`/`crate::encode` with their
//! 7zippy-parity signatures.

mod internal;

mod decoder;
mod encoder;

#[doc(hidden)]
pub use decoder::Ppmd7Decoder;
#[doc(hidden)]
pub use encoder::Ppmd7Encoder;

/// The minimal order PPMd7 supports.
pub const PPMD7_MIN_ORDER: u32 = 2;

/// The maximal order PPMd7 supports.
pub const PPMD7_MAX_ORDER: u32 = 64;

/// The minimal memory that PPMd7 supports.
pub const PPMD7_MIN_MEM_SIZE: u32 = 2048;

/// The maximal memory that PPMd7 supports (~4 GiB).
pub const PPMD7_MAX_MEM_SIZE: u32 = u32::MAX - 36;

pub(crate) const SYM_END: i32 = -1;
pub(crate) const SYM_ERROR: i32 = -2;

/// Error type of the vendored core.
#[doc(hidden)]
pub enum Error {
    /// The range decoder could not be properly initialized.
    RangeDecoderInitialization,
    /// Invalid parameters provided.
    InvalidParameter,
    /// General IO error.
    IoError(std::io::Error),
    /// The needed memory could not be allocated.
    MemoryAllocation,
}

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::RangeDecoderInitialization => {
                write!(f, "Could not initialize the range decoder")
            }
            Error::InvalidParameter => write!(f, "Wrong PPMd parameter"),
            Error::IoError(err) => write!(f, "Io error: {err}"),
            Error::MemoryAllocation => write!(f, "Memory allocation error (out of memory?)"),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::RangeDecoderInitialization => {
                write!(f, "Could not initialize the range decoder")
            }
            Error::InvalidParameter => write!(f, "Wrong PPMd parameter"),
            Error::IoError(err) => write!(f, "Io error: {err}"),
            Error::MemoryAllocation => write!(f, "Memory allocation error (out of memory?)"),
        }
    }
}

impl std::error::Error for Error {}

/// Result alias of the vendored core.
pub type Result<T> = core::result::Result<T, Error>;
