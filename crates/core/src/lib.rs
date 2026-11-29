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
pub mod f14;
pub mod i14;
pub mod i7;
#[cfg(feature = "alloc")]
pub mod std;
pub mod u14;
pub mod u7;
pub mod value;

pub use constants::*;
pub use date::*;
pub use f14::{encode_f14, F14};
pub use i14::I14;
pub use i7::I7;
pub use u14::{ArenaIndex, ArenaWord, CalendarDay, DataPointer, U14, U14_MAX};
pub use u7::{Char, U7, U7_MAX};
pub use value::{cells_for_width, mask_for_width, pack_u32_7, unpack_u32_7};
