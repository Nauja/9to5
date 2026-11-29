//! Browser bindings for the Schedule Compiler Kit.

pub use nineto5_sck::value_format;

#[cfg(feature = "wasm")]
#[path = "../../sck/src/wasm.rs"]
mod wasm;
