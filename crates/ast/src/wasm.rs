//! Browser API for the AST/parser (`--features wasm`).
//!
//! Built with `wasm-bindgen` + `serde-wasm-bindgen` (JSON-compatible objects):
//! - [`parse_schedule`] — `.9t5` → [`SourceSchedule`] object
//! - [`parse_instruction`] — event title → `{ ok, op }` / diagnostics
//!
//! Execution is provided by `nineto5-lang`.

use crate::parser::error::ParseError;
use crate::{AstNode, Instruction, SourceSchedule};
use serde::Serialize;
use std::io::Cursor;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
struct Diagnostic {
    message: String,
    start: usize,
    end: usize,
    line: usize,
    column: usize,
}

#[derive(Serialize)]
struct ErrorPayload {
    ok: bool,
    error: String,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Serialize)]
struct InstructionOk {
    ok: bool,
    op: String,
}

fn offset_to_line_col(source: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(source.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (i, ch) in source.char_indices() {
        if i >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn diagnostic(source: &str, message: String, start: usize, end: usize) -> Diagnostic {
    let (line, column) = offset_to_line_col(source, start);
    Diagnostic {
        message,
        start,
        end,
        line,
        column,
    }
}

fn diagnostics_for(source: &str, err: &ParseError) -> Vec<Diagnostic> {
    match err {
        ParseError::Chumsky(rich) => {
            let span = rich.span();
            let start = span.start;
            let end = span.end.max(start);
            vec![diagnostic(source, err.to_string(), start, end)]
        }
        _ => vec![diagnostic(source, err.to_string(), 0, 0)],
    }
}

fn error_payload(source: &str, err: ParseError) -> ErrorPayload {
    ErrorPayload {
        ok: false,
        error: err.to_string(),
        diagnostics: diagnostics_for(source, &err),
    }
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    value
        .serialize(&serializer)
        .map_err(|e| JsValue::from_str(&e.to_string()))
}

fn err_js(source: &str, err: ParseError) -> JsValue {
    to_js(&error_payload(source, err)).unwrap_or_else(|e| e)
}

fn instruction_op(ins: &Instruction) -> &str {
    match ins {
        other => other.title(),
    }
}

/// Parse `.9t5` source into a [`SourceSchedule`] object. Throws an
/// `{ ok: false, error, diagnostics }` value on failure.
#[wasm_bindgen(js_name = parseSchedule)]
pub fn parse_schedule(source: &str) -> Result<JsValue, JsValue> {
    match SourceSchedule::from_reader::<Cursor<&[u8]>>(Cursor::new(source.as_bytes())) {
        Ok(schedule) => to_js(&schedule),
        Err(err) => Err(err_js(source, err)),
    }
}

/// Parse one event title. Always resolves; body is `{ ok: true, op }` or
/// `{ ok: false, error, diagnostics }`.
#[wasm_bindgen(js_name = parseInstruction)]
pub fn parse_instruction(title: &str) -> Result<JsValue, JsValue> {
    match title.parse::<Instruction>() {
        Ok(ins) => to_js(&InstructionOk {
            ok: true,
            op: instruction_op(&ins).to_owned(),
        }),
        Err(err) => to_js(&error_payload(title, err)),
    }
}
