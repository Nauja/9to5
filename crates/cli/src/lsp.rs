//! Minimal stdio Language Server Protocol implementation for the 9to5 editor.
//! The server reuses the language parser, compiler, and formatter rather than
//! duplicating their syntax rules in the editor.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Write};
use std::sync::OnceLock;

use nineto5_ast::{
    dump::format_schedule,
    parse_schedule,
    parser::{is_label_name, is_record_field_type_name, parse_schedule_header, ParseError},
};
use nineto5_sck::{schedule_name_from_slug, HomeScheduleLoader, SourcePacker};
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
                let result = doc.and_then(|doc| {
                    dependency_target(&documents, &uri, &doc.text, line, character)
                        .map(|target| target.hover(line))
                        .or_else(|| hover(&uri, &doc.text, line, character))
                });
                respond(&mut output, id, result.unwrap_or(Value::Null))?;
            }
            "textDocument/definition" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let result = doc.and_then(|doc| {
                    dependency_target(&documents, &uri, &doc.text, line, character)
                        .map(|target| target.location())
                        .or_else(|| definition(&uri, &doc.text, line, character))
                });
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
        Ok(_) if uri.starts_with("nineto5-package-source:") => {
            // The preview has the entry text, but not the dependency sources
            // needed to recompile an already-packed calendar.
        }
        Ok(_) => {
            let file_path = url::Url::parse(uri)
                .ok()
                .and_then(|uri| uri.to_file_path().ok());
            let result = if let Some(root) = file_path.as_deref().and_then(std::path::Path::parent)
            {
                nineto5_sck::compile_packer_with_setup(
                    nineto5_sck::SourcePacker::from_source(root, &doc.text),
                    true,
                    true,
                    crate::compiler::builtin_syscall_mapping(),
                    crate::compiler::configure_compiler,
                )
            } else {
                nineto5_sck::compile_packer_with_setup(
                    nineto5_sck::MemPacker::new(&doc.text, BTreeMap::new()),
                    true,
                    true,
                    crate::compiler::builtin_syscall_mapping(),
                    crate::compiler::configure_compiler,
                )
            };
            if let Err(error) = result {
                if let Some(batch) = error.downcast_ref::<nineto5_sck::CompileDiagnosticsError>() {
                    let schedule = parse_schedule_header(doc.text.as_bytes())
                        .ok()
                        .map(|header| header.name)
                        .filter(|name| !name.is_empty())
                        .or_else(|| {
                            file_path
                                .as_deref()
                                .and_then(std::path::Path::file_name)
                                .and_then(std::ffi::OsStr::to_str)
                                .map(nineto5_sck::schedule_name_from_slug)
                        });
                    for diagnostic in batch.diagnostics.iter().filter(|diagnostic| {
                        schedule
                            .as_deref()
                            .is_none_or(|schedule| diagnostic.schedule == schedule)
                    }) {
                        let line = diagnostic.location.line_no.saturating_sub(1);
                        diagnostics.push(json!({
                            "range":source_range(
                                &doc.text,
                                usize::try_from(line).unwrap_or(usize::MAX),
                                usize::try_from(diagnostic.location.column).unwrap_or(usize::MAX),
                                usize::try_from(diagnostic.location.length).unwrap_or(usize::MAX),
                            ),
                            "severity":1,
                            "source":"9to5",
                            "message":diagnostic.message
                        }));
                    }
                } else if let Some(error) =
                    error.downcast_ref::<nineto5_sck::StackVerificationError>()
                {
                    if let Some(source) = &error.source {
                        let line = source.line.saturating_sub(1);
                        diagnostics.push(json!({
                            "range":source_range(
                                &doc.text,
                                usize::try_from(line).unwrap_or(usize::MAX),
                                usize::try_from(source.column).unwrap_or(usize::MAX),
                                usize::try_from(source.length).unwrap_or(usize::MAX),
                            ),
                            "severity":1,
                            "source":"9to5",
                            "message":error.message
                        }));
                    } else {
                        diagnostics.push(json!({"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"severity":1,"source":"9to5","message":format!("schedule compilation failed: {error:#}")}));
                    }
                } else {
                    diagnostics.push(json!({"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"severity":1,"source":"9to5","message":format!("schedule compilation failed: {error:#}")}));
                }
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

fn scalar_column_to_utf16(line: &str, column: usize) -> usize {
    line.chars().take(column).map(char::len_utf16).sum()
}

fn source_range(text: &str, line: usize, column: usize, length: usize) -> Value {
    let source = line_at(text, line).unwrap_or_default();
    let column = column.saturating_sub(1);
    let start = scalar_column_to_utf16(source, column);
    let end = scalar_column_to_utf16(source, column.saturating_add(length.max(1)));
    json!({"start":{"line":line,"character":start},"end":{"line":line,"character":end}})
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
    let is_word = |ch: char| ch.is_alphanumeric() || matches!(ch, '_' | '-');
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
        } else {
            let declaration = line.split(['=', '#']).next().unwrap_or("").trim_end();
            let mut words = declaration.split_ascii_whitespace().rev();
            if let (Some(name), Some(kind)) = (words.next(), words.next()) {
                if is_label_name(name)
                    && is_record_field_type_name(kind)
                    && words.next().is_none_or(|year| year.parse::<i32>().is_ok())
                {
                    add_symbol(&mut symbols, declaration, line_no, name, 13, "data label");
                }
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
    let Some(start) = line
        .strip_suffix(name)
        .map(str::len)
        .or_else(|| line.find(name))
    else {
        return;
    };
    if symbols
        .iter()
        .any(|item| item.name == name && item.kind == kind)
    {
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

struct DependencyTarget {
    uri: url::Url,
    symbol: Symbol,
    origin_start: usize,
    origin_end: usize,
    library: String,
}

impl DependencyTarget {
    fn location(&self) -> Value {
        let symbol = &self.symbol;
        json!({
            "uri": self.uri.as_str(),
            "range": {
                "start":{"line":symbol.line,"character":symbol.start},
                "end":{"line":symbol.line,"character":symbol.end}
            }
        })
    }

    fn hover(&self, line: usize) -> Value {
        let symbol = &self.symbol;
        let name = if symbol.kind == 2 {
            self.library.clone()
        } else {
            format!("{}.{}", self.library, symbol.name)
        };
        let value = format!(
            "**{name}** — {}\n\nDefined in `{}` on line {}.",
            symbol.detail,
            self.uri
                .path_segments()
                .and_then(Iterator::last)
                .unwrap_or_default(),
            symbol.line + 1
        );
        json!({
            "contents":{"kind":"markdown","value":value},
            "range":{
                "start":{"line":line,"character":self.origin_start},
                "end":{"line":line,"character":self.origin_end}
            }
        })
    }
}

// Find the part of the requested YAML line that can contain a schedule name.
// Resolve names against the parsed header, so similarly spelled metadata is
// never treated as a dependency.
fn schedules_list_line(text: &str, target: usize) -> Option<&str> {
    let mut list = None;
    for (index, line) in text.lines().enumerate().take(target + 1) {
        let trimmed = line.trim_start();
        if trimmed.trim_end() == "---" {
            break;
        }
        let indent = line.len() - trimmed.len();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let value = if let Some((_, true)) = list {
            if trimmed.contains(']') {
                list = None;
            }
            trimmed
        } else if let Some((_, value)) = trimmed.split_once(':').filter(|(key, _)| {
            matches!(
                key.trim_end(),
                "schedules" | "'schedules'" | "\"schedules\""
            )
        }) {
            let value = value.trim_start();
            if value.starts_with('[') {
                list = (!value.contains(']')).then_some((indent, true));
                value
            } else {
                list = Some((indent, false));
                continue;
            }
        } else if let Some((list_indent, false)) = list {
            if indent > list_indent && trimmed.starts_with('[') {
                list = (!trimmed.contains(']')).then_some((list_indent, true));
                trimmed
            } else if let Some(value) = trimmed
                .strip_prefix('-')
                .filter(|value| indent >= list_indent && value.starts_with(char::is_whitespace))
            {
                value.trim_start()
            } else {
                list = None;
                continue;
            }
        } else {
            continue;
        };
        if index == target {
            return Some(value);
        }
    }
    None
}

fn schedule_list_reference<'a>(
    text: &str,
    line: usize,
    character: usize,
    names: &'a [String],
) -> Option<(&'a str, usize, usize)> {
    let line_text = line_at(text, line)?;
    let value = schedules_list_line(text, line)?;
    let offset = line_text.len() - value.len();
    let value = value.split_once(" #").map_or(value, |(value, _)| value);
    for name in names {
        for (start, _) in value.match_indices(name) {
            let end = start + name.len();
            let before = value[..start].trim_end().chars().next_back();
            let after = value[end..].trim_start().chars().next();
            if !matches!(before, None | Some('[' | ',' | '\'' | '"'))
                || !matches!(after, None | Some(']' | ',' | '\'' | '"'))
            {
                continue;
            }
            let start = line_text[..offset + start].encode_utf16().count();
            let end = start + name.encode_utf16().count();
            if (start..end).contains(&character) {
                return Some((name, start, end));
            }
        }
    }
    None
}

fn dependency_target(
    documents: &BTreeMap<String, Document>,
    uri: &str,
    text: &str,
    line: usize,
    character: usize,
) -> Option<DependencyTarget> {
    let source_line = line_at(text, line)?;
    if source_line.trim_start().starts_with('#') {
        return None;
    }
    let mut pending = parse_schedule_header(text.as_bytes()).ok()?.schedules?;
    let (library, label, start, end) = if let Some((dependency, start, end)) =
        schedule_list_reference(text, line, character, &pending)
    {
        pending = vec![dependency.to_owned()];
        (None, None, start, end)
    } else {
        let (word, start, end) = word_at(text, line, character)?;
        let (library, label) =
            if start > 1 && source_line.encode_utf16().nth(start - 1) == Some(b'.'.into()) {
                (word_at(text, line, start - 2)?.0, Some(word))
            } else if source_line.encode_utf16().nth(end) == Some(b'.'.into()) {
                let (label, _, _) = word_at(text, line, end + 1)?;
                if !is_label_name(&label) {
                    return None;
                }
                (word, None)
            } else {
                return None;
            };
        if !is_label_name(&library) || label.as_ref().is_some_and(|label| !is_label_name(label)) {
            return None;
        }

        (Some(library), label, start, end)
    };

    let path = url::Url::parse(uri).ok()?.to_file_path().ok()?;
    let loader = SourcePacker::from_source(path.parent()?, "");
    let home = HomeScheduleLoader::new();
    pending.reverse();
    let mut visited = BTreeSet::new();
    while let Some(dependency) = pending.pop() {
        if !visited.insert(dependency.to_lowercase()) {
            continue;
        }
        let Some(path) = loader
            .local_dependency_path(&dependency)
            .ok()
            .flatten()
            .or_else(|| home.dependency_path(&dependency).ok().flatten())
        else {
            continue;
        };
        let Ok(uri) = url::Url::from_file_path(&path) else {
            continue;
        };
        let source = if let Some(document) = documents.get(uri.as_str()) {
            document.text.clone()
        } else if let Ok(source) = std::fs::read_to_string(path) {
            source
        } else {
            continue;
        };
        let Ok(header) = parse_schedule_header(source.as_bytes()) else {
            continue;
        };
        let name = if header.name.is_empty() {
            schedule_name_from_slug(&dependency)
        } else {
            header.name
        };
        if library
            .as_deref()
            .is_none_or(|library| name.eq_ignore_ascii_case(library))
        {
            let symbol = if let Some(label) = label {
                symbols(&source)
                    .into_iter()
                    .find(|symbol| symbol.kind == 13 && symbol.name == label)?
            } else {
                dependency_name_symbol(&source, &name)
            };
            return Some(DependencyTarget {
                uri,
                symbol,
                origin_start: start,
                origin_end: end,
                library: name,
            });
        }
        pending.extend(header.schedules.into_iter().flatten().rev());
    }
    None
}

fn dependency_name_symbol(source: &str, name: &str) -> Symbol {
    let (line, start, end) = source
        .lines()
        .take_while(|line| line.trim() != "---")
        .enumerate()
        .find_map(|(line, text)| {
            let (key, value) = text.split_once(':')?;
            if key.trim() != "name" {
                return None;
            }
            let start_byte = key.len() + 1 + value.find(name)?;
            let start = text[..start_byte].encode_utf16().count();
            Some((line, start, start + name.encode_utf16().count()))
        })
        .unwrap_or((0, 0, 0));
    Symbol {
        name: name.to_owned(),
        line,
        start,
        end,
        kind: 2,
        detail: "dependency schedule".to_owned(),
    }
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
        ("book", 14),
        ("overbook", 14),
        ("underbook", 14),
        ("recur", 14),
        ("settle", 14),
        ("inc", 14),
        ("dec", 14),
        ("compare", 14),
        ("dispatch", 14),
        ("free", 14),
        ("merge", 14),
        ("shift", 14),
        ("halt", 14),
        ("return", 14),
        ("handoff", 14),
        ("consult", 14),
        ("swap", 14),
        ("shelve", 14),
        ("unshelve", 14),
        ("discard", 14),
        ("not", 14),
        ("flip", 14),
        ("only-or", 14),
        ("only-and", 14),
        ("roll", 14),
        ("by", 14),
        ("if", 14),
        ("as", 14),
        ("record", 14),
        ("bool", 7),
        ("char", 7),
        ("label", 7),
        ("type", 7),
        ("U7", 7),
        ("I7", 7),
        ("U14", 7),
        ("I14", 7),
        ("f14", 7),
    ];
    let mut items: Vec<Value> = WORDS
        .iter()
        .map(|(label, kind)| json!({"label":label,"kind":kind,"detail":"9to5 language"}))
        .collect();
    items.extend(
        syscall_descriptions()
            .keys()
            .map(|name| json!({"label":name,"kind":3,"detail":"built-in syscall"})),
    );
    items.extend(
        symbols(text)
            .into_iter()
            .map(|symbol| json!({"label":symbol.name,"kind":6,"detail":symbol.detail})),
    );
    items
}

fn hover(uri: &str, text: &str, line: usize, character: usize) -> Option<Value> {
    let (word, start, end) = word_at(text, line, character)?;
    let symbol = symbols(text)
        .into_iter()
        .filter(|symbol| symbol.name == word)
        .max_by_key(|symbol| {
            (
                symbol.line == line && symbol.start == start,
                symbol.detail == "data label",
            )
        });
    let contents = if let Some(symbol) = symbol {
        format!(
            "**{}** — {}\n\nDefined on line {}.",
            symbol.name,
            symbol.detail,
            symbol.line + 1
        )
    } else {
        keyword_help(&word)
            .map(str::to_owned)
            .or_else(|| syscall_help(&word))?
    };
    let _ = uri;
    Some(
        json!({"contents":{"kind":"markdown","value":contents},"range":{"start":{"line":line,"character":start},"end":{"line":line,"character":end}}}),
    )
}

fn syscall_help(name: &str) -> Option<String> {
    let description = syscall_descriptions().get(name)?;
    Some(format!("`{name}` — built-in syscall\n\n{description}"))
}

fn syscall_descriptions() -> &'static BTreeMap<String, String> {
    type SyscallDescriptions = Vec<(String, Vec<(u16, String, String)>)>;
    static SYSCALLS: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    SYSCALLS.get_or_init(|| {
        let categories: SyscallDescriptions =
            serde_json::from_str(include_str!("builtin_syscalls.json"))
                .expect("valid built-in syscall descriptions");
        categories
            .into_iter()
            .flat_map(|(_, syscalls)| syscalls)
            .map(|(_, name, description)| (name, description))
            .collect()
    })
}

fn keyword_help(word: &str) -> Option<&'static str> {
    Some(match word {
        "halt" => "`halt [if condition]` stops execution when its condition passes.",
        "return" => "`return [if condition]` restores the caller's execution context.",
        "on" => {
            "`on address` selects the data pointer target, including an indexed element or record field."
        }
        "book" => {
            "`book [value | address]` writes a value or copies data to the data pointer. Bare `book` marks the target occupied. `book not` and `book flip` perform logical negation and bitwise complement."
        }
        "overbook" => {
            "`overbook [value | address]` adds to the integer at the data pointer. With no operand it adds one."
        }
        "underbook" => {
            "`underbook [value | address]` subtracts from the integer at the data pointer. With no operand it subtracts one."
        }
        "recur" => {
            "`recur value | address` multiplies the integer at the data pointer by the operand."
        }
        "settle" => {
            "`settle [address]` stores the absolute value of the integer at the data pointer or the supplied address back at the data pointer."
        }
        "inc" => {
            "`inc address` increments the integer at the address while leaving the data pointer in place."
        }
        "dec" => {
            "`dec address` decrements the integer at the address while leaving the data pointer in place."
        }
        "compare" => "`compare value | address` saves an operand for later conditional branches.",
        "dispatch" => {
            "`dispatch syscall | address` invokes a named syscall or reads its ID from an address."
        }
        "free" => {
            "`free [value | address]` clears a typed value or clears selected bits using a mask."
        }
        "merge" => {
            "`merge [only-or | only-and] value | address` combines bits at the data pointer using OR by default, XOR with `only-or`, or AND with `only-and`."
        }
        "only-or" => "`only-or` selects XOR mode for `merge`.",
        "only-and" => "`only-and` selects intersection mode for `merge`.",
        "shift" => {
            "`shift [roll] [by value | address]` shifts bits left for positive counts and right for negative counts. Use `roll` to rotate instead. The default count is one."
        }
        "roll" => "`roll` makes `shift` rotate bits within the pointed-to integer width.",
        "by" => "`by value | address` supplies the count for `shift`.",
        "handoff" => {
            "`handoff address [if condition]` transfers execution to the target when its condition passes."
        }
        "consult" => {
            "`consult address [if condition]` calls the target when its condition passes and saves the caller's execution context."
        }
        "swap" => {
            "`swap address` exchanges the scalar at the address with the scalar at the data pointer."
        }
        "shelve" => {
            "`shelve [value | address]` pushes a value onto the operand stack. With no operand it uses the data pointer."
        }
        "unshelve" => {
            "`unshelve [address | discard | as type]` pops a value into calendar memory or discards it. `as` overrides the type used to read the stack payload."
        }
        "discard" => "`discard` discards the value popped by `unshelve`.",
        "not" => "`not` selects logical negation for `book`.",
        "flip" => "`flip` selects bitwise complement for `book`.",
        "if" => "`if condition` controls whether a halt, return, handoff, or consult is taken.",
        "as" => "`as Type` interprets a value using the specified type.",
        "record" => "`record Name:` declares a record type and its fields.",
        "U7" => "`U7` is an unsigned 7-bit integer type.",
        "I7" => "`I7` is a signed 7-bit integer type.",
        "U14" => "`U14` is an unsigned 14-bit integer type.",
        "I14" => "`I14` is a signed 14-bit integer type.",
        "f14" => "`f14` is a 14-bit floating-point type.",
        "bool" => "`bool` is a boolean type.",
        "char" => "`char` is a character type.",
        "label" => "`label` is a typed pointer to a calendar day.",
        "type" => "`type` is the type of runtime type values used by reflection syscalls.",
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
    fn resolves_schedule_names_in_yaml_lists() {
        let entry = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../public/examples/unsaved schedule.9t5");
        let uri = url::Url::from_file_path(entry).unwrap();
        let documents = BTreeMap::new();
        for (header, line, column) in [
            ("schedules:\n- \"hello\" # comment", 1, 3),
            ("schedules: ['hello']", 0, 13),
            ("schedules: [\n  hello\n]", 1, 2),
        ] {
            let text = format!("{header}\nblurb: hello\n---\nMon 30 Nov 2026 Main:\n  halt\n");
            let target = dependency_target(&documents, uri.as_str(), &text, line, column).unwrap();
            assert!(target.uri.path().ends_with("/hello.9t5"));
            assert_eq!(target.symbol.name, "Hello");
            assert_eq!(target.origin_end - target.origin_start, 5);
            let blurb_line = header.lines().count();
            assert!(dependency_target(&documents, uri.as_str(), &text, blurb_line, 7).is_none());
        }
    }

    #[test]
    fn resolves_both_parts_of_a_qualified_dependency_label() {
        let entry = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../public/examples/unsaved schedule.9t5");
        let uri = url::Url::from_file_path(entry).unwrap();
        let text = "schedules: [hello]\n---\nMon 30 Nov 2026 Main:\n  on Hello.Message\n";
        let documents = BTreeMap::new();
        for (column, expected) in [(5, "Hello"), (11, "Message")] {
            let target = dependency_target(&documents, uri.as_str(), text, 3, column).unwrap();
            let file = std::fs::read_to_string(target.uri.to_file_path().unwrap()).unwrap();
            let line = file.lines().nth(target.symbol.line).unwrap();
            assert_eq!(&line[target.symbol.start..target.symbol.end], expected);
            assert!(target.hover(3)["contents"]["value"]
                .as_str()
                .unwrap()
                .contains(expected));
        }
    }

    #[test]
    fn diagnostics_resolve_sibling_dependencies_from_the_buffer_uri() {
        let entry = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../public/examples/unsaved schedule.9t5");
        let uri = url::Url::from_file_path(entry).unwrap();
        let doc = Document {
            text: "name: Unsaved\nschedules: [hello]\n---\nMon 30 Nov 2026 Main:\n  halt\n"
                .to_owned(),
            version: 1,
        };
        let mut output = Vec::new();
        publish_diagnostics(&mut output, uri.as_str(), &doc).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("\"diagnostics\":[]"), "{output}");
    }

    #[test]
    fn resolves_record_types_and_schedule_labels() {
        let text = "record Point:\n  U7 x\n\nMon 30 Nov 2026 Start:\n  on Position\nPoint Position = Point(x=2)\n";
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
