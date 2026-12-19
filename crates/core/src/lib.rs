//! Shared foundation for the 9to5 crates: address-space constants, civil-date
//! arithmetic, and the [`std`] alloc/std shim.
//!
//! `no_std` by default. Enable `alloc` for the shim and [`date::day_to_iso`],
//! or `std` (which implies `alloc`) when dependents want the real standard
//! library behind the same import paths.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "alloc")]
extern crate alloc;

pub mod constants;
pub mod date;
#[path = "f14.rs"]
mod float;
#[path = "i14.rs"]
mod i14_impl;
#[path = "i7.rs"]
mod i7_impl;
#[cfg(feature = "alloc")]
pub mod std;
#[path = "u14.rs"]
mod u14_impl;
#[path = "u7.rs"]
mod u7_impl;
pub mod value;

pub use constants::*;
pub use date::*;
pub use float::{encode_f14, f14};
pub use i14_impl::{decode_i14, encode_i14, i14};
pub use i7_impl::{decode_i7, encode_i7, i7};
pub use u14_impl::{u14, CalendarDay, DataPointer, SourceDay, U14_MAX};
pub use u7_impl::{asciichar, u7, U7_MAX};
pub use value::{cells_for_width, mask_for_width, pack_u32_7, unpack_u32_7};
