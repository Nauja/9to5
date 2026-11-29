//! Common allocation-requiring types/macros: real `std` when the `std` feature
//! is enabled, their `alloc` equivalents otherwise. Dependent crates import
//! leaf items through this path (e.g. `nineto5_core::std::string::String`)
//! instead of each declaring their own `extern crate alloc;` + fallback.
//!
//! Always import specific items — never `use nineto5_core::std;` bare or via
//! glob, which would bind/shadow the local name `std` for any later
//! unqualified `std::` path in that same scope.

#[cfg(feature = "std")]
pub use std::{boxed, collections, format, string, sync, vec};

#[cfg(all(feature = "alloc", not(feature = "std")))]
pub use alloc::{boxed, collections, format, string, vec};
