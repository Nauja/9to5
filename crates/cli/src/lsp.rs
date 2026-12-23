//! Minimal stdio Language Server Protocol implementation for the 9to5 editor.
//! The server reuses the language parser, compiler, and formatter rather than
//! duplicating their syntax rules in the editor.

use std::collections::{hash_map::DefaultHasher, BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use nineto5_ast::{
    dump::format_schedule,
    parse_schedule,
    parser::{
        instruction_expected_args, is_label_name, is_record_field_type_name, parse_address,
        parse_schedule_header, ParseError, INSTRUCTION_COMPLETION_KEYWORDS,
    },
    AddressExpr, HeaderValue, RecordPathStep, ValueExpr,
};
use nineto5_sck::{
    schedule_name_from_slug, HomeScheduleLoader, HostFieldType, LoadedSchedule, Packer,
    PackerError, SourcePacker, StackInputAccess, SyscallDefinition, SyscallMapping,
    SyscallStackInputSpec, SyscallStackInputType, SyscallStackValueType,
};
use serde_json::{json, Value};

#[derive(Clone)]
struct Document {
    text: String,
    version: i64,
    types: TypeCatalog,
    symbols: Vec<Symbol>,
}

#[derive(Clone)]
struct Symbol {
    name: String,
    line: usize,
    start: usize,
    end: usize,
    kind: u32,
    detail: String,
    container: Option<String>,
}

#[derive(Clone)]
struct RecordFieldInfo {
    name: String,
    kind: String,
    comment: Option<String>,
}

#[derive(Clone, Default)]
struct TypeCatalog {
    records: BTreeMap<String, Vec<RecordFieldInfo>>,
    labels: BTreeMap<String, String>,
    schedule_labels: BTreeSet<String>,
    label_comments: BTreeMap<String, String>,
    value_label_dates: BTreeMap<usize, String>,
    schedule_label_dates: BTreeMap<usize, String>,
    schedule_name: Option<String>,
    record_comments: BTreeMap<String, String>,
}

#[derive(Default)]
struct TypeEnvironment {
    local: TypeCatalog,
    qualified: BTreeMap<String, TypeCatalog>,
    libraries: BTreeMap<String, TypeCatalog>,
    records: BTreeMap<String, Vec<RecordFieldInfo>>,
}

#[derive(Clone)]
struct DependencyTypeInfo {
    name: String,
    schedules: Vec<String>,
    catalog: TypeCatalog,
}

struct CachedDiskTypeInfo {
    fingerprint: u64,
    info: DependencyTypeInfo,
}

static DISK_TYPE_CATALOGS: OnceLock<Mutex<BTreeMap<PathBuf, CachedDiskTypeInfo>>> = OnceLock::new();

impl Document {
    fn new(text: String, version: i64) -> Self {
        Self::new_preserving_types(text, version, None)
    }

    fn new_preserving_types(
        text: String,
        version: i64,
        previous_types: Option<TypeCatalog>,
    ) -> Self {
        // Type information must describe the current buffer. If parsing fails,
        // keep the last valid catalog so completions survive while the user is
        // midway through typing an address or record initializer.
        let types = parsed_type_catalog(&text)
            .or(previous_types)
            .unwrap_or_else(builtin_type_catalog);
        Self {
            symbols: symbols(&text),
            text,
            version,
            types,
        }
    }
}

pub fn run() -> anyhow::Result<()> {
    enum Incoming {
        Message(Value),
        Error(String),
        Eof,
    }

    let (incoming_tx, incoming_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let stdin = io::stdin();
        let mut input = stdin.lock();
        loop {
            match read_message(&mut input) {
                Ok(Some(message)) => {
                    if incoming_tx.send(Incoming::Message(message)).is_err() {
                        break;
                    }
                }
                Ok(None) => {
                    let _ = incoming_tx.send(Incoming::Eof);
                    break;
                }
                Err(error) => {
                    let _ = incoming_tx.send(Incoming::Error(error.to_string()));
                    break;
                }
            }
        }
    });

    let (diagnostics_tx, diagnostics_rx) = mpsc::channel::<DiagnosticUpdate>();
    let generation = Arc::new(AtomicU64::new(0));
    let diagnostic_queue = Arc::new(DiagnosticQueue::default());
    spawn_diagnostic_worker(diagnostic_queue.clone(), diagnostics_tx, generation.clone());

    let stdout = io::stdout();
    let mut output = stdout.lock();
    let mut documents = BTreeMap::<String, Document>::new();

    loop {
        while let Ok(update) = diagnostics_rx.try_recv() {
            if update.generation != generation.load(Ordering::SeqCst) {
                continue;
            }
            send(
                &mut output,
                json!({
                    "jsonrpc":"2.0",
                    "method":"textDocument/publishDiagnostics",
                    "params":{"uri":update.uri,"version":update.version,"diagnostics":update.diagnostics}
                }),
            )?;
        }
        let message = match incoming_rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Incoming::Message(message)) => message,
            Ok(Incoming::Error(error)) => anyhow::bail!("reading LSP message: {error}"),
            Ok(Incoming::Eof) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
        };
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
                            "completionProvider":{"triggerCharacters":[".", ":", ">", "(", ","]},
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
                    documents.insert(uri.clone(), Document::new(text, version));
                    schedule_diagnostics(&diagnostic_queue, &generation, &documents);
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
                        let current_version = documents
                            .get(&uri)
                            .map(|current| current.version)
                            .unwrap_or(-1);
                        let version = document
                            .get("version")
                            .and_then(Value::as_i64)
                            .unwrap_or_else(|| current_version.saturating_add(1));
                        if version <= current_version {
                            continue;
                        }
                        let previous_types =
                            documents.get(&uri).map(|current| current.types.clone());
                        let doc = Document::new_preserving_types(
                            text.to_owned(),
                            version,
                            previous_types,
                        );
                        documents.insert(uri.clone(), doc.clone());
                        schedule_diagnostics(&diagnostic_queue, &generation, &documents);
                    }
                }
            }
            "textDocument/didClose" => {
                let uri = params
                    .pointer("/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                documents.remove(uri);
                schedule_diagnostics(&diagnostic_queue, &generation, &documents);
                send(
                    &mut output,
                    json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":uri,"diagnostics":[]}}),
                )?;
            }
            "workspace/didChangeWatchedFiles" => {
                schedule_diagnostics(&diagnostic_queue, &generation, &documents);
            }
            "textDocument/completion" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let items = doc
                    .map(|doc| completions(&uri, doc, &documents, line, character))
                    .unwrap_or_default();
                respond(&mut output, id, json!({"isIncomplete":false,"items":items}))?;
                let _ = uri;
            }
            "textDocument/hover" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let result = doc.and_then(|doc| {
                    dependency_target(&documents, &uri, &doc.text, line, character)
                        .map(|target| target.hover(line, &documents))
                        .or_else(|| hover(&uri, doc, &documents, line, character))
                });
                respond(&mut output, id, result.unwrap_or(Value::Null))?;
            }
            "textDocument/definition" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let result = doc.and_then(|doc| {
                    dependency_target(&documents, &uri, &doc.text, line, character)
                        .map(|target| target.location())
                        .or_else(|| definition(&uri, doc, &documents, line, character))
                });
                respond(&mut output, id, result.unwrap_or(Value::Null))?;
            }
            "textDocument/references" => {
                let (uri, doc, line, character) = request_document(&params, &documents);
                let result = doc
                    .map(|doc| references(&uri, doc, &documents, line, character))
                    .unwrap_or_default();
                respond(&mut output, id, Value::Array(result))?;
            }
            "textDocument/documentSymbol" => {
                let (uri, doc, _, _) = request_document(&params, &documents);
                let result = doc.map(document_symbols).unwrap_or_default();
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
            _ if id.is_some() => send(
                &mut output,
                json!({
                    "jsonrpc":"2.0",
                    "id":id,
                    "error":{"code":-32601,"message":format!("method not found: {method}")}
                }),
            )?,
            _ => {}
        }
    }
    Ok(())
}

#[derive(Clone)]
struct DiagnosticJob {
    generation: u64,
    documents: BTreeMap<String, Document>,
}

struct DiagnosticUpdate {
    generation: u64,
    uri: String,
    version: i64,
    diagnostics: Vec<Value>,
}

#[derive(Default)]
struct DiagnosticQueue {
    latest: Mutex<Option<DiagnosticJob>>,
    ready: Condvar,
}

fn schedule_diagnostics(
    queue: &DiagnosticQueue,
    generation: &AtomicU64,
    documents: &BTreeMap<String, Document>,
) {
    let current = generation.fetch_add(1, Ordering::SeqCst) + 1;
    *queue.latest.lock().expect("diagnostic queue poisoned") = Some(DiagnosticJob {
        generation: current,
        documents: documents.clone(),
    });
    queue.ready.notify_one();
}

fn spawn_diagnostic_worker(
    queue: Arc<DiagnosticQueue>,
    updates: mpsc::Sender<DiagnosticUpdate>,
    generation: Arc<AtomicU64>,
) {
    std::thread::spawn(move || loop {
        let mut pending = queue.latest.lock().expect("diagnostic queue poisoned");
        while pending.is_none() {
            pending = queue
                .ready
                .wait(pending)
                .expect("diagnostic queue poisoned");
        }
        let mut job = pending.take().expect("pending diagnostic job");
        loop {
            let (next, timeout) = queue
                .ready
                .wait_timeout(pending, Duration::from_millis(120))
                .expect("diagnostic queue poisoned");
            pending = next;
            if let Some(newer) = pending.take() {
                job = newer;
            } else if timeout.timed_out() {
                break;
            }
        }
        drop(pending);
        if generation.load(Ordering::SeqCst) != job.generation {
            continue;
        }
        for (uri, document) in &job.documents {
            if generation.load(Ordering::SeqCst) != job.generation {
                break;
            }
            let diagnostics = diagnostics_for(uri, document, &job.documents);
            if generation.load(Ordering::SeqCst) != job.generation {
                break;
            }
            if updates
                .send(DiagnosticUpdate {
                    generation: job.generation,
                    uri: uri.clone(),
                    version: document.version,
                    diagnostics,
                })
                .is_err()
            {
                return;
            }
        }
    });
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

fn diagnostics_for(
    uri: &str,
    doc: &Document,
    documents: &BTreeMap<String, Document>,
) -> Vec<Value> {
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
                    OverlayPacker::new(root, &doc.text, documents),
                    &nineto5_host::compiler::compile_options(),
                    |compiler| {
                        nineto5_host::compiler::configure_compiler(compiler)?;
                        Ok(())
                    },
                )
            } else {
                nineto5_sck::compile_packer_with_setup(
                    nineto5_sck::MemPacker::new(&doc.text, BTreeMap::new()),
                    &nineto5_host::compiler::compile_options(),
                    |compiler| {
                        nineto5_host::compiler::configure_compiler(compiler)?;
                        Ok(())
                    },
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
                    let dependency_errors = batch.diagnostics.iter().filter(|diagnostic| {
                        schedule
                            .as_deref()
                            .is_some_and(|schedule| diagnostic.schedule != schedule)
                    });
                    for diagnostic in dependency_errors {
                        let related =
                            documents
                                .iter()
                                .find_map(|(dependency_uri, dependency_doc)| {
                                    (schedule_name_for_document(dependency_uri, dependency_doc)
                                .as_deref()
                                == Some(diagnostic.schedule.as_str()))
                            .then(|| json!({
                                "location":{
                                    "uri":dependency_uri,
                                    "range":source_range(
                                        &dependency_doc.text,
                                        diagnostic.location.line_no.saturating_sub(1) as usize,
                                        diagnostic.location.column as usize,
                                        diagnostic.location.length as usize,
                                    )
                                },
                                "message":diagnostic.message
                            }))
                                });
                        let mut item = json!({
                            "range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},
                            "severity":1,
                            "source":"9to5",
                            "message":format!("dependency {}: {}", diagnostic.schedule, diagnostic.message)
                        });
                        if let Some(related) = related {
                            item["relatedInformation"] = json!([related]);
                        }
                        diagnostics.push(item);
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
    diagnostics
}

fn schedule_name_for_document(uri: &str, doc: &Document) -> Option<String> {
    parse_schedule_header(doc.text.as_bytes())
        .ok()
        .map(|header| header.name)
        .filter(|name| !name.is_empty())
        .or_else(|| {
            url::Url::parse(uri)
                .ok()?
                .to_file_path()
                .ok()?
                .file_name()?
                .to_str()
                .map(schedule_name_from_slug)
        })
}

struct OverlayPacker {
    source: SourcePacker,
    overlays: BTreeMap<PathBuf, String>,
}

impl OverlayPacker {
    fn new(root: &Path, entry: &str, documents: &BTreeMap<String, Document>) -> Self {
        let overlays = documents
            .iter()
            .filter_map(|(uri, document)| {
                url::Url::parse(uri)
                    .ok()?
                    .to_file_path()
                    .ok()
                    .map(|path| (normalize_path(path), document.text.clone()))
            })
            .collect();
        Self {
            source: SourcePacker::from_source(root, entry),
            overlays,
        }
    }

    fn open_schedule(&self, path: &Path) -> Option<Result<LoadedSchedule, PackerError>> {
        let source = self.overlays.get(&normalize_path(path))?.clone();
        Some(
            parse_schedule(source.as_bytes())
                .map(|schedule| LoadedSchedule { schedule, source })
                .map_err(|error| PackerError::SourceDecode(error.to_string())),
        )
    }
}

impl Packer for OverlayPacker {
    fn load_entry_schedule_header(
        &mut self,
    ) -> Result<nineto5_ast::SourceScheduleHeader, PackerError> {
        self.source.load_entry_schedule_header()
    }

    fn entry_schedule_name_hint(&self) -> Option<String> {
        self.source.entry_schedule_name_hint()
    }

    fn load_entry_schedule(&mut self) -> Result<LoadedSchedule, PackerError> {
        self.source.load_entry_schedule()
    }

    fn load_schedule(&mut self, name: &str) -> Result<LoadedSchedule, PackerError> {
        if let Some(path) = self.source.local_dependency_path(name)? {
            if let Some(schedule) = self.open_schedule(&path) {
                return schedule;
            }
        }
        if let Some(path) = HomeScheduleLoader::new().dependency_path(name)? {
            if let Some(schedule) = self.open_schedule(&path) {
                return schedule;
            }
        }
        self.source.load_schedule(name)
    }
}

fn normalize_path(path: impl AsRef<Path>) -> PathBuf {
    std::fs::canonicalize(path.as_ref()).unwrap_or_else(|_| path.as_ref().to_path_buf())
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

fn primitive_literal_hover(source_line: &str, character: usize) -> Option<String> {
    let cursor = byte_offset_at_utf16_column(source_line, character);
    let bytes = source_line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        let first = bytes[index];
        if first == b'\'' {
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
                    index = (index + 2).min(bytes.len());
                } else if bytes[index] == b'\'' {
                    index += 1;
                    break;
                } else {
                    index += 1;
                }
            }
        } else if first.is_ascii_digit()
            || (matches!(first, b'+' | b'-')
                && bytes.get(index + 1).is_some_and(u8::is_ascii_digit))
        {
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || matches!(bytes[index], b'.' | b'_'))
            {
                index += 1;
            }
        } else if first.is_ascii_alphabetic() {
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || matches!(bytes[index], b'_' | b'-'))
            {
                index += 1;
            }
        } else {
            index += 1;
            continue;
        }

        if !(start <= cursor && cursor <= index) {
            continue;
        }
        // Neither component of a time slot (such as `10:00`) is a value
        // literal. The hour is followed by a colon; the minute follows a
        // colon and a two-digit hour.
        let is_hour = bytes.get(index) == Some(&b':')
            && index - start == 2
            && bytes[start..index].iter().all(u8::is_ascii_digit)
            && bytes.get(index + 1).is_some_and(u8::is_ascii_digit)
            && bytes.get(index + 2).is_some_and(u8::is_ascii_digit);
        let is_minute = start >= 3
            && bytes[start - 1] == b':'
            && bytes[start - 3..start - 1].iter().all(u8::is_ascii_digit)
            && index - start == 2
            && bytes[start..index].iter().all(u8::is_ascii_digit);
        if is_hour || is_minute || is_date_component(source_line, start, index) {
            return None;
        }
        let literal = &source_line[start..index];
        let expression = nineto5_ast::parser::parse_value(literal.as_bytes())?;
        let kind = match expression {
            ValueExpr::Bool(_) => "bool",
            ValueExpr::Char(_) => "char",
            ValueExpr::Int(_) => "u14",
            ValueExpr::SignedInt(_) => "i14",
            ValueExpr::Float(_) => "f14",
            _ => return None,
        };
        return Some(format!(
            "```9to5\n{kind}\n```\n\n---\n\nvalue of literal: `{literal}`"
        ));
    }
    None
}

fn is_date_component(source_line: &str, start: usize, end: usize) -> bool {
    let tokens = source_line
        .split_whitespace()
        .scan(0, |offset, token| {
            let token_start = source_line[*offset..].find(token)? + *offset;
            *offset = token_start + token.len();
            Some((token, token_start, *offset))
        })
        .collect::<Vec<_>>();
    let Some(index) = tokens
        .iter()
        .position(|(_, token_start, token_end)| *token_start == start && *token_end == end)
    else {
        return false;
    };
    let (token, _, _) = tokens[index];
    if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let is_weekday =
        |token: &str| matches!(token, "Mon" | "Tue" | "Wed" | "Thu" | "Fri" | "Sat" | "Sun");
    let is_month = |token: &str| {
        matches!(
            token,
            "Jan"
                | "Feb"
                | "Mar"
                | "Apr"
                | "May"
                | "Jun"
                | "Jul"
                | "Aug"
                | "Sep"
                | "Oct"
                | "Nov"
                | "Dec"
        )
    };
    (index >= 1
        && index + 1 < tokens.len()
        && is_weekday(tokens[index - 1].0)
        && is_month(tokens[index + 1].0))
        || (index >= 1 && is_month(tokens[index - 1].0) && token.len() == 4)
}

fn symbols(text: &str) -> Vec<Symbol> {
    let mut symbols = Vec::new();
    let mut in_record = false;
    let mut record_name = None;
    // YAML keys and block scalar contents are metadata, not language symbols.
    // Keep supporting body-only snippets used by editor helpers and tests.
    let body_start = text
        .lines()
        .position(|line| line.trim() == "---")
        .map_or(0, |separator| separator + 1);
    for (line_no, line) in text.lines().enumerate().skip(body_start) {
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
                add_symbol(&mut symbols, line, line_no, name, 5, "record type", None);
                record_name = Some(name.to_owned());
            }
            continue;
        }
        if in_record && indent >= 2 && !trimmed.ends_with(':') {
            let declaration = trimmed
                .split('#')
                .next()
                .unwrap_or_default()
                .split_once('=')
                .map_or_else(|| trimmed, |(declaration, _)| declaration)
                .trim();
            let mut parts = declaration.split_ascii_whitespace();
            if let (Some(kind), Some(name)) = (parts.next(), parts.next()) {
                if parts.next().is_none() {
                    let detail = format!("record field: {kind}");
                    add_symbol(
                        &mut symbols,
                        line,
                        line_no,
                        name,
                        8,
                        &detail,
                        record_name.clone(),
                    );
                }
            }
            continue;
        }
        if indent == 0 {
            in_record = false;
            record_name = None;
        }
        if trimmed.ends_with(':') {
            let heading = trimmed
                .trim_end_matches(':')
                .split_whitespace()
                .last()
                .unwrap_or_default();
            if !heading.is_empty() {
                add_symbol(
                    &mut symbols,
                    line,
                    line_no,
                    heading,
                    13,
                    "schedule label",
                    None,
                );
            }
        } else {
            let declaration = line.split(['=', '#']).next().unwrap_or("").trim_end();
            let mut words = declaration.split_ascii_whitespace().rev();
            if let (Some(name), Some(kind)) = (words.next(), words.next()) {
                if is_label_name(name)
                    && is_record_field_type_name(kind)
                    && words
                        .next()
                        .is_none_or(|prefix| prefix == "const" || prefix.parse::<i32>().is_ok())
                {
                    let detail = format!("data label: {kind}");
                    add_symbol(&mut symbols, declaration, line_no, name, 13, &detail, None);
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
    container: Option<String>,
) {
    let Some(start_byte) = line
        .strip_suffix(name)
        .map(str::len)
        .or_else(|| line.find(name))
    else {
        return;
    };
    symbols.push(Symbol {
        name: name.to_owned(),
        line: line_no,
        start: line[..start_byte].encode_utf16().count(),
        end: line[..start_byte + name.len()].encode_utf16().count(),
        kind,
        detail: detail.to_owned(),
        container,
    });
}

struct DependencyTarget {
    uri: url::Url,
    symbol: Symbol,
    origin_start: usize,
    origin_end: usize,
    library: String,
    source: String,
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

    fn hover(&self, line: usize, documents: &BTreeMap<String, Document>) -> Value {
        let document = documents
            .get(self.uri.as_str())
            .cloned()
            .unwrap_or_else(|| Document::new(self.source.clone(), 0));
        let value = if self.symbol.kind == 2 {
            schedule_hover(&document.text, &self.library)
        } else {
            let mut environment = type_environment(self.uri.as_str(), &document, documents);
            environment.local.schedule_name = Some(self.library.clone());
            label_hover(
                self.uri.as_str(),
                &document,
                documents,
                &self.symbol,
                false,
                &environment,
            )
        };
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
                documents
                    .get(uri.as_str())
                    .map(|document| document.symbols.clone())
                    .unwrap_or_else(|| symbols(&source))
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
                source,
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
        container: None,
    }
}

fn document_symbols(document: &Document) -> Vec<Value> {
    document
        .symbols
        .iter()
        .cloned()
        .map(|symbol| {
            let mut item = json!({
                "name":symbol.name,"kind":symbol.kind,"detail":symbol.detail,
                "range":{"start":{"line":symbol.line,"character":symbol.start},"end":{"line":symbol.line,"character":symbol.end}},
                "selectionRange":{"start":{"line":symbol.line,"character":symbol.start},"end":{"line":symbol.line,"character":symbol.end}}
            });
            if let Some(container) = symbol.container {
                item["containerName"] = json!(container);
            }
            item
        })
        .collect()
}

fn type_catalog(text: &str) -> TypeCatalog {
    parsed_type_catalog(text).unwrap_or_else(builtin_type_catalog)
}

fn parsed_type_catalog(text: &str) -> Option<TypeCatalog> {
    let schedule = parse_schedule(text.as_bytes()).ok()?;
    let mut catalog = TypeCatalog {
        schedule_name: Some(schedule.header.name.clone()),
        ..TypeCatalog::default()
    };
    let all_symbols = symbols(text);
    catalog.schedule_labels = all_symbols
        .iter()
        .filter(|symbol| symbol.kind == 13 && symbol.detail == "schedule label")
        .map(|symbol| symbol.name.clone())
        .collect();
    if let Ok(days) = nineto5_sck::source_days(&schedule.body) {
        let mut schedule_symbols = all_symbols
            .iter()
            .filter(|symbol| symbol.kind == 13 && symbol.detail == "schedule label");
        let mut value_symbols = all_symbols
            .iter()
            .filter(|symbol| symbol.kind == 13 && symbol.detail.starts_with("data label:"));
        for (index, entry) in schedule.body.entries.iter().enumerate() {
            let Some(day) = days.get(index).copied() else {
                continue;
            };
            if entry.is_data() || entry.declared_kind.is_some() || entry.value.is_some() {
                let Some(label) = entry.label.as_ref() else {
                    continue;
                };
                let Some(symbol) = value_symbols.find(|symbol| &symbol.name == label) else {
                    continue;
                };
                catalog
                    .value_label_dates
                    .insert(symbol.line, format_source_day(day));
                continue;
            }
            if entry.label.is_none() {
                continue;
            }
            let Some(symbol) =
                schedule_symbols.find(|symbol| Some(&symbol.name) == entry.label.as_ref())
            else {
                continue;
            };
            catalog
                .schedule_label_dates
                .insert(symbol.line, format_source_day(day));
        }
    }
    for record in schedule.body.records {
        let record_name = record.name.clone();
        if let Some(comment) = record_comment(text, &record.name) {
            catalog.record_comments.insert(record.name.clone(), comment);
        }
        catalog.records.insert(
            record.name,
            record
                .fields
                .into_iter()
                .map(|field| RecordFieldInfo {
                    comment: record_field_comment(text, &record_name, &field.name),
                    name: field.name,
                    kind: field.kind,
                })
                .collect(),
        );
    }
    for entry in schedule
        .body
        .entries
        .into_iter()
        .filter(|entry| entry.is_data())
    {
        let Some(name) = entry.label else {
            continue;
        };
        let kind = entry.declared_kind.or_else(|| match entry.value {
            Some(HeaderValue::Record { name, .. }) => Some(name),
            Some(HeaderValue::ArrayRecord { name, len }) => Some(format!("{name}[{len}]")),
            _ => None,
        });
        if let Some(kind) = kind {
            if let Some(comment) = entry.leading_comment {
                catalog.label_comments.insert(name.clone(), comment);
            }
            catalog.labels.insert(name, kind);
        }
    }
    add_builtin_record_types(&mut catalog);
    Some(catalog)
}

fn record_comment(text: &str, name: &str) -> Option<String> {
    let lines = text.lines().collect::<Vec<_>>();
    let definition = format!("record {name}:");
    let index = lines.iter().position(|line| line.trim() == definition)?;
    let mut comment = Vec::new();
    for line in lines[..index].iter().rev() {
        let trimmed = line.trim();
        if let Some(text) = trimmed.strip_prefix('#') {
            comment.push(text.trim().to_owned());
        } else {
            break;
        }
    }
    if comment.is_empty() {
        None
    } else {
        comment.reverse();
        Some(comment.join("\n"))
    }
}

fn record_field_comment(text: &str, record: &str, field: &str) -> Option<String> {
    let lines = text.lines().collect::<Vec<_>>();
    let definition = format!("record {record}:");
    let start = lines.iter().position(|line| line.trim() == definition)? + 1;
    let mut pending = Vec::new();
    for line in lines.iter().skip(start) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if line.len() == line.trim_start().len() {
            break;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            pending.push(comment.trim().to_owned());
            continue;
        }
        let declaration = trimmed.split('#').next().unwrap_or_default();
        let declaration = declaration
            .split_once('=')
            .map_or(declaration, |(left, _)| left)
            .trim();
        let mut parts = declaration.split_ascii_whitespace();
        let Some(_kind) = parts.next() else { continue };
        let Some(name) = parts.next() else { continue };
        if parts.next().is_none() && name == field {
            return (!pending.is_empty()).then(|| pending.join("\n"));
        }
        pending.clear();
    }
    None
}

fn builtin_type_catalog() -> TypeCatalog {
    let mut catalog = TypeCatalog::default();
    add_builtin_record_types(&mut catalog);
    catalog
}

fn add_builtin_record_types(catalog: &mut TypeCatalog) {
    for record in nineto5_host::types::BUILTIN_RECORDS {
        catalog.records.insert(
            record.name.to_owned(),
            record
                .fields
                .iter()
                .map(|(name, kind)| RecordFieldInfo {
                    name: (*name).to_owned(),
                    kind: kind.tag().name().to_owned(),
                    comment: None,
                })
                .collect(),
        );
    }
}

fn type_environment(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
) -> TypeEnvironment {
    let mut environment = TypeEnvironment {
        local: document.types.clone(),
        ..TypeEnvironment::default()
    };
    environment.records.extend(
        environment
            .local
            .records
            .iter()
            .map(|(name, fields)| (name.clone(), fields.clone())),
    );

    let Some(dependencies) = parse_schedule_header(document.text.as_bytes())
        .ok()
        .and_then(|header| header.schedules)
    else {
        return environment;
    };
    let Some(root) = url::Url::parse(uri)
        .ok()
        .and_then(|uri| uri.to_file_path().ok())
        .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
    else {
        return environment;
    };

    let loader = SourcePacker::from_source(&root, "");
    let home = HomeScheduleLoader::new();
    let mut pending = dependencies;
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
        let Ok(dependency_uri) = url::Url::from_file_path(&path) else {
            continue;
        };
        let info = if let Some(open) = documents.get(dependency_uri.as_str()) {
            let Ok(header) = parse_schedule_header(open.text.as_bytes()) else {
                continue;
            };
            DependencyTypeInfo {
                name: if header.name.is_empty() {
                    schedule_name_from_slug(&dependency)
                } else {
                    header.name
                },
                schedules: header.schedules.unwrap_or_default(),
                catalog: open.types.clone(),
            }
        } else {
            let Some(info) = cached_dependency_type_info(&path, &dependency) else {
                continue;
            };
            info
        };
        let name = info.name;
        let catalog = info.catalog;
        for (record, fields) in &catalog.records {
            environment
                .records
                .entry(record.clone())
                .or_insert_with(|| fields.clone());
        }
        environment
            .qualified
            .insert(name.to_lowercase(), catalog.clone());
        environment
            .qualified
            .insert(dependency.to_lowercase(), catalog.clone());
        environment.libraries.insert(name, catalog);
        pending.extend(info.schedules.into_iter().rev());
    }
    environment
}

fn cached_dependency_type_info(path: &Path, dependency: &str) -> Option<DependencyTypeInfo> {
    let source = std::fs::read_to_string(path).ok()?;
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    let fingerprint = hasher.finish();
    let cache = DISK_TYPE_CATALOGS.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Some(info) = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(path)
        .filter(|cached| cached.fingerprint == fingerprint)
        .map(|cached| cached.info.clone())
    {
        return Some(info);
    }

    let header = parse_schedule_header(source.as_bytes()).ok()?;
    let info = DependencyTypeInfo {
        name: if header.name.is_empty() {
            schedule_name_from_slug(dependency)
        } else {
            header.name
        },
        schedules: header.schedules.unwrap_or_default(),
        catalog: type_catalog(&source),
    };
    cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            path.to_path_buf(),
            CachedDiskTypeInfo {
                fingerprint,
                info: info.clone(),
            },
        );
    Some(info)
}

#[derive(Clone)]
struct TypeShape {
    name: String,
    /// Outer-to-inner wrappers, matching the order in which a path consumes
    /// array indices and pointer dereferences.
    wrappers: Vec<TypeWrapper>,
}

#[derive(Clone, Copy)]
enum TypeWrapper {
    Array,
    Pointer,
}

fn type_shape(kind: &str) -> Option<TypeShape> {
    let kind = kind.trim();
    let suffix_start = kind.find(['[', '*']).unwrap_or(kind.len());
    let name = &kind[..suffix_start];
    let mut suffix = &kind[suffix_start..];
    let mut wrappers = Vec::new();
    while !suffix.is_empty() {
        if let Some(rest) = suffix.strip_prefix('*') {
            wrappers.push(TypeWrapper::Pointer);
            suffix = rest;
        } else if let Some(rest) = suffix.strip_prefix('[') {
            let end = rest.find(']')?;
            let length = &rest[..end];
            if !length.is_empty() {
                length.parse::<usize>().ok()?;
            }
            wrappers.push(TypeWrapper::Array);
            suffix = &rest[end + 1..];
        } else {
            return None;
        }
    }
    wrappers.reverse();
    (!name.is_empty()).then(|| TypeShape {
        name: name.to_owned(),
        wrappers,
    })
}

fn resolve_address_type(address: &AddressExpr, environment: &TypeEnvironment) -> Option<TypeShape> {
    let (base, steps) = match address {
        AddressExpr::Label { base, .. } => (base, &[][..]),
        AddressExpr::RecordPath { base, steps } => (base, steps.as_slice()),
    };
    let label_catalog = catalog_for_base(base, environment)?;
    let mut shape = type_shape(label_catalog.labels.get(&base.name)?)?;
    for step in steps {
        match step {
            RecordPathStep::Field(name) => {
                if !shape.wrappers.is_empty() {
                    return None;
                }
                let field = label_catalog
                    .records
                    .get(&shape.name)
                    .or_else(|| environment.records.get(&shape.name))?
                    .iter()
                    .find(|field| field.name == *name)?;
                shape = type_shape(&field.kind)?;
            }
            RecordPathStep::Index(_) => {
                if !matches!(shape.wrappers.first(), Some(TypeWrapper::Array)) {
                    return None;
                }
                shape.wrappers.remove(0);
            }
            RecordPathStep::Dereference => {
                if !matches!(shape.wrappers.first(), Some(TypeWrapper::Pointer)) {
                    return None;
                }
                shape.wrappers.remove(0);
            }
            RecordPathStep::AsType(kind) => shape = type_shape(kind)?,
        }
    }
    Some(shape)
}

fn catalog_for_base<'a>(
    base: &nineto5_ast::LabelExpr,
    environment: &'a TypeEnvironment,
) -> Option<&'a TypeCatalog> {
    if let Some(library) = &base.lib {
        environment.qualified.get(&library.to_lowercase())
    } else {
        Some(&environment.local)
    }
}

fn byte_offset_at_utf16_column(text: &str, column: usize) -> usize {
    let mut utf16 = 0;
    for (byte, ch) in text.char_indices() {
        if utf16 >= column {
            return byte;
        }
        utf16 += ch.len_utf16();
    }
    text.len()
}

fn path_suffix(text: &str) -> &str {
    let start = text
        .char_indices()
        .rev()
        .take_while(|(_, ch)| {
            ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '[' | ']' | '*' | '>' | '-')
        })
        .last()
        .map_or(text.len(), |(start, _)| start);
    &text[start..]
}

fn completion_path(text: &str, line: usize, character: usize) -> Option<(String, String, bool)> {
    let source_line = line_at(text, line)?;
    let cursor = byte_offset_at_utf16_column(source_line, character);
    let prefix = source_line[..cursor].trim_end();
    let arrow = prefix.rfind("->");
    let dot = prefix.rfind('.');
    let (before_separator, member_prefix, dereference) = if prefix.ends_with("->") {
        (&prefix[..prefix.len() - 2], String::new(), true)
    } else if prefix.ends_with('.') {
        (&prefix[..prefix.len() - 1], String::new(), false)
    } else if arrow.is_some_and(|arrow| dot.is_none_or(|dot| arrow > dot)) {
        let arrow = arrow.unwrap();
        (&prefix[..arrow], prefix[arrow + 2..].to_owned(), true)
    } else if let Some(dot) = dot {
        (&prefix[..dot], prefix[dot + 1..].to_owned(), false)
    } else {
        return None;
    };
    let path = path_suffix(before_separator).trim();
    if path.is_empty() {
        return None;
    }
    Some((path.to_owned(), member_prefix, dereference))
}

fn contextual_field_items(
    text: &str,
    line: usize,
    character: usize,
    environment: &TypeEnvironment,
) -> Option<Vec<Value>> {
    if let Some(items) = initializer_field_items(text, line, character, environment) {
        return Some(items);
    }
    let (path, member_prefix, dereference) = completion_path(text, line, character)?;
    let address = parse_address(path.as_bytes())?;
    let mut shape = resolve_address_type(&address, environment)?;
    if dereference {
        if !matches!(shape.wrappers.first(), Some(TypeWrapper::Pointer)) {
            return None;
        }
        shape.wrappers.remove(0);
    }
    if !shape.wrappers.is_empty() {
        return Some(Vec::new());
    }
    let base = match &address {
        AddressExpr::Label { base, .. } | AddressExpr::RecordPath { base, .. } => base,
    };
    let catalog = catalog_for_base(base, environment)?;
    let Some(fields) = catalog
        .records
        .get(&shape.name)
        .or_else(|| environment.records.get(&shape.name))
    else {
        return Some(Vec::new());
    };
    Some(
        fields
            .iter()
            .filter(|field| field.name.starts_with(&member_prefix))
            .map(|field| {
                json!({
                    "label":field.name,
                    "kind":5,
                    "detail":format!("{} field", field.kind),
                    "documentation":{"kind":"markdown","value":format!("`{}.{}` — field of type `{}`.", shape.name, field.name, field.kind)},
                    "filterText":field.name
                })
            })
            .collect(),
    )
}

fn initializer_field_items(
    text: &str,
    line: usize,
    character: usize,
    environment: &TypeEnvironment,
) -> Option<Vec<Value>> {
    let source_line = line_at(text, line)?;
    let cursor = byte_offset_at_utf16_column(source_line, character);
    let prefix = &source_line[..cursor];
    let open = prefix.rfind('(')?;
    if prefix[open + 1..].contains(')') {
        return None;
    }
    let before_open = prefix[..open].trim_end();
    let type_start = before_open
        .char_indices()
        .rev()
        .take_while(|(_, ch)| ch.is_ascii_alphanumeric() || *ch == '_')
        .last()
        .map(|(index, _)| index)?;
    let record_name = &before_open[type_start..];
    let fields = environment.records.get(record_name)?;
    let arguments = &prefix[open + 1..];
    let current = arguments
        .rsplit(',')
        .next()
        .unwrap_or_default()
        .trim_start();
    if current.contains('=') {
        return None;
    }
    let partial = current.trim();
    let assigned = arguments
        .split(',')
        .take(arguments.matches(',').count())
        .filter_map(|argument| argument.split_once('=').map(|(name, _)| name.trim()))
        .collect::<BTreeSet<_>>();

    Some(
        fields
            .iter()
            .filter(|field| {
                field.name.starts_with(partial) && !assigned.contains(field.name.as_str())
            })
            .map(|field| {
                json!({
                    "label":field.name,
                    "kind":5,
                    "detail":format!("{} field of {record_name}", field.kind),
                    "documentation":{"kind":"markdown","value":format!("`{}.{}` — field of type `{}`.", record_name, field.name, field.kind)},
                    "filterText":field.name,
                    "insertText":format!("{}=${{1}}", field.name),
                    "insertTextFormat":2
                })
            })
            .collect(),
    )
}

fn field_owner_at(
    text: &str,
    line: usize,
    start: usize,
    environment: &TypeEnvironment,
) -> Option<String> {
    let source_line = line_at(text, line)?;
    let cursor = byte_offset_at_utf16_column(source_line, start);
    let prefix = source_line[..cursor].trim_end();
    let (before_separator, dereference) = if let Some(before) = prefix.strip_suffix("->") {
        (before, true)
    } else if let Some(before) = prefix.strip_suffix('.') {
        (before, false)
    } else {
        return None;
    };
    let address = parse_address(path_suffix(before_separator).trim().as_bytes())?;
    let mut shape = resolve_address_type(&address, environment)?;
    if dereference {
        if !matches!(shape.wrappers.first(), Some(TypeWrapper::Pointer)) {
            return None;
        }
        shape.wrappers.remove(0);
    }
    shape.wrappers.is_empty().then_some(shape.name)
}

fn field_hover(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    text: &str,
    line: usize,
    start: usize,
    field_name: &str,
    environment: &TypeEnvironment,
) -> Option<String> {
    let source_line = line_at(text, line)?;
    let cursor = byte_offset_at_utf16_column(source_line, start);
    let prefix = source_line[..cursor].trim_end();
    let (before_separator, dereference) = if let Some(before) = prefix.strip_suffix("->") {
        (before, true)
    } else if let Some(before) = prefix.strip_suffix('.') {
        (before, false)
    } else {
        return None;
    };
    let address = parse_address(path_suffix(before_separator).trim().as_bytes())?;
    let mut shape = resolve_address_type(&address, environment)?;
    if dereference {
        if !matches!(shape.wrappers.first(), Some(TypeWrapper::Pointer)) {
            return None;
        }
        shape.wrappers.remove(0);
    }
    if !shape.wrappers.is_empty() {
        return None;
    }
    let base = match &address {
        AddressExpr::Label { base, .. } | AddressExpr::RecordPath { base, .. } => base,
    };
    let catalog = catalog_for_base(base, environment)?;
    let field = catalog
        .records
        .get(&shape.name)
        .or_else(|| environment.records.get(&shape.name))?
        .iter()
        .find(|field| field.name == field_name)?;
    Some(field_hover_text(
        uri,
        document,
        documents,
        &shape.name,
        field,
        catalog.schedule_name.as_deref().unwrap_or("Record type"),
        false,
        &environment.records,
    ))
}

fn initializer_field_hover(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    text: &str,
    line: usize,
    start: usize,
    field_name: &str,
    environment: &TypeEnvironment,
) -> Option<String> {
    let source_line = line_at(text, line)?;
    let field_start = byte_offset_at_utf16_column(source_line, start);
    let prefix = &source_line[..field_start];
    let open = prefix.rfind('(')?;
    let before_open = prefix[..open].trim_end();
    let type_start = before_open
        .char_indices()
        .rev()
        .take_while(|(_, ch)| ch.is_ascii_alphanumeric() || *ch == '_')
        .last()
        .map(|(index, _)| index)?;
    let record_name = &before_open[type_start..];
    let current_argument = prefix[open + 1..].rsplit(',').next()?.trim();
    if !current_argument.is_empty() {
        return None;
    }
    let after_field = source_line
        .get(field_start + field_name.len()..)?
        .trim_start();
    if !after_field.starts_with('=') {
        return None;
    }
    let field = environment
        .records
        .get(record_name)?
        .iter()
        .find(|field| field.name == field_name)?;
    let schedule = environment
        .local
        .schedule_name
        .as_deref()
        .unwrap_or("Schedule");
    Some(field_hover_text(
        uri,
        document,
        documents,
        record_name,
        field,
        schedule,
        false,
        &environment.records,
    ))
}

fn completions(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    line: usize,
    character: usize,
) -> Vec<Value> {
    let environment = type_environment(uri, document, documents);
    let text = &document.text;
    if let Some(items) = contextual_field_items(text, line, character, &environment) {
        return items;
    }
    let Some(source_line) = line_at(text, line) else {
        return Vec::new();
    };
    let cursor = byte_offset_at_utf16_column(source_line, character);
    let prefix = &source_line[..cursor];
    let trimmed = prefix.trim_start();
    let words: Vec<_> = trimmed.split_ascii_whitespace().collect();
    let partial = if prefix.ends_with(char::is_whitespace) {
        ""
    } else {
        words.last().copied().unwrap_or_default()
    };

    let mut candidates = Vec::new();
    let type_context = (inside_record_declaration(text, line)
        && (words.is_empty() || (words.len() == 1 && !prefix.ends_with(char::is_whitespace))))
        || words.last().is_some_and(|word| *word == "as")
        || words.iter().rev().nth(1).is_some_and(|word| *word == "as");
    if type_context {
        candidates.extend(
            nineto5_host::types::BUILTIN_TYPES
                .iter()
                .map(|kind| primitive_type_completion(kind.tag())),
        );
        candidates.extend(
            environment
                .records
                .iter()
                .map(|(name, fields)| record_type_completion(name, fields)),
        );
    } else if words.is_empty() || (words.len() == 1 && !prefix.ends_with(char::is_whitespace)) {
        candidates.extend(
            INSTRUCTION_COMPLETION_KEYWORDS
                .iter()
                .map(|name| instruction_completion(name)),
        );
        candidates.extend(
            lsp_builtin_syscalls()
                .iter()
                .map(|(name, definition)| syscall_completion(name, definition)),
        );
    } else if words.first().is_some_and(|word| {
        matches!(
            *word,
            "on" | "book"
                | "overbook"
                | "underbook"
                | "recur"
                | "settle"
                | "inc"
                | "dec"
                | "compare"
                | "free"
                | "merge"
                | "shift"
                | "handoff"
                | "consult"
                | "swap"
                | "shelve"
                | "unshelve"
        )
    }) {
        candidates.extend(label_completion_items(
            &document.symbols,
            &environment,
            partial,
        ));
    }
    let member_partial = partial
        .split_once('.')
        .map_or(partial, |(_, member)| member);
    candidates
        .into_iter()
        .filter(|item| {
            item.get("label")
                .and_then(Value::as_str)
                .is_some_and(|label| label.starts_with(member_partial))
        })
        .map(|mut item| {
            if partial.contains('.') {
                let cursor_column = prefix.encode_utf16().count();
                let start = cursor_column - member_partial.encode_utf16().count();
                let suffix_length: usize = source_line[cursor..]
                    .chars()
                    .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                    .map(char::len_utf16)
                    .sum();
                item["textEdit"] = json!({
                    "range": {
                        "start": {"line":line, "character":start},
                        "end": {"line":line, "character":cursor_column + suffix_length}
                    },
                    "newText":item["label"]
                });
            }
            item
        })
        .collect()
}

fn inside_record_declaration(text: &str, target_line: usize) -> bool {
    let mut body = false;
    let mut in_record = false;
    for (line_no, line) in text.lines().enumerate().take(target_line + 1) {
        let trimmed = line.trim();
        if !body && trimmed == "---" {
            body = true;
            continue;
        }
        if !body {
            continue;
        }
        if trimmed.starts_with("record ") {
            in_record = true;
            if line_no == target_line {
                return false;
            }
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if line_no == target_line {
            return in_record && indent >= 2 && !trimmed.starts_with('#');
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if indent == 0 {
            in_record = false;
        }
    }
    false
}

fn label_completion_items(
    symbols: &[Symbol],
    environment: &TypeEnvironment,
    partial: &str,
) -> Vec<Value> {
    let mut items: Vec<_> = symbols
        .iter()
        .cloned()
        .filter(|symbol| symbol.kind == 13 && !partial.contains('.'))
        .map(|symbol| {
            let documentation = if let Some(kind) = symbol.detail.strip_prefix("data label: ") {
                format!(
                    "`{}` is a data label declared with type `{kind}`.",
                    symbol.name
                )
            } else {
                format!("`{}` is a {}.", symbol.name, symbol.detail)
            };
            json!({
                "label":symbol.name,
                "kind":6,
                "detail":symbol.detail,
                "documentation":{"kind":"markdown","value":documentation}
            })
        })
        .collect();
    if !partial.contains('.') {
        items.extend(environment.libraries.keys().map(|library| {
            json!({
                "label":library,
                "kind":9,
                "detail":"dependency schedule",
                "documentation":{"kind":"markdown","value":format!("`{library}` is a dependency schedule. Type `{library}.` to complete its public labels.")}
            })
        }));
    }
    let mut qualified_labels = BTreeSet::new();
    for (library, catalog) in environment.libraries.iter().filter(|(library, _)| {
        partial
            .split_once('.')
            .is_some_and(|(qualifier, _)| qualifier == library.as_str())
    }) {
        for (label, kind) in catalog
            .labels
            .iter()
            .filter(|(label, _)| !label.starts_with('_'))
        {
            let qualified = format!("{library}.{label}");
            if qualified_labels.insert(qualified.clone()) {
                items.push(json!({
                    "label":label,
                    "kind":6,
                    "detail":format!("dependency label: {kind}"),
                    "documentation":{"kind":"markdown","value":format!("`{qualified}` is declared as `{kind}` in `{library}`.")}
                }));
            }
        }
        for label in catalog
            .schedule_labels
            .iter()
            .filter(|label| !label.starts_with('_'))
        {
            let qualified = format!("{library}.{label}");
            if qualified_labels.insert(qualified.clone()) {
                items.push(json!({
                    "label":label,
                    "kind":6,
                    "detail":"dependency schedule label",
                    "documentation":{"kind":"markdown","value":format!("`{qualified}` is a schedule label in `{library}`.")}
                }));
            }
        }
    }
    items
}

fn primitive_type_completion(tag: nineto5_lang::CalendarTypeTag) -> Value {
    let description = primitive_type_description(tag).unwrap_or("Primitive calendar type.");
    json!({
        "label":tag.name(),
        "kind":7,
        "detail":description,
        "documentation":{"kind":"markdown","value":format!("`{}` — {description}", tag.name())}
    })
}

fn record_type_completion(name: &str, fields: &[RecordFieldInfo]) -> Value {
    let field_list = fields
        .iter()
        .map(|field| format!("- `{}`: `{}`", field.name, field.kind))
        .collect::<Vec<_>>()
        .join("\n");
    let documentation = if field_list.is_empty() {
        format!("`{name}` record type.")
    } else {
        format!(
            "`{name}` record type with {} fields.\n\n{field_list}",
            fields.len()
        )
    };
    json!({
        "label":name,
        "kind":7,
        "detail":format!("record type, {} fields", fields.len()),
        "documentation":{"kind":"markdown","value":documentation}
    })
}

fn instruction_completion(name: &str) -> Value {
    let expected = instruction_expected_args(name);
    let detail = expected
        .map(|arguments| format!("expects {arguments}"))
        .unwrap_or_else(|| "language keyword".to_owned());
    let documentation = keyword_help(name)
        .map(str::to_owned)
        .or_else(|| expected.map(|arguments| format!("Expected arguments: {arguments}.")))
        .unwrap_or_else(|| format!("`{name}` is a 9to5 language keyword."));
    let insert_text = instruction_snippet(name);
    json!({
        "label":name,
        "kind":14,
        "detail":detail,
        "documentation":{"kind":"markdown","value":documentation},
        "insertText":insert_text,
        "insertTextFormat":2
    })
}

fn instruction_snippet(name: &str) -> String {
    let snippet = match name {
        "on" => "on ${1:address}",
        "book" => "book ${1:value}",
        "overbook" | "underbook" => name,
        "free" => "free ${1:value}",
        "shelve" => "shelve ${1:value}",
        "recur" => "recur ${1:value}",
        "compare" => "compare ${1:value}",
        "inc" => "inc ${1:address}",
        "dec" => "dec ${1:address}",
        "swap" => "swap ${1:address}",
        "settle" => "settle ${1:address}",
        "merge" => "merge ${1:value}",
        "shift" => "shift by ${1:count}",
        "halt" | "return" => "${1:condition}",
        "handoff" | "consult" => "${1:address} if ${2:condition}",
        "unshelve" => "unshelve ${1:address}",
        "if" => "if ${1:condition}",
        "as" => "as ${1:Type}",
        "record" => "record ${1:Name}:\n  ${2:Type} ${3:field}",
        "by" => "by ${1:count}",
        "discard" | "not" | "flip" | "only-or" | "only-and" | "roll" => name,
        _ => name,
    };
    if matches!(name, "halt" | "return") {
        format!("{name} if ${{1:condition}}")
    } else if matches!(name, "handoff" | "consult") {
        format!("{name} {snippet}")
    } else {
        snippet.to_owned()
    }
}

fn syscall_completion(name: &str, definition: &SyscallDefinition) -> Value {
    let stack = syscall_stack_signature(definition);
    let description = syscall_descriptions()
        .get(name)
        .map(String::as_str)
        .unwrap_or("No additional description is available.");
    json!({
        "label":name,
        "kind":3,
        "detail":stack,
        "documentation":{"kind":"markdown","value":description}
    })
}

fn syscall_stack_signature(definition: &SyscallDefinition) -> String {
    if let Some(effect) = &definition.effect {
        let inputs = effect
            .inputs
            .iter()
            .map(|input| {
                let (name, access, kind, description) = match input {
                    SyscallStackInputSpec::Input(input) => {
                        let access = match input.access {
                            StackInputAccess::Consume => "pop",
                            StackInputAccess::Peek => "peek",
                        };
                        (
                            input.name.to_owned(),
                            access,
                            syscall_input_type_name(input.kind),
                            input.description,
                        )
                    }
                    SyscallStackInputSpec::OneOf {
                        name,
                        description,
                        access,
                        kinds,
                    } => {
                        let access = match access {
                            StackInputAccess::Consume => "pop",
                            StackInputAccess::Peek => "peek",
                        };
                        (
                            String::from(*name),
                            access,
                            host_field_types_name(kinds.iter()),
                            *description,
                        )
                    }
                    SyscallStackInputSpec::OptionalGroup(inputs) => {
                        let members = inputs
                            .iter()
                            .map(|input| {
                                format!(
                                    "{}: {} — {}",
                                    input.name,
                                    syscall_input_type_name(input.kind),
                                    input.description
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        (String::new(), "optional", format!("[{members}]"), "")
                    }
                };
                if access == "optional" {
                    kind
                } else {
                    format!("{name}: {access} {kind} — {description}")
                }
            })
            .collect::<Vec<_>>();
        let outputs = effect
            .outputs
            .iter()
            .map(|output| match output {
                SyscallStackValueType::Any => "push value".to_owned(),
                SyscallStackValueType::OneOf(kinds) => {
                    format!("push {}", host_field_types_name(kinds.iter()))
                }
            })
            .collect::<Vec<_>>();
        let inputs = if inputs.is_empty() {
            "—".to_owned()
        } else {
            inputs.join(", ")
        };
        let outputs = if outputs.is_empty() {
            "—".to_owned()
        } else {
            outputs.join(", ")
        };
        let unknown = if effect.unknown {
            "; additional stack effect is dynamic"
        } else {
            ""
        };
        format!("{inputs} → {outputs}{unknown}")
    } else if definition.inputs.is_empty() && definition.outputs.is_empty() {
        "stack effect unavailable".to_owned()
    } else {
        let inputs = if definition.inputs.is_empty() {
            "—".to_owned()
        } else {
            format!("pop {}", host_field_types_name(definition.inputs.iter()))
        };
        let outputs = if definition.outputs.is_empty() {
            "—".to_owned()
        } else {
            format!("push {}", host_field_types_name(definition.outputs.iter()))
        };
        format!("{inputs} → {outputs}")
    }
}

fn syscall_input_type_name(kind: SyscallStackInputType) -> String {
    match kind {
        SyscallStackInputType::Any => "any value".to_owned(),
        SyscallStackInputType::Value(value) => format!("{value:?}"),
        SyscallStackInputType::OneOrMore(value) => format!("one or more {value:?}"),
        SyscallStackInputType::ZeroOrMore(value) => format!("zero or more {value:?}"),
        SyscallStackInputType::OneOrMoreAny => "one or more values".to_owned(),
        SyscallStackInputType::ZeroOrMoreAny => "zero or more values".to_owned(),
    }
}

fn host_field_types_name<'a>(types: impl Iterator<Item = &'a HostFieldType>) -> String {
    let names = types.map(host_field_type_name).collect::<Vec<_>>();
    match names.as_slice() {
        [] => "value".to_owned(),
        [name] => name.clone(),
        _ => format!("({})", names.join(" | ")),
    }
}

fn host_field_type_name(kind: &HostFieldType) -> String {
    match kind {
        HostFieldType::Value(descriptor) => nineto5_host::types::BUILTIN_RECORDS
            .iter()
            .find(|record| record.descriptor.tag() == descriptor.tag())
            .map(|record| record.name.to_owned())
            .unwrap_or_else(|| descriptor.tag().name().to_owned()),
        HostFieldType::Array { element, length } => {
            format!("{}[{length}]", host_field_type_name(element))
        }
        HostFieldType::Pointer(target) => format!("{}*", host_field_type_name(target)),
    }
}

fn host_field_type_lines(kind: &HostFieldType) -> Vec<String> {
    match kind {
        HostFieldType::Value(_) => vec![host_field_type_name(kind)],
        HostFieldType::Array { element, length } => host_field_type_lines(element)
            .into_iter()
            .map(|line| format!("{line}[{length}]"))
            .collect(),
        HostFieldType::Pointer(target) => host_field_type_lines(target)
            .into_iter()
            .map(|line| format!("{line}*"))
            .collect(),
    }
}

fn hover(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    line: usize,
    character: usize,
) -> Option<Value> {
    let text = &document.text;
    let environment = type_environment(uri, document, documents);
    let (word, start, end) = word_at(text, line, character)?;
    let symbol = document
        .symbols
        .iter()
        .cloned()
        .filter(|symbol| symbol.name == word)
        .max_by_key(|symbol| {
            (
                symbol.line == line && symbol.start == start,
                symbol.detail.starts_with("data label:"),
            )
        });
    let field_definition = document.symbols.iter().find(|symbol| {
        symbol.kind == 8 && symbol.name == word && symbol.line == line && symbol.start == start
    });
    let schedule_name = environment.local.schedule_name.as_deref().filter(|name| {
        let symbol = dependency_name_symbol(text, name);
        symbol.line == line && symbol.start == start && symbol.end == end
    });
    let contents = if let Some(name) = schedule_name {
        schedule_hover(text, name)
    } else if let Some(symbol) = field_definition {
        let record_name = symbol.container.as_deref()?;
        let field = environment
            .local
            .records
            .get(record_name)?
            .iter()
            .find(|field| field.name == word)?;
        field_hover_text(
            uri,
            document,
            documents,
            record_name,
            field,
            environment
                .local
                .schedule_name
                .as_deref()
                .unwrap_or("Schedule"),
            true,
            &environment.local.records,
        )
    } else if let Some(contents) = initializer_field_hover(
        uri,
        document,
        documents,
        text,
        line,
        start,
        &word,
        &environment,
    ) {
        contents
    } else if let Some(contents) = field_hover(
        uri,
        document,
        documents,
        text,
        line,
        start,
        &word,
        &environment,
    ) {
        contents
    } else if let Some(contents) =
        line_at(text, line).and_then(|source_line| primitive_literal_hover(source_line, character))
    {
        contents
    } else if let Some(symbol) = symbol
        .as_ref()
        .filter(|symbol| symbol.kind == 13 && !is_record_type_position(text, line, start))
    {
        let at_definition = symbol.line == line && symbol.start == start;
        label_hover(
            uri,
            document,
            documents,
            symbol,
            at_definition,
            &environment,
        )
    } else if let Some(fields) = environment.records.get(&word) {
        if let Some(local_fields) = environment.local.records.get(&word) {
            if is_record_definition_at(text, line, &word) {
                record_type_help_with_context(
                    &word,
                    local_fields,
                    environment
                        .local
                        .schedule_name
                        .as_deref()
                        .unwrap_or("Schedule"),
                    environment
                        .local
                        .record_comments
                        .get(&word)
                        .map(String::as_str),
                    &environment.local.records,
                )
            } else {
                let mut value = record_type_preview(
                    &word,
                    local_fields,
                    environment
                        .local
                        .schedule_name
                        .as_deref()
                        .unwrap_or("Schedule"),
                );
                append_record_comment(
                    &mut value,
                    environment
                        .local
                        .record_comments
                        .get(&word)
                        .map(String::as_str),
                );
                value
            }
        } else {
            host_type_help(&word).unwrap_or_else(|| record_type_help(&word, fields))
        }
    } else if let Some(symbol) = symbol {
        format!(
            "**{}** — {}\n\nDefined on line {}.",
            symbol.name,
            symbol.detail,
            symbol.line + 1
        )
    } else {
        host_type_help(&word)
            .or_else(|| primitive_type_help(&word))
            .or_else(|| {
                keyword_help(&word).map(|description| {
                    let schedule = environment
                        .local
                        .schedule_name
                        .as_deref()
                        .unwrap_or("Schedule");
                    let source_time =
                        compiled_instruction_time(uri, document, documents, schedule, line);
                    instruction_keyword_hover(&word, description, source_time.as_deref())
                })
            })
            .or_else(|| {
                syscall_help(&word).map(|help| {
                    let schedule = environment
                        .local
                        .schedule_name
                        .as_deref()
                        .unwrap_or("Schedule");
                    let source_time =
                        compiled_instruction_time(uri, document, documents, schedule, line);
                    prepend_instruction_time(&help, &word, source_time.as_deref())
                })
            })?
    };
    Some(
        json!({"contents":{"kind":"markdown","value":contents},"range":{"start":{"line":line,"character":start},"end":{"line":line,"character":end}}}),
    )
}

fn instruction_keyword_hover(
    keyword: &str,
    description: &str,
    source_time: Option<&str>,
) -> String {
    let source_time = source_time
        .map(|source_time| format!("{source_time} {keyword}"))
        .unwrap_or_else(|| keyword.to_owned());
    format!("```9to5\n{source_time}\n```\n\n---\n\n{description}")
}

fn prepend_instruction_time(hover: &str, keyword: &str, source_time: Option<&str>) -> String {
    let Some(source_time) = source_time else {
        return hover.to_owned();
    };
    let current = format!("```9to5\n{keyword}\n```");
    let replacement = format!("```9to5\n{source_time} {keyword}\n```");
    hover.replacen(&current, &replacement, 1)
}

fn is_record_type_position(text: &str, line: usize, start: usize) -> bool {
    let Some(source_line) = line_at(text, line) else {
        return false;
    };
    let byte = byte_offset_at_utf16_column(source_line, start);
    let prefix = &source_line[..byte];
    let Some((word, _, end)) = word_at(text, line, start) else {
        return false;
    };
    let end_byte = byte_offset_at_utf16_column(source_line, end);
    let after_name = source_line[end_byte..].trim_start();
    let type_declaration = prefix.trim().is_empty()
        && (after_name.starts_with('(')
            || after_name
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_'));
    let declared_record = source_line
        .trim_start()
        .strip_prefix("record ")
        .and_then(|declaration| declaration.split(':').next())
        .is_some_and(|name| name.trim() == word);
    type_declaration || declared_record
}

fn value_label_hover(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    label: &str,
    kind: &str,
    schedule: &str,
    source_date: Option<&str>,
    comment: Option<&str>,
    at_definition: bool,
    records: &BTreeMap<String, Vec<RecordFieldInfo>>,
    compiled_info: Option<(String, usize)>,
) -> String {
    let is_const = document
        .symbols
        .iter()
        .find(|symbol| symbol.name == label && symbol.kind == 13)
        .and_then(|symbol| line_at(&document.text, symbol.line))
        .is_some_and(|line| {
            line.split_once('=')
                .map_or(line, |(declaration, _)| declaration)
                .split_ascii_whitespace()
                .any(|word| word == "const")
        });
    let date = if is_const {
        String::new()
    } else {
        source_date
            .map(|date| format!("{date}\n"))
            .unwrap_or_default()
    };
    let modifier = if is_const { "const " } else { "" };
    let display_kind = compiled_info
        .as_ref()
        .map_or(kind, |(resolved_kind, _)| resolved_kind.as_str());
    let mut value = format!("```9to5\n{schedule}\n{date}{modifier}{display_kind} {label}\n```");
    if is_const {
        value.push_str("\n\n---\n\nCompile-time constant; no calendar storage.");
    } else if at_definition {
        let size = field_type_size(kind, records)
            .or_else(|| compiled_info.as_ref().map(|(_, size)| *size))
            .map(|size| format!("{size} {}", if size == 1 { "byte" } else { "bytes" }))
            .unwrap_or_else(|| "unknown size".to_owned());
        value.push_str(&format!("\n\n---\n\nSize: {size}"));
    }
    append_record_comment(&mut value, comment);
    if at_definition {
        if let Some(link) = record_type_link_any(uri, document, documents, kind) {
            value.push_str(&format!("\n\n---\n\nGo to {link}"));
        }
    }
    value
}

fn compiled_label_type_info(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    schedule: &str,
    label: &str,
    kind: &str,
) -> Option<(String, usize)> {
    let package = compiled_document_package(uri, document, documents)?;
    let qualified = format!("{schedule}.{label}");
    let value_label = package
        .label_named(&qualified)
        .or_else(|| package.label_named(label))?;
    let descriptor = package.types.get(usize::from(value_label.kind))?;
    let size = usize::from(descriptor.value_span);
    let resolved_kind =
        if kind.ends_with("[]") && descriptor.tag() == nineto5_lang::CalendarTypeTag::Array {
            let element = package.types.get(usize::from(descriptor.payload))?;
            let element_size = usize::from(element.value_span);
            if element_size == 0 || size % element_size != 0 {
                return None;
            }
            format!("{}[{}]", element.tag().name(), size / element_size)
        } else {
            kind.to_owned()
        };
    Some((resolved_kind, size))
}

fn compiled_document_package(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
) -> Option<nineto5_lang::Package> {
    let file_path = url::Url::parse(uri).ok()?.to_file_path().ok();
    if let Some(root) = file_path.as_deref().and_then(Path::parent) {
        nineto5_sck::compile_packer_with_setup(
            OverlayPacker::new(root, &document.text, documents),
            &nineto5_host::compiler::compile_options(),
            |compiler| {
                nineto5_host::compiler::configure_compiler(compiler)?;
                Ok(())
            },
        )
        .ok()?
    } else {
        nineto5_sck::compile_packer_with_setup(
            nineto5_sck::MemPacker::new(&document.text, BTreeMap::new()),
            &nineto5_host::compiler::compile_options(),
            |compiler| {
                nineto5_host::compiler::configure_compiler(compiler)?;
                Ok(())
            },
        )
        .ok()?
    }
    .into()
}

fn compiled_instruction_time(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    schedule_name: &str,
    line: usize,
) -> Option<String> {
    let package = compiled_document_package(uri, document, documents)?;
    let schedule = package
        .source_map
        .schedules
        .iter()
        .find(|schedule| schedule.header.name.as_deref() == Some(schedule_name))?;
    let start = usize::from(schedule.start);
    let end = start + usize::from(schedule.span);
    package
        .source_map
        .days
        .iter()
        .filter(|(day, _)| (start..end).contains(&usize::from(**day)))
        .find_map(|(_, day)| {
            day.slots
                .iter()
                .enumerate()
                .find(|(_, slot)| {
                    slot.source.line_no == (line + 1) as u32 && !slot.source.raw.is_empty()
                })
                .and_then(|(slot, entry)| {
                    nineto5_core::WORKING_HOURS.get(slot).map(|hour| {
                        format!(
                            "{}\n{hour:02}:00",
                            format_source_day(entry.source.source_day)
                        )
                    })
                })
        })
}

fn schedule_hover(text: &str, schedule: &str) -> String {
    let mut value = format!("```9to5\n{schedule}\n```");
    if let Some(blurb) = parse_schedule_header(text.as_bytes())
        .ok()
        .map(|header| header.blurb)
    {
        if !blurb.trim().is_empty() {
            value.push_str("\n\n---\n\n");
            value.push_str(&blurb);
        }
    }
    value
}

fn label_hover(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    symbol: &Symbol,
    at_definition: bool,
    environment: &TypeEnvironment,
) -> String {
    let schedule = environment
        .local
        .schedule_name
        .as_deref()
        .unwrap_or("Schedule");
    if let Some(kind) = symbol.detail.strip_prefix("data label: ") {
        let compiled_info = field_type_size(kind, &environment.records)
            .is_none()
            .then(|| {
                compiled_label_type_info(uri, document, documents, schedule, &symbol.name, kind)
            })
            .flatten();
        value_label_hover(
            uri,
            document,
            documents,
            &symbol.name,
            kind,
            schedule,
            environment
                .local
                .value_label_dates
                .get(&symbol.line)
                .map(String::as_str),
            environment
                .local
                .label_comments
                .get(&symbol.name)
                .map(String::as_str),
            at_definition,
            &environment.records,
            compiled_info,
        )
    } else {
        schedule_label_hover(
            &document.text,
            symbol,
            schedule,
            environment
                .local
                .schedule_label_dates
                .get(&symbol.line)
                .map(String::as_str),
        )
    }
}

fn schedule_label_hover(
    text: &str,
    symbol: &Symbol,
    schedule: &str,
    source_date: Option<&str>,
) -> String {
    let date = source_date
        .map(|date| format!("{date}\n"))
        .unwrap_or_default();
    let mut value = format!("```9to5\n{schedule}\n{date}label {}\n```", symbol.name);
    if let Some(comment) = comment_before_line(text, symbol.line) {
        value.push_str("\n\n---\n\n");
        value.push_str(&comment);
    }
    value
}

fn format_source_day(day: u32) -> String {
    const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let weekday = WEEKDAYS[usize::from(nineto5_core::weekday_of(day))];
    let (year, month, day_of_month) = nineto5_core::civil_from_days(day);
    format!(
        "{weekday} {day_of_month} {} {year:04}",
        MONTHS[(month - 1) as usize]
    )
}

fn comment_before_line(text: &str, line: usize) -> Option<String> {
    let lines = text.lines().take(line).collect::<Vec<_>>();
    let mut comments = Vec::new();
    for source_line in lines.iter().rev() {
        let trimmed = source_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            comments.push(comment.trim().to_owned());
        } else {
            break;
        }
    }
    if comments.is_empty() {
        None
    } else {
        comments.reverse();
        Some(comments.join("\n"))
    }
}

fn record_type_link_any(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    record_name: &str,
) -> Option<String> {
    let local = document
        .symbols
        .iter()
        .find(|symbol| symbol.kind == 5 && symbol.name == record_name)
        .map(|symbol| (uri.to_owned(), symbol.line));
    let (target_uri, line) = local.or_else(|| {
        documents.iter().find_map(|(candidate_uri, candidate)| {
            candidate
                .symbols
                .iter()
                .find(|symbol| symbol.kind == 5 && symbol.name == record_name)
                .map(|symbol| (candidate_uri.clone(), symbol.line))
        })
    })?;
    Some(format!("[`{record_name}`]({target_uri}#L{})", line + 1))
}

fn field_hover_text(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    record_name: &str,
    field: &RecordFieldInfo,
    schedule: &str,
    at_definition: bool,
    records: &BTreeMap<String, Vec<RecordFieldInfo>>,
) -> String {
    let mut value = format!(
        "```9to5\n{schedule}.{record_name}\n{} {}\n```",
        field.kind, field.name,
    );
    if at_definition {
        let size = field_type_size(&field.kind, records)
            .map(|size| format!("{size} {}", if size == 1 { "byte" } else { "bytes" }))
            .unwrap_or_else(|| "unknown size".to_owned());
        value.push_str(&format!("\n\n---\n\nSize: {size}"));
    }
    append_record_comment(&mut value, field.comment.as_deref());
    if !at_definition {
        if let Some(link) = record_type_link(uri, document, documents, record_name, schedule) {
            value.push_str(&format!("\n\n---\n\nGo to {link}"));
        }
    }
    value
}

fn field_type_size(kind: &str, records: &BTreeMap<String, Vec<RecordFieldInfo>>) -> Option<usize> {
    let kind = kind.trim();
    if kind.ends_with('*') {
        return Some(2);
    }
    if let Some((element, length)) = kind.split_once('[') {
        let (length, rest) = length.split_once(']')?;
        if !rest.is_empty() {
            return None;
        }
        let length = length.parse::<usize>().ok()?;
        return field_type_size(element, records)?.checked_mul(length);
    }
    match kind {
        "bool" | "char" | "u7" | "i7" => Some(1),
        "label" | "u14" | "i14" | "f14" | "type" => Some(2),
        _ => record_size(kind, records, &mut BTreeSet::new()),
    }
}

fn record_type_link(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    record_name: &str,
    schedule: &str,
) -> Option<String> {
    let local_schedule_matches = document.types.schedule_name.as_deref() == Some(schedule)
        || (schedule == "Schedule" && document.types.schedule_name.as_deref() == Some(""));
    let local = local_schedule_matches
        .then(|| {
            document
                .symbols
                .iter()
                .find(|symbol| symbol.kind == 5 && symbol.name == record_name)
                .map(|symbol| (uri.to_owned(), symbol.line))
        })
        .flatten();
    let (target_uri, line) = local.or_else(|| {
        documents.iter().find_map(|(candidate_uri, candidate)| {
            if candidate.types.schedule_name.as_deref() != Some(schedule) {
                return None;
            }
            candidate
                .symbols
                .iter()
                .find(|symbol| symbol.kind == 5 && symbol.name == record_name)
                .map(|symbol| (candidate_uri.clone(), symbol.line))
        })
    })?;
    Some(format!("[`{record_name}`]({target_uri}#L{})", line + 1))
}

fn is_record_definition_at(text: &str, line: usize, name: &str) -> bool {
    text.lines()
        .nth(line)
        .is_some_and(|source| source.trim() == format!("record {name}:"))
}

fn host_type_help(name: &str) -> Option<String> {
    let record = nineto5_host::types::BUILTIN_RECORDS
        .iter()
        .find(|record| record.name == name)?;
    let fields = record
        .fields
        .iter()
        .map(|(name, kind)| format!("- `{name}: {}`", kind.tag().name()))
        .collect::<Vec<_>>()
        .join("\n");
    Some(format!(
        "`{}` — builtin host record type (tag {}).\n\nFields:\n{fields}",
        record.name, record.tag
    ))
}

fn record_type_help(name: &str, fields: &[RecordFieldInfo]) -> String {
    record_type_preview(name, fields, "Record type")
}

fn record_type_preview(name: &str, fields: &[RecordFieldInfo], schedule: &str) -> String {
    let fields = fields
        .iter()
        .map(|field| format!("  {} {}", field.kind, field.name))
        .collect::<Vec<_>>()
        .join("\n");
    format!("```9to5\n{schedule}\nrecord {name}:\n{fields}\n```")
}

fn record_type_help_with_context(
    name: &str,
    fields: &[RecordFieldInfo],
    schedule: &str,
    comment: Option<&str>,
    records: &BTreeMap<String, Vec<RecordFieldInfo>>,
) -> String {
    let mut value = record_type_preview(name, fields, schedule);
    let size = record_size(name, records, &mut BTreeSet::new())
        .map(|size| format!("{size} {}", if size == 1 { "byte" } else { "bytes" }))
        .unwrap_or_else(|| "unknown size".to_owned());
    value.push_str(&format!("\n\n---\n\nSize: {size}"));
    append_record_comment(&mut value, comment);
    value
}

fn append_record_comment(value: &mut String, comment: Option<&str>) {
    if let Some(comment) = comment.filter(|comment| !comment.is_empty()) {
        value.push_str("\n\n---\n\n");
        value.push_str(comment);
    }
}

fn record_size(
    name: &str,
    records: &BTreeMap<String, Vec<RecordFieldInfo>>,
    visiting: &mut BTreeSet<String>,
) -> Option<usize> {
    if !visiting.insert(name.to_owned()) {
        return None;
    }
    let fields = records.get(name)?;
    let mut size = 0usize;
    for field in fields {
        let kind = field.kind.to_ascii_lowercase();
        let span = match kind.as_str() {
            "bool" | "char" | "u7" | "i7" => 1,
            "label" | "u14" | "i14" | "f14" | "type" => 2,
            _ => record_size(&field.kind, records, visiting)?,
        };
        size = size.checked_add(span)?;
    }
    visiting.remove(name);
    Some(size)
}

fn primitive_type_help(name: &str) -> Option<String> {
    let tag = nineto5_host::types::BUILTIN_TYPES
        .into_iter()
        .map(|kind| kind.tag())
        .find(|tag| tag.name() == name)?;
    primitive_type_description(tag)?;
    Some(format!("```9to5\n{}\n```", tag.name()))
}

fn primitive_type_description(tag: nineto5_lang::CalendarTypeTag) -> Option<&'static str> {
    use nineto5_lang::CalendarTypeTag as Tag;
    Some(match tag {
        Tag::Label => "A typed pointer to a calendar day.",
        Tag::Bool => "A boolean value.",
        Tag::Char => "An ASCII character.",
        Tag::U7 => "An unsigned 7-bit integer.",
        Tag::I7 => "A signed 7-bit integer.",
        Tag::U14 => "An unsigned 14-bit integer.",
        Tag::I14 => "A signed 14-bit integer.",
        Tag::F14 => "A 14-bit floating-point number.",
        Tag::Type => "A runtime type value, used by reflection syscalls.",
        _ => return None,
    })
}

fn syscall_help(name: &str) -> Option<String> {
    let definition = lsp_builtin_syscalls().get(name)?;
    let description = syscall_descriptions()
        .get(name)
        .map(String::as_str)
        .unwrap_or("No additional description is available.");
    let popped = syscall_popped_types(definition);
    let pushed = syscall_pushed_types(definition);
    let arguments = syscall_argument_docs(definition);
    Some(format!(
        "```9to5\n{name}\n```\n\n---\n\n{description}\n\n{}\n\n---\n\n```9to5\nUnshelved: {}\nShelved: {}\n```",
        if arguments.is_empty() { String::new() } else { format!("**Arguments**\n\n{}", arguments.iter().map(|argument| format!("- {argument}")).collect::<Vec<_>>().join("\n")) },
        syscall_type_list(popped),
        syscall_type_list(pushed),
    ))
}

fn syscall_argument_docs(definition: &SyscallDefinition) -> Vec<String> {
    let Some(effect) = &definition.effect else {
        return definition
            .inputs
            .iter()
            .enumerate()
            .map(|(index, input)| {
                format!(
                    "`argument_{}` (`{}`): Value accepted by this syscall.",
                    index + 1,
                    host_field_type_name(input)
                )
            })
            .collect();
    };
    effect
        .inputs
        .iter()
        .flat_map(|input| match input {
            SyscallStackInputSpec::Input(input) => vec![format!(
                "`{}` (`{}`): {}",
                input.name,
                syscall_input_type_name(input.kind),
                input.description
            )],
            SyscallStackInputSpec::OneOf {
                name,
                kinds,
                description,
                ..
            } => vec![format!(
                "`{name}` (`{}`): {description}",
                host_field_types_name(kinds.iter())
            )],
            SyscallStackInputSpec::OptionalGroup(inputs) => vec![format!(
                "Optional group: {}",
                inputs
                    .iter()
                    .map(|input| format!(
                        "`{}` (`{}`): {}",
                        input.name,
                        syscall_input_type_name(input.kind),
                        input.description
                    ))
                    .collect::<Vec<_>>()
                    .join("; ")
            )],
        })
        .collect()
}

fn syscall_popped_types(definition: &SyscallDefinition) -> Vec<String> {
    if let Some(effect) = &definition.effect {
        effect
            .inputs
            .iter()
            .filter(|input| match input {
                SyscallStackInputSpec::Input(input) => input.access == StackInputAccess::Consume,
                SyscallStackInputSpec::OneOf { access, .. } => *access == StackInputAccess::Consume,
                SyscallStackInputSpec::OptionalGroup(inputs) => inputs
                    .iter()
                    .any(|input| input.access == StackInputAccess::Consume),
            })
            .flat_map(|input| match input {
                SyscallStackInputSpec::Input(input) => vec![format!(
                    "{}: {} — {}",
                    input.name,
                    syscall_input_type_name(input.kind),
                    input.description
                )],
                SyscallStackInputSpec::OneOf {
                    name,
                    kinds,
                    description,
                    ..
                } => {
                    vec![format!(
                        "{}: {} — {}",
                        name,
                        host_field_types_name(kinds.iter()),
                        description
                    )]
                }
                SyscallStackInputSpec::OptionalGroup(inputs) => inputs
                    .iter()
                    .filter(|input| input.access == StackInputAccess::Consume)
                    .map(|input| {
                        format!(
                            "{}: {} — {}",
                            input.name,
                            syscall_input_type_name(input.kind),
                            input.description
                        )
                    })
                    .collect(),
            })
            .collect()
    } else {
        definition
            .inputs
            .iter()
            .flat_map(host_field_type_lines)
            .collect()
    }
}

fn syscall_pushed_types(definition: &SyscallDefinition) -> Vec<String> {
    if let Some(effect) = &definition.effect {
        effect
            .outputs
            .iter()
            .flat_map(|output| match output {
                SyscallStackValueType::Any => vec!["any".to_owned()],
                SyscallStackValueType::OneOf(kinds) => {
                    kinds.iter().flat_map(host_field_type_lines).collect()
                }
            })
            .collect()
    } else {
        definition
            .outputs
            .iter()
            .flat_map(host_field_type_lines)
            .collect()
    }
}

fn syscall_type_list(types: Vec<String>) -> String {
    if types.is_empty() {
        "—".to_owned()
    } else {
        types.join(", ")
    }
}

fn lsp_builtin_syscalls() -> &'static SyscallMapping {
    static MAPPING: OnceLock<SyscallMapping> = OnceLock::new();
    MAPPING.get_or_init(nineto5_host::compiler::builtin_syscall_mapping)
}

fn syscall_descriptions() -> &'static BTreeMap<String, String> {
    type SyscallDescriptions = Vec<(String, Vec<(u16, String, String)>)>;
    static SYSCALLS: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    SYSCALLS.get_or_init(|| {
        let categories: SyscallDescriptions =
            serde_json::from_str(nineto5_host::syscall::BUILTIN_SYSCALL_DOCUMENTATION)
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
        "halt" => "Stops execution when its condition passes.",
        "return" => "Restores the caller's execution context.",
        "on" => "Selects the calendar position that subsequent data operations use.",
        "book" => "Stores a value at the selected calendar position.",
        "overbook" => "Adds to the integer at the selected calendar position.",
        "underbook" => "Subtracts from the integer at the selected calendar position.",
        "recur" => "Multiplies the integer at the selected calendar position.",
        "settle" => "Replaces the selected integer with its absolute value.",
        "inc" => "Increments the integer at an addressed calendar position.",
        "dec" => "Decrements the integer at an addressed calendar position.",
        "compare" => "Saves a value for use by a later conditional instruction.",
        "free" => "Clears data at the selected calendar position.",
        "merge" => "Combines bits in the integer at the selected calendar position.",
        "only-or" => "Selects XOR mode for the merge operation.",
        "only-and" => "Selects AND mode for the merge operation.",
        "shift" => "Shifts the integer at the selected calendar position.",
        "roll" => "Makes a shift rotate bits within the integer's width.",
        "by" => "Introduces the shift count.",
        "handoff" => "Transfers execution to another calendar position when its condition passes.",
        "consult" => "Calls another calendar position and saves the caller's execution context.",
        "swap" => "Exchanges the values at two calendar positions.",
        "shelve" => "Pushes a value onto the operand stack.",
        "unshelve" => "Pops a value from the operand stack.",
        "discard" => "Discards a value popped from the operand stack.",
        "not" => "Selects logical negation for the book operation.",
        "flip" => "Selects bitwise complement for the book operation.",
        "if" => "Introduces the condition that controls a conditional instruction.",
        "as" => "Selects the type used to interpret a value.",
        "record" => "Declares a record type and its fields.",
        _ => return None,
    })
}

fn definition(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    line: usize,
    character: usize,
) -> Option<Value> {
    let text = &document.text;
    let (word, _, _) = word_at(text, line, character)?;
    let declarations = document
        .symbols
        .iter()
        .cloned()
        .filter(|symbol| symbol.name == word)
        .collect::<Vec<_>>();
    let environment = type_environment(uri, document, documents);
    let field_container =
        field_owner_at(text, line, word_at(text, line, character)?.1, &environment);
    let symbol = field_container
        .as_ref()
        .and_then(|container| {
            declarations.iter().find(|symbol| {
                symbol.kind == 8 && symbol.container.as_deref() == Some(container.as_str())
            })
        })
        .or_else(|| {
            declarations.iter().find(|symbol| {
                symbol.line == line && (symbol.start..symbol.end).contains(&character)
            })
        })
        .or_else(|| {
            declarations
                .iter()
                .filter(|symbol| symbol.line <= line)
                .max_by_key(|symbol| (symbol.line, symbol.start))
        })
        .or_else(|| declarations.first())?;
    Some(
        json!({"uri":uri,"range":{"start":{"line":symbol.line,"character":symbol.start},"end":{"line":symbol.line,"character":symbol.end}}}),
    )
}

fn references(
    uri: &str,
    document: &Document,
    documents: &BTreeMap<String, Document>,
    line: usize,
    character: usize,
) -> Vec<Value> {
    let Some((word, word_start, _)) = word_at(&document.text, line, character) else {
        return Vec::new();
    };

    if let Some(target) = dependency_target(documents, uri, &document.text, line, character) {
        let target_uri = target.uri.to_string();
        let target_text = documents
            .get(&target_uri)
            .map(|document| document.text.clone())
            .or_else(|| std::fs::read_to_string(target.uri.to_file_path().ok()?).ok());
        let mut locations = target_text
            .as_deref()
            .map(|text| code_identifier_locations(&target_uri, text, &target.symbol.name))
            .unwrap_or_default();
        if target.symbol.kind == 13 {
            for (open_uri, open_doc) in documents {
                locations.extend(qualified_identifier_locations(
                    open_uri,
                    &open_doc.text,
                    &target.library,
                    &target.symbol.name,
                ));
            }
        } else if target.symbol.kind == 2 {
            locations.push(target.location());
            let names = [target.library.clone(), target.library.to_lowercase()];
            for (open_uri, open_doc) in documents {
                for (line_no, source_line) in open_doc.text.lines().enumerate() {
                    for character in 0..=source_line.encode_utf16().count() {
                        if let Some((_, start, end)) =
                            schedule_list_reference(&open_doc.text, line_no, character, &names)
                        {
                            locations.push(json!({"uri":open_uri,"range":{"start":{"line":line_no,"character":start},"end":{"line":line_no,"character":end}}}));
                            break;
                        }
                    }
                }
            }
        }
        return unique_locations(locations);
    }

    let mut locations = code_identifier_locations(uri, &document.text, &word);
    let local_label = document.symbols.iter().any(|symbol| {
        symbol.name == word && symbol.kind == 13 && symbol.detail.starts_with("data label:")
    });
    if local_label {
        if let Some(library) = schedule_name_for_document(uri, document) {
            for (open_uri, open_doc) in documents {
                locations.extend(qualified_identifier_locations(
                    open_uri,
                    &open_doc.text,
                    &library,
                    &word,
                ));
            }
        }
    }
    let environment = type_environment(uri, document, documents);
    if let Some(container) = field_owner_at(&document.text, line, word_start, &environment) {
        let field_declarations = document
            .symbols
            .iter()
            .cloned()
            .filter(|symbol| {
                symbol.kind == 8
                    && symbol.name == word
                    && symbol.container.as_deref() == Some(container.as_str())
            })
            .map(|symbol| (symbol.line, symbol.start))
            .collect::<BTreeSet<_>>();
        return unique_locations(
            locations
                .into_iter()
                .filter(|location| {
                    let at_line = location
                        .pointer("/range/start/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize;
                    let at_start = location
                        .pointer("/range/start/character")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize;
                    field_declarations.contains(&(at_line, at_start))
                        || field_owner_at(&document.text, at_line, at_start, &environment)
                            .as_deref()
                            == Some(container.as_str())
                })
                .collect(),
        );
    }
    unique_locations(locations)
}

fn code_identifier_locations(uri: &str, text: &str, name: &str) -> Vec<Value> {
    text.lines()
        .enumerate()
        .flat_map(|(line_no, line)| {
            code_identifiers(line)
                .into_iter()
                .filter(move |(token, _, _)| token == name)
                .map(move |(_, start, end)| {
                    json!({"uri":uri,"range":{"start":{"line":line_no,"character":start},"end":{"line":line_no,"character":end}}})
                })
        })
        .collect()
}

fn qualified_identifier_locations(uri: &str, text: &str, library: &str, label: &str) -> Vec<Value> {
    let mut locations = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        let tokens = code_identifiers(line);
        for pair in tokens.windows(2) {
            if pair[0].0 == library
                && pair[1].0 == label
                && line[pair[0].2..pair[1].1].trim() == "."
            {
                locations.push(json!({"uri":uri,"range":{"start":{"line":line_no,"character":pair[1].1},"end":{"line":line_no,"character":pair[1].2}}}));
            }
        }
    }
    locations
}

fn code_identifiers(line: &str) -> Vec<(String, usize, usize)> {
    let mut identifiers = Vec::new();
    let mut quoted = None;
    let mut escaped = false;
    let mut start = None;
    for (byte, ch) in line.char_indices() {
        if let Some(delimiter) = quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == delimiter {
                quoted = None;
            }
            continue;
        }
        if ch == '#' {
            break;
        }
        if matches!(ch, '\'' | '"') {
            if let Some(begin) = start.take() {
                push_identifier(line, begin, byte, &mut identifiers);
            }
            quoted = Some(ch);
            continue;
        }
        if ch.is_alphanumeric() || matches!(ch, '_' | '-') {
            start.get_or_insert(byte);
        } else if let Some(begin) = start.take() {
            push_identifier(line, begin, byte, &mut identifiers);
        }
    }
    if let Some(begin) = start {
        push_identifier(line, begin, line.len(), &mut identifiers);
    }
    identifiers
}

fn push_identifier(line: &str, start: usize, end: usize, output: &mut Vec<(String, usize, usize)>) {
    let value = &line[start..end];
    output.push((
        value.to_owned(),
        line[..start].encode_utf16().count(),
        line[..end].encode_utf16().count(),
    ));
}

fn unique_locations(locations: Vec<Value>) -> Vec<Value> {
    let mut seen = BTreeSet::new();
    locations
        .into_iter()
        .filter(|location| {
            let key = (
                location
                    .pointer("/uri")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                location
                    .pointer("/range/start/line")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                location
                    .pointer("/range/start/character")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                location
                    .pointer("/range/end/character")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
            );
            seen.insert(key)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn const_labels_have_hover_at_declarations_and_references() {
        let source = "name: Constants\n---\nrecord Settings:\n  u14 answer\nMon 30 Nov 2026 Main:\n  shelve Constant\n  shelve Message[1]\n  shelve Configuration.answer\n  halt\nconst u14 Constant = 1234\nconst char[] Message = \"hello\"\nconst Settings Configuration = Settings(answer=42)\n";
        let document = Document::new(source.to_owned(), 1);
        let documents = BTreeMap::new();
        let uri = "file:///tmp/constants-hover.9t5";
        for (line, name, kind) in [
            (5, "Constant", "u14"),
            (6, "Message", "char[]"),
            (7, "Configuration", "Settings"),
            (9, "Constant", "u14"),
            (10, "Message", "char[]"),
            (11, "Configuration", "Settings"),
        ] {
            let column = source.lines().nth(line).unwrap().find(name).unwrap();
            let result = hover(uri, &document, &documents, line, column).expect("const hover");
            let text = result["contents"]["value"].as_str().unwrap();
            assert!(text.contains(&format!("const {kind} {name}")), "{text}");
            assert!(text.contains("no calendar storage"), "{text}");
            assert!(!text.contains("Size:"), "{text}");
        }
        let result = hover(uri, &document, &documents, 7, 24).expect("const record field hover");
        assert!(result["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("answer"));
    }

    #[test]
    fn yaml_header_keys_and_block_scalars_are_not_labels() {
        let source = "name: PicoTime\nschedules:\n  - TM1637\nblurb: |\n  Fake:\n  u14 Phantom\n---\nMon 30 Nov 2026\nRefresh:\n  halt\nu14 Counter\n";
        let document = Document::new(source.to_owned(), 1);
        let names: Vec<_> = document
            .symbols
            .iter()
            .map(|symbol| symbol.name.as_str())
            .collect();
        assert_eq!(names, vec!["Refresh", "Counter"]);
        let documents = BTreeMap::new();
        assert!(hover("file:///pico-time.9t5", &document, &documents, 1, 2).is_none());
        assert!(definition("file:///pico-time.9t5", &document, &documents, 1, 2).is_none());
        assert_eq!(document.symbols[0].line, 8);
        let local = hover("file:///pico-time.9t5", &document, &documents, 8, 2).unwrap();
        assert!(local["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("label Refresh"));
    }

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
            assert!(target.hover(3, &documents)["contents"]["value"]
                .as_str()
                .unwrap()
                .contains(expected));
        }
    }

    #[test]
    fn dependency_completions_include_public_code_labels_and_hide_private_labels() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let uri = url::Url::from_file_path(root.join("schedules/completion-caller.9t5")).unwrap();
        let documents = BTreeMap::new();
        for (instruction, expected) in [
            ("consult ", Some("Main")),
            ("shelve ", Some("Clock")),
            ("shelve Cl", Some("Clock")),
            ("shelve TM", Some("TM1637")),
            ("consult TM1637.Di", Some("DisplayTime")),
            ("shelve TM1637.", Some("Display")),
            ("shelve TM1637._", None),
        ] {
            let source = format!(
                "name: Caller\nschedules: [TM1637]\n---\nMon 30 Nov 2026 Main:\n  {instruction}\nu7 Clock\n"
            );
            let document = Document::new(source, 1);
            let items = completions(
                uri.as_str(),
                &document,
                &documents,
                4,
                instruction.len() + 2,
            );
            let names: Vec<_> = items
                .iter()
                .map(|item| item["label"].as_str().unwrap())
                .collect();
            if let Some(expected) = expected {
                assert!(names.contains(&expected), "{names:?}");
            } else {
                assert!(names.is_empty(), "{names:?}");
            }
            if !instruction.contains('.') {
                assert!(!names.iter().any(|name| name.contains('.')), "{names:?}");
                if instruction.ends_with(' ') {
                    assert!(names.contains(&"TM1637"), "{names:?}");
                }
            }
            assert!(!names.iter().any(|name| name.starts_with('_')), "{names:?}");
        }
        let driver = Document::new(
            std::fs::read_to_string(root.join("schedules/TM1637.9t5")).unwrap(),
            1,
        );
        let environment = type_environment("file:///TM1637.9t5", &driver, &documents);
        let items = label_completion_items(&driver.symbols, &environment, "");
        assert!(items.iter().any(|item| item["label"] == "_Hour"));
        assert!(items.iter().any(|item| item["label"] == "_StartCondition"));
    }

    #[test]
    fn qualified_completions_are_limited_to_the_selected_dependency() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let uri = url::Url::from_file_path(root.join("completion-caller.9t5")).unwrap();
        for (partial, expected) in [
            ("", "TM1637"),
            ("TM", "TM1637"),
            ("He", "Hello"),
            ("TM1637.", "DisplayTime"),
            ("Hello.", "Print"),
        ] {
            let source = format!("name: Caller\nschedules: [schedules/TM1637, public/examples/hello]\n---\nMon 30 Nov 2026 Main:\n  shelve {partial}\n");
            let document = Document::new(source, 1);
            let items = completions(
                uri.as_str(),
                &document,
                &BTreeMap::new(),
                4,
                9 + partial.len(),
            );
            assert!(
                items.iter().any(|item| item["label"] == expected),
                "{items:?}"
            );
            assert!(
                items
                    .iter()
                    .all(|item| item["label"].as_str().unwrap().starts_with(
                        partial
                            .split_once('.')
                            .map_or(partial, |(_, member)| member)
                    )),
                "{items:?}"
            );
            assert!(
                items
                    .iter()
                    .all(|item| !item["label"].as_str().unwrap().contains('.')),
                "{items:?}"
            );
            if let Some((library, _)) = partial.split_once('.') {
                assert!(
                    !items.iter().any(|item| item["label"] == library),
                    "{items:?}"
                );
            }
            if partial.is_empty() {
                assert!(
                    items.iter().any(|item| item["label"] == "Hello"),
                    "{items:?}"
                );
                assert_eq!(items.len(), 3, "{items:?}");
            }
        }
    }

    #[test]
    fn accepting_qualified_completion_replaces_only_the_label_name() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let uri = url::Url::from_file_path(root.join("schedules/completion-caller.9t5")).unwrap();
        for (source_line, typed) in [
            ("  shelve TM1637.", "TM1637."),
            ("  shelve TM1637.Di", "TM1637.Di"),
            ("  shelve TM1637.Digits # keep comment", "TM1637.Di"),
        ] {
            let source = format!(
                "name: Caller\nschedules: [TM1637]\n---\nMon 30 Nov 2026 Main:\n{source_line}\n"
            );
            let document = Document::new(source, 1);
            let items = completions(
                uri.as_str(),
                &document,
                &BTreeMap::new(),
                4,
                9 + typed.len(),
            );
            let item = items
                .iter()
                .find(|item| item["label"] == "Digits")
                .expect("Digits completion");
            let edit = &item["textEdit"];
            assert_eq!(edit["newText"], "Digits");
            assert_eq!(edit["range"]["start"]["line"], 4);
            assert_eq!(edit["range"]["start"]["character"], 16);
            assert_eq!(edit["range"]["end"]["line"], 4);
            let start = byte_offset_at_utf16_column(
                source_line,
                edit["range"]["start"]["character"].as_u64().unwrap() as usize,
            );
            let end = byte_offset_at_utf16_column(
                source_line,
                edit["range"]["end"]["character"].as_u64().unwrap() as usize,
            );
            let mut accepted = source_line.to_owned();
            accepted.replace_range(start..end, edit["newText"].as_str().unwrap());
            let expected = if source_line.contains('#') {
                "  shelve TM1637.Digits # keep comment"
            } else {
                "  shelve TM1637.Digits"
            };
            assert_eq!(accepted, expected);
        }
    }

    #[test]
    fn pico_time_dependency_hovers_match_local_schedule_and_label_hovers() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let source = std::fs::read_to_string(root.join("public/examples/pico-time.9t5")).unwrap();
        // Resolve the real driver as a sibling without changing NINETO5_HOME.
        let uri = url::Url::from_file_path(root.join("schedules/pico-time-hover.9t5")).unwrap();
        let documents = BTreeMap::new();
        let yaml_line = source
            .lines()
            .position(|line| line.trim() == "- TM1637")
            .unwrap();
        let call_line = source
            .lines()
            .position(|line| line.contains("consult TM1637.DisplayTime"))
            .unwrap();
        for (line, word) in [
            (yaml_line, "TM1637"),
            (call_line, "TM1637"),
            (call_line, "DisplayTime"),
        ] {
            let start = source.lines().nth(line).unwrap().find(word).unwrap();
            let target = dependency_target(&documents, uri.as_str(), &source, line, start).unwrap();
            let dependency = Document::new(target.source.clone(), 1);
            let imported = target.hover(line, &documents);
            let local = hover(
                target.uri.as_str(),
                &dependency,
                &documents,
                target.symbol.line,
                target.symbol.start,
            )
            .unwrap();
            assert_eq!(imported["contents"], local["contents"]);
            let text = imported["contents"]["value"].as_str().unwrap();
            assert!(text.starts_with("```9to5\nTM1637\n"), "{text}");
            assert!(!text.contains("Defined in"), "{text}");
            if word == "DisplayTime" {
                assert!(
                    text.contains("Mon 30 Nov 2026\nlabel DisplayTime"),
                    "{text}"
                );
            } else {
                assert!(text.contains("Send hour and minute values"), "{text}");
            }
            assert_eq!(imported["range"]["start"]["line"], line);
            assert_eq!(imported["range"]["start"]["character"], start);
            assert_eq!(imported["range"]["end"]["character"], start + word.len());
        }
    }

    #[test]
    fn dependency_value_hover_uses_unsaved_source_and_local_reference_style() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let uri = url::Url::from_file_path(root.join("public/examples/hover-caller.9t5")).unwrap();
        let dependency_uri =
            url::Url::from_file_path(root.join("public/examples/hello.9t5")).unwrap();
        let source = "name: Caller\nschedules: [hello]\n---\nMon 30 Nov 2026 Main:\n  shelve Hello.Count\n  halt\n";
        let dependency = Document::new("name: Hello\nblurb: Unsaved dependency\n---\nMon 30 Nov 2026 Main:\n  shelve Count\n  halt\n# Unsaved constant comment.\nconst u14 Count = 42\n".to_owned(), 2);
        let documents = BTreeMap::from([(dependency_uri.to_string(), dependency.clone())]);
        let target = dependency_target(&documents, uri.as_str(), source, 4, 16).unwrap();
        let imported = target.hover(4, &documents);
        let local = hover(dependency_uri.as_str(), &dependency, &documents, 4, 10).unwrap();
        assert_eq!(imported["contents"], local["contents"]);
        let text = imported["contents"]["value"].as_str().unwrap();
        assert!(text.contains("const u14 Count"), "{text}");
        assert!(text.contains("no calendar storage"), "{text}");
        assert!(text.contains("Unsaved constant comment."), "{text}");
    }

    #[test]
    fn const_index_errors_point_to_the_instruction() {
        let source = "name: Constants\n---\nMon 30 Nov 2026 Main:\n  shelve Message[Index]\n  shelve Message[99]\n  halt\nconst char[] Message = \"hello\"\nu14 Index = 1\n";
        let doc = Document::new(source.to_owned(), 1);
        let diagnostics = diagnostics_for(
            "file:///tmp/constants-diagnostic.9t5",
            &doc,
            &BTreeMap::new(),
        );
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        for (diagnostic, line, message) in [
            (&diagnostics[0], 3, "const array index must be constant"),
            (&diagnostics[1], 4, "const array index out of bounds"),
        ] {
            assert_eq!(diagnostic["range"]["start"]["line"], line);
            assert_eq!(diagnostic["range"]["start"]["character"], 2);
            assert_eq!(diagnostic["message"], message);
        }
    }

    #[test]
    fn diagnostics_resolve_sibling_dependencies_from_the_buffer_uri() {
        let entry = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../public/examples/unsaved schedule.9t5");
        let uri = url::Url::from_file_path(entry).unwrap();
        let doc = Document::new(
            "name: Unsaved\nschedules: [hello]\n---\nMon 30 Nov 2026 Main:\n  halt\n".to_owned(),
            1,
        );
        let diagnostics = diagnostics_for(uri.as_str(), &doc, &BTreeMap::new());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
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
        let document = Document::new(text.to_owned(), 1);
        let location = definition(
            "file:///demo.9t5",
            &document,
            &BTreeMap::new(),
            position_line,
            position_column + 2,
        )
        .unwrap();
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
