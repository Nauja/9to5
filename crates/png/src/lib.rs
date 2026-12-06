//! Extract or embed a serialized `Calendar` in a PNG calendar's `tEXt` chunk.
//!
//! The `.9t5c` bytes are stored under the `9to5` keyword.
//! With the `render` feature, [`render`] can render a compiled
//! [`nineto5_lang::Calendar32k`] as a calendar image.
#![doc = include_str!("../README.md")]

mod codec;
pub mod error;
#[cfg(feature = "render")]
pub mod render;

pub use codec::{
    embed_calendar_buffer, embed_calendar_file, embed_calendar_path, embed_calendar_reader,
    load_calendar_buffer, load_calendar_path, load_calendar_reader,
};

#[cfg(feature = "render")]
pub use render::{calendar_to_png, calendar_to_png_with_month_limit};
