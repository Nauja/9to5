//! `core::str::FromStr` impls for AST types that have a standalone textual
//! grammar — lets callers write `"halt".parse::<Instruction>()`
//! instead of reaching for the free `parse_*` functions directly.

use core::str::FromStr;

use chumsky::Parser;

use crate::{
    AddressExpr, CombineMode, CompareOp, HeaderValue, Instruction, SourceSchedule,
    SourceScheduleBody, SourceScheduleHeader, ValueExpr,
};

use crate::parser::error::ParseError;
use nineto5_core::std::format;

use super::address::address_parser;
use super::instructions::parse_combine_mode;
use super::value::{parse_compare_op, parse_header_value, value_parser};
use super::{parse_instruction, parse_schedule, parse_schedule_body, parse_schedule_header};

impl FromStr for Instruction {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_instruction(s.as_bytes())
    }
}

impl FromStr for SourceScheduleBody {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_schedule_body(s.as_bytes())
    }
}

impl FromStr for AddressExpr {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        address_parser()
            .parse(s.as_bytes())
            .into_result()
            .map_err(|errs| {
                errs.into_iter()
                    .next()
                    .map(|e| ParseError::Message(format!("{}", e.map_token(|b| b as char))))
                    .unwrap_or_else(|| ParseError::Message("invalid address".into()))
            })
    }
}

impl FromStr for ValueExpr {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        value_parser()
            .parse(s.as_bytes())
            .into_result()
            .map_err(|errs| {
                errs.into_iter()
                    .next()
                    .map(|e| ParseError::Message(format!("{}", e.map_token(|b| b as char))))
                    .unwrap_or_else(|| ParseError::Message("invalid value".into()))
            })
    }
}

impl FromStr for HeaderValue {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_header_value(s.trim().as_bytes())
            .ok_or_else(|| ParseError::Message(format!("invalid header value \"{s}\"")))
    }
}

impl FromStr for CombineMode {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_combine_mode(s.as_bytes())
            .ok_or_else(|| ParseError::Message(format!("unrecognized combine mode \"{s}\"")))
    }
}

impl FromStr for CompareOp {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_compare_op(s.as_bytes())
            .ok_or_else(|| ParseError::Message(format!("unrecognized compare op \"{s}\"")))
    }
}

impl FromStr for SourceScheduleHeader {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_schedule_header(s.as_bytes())
    }
}

impl FromStr for SourceSchedule {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_schedule(s.as_bytes())
    }
}
