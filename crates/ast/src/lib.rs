//! 9to5 calendar language AST types, chumsky parser, and `.9t5` source schedule model.
#![doc = include_str!("../README.md")]
#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "alloc")]
pub mod dump;
#[cfg(feature = "parser")]
pub mod parser;
mod types;
#[cfg(feature = "wasm")]
mod wasm;

pub use nineto5_core::U14;
#[cfg(feature = "parser")]
pub use parser::{
    parse_instruction, parse_schedule, parse_schedule_body, parse_schedule_header, parse_value,
};
pub use types::*;
