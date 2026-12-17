//! Chumsky-based instruction and schedule-body parser.
//!
//! Free functions are the public API: [`parse_instruction`], [`parse_address`],
//! [`parse_schedule_body`], and friends.

mod address;
mod body;
mod book_encoding;
pub mod error;
mod from_str;
mod instructions;
mod schedule;
mod time;
mod util;
mod value;

#[cfg(test)]
mod tests;

pub use address::parse_address;
pub use body::{is_record_field_type_name, parse_schedule_body};
pub use error::{OwnedRich, ParseError, ParseResult};
pub use instructions::{
    instruction_expected_args, parse_combine_mode, parse_instruction,
    INSTRUCTION_COMPLETION_KEYWORDS,
};
pub use schedule::{parse_schedule, parse_schedule_header};
pub use time::parse_time;
pub use util::is_label_name;
pub use value::{parse_compare_op, parse_header_value, parse_int_literal, parse_value};
