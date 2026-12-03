//! Minimal stdio Language Server Protocol implementation for the 9to5 editor.
//! The server reuses the language parser, compiler, and formatter rather than
//! duplicating their syntax rules in the editor.

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

use nineto5_ast::{dump::format_schedule, parse_schedule, parser::ParseError};
use serde_json::{json, Value};

#[derive(Clone)]
struct Document {
    text: String,
    version: i64,
}

#[derive(Clone)]
struct Symbol {
    name: String,
    line: usize,
    start: usize,
    end: usize,
    kind: u32,
    detail: String,
}

pub fn run() -> anyhow::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    let mut documents = BTreeMap::<String, Document>::new();

    while let Some(message) = read_message(&mut input)? {
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let id = message.get("id").cloned();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        match method {
            "initialize" => {
                send(
                    &mut output,
                    json!({
                        "jsonrpc":"2.0", "id":id,
                        "result":{"capabilities":{
                            "textDocumentSync":1,
                            "completionProvider":{"triggerCharacters":[".", ":"]},
                            "hoverProvider":true,
                            "definitionProvider":true,
                            "referencesProvider":true,
                            "documentSymbolProvider":true,
                            "documentFormattingProvider":true
                        },"serverInfo":{"name":"9to5-language-server","version":env!("CARGO_PKG_VERSION")}}
                    }),
                )?;
            }
            "initialized" | "$/cancelRequest" => {}
            "shutdown" => send(&mut output, json!({"jsonrpc":"2.0","id":id,"result":null}))?,
            "exit" => break,
            "textDocument/didOpen" => {
                if let Some(document) = params.get("textDocument") {
                    let uri = string(document, "uri");
                    let text = string(document, "text");
                    let version = document.get("version").and_then(Value::as_i64).unwrap_or(0);
                    documents.insert(uri.clone(), Document { text, version });
                    publish_diagnostics(&mut output, &uri, documents.get(&uri).unwrap())?;
                }
            }
            "textDocument/didChange" => {
                if let Some(document) = params.get("textDocument") {
                    let uri = string(document, "uri");
                    if let Some(text) = params
                        .get("contentChanges")
                        .and_then(Value::as_array)
                        .and_then(|changes| changes.last())
                        .and_then(|change| change.get("text"))
                        .and_then(Value::as_str)
                    {
                        let version = document.get("version").and_then(Value::as_i64).unwrap_or(0);
                        let doc = Document {
                            text: text.to_owned(),
                            version,
                        };
                        documents.insert(uri.clone(), doc.clone());
                        publish_diagnostics(&mut output, &uri, &doc)?;
                    }
                }
            }
            "textDocument/didClose" => {
                let uri = params
                    .pointer("/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                documents.remove(uri);
                send(
                    &mut output,
                    json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":uri,"diagnostics":[]}}),
                )?;
            }
            "textDocument/completion" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let items = doc
                    .map(|doc| completions(&doc.text, line, character))
                    .unwrap_or_default();
                respond(&mut output, id, json!({"isIncomplete":false,"items":items}))?;
                let _ = uri;
            }
            "textDocument/hover" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let result = doc.and_then(|doc| hover(&uri, &doc.text, line, character));
                respond(&mut output, id, result.unwrap_or(Value::Null))?;
            }
            "textDocument/definition" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let result = doc.and_then(|doc| definition(&uri, &doc.text, line, character));
                respond(&mut output, id, result.unwrap_or(Value::Null))?;
            }
            "textDocument/references" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let result = doc
                    .map(|doc| references(&uri, &doc.text, line, character))
                    .unwrap_or_default();
                respond(&mut output, id, Value::Array(result))?;
            }
            "textDocument/documentSymbol" => {
                let (uri, doc, _, _) = request_document(&params, &documents);
                let result = doc
                    .map(|doc| document_symbols(&doc.text))
                    .unwrap_or_default();
                respond(&mut output, id, Value::Array(result))?;
                let _ = uri;
            }
            "textDocument/formatting" => {
                let (uri, doc, _, _) = request_document(&params, &documents);
                let edits = doc
                    .and_then(|doc| format_schedule(&doc.text).ok().map(|formatted| (doc, formatted)))
                    .and_then(|(doc, formatted)| {
                        if formatted == doc.text { return None; }
                        let end = end_position(&doc.text);
                        Some(vec![json!({"range":{"start":{"line":0,"character":0},"end":end},"newText":formatted})])
                    })
                    .unwrap_or_default();
                respond(&mut output, id, Value::Array(edits))?;
                let _ = uri;
            }
            _ if id.is_some() => respond(&mut output, id, Value::Null)?,
            _ => {}
        }
    }
    Ok(())
}

fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut content_length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse::<usize>().ok();
            }
        }
    }
    let Some(length) = content_length else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing LSP Content-Length header",
        ));
    };
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn send(writer: &mut impl Write, value: Value) -> io::Result<()> {
    let body = serde_json::to_vec(&value).map_err(io::Error::other)?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()
}

fn respond(writer: &mut impl Write, id: Option<Value>, result: Value) -> io::Result<()> {
    if let Some(id) = id {
        send(writer, json!({"jsonrpc":"2.0","id":id,"result":result}))?;
    }
    Ok(())
}

fn string(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn request_document<'a>(
    params: &Value,
    documents: &'a BTreeMap<String, Document>,
) -> (String, Option<&'a Document>, usize, usize) {
    let uri = params
        .pointer("/textDocument/uri")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let line = params
        .pointer("/position/line")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let character = params
        .pointer("/position/character")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let doc = documents.get(&uri);
    (uri, doc, line, character)
}

fn publish_diagnostics(writer: &mut impl Write, uri: &str, doc: &Document) -> io::Result<()> {
    let mut diagnostics = Vec::new();
    match parse_schedule(doc.text.as_bytes()) {
        Ok(_) => {
            let packer = nineto5_sck::MemPacker::new(doc.text.clone(), BTreeMap::new());
            if let Err(error) = nineto5_sck::compile_packer(packer) {
                diagnostics.push(json!({"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"severity":1,"source":"9to5","message":format!("schedule compilation failed: {error:#}")}));
            }
        }
        Err(error) => {
            let (start, end) = match &error {
                ParseError::Chumsky(rich) => (rich.span().start, rich.span().end),
                _ => (0, 1),
            };
            diagnostics.push(json!({"range":{"start":offset_position(&doc.text,start),"end":offset_position(&doc.text,end)},"severity":1,"source":"9to5","message":error.to_string()}));
        }
    }
    send(
        writer,
        json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":uri,"version":doc.version,"diagnostics":diagnostics}}),
    )
}

fn offset_position(text: &str, offset: usize) -> Value {
    let offset = offset.min(text.len());
    let mut boundary = offset;
    while !text.is_char_boundary(boundary) {
        boundary -= 1;
    }
    let prefix = &text[..boundary];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count();
    let column = prefix
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .encode_utf16()
        .count();
    json!({"line":line,"character":column})
}

fn end_position(text: &str) -> Value {
    let line = text.bytes().filter(|byte| *byte == b'\n').count();
    let last = text
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .encode_utf16()
        .count();
    json!({"line":line,"character":last})
}

fn line_at(text: &str, line: usize) -> Option<&str> {
    text.lines().nth(line)
}

fn word_at(text: &str, line: usize, character: usize) -> Option<(String, usize, usize)> {
    let text = line_at(text, line)?;
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    let mut units = 0;
    while index < chars.len() && units < character {
        units += chars[index].len_utf16();
        index += 1;
    }
    let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
    if index == chars.len() && index > 0 {
        index -= 1;
    }
    if !chars.get(index).copied().is_some_and(is_word)
        && index > 0
        && chars.get(index - 1).copied().is_some_and(is_word)
    {
        index -= 1;
    }
    if !chars.get(index).copied().is_some_and(is_word) {
        return None;
    }
    let mut start = index;
    let mut end = index + 1;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    Some((
        chars[start..end].iter().collect(),
        chars[..start].iter().map(|ch| ch.len_utf16()).sum(),
        chars[..end].iter().map(|ch| ch.len_utf16()).sum(),
    ))
}

fn symbols(text: &str) -> Vec<Symbol> {
    let mut symbols = Vec::new();
    let mut in_record = false;
    for (line_no, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if trimmed.starts_with("record ") {
            in_record = true;
            if let Some(name) = trimmed
                .strip_prefix("record ")
                .map(|s| s.trim_end_matches(':').trim())
            {
                add_symbol(&mut symbols, line, line_no, name, 5, "record type");
            }
            continue;
        }
        if in_record && indent >= 2 && !trimmed.ends_with(':') {
            if let Some(name) = trimmed.split_whitespace().last() {
                add_symbol(&mut symbols, line, line_no, name, 8, "record field");
            }
            continue;
        }
        if indent == 0 {
            in_record = false;
        }
        if trimmed.ends_with(':') {
            let heading = trimmed
                .trim_end_matches(':')
                .split_whitespace()
                .last()
                .unwrap_or_default();
            if !heading.is_empty() {
                add_symbol(&mut symbols, line, line_no, heading, 13, "schedule label");
            }
        } else if let Some((left, _)) = trimmed.split_once('=') {
            if let Some(name) = left.split_whitespace().last() {
                add_symbol(&mut symbols, line, line_no, name, 13, "data label");
            }
        }
    }
    symbols
}

fn add_symbol(
    symbols: &mut Vec<Symbol>,
    line: &str,
    line_no: usize,
    name: &str,
    kind: u32,
    detail: &str,
) {
    let Some(start) = line.find(name) else {
        return;
    };
    if symbols.iter().any(|item| item.name == name) {
        return;
    }
    symbols.push(Symbol {
        name: name.to_owned(),
        line: line_no,
        start,
        end: start + name.len(),
        kind,
        detail: detail.to_owned(),
    });
}

fn document_symbols(text: &str) -> Vec<Value> {
    symbols(text).into_iter().map(|symbol| json!({
        "name":symbol.name,"kind":symbol.kind,"detail":symbol.detail,
        "range":{"start":{"line":symbol.line,"character":symbol.start},"end":{"line":symbol.line,"character":symbol.end}},
        "selectionRange":{"start":{"line":symbol.line,"character":symbol.start},"end":{"line":symbol.line,"character":symbol.end}}
    })).collect()
}

fn completions(text: &str, _line: usize, _character: usize) -> Vec<Value> {
    const WORDS: &[(&str, u32)] = &[
        ("on", 14),
        ("off", 14),
        ("if", 14),
        ("as", 14),
        ("record", 14),
        ("book", 14),
        ("shelve", 14),
        ("unshelve", 14),
        ("brief", 14),
        ("halt", 14),
        ("println", 14),
        ("print", 14),
        ("jump", 14),
        ("call", 14),
        ("return", 14),
        ("u7", 7),
        ("u14", 7),
        ("i14", 7),
        ("f14", 7),
        ("bool", 7),
        ("char", 7),
    ];
    let mut items: Vec<Value> = WORDS
        .iter()
        .map(|(label, kind)| json!({"label":label,"kind":kind,"detail":"9to5 language"}))
        .collect();
    items.extend(
        symbols(text)
            .into_iter()
            .map(|symbol| json!({"label":symbol.name,"kind":6,"detail":symbol.detail})),
    );
    items
}

fn hover(uri: &str, text: &str, line: usize, character: usize) -> Option<Value> {
    let (word, start, end) = word_at(text, line, character)?;
    let contents =
        if let Some(symbol) = symbols(text).into_iter().find(|symbol| symbol.name == word) {
            format!(
                "**{}** — {}\n\nDefined on line {}.",
                symbol.name,
                symbol.detail,
                symbol.line + 1
            )
        } else {
            keyword_help(&word)?.to_owned()
        };
    let _ = uri;
    Some(
        json!({"contents":{"kind":"markdown","value":contents},"range":{"start":{"line":line,"character":start},"end":{"line":line,"character":end}}}),
    )
}

fn keyword_help(word: &str) -> Option<&'static str> {
    Some(match word {
        "on" => "`on address` sets the data pointer to a calendar address.",
        "off" => "`off` clears the current data pointer.",
        "book" => "`book value` writes a value to the calendar at the data pointer.",
        "shelve" => "`shelve address` saves a value at an address.",
        "unshelve" => "`unshelve address` restores a saved value.",
        "brief" => "`brief` discards the current data pointer value.",
        "if" => "`if` conditionally executes the following instruction.",
        "as" => "`as Type` interprets a value using the specified type.",
        "record" => "`record Name:` declares a record type and its fields.",
        "halt" => "`halt` stops schedule execution.",
        "return" => "`return` returns from a schedule call.",
        "u7" => "`u7` is an unsigned 7-bit integer type.",
        "u14" => "`u14` is an unsigned 14-bit integer type.",
        "i14" => "`i14` is a signed 14-bit integer type.",
        "f14" => "`f14` is a 14-bit floating-point type.",
        "bool" => "`bool` is a boolean type.",
        "char" => "`char` is a character type.",
        _ => return None,
    })
}

fn definition(uri: &str, text: &str, line: usize, character: usize) -> Option<Value> {
    let (word, _, _) = word_at(text, line, character)?;
    let symbol = symbols(text)
        .into_iter()
        .find(|symbol| symbol.name == word)?;
    Some(
        json!({"uri":uri,"range":{"start":{"line":symbol.line,"character":symbol.start},"end":{"line":symbol.line,"character":symbol.end}}}),
    )
}

fn references(uri: &str, text: &str, line: usize, character: usize) -> Vec<Value> {
    let Some((word, _, _)) = word_at(text, line, character) else {
        return Vec::new();
    };
    let mut locations = Vec::new();
    for (line_no, source_line) in text.lines().enumerate() {
        for (start, _) in source_line.match_indices(&word) {
            let before = source_line[..start].chars().next_back();
            let after = source_line[start + word.len()..].chars().next();
            if before.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
                || after.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
            {
                continue;
            }
            locations.push(json!({"uri":uri,"range":{"start":{"line":line_no,"character":start},"end":{"line":line_no,"character":start + word.len()}}}));
        }
    }
    locations
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_record_types_and_schedule_labels() {
        let text = "record Point:\n  u7 x\n\nMon 30 Nov 2026 Start:\n  on Position\nPoint Position = Point(x=2)\n";
        let found = symbols(text);
        assert!(found
            .iter()
            .any(|symbol| symbol.name == "Point" && symbol.kind == 5));
        assert!(found
            .iter()
            .any(|symbol| symbol.name == "Start" && symbol.kind == 13));
        let position_line = 4;
        let position_column = text
            .lines()
            .nth(position_line)
            .unwrap()
            .find("Position")
            .unwrap();
        let location =
            definition("file:///demo.9t5", text, position_line, position_column + 2).unwrap();
        assert_eq!(location["range"]["start"]["line"], 5);
    }

    #[test]
    fn formatter_and_utf16_positions_match_lsp_coordinates() {
        let text = "name: Demo\n---\nMon 13 Apr 1970:\n  halt\n";
        assert_eq!(
            offset_position("😀\nnext", 4),
            json!({"line":0,"character":2})
        );
        assert!(format_schedule(text).is_ok());
    }
}
