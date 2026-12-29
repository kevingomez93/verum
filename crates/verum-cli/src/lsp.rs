//! Minimal LSP 3.17 server over stdio. All documents are immutable snapshots.
use crate::ide::{self, Analysis, Site};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};
use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::{TokenKind, lex};

fn uri(path: &Path) -> String {
    let mut s = "file://".to_owned();
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~:".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

fn path(uri: &str) -> Option<PathBuf> {
    let raw = uri.strip_prefix("file://")?;
    let raw = raw.strip_prefix("localhost").unwrap_or(raw);
    if !raw.starts_with('/') {
        return None;
    }
    let mut out = Vec::new();
    let mut bytes = raw.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hi = (bytes.next()? as char).to_digit(16)?;
            let lo = (bytes.next()? as char).to_digit(16)?;
            out.push((hi * 16 + lo) as u8);
        } else {
            out.push(b);
        }
    }
    let p = PathBuf::from(String::from_utf8(out).ok()?);
    Some(p.canonicalize().unwrap_or(p))
}

fn read_message(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return if length.is_none() {
                Ok(None)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            length = Some(
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| io::ErrorKind::InvalidData)?,
            );
        }
    }
    let length = length
        .filter(|n| *n <= 16 * 1024 * 1024)
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}

fn send(out: &mut impl Write, message: Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(&message)?;
    write!(out, "Content-Length: {}\r\n\r\n", bytes.len())?;
    out.write_all(&bytes)?;
    out.flush()
}

fn location(a: &Analysis, site: &Site, uris: &BTreeMap<PathBuf, String>) -> Value {
    let (p, text) = &a.files[site.file];
    json!({"uri":uris.get(p).cloned().unwrap_or_else(|| uri(p)), "range":ide::range(text, site.bytes.clone())})
}

fn diagnostics(a: &Analysis) -> Vec<Value> {
    a.issues
        .iter()
        .map(|issue| {
            let d = &issue.diagnostic;
            let file = d.span.file().0 as usize;
            let (range, message) = if file == 0 {
                (
                    ide::range(&a.files[0].1, d.span.range()),
                    d.message.to_string(),
                )
            } else {
                let (p, text) = &a.files[file];
                let pos = ide::position(text, d.span.range().start);
                (
                    ide::range(&a.files[0].1, 0..0),
                    format!(
                        "{}:{}:{}: {}",
                        p.display(),
                        pos["line"].as_u64().unwrap_or(0) + 1,
                        pos["character"].as_u64().unwrap_or(0) + 1,
                        d.message
                    ),
                )
            };
            json!({"range":range, "severity":1, "code":d.code, "source":"verum",
            "message":format!("{message}\n{}", d.help), "data":{"counterexample":issue.model}})
        })
        .collect()
}

struct Server {
    open: BTreeMap<PathBuf, String>,
    uris: BTreeMap<PathBuf, String>,
    analyses: BTreeMap<PathBuf, Analysis>,
    shutdown: bool,
}

impl Server {
    fn refresh(&mut self, out: &mut impl Write) -> io::Result<()> {
        self.analyses.clear();
        for (p, text) in &self.open {
            let a = ide::analyze(p, text, &self.open, true);
            send(
                out,
                json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics",
                "params":{"uri":self.uris.get(p).cloned().unwrap_or_else(|| uri(p)),"diagnostics":diagnostics(&a)}}),
            )?;
            self.analyses.insert(p.clone(), a);
        }
        Ok(())
    }

    fn request(&self, method: &str, params: &Value) -> Result<Value, String> {
        if method == "initialize" {
            return Ok(json!({"capabilities":{
                "textDocumentSync":1, "documentFormattingProvider":true,
                "completionProvider":{"triggerCharacters":["."]},
                "hoverProvider":true, "definitionProvider":true, "referencesProvider":true,
                "renameProvider":{"prepareProvider":true}, "inlayHintProvider":true
            }, "serverInfo":{"name":"verum","version":env!("CARGO_PKG_VERSION")}}));
        }
        if method == "shutdown" {
            return Ok(Value::Null);
        }
        let p = params["textDocument"]["uri"]
            .as_str()
            .and_then(path)
            .ok_or("expected a file document URI")?;
        let a = self.analyses.get(&p).ok_or("document is not open")?;
        let text = &a.files[0].1;
        let at = || params.get("position").and_then(|v| ide::offset(text, v));
        let symbol = || at().and_then(|n| ide::symbol_at(a, n));
        Ok(match method {
            "textDocument/formatting" => match crate::format::format(text) {
                Some(formatted) if formatted != *text => json!([{
                    "range":ide::range(text, 0..text.len()),"newText":formatted
                }]),
                _ => json!([]),
            },
            "textDocument/completion" => {
                let n = at().unwrap_or(0);
                let mut items: BTreeMap<String, Value> = BTreeMap::new();
                for word in "fn let mut return if else while struct enum match use type async await proof requires ensures invariant decreases ghost assert".split_whitespace() {
                    items.insert(word.into(), json!({"label":word,"kind":14}));
                }
                for (name, _, _) in verum_types::BUILTINS {
                    items.insert((*name).into(), json!({"label":name,"kind":3}));
                }
                items.insert("println".into(), json!({"label":"println","kind":3}));
                // During an incomplete edit, use declaration tokens as a
                // fallback for completion only. Navigation still requires
                // successful resolution.
                if a.fingerprint.is_none() {
                    let source = SourceFile::new(FileId(0), text);
                    let tokens = lex(&source).tokens;
                    for pair in tokens.windows(2) {
                        if matches!(pair[0].kind, TokenKind::Fn | TokenKind::Let)
                            && pair[1].kind == TokenKind::Identifier
                        {
                            let name = source.slice(pair[1].span).unwrap_or("");
                            items.insert(name.into(), json!({"label":name,"kind":if pair[0].kind == TokenKind::Fn {3} else {6}}));
                        }
                    }
                }
                for s in &a.symbols {
                    if s.key.starts_with('l')
                        && !(s.definition.as_ref().is_some_and(|d| d.file == 0)
                            && s.visibility.as_ref().is_some_and(|r| r.contains(&n)))
                    {
                        continue;
                    }
                    items.insert(s.name.clone(), json!({"label":s.name,"kind":if s.key.starts_with('l') {6} else {3},"detail":s.detail}));
                }
                json!({"isIncomplete":false,"items":items.into_values().collect::<Vec<_>>()})
            }
            "textDocument/hover" => {
                if let Some(s) = symbol() {
                    json!({"contents":{"kind":"markdown","value":format!("~~~verum\n{}\n~~~\n{}",s.detail.split_once('\n').map_or(s.detail.as_str(), |(sig,_)| sig), s.detail.split_once('\n').map_or("", |(_,doc)| doc))}})
                } else {
                    Value::Null
                }
            }
            "textDocument/definition" => symbol()
                .and_then(|s| s.definition.as_ref())
                .map_or(Value::Null, |s| location(a, s, &self.uris)),
            "textDocument/references" => {
                let include = params["context"]["includeDeclaration"]
                    .as_bool()
                    .unwrap_or(true);
                let refs = symbol()
                    .map(|s| {
                        s.occurrences
                            .iter()
                            .filter(|o| include || s.definition.as_ref() != Some(*o))
                            .map(|o| location(a, o, &self.uris))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                json!(refs)
            }
            "textDocument/prepareRename" => symbol()
                .filter(|s| s.renameable)
                .and_then(|s| {
                    let n = at()?;
                    let site = s
                        .occurrences
                        .iter()
                        .find(|o| o.file == 0 && o.bytes.contains(&n))?;
                    Some(json!({"range":ide::range(text, site.bytes.clone()),"placeholder":s.name}))
                })
                .unwrap_or(Value::Null),
            "textDocument/rename" => {
                let s = symbol()
                    .filter(|s| s.renameable)
                    .ok_or("symbol cannot be safely renamed")?;
                let name = params["newName"].as_str().ok_or("missing new name")?;
                if !ide::valid_identifier(name) {
                    return Err("new name must be an identifier".into());
                }
                if name == s.name {
                    return Ok(json!({"changes":{}}));
                }
                // Specifications and field/type names are not all represented by
                // the local resolver. Refuse edits when an old spelling is untracked.
                for (file, (_, source)) in a.files.iter().enumerate() {
                    if file != 0 && s.key.starts_with('l') {
                        continue;
                    }
                    let f = SourceFile::new(FileId(file as u32), source);
                    for t in lex(&f)
                        .tokens
                        .iter()
                        .filter(|t| t.kind == TokenKind::Identifier)
                    {
                        let word = f.slice(t.span).unwrap_or("");
                        if word == name {
                            return Err("new name already occurs in this compilation unit".into());
                        }
                        if word == s.name
                            && !a.symbols.iter().any(|other| {
                                other
                                    .occurrences
                                    .iter()
                                    .any(|o| o.file == file && o.bytes == t.span.range())
                            })
                        {
                            return Err("name also occurs in syntax without resolved references; rename manually".into());
                        }
                    }
                }
                let mut changed = text.clone();
                let mut edits = Vec::new();
                for site in s.occurrences.iter().rev() {
                    changed.replace_range(site.bytes.clone(), name);
                    edits.push(json!({"range":ide::range(text,site.bytes.clone()),"newText":name}));
                }
                let checked = ide::analyze(&p, &changed, &self.open, false);
                if checked.fingerprint.is_none() || checked.fingerprint != a.fingerprint {
                    return Err("rename would change name resolution".into());
                }
                let mut changes = serde_json::Map::new();
                changes.insert(
                    self.uris.get(&p).cloned().unwrap_or_else(|| uri(&p)),
                    json!(edits),
                );
                json!({"changes":changes})
            }
            "textDocument/inlayHint" => {
                let start = params["range"]["start"].clone();
                let end = params["range"]["end"].clone();
                let lo = ide::offset(text, &start).unwrap_or(0);
                let hi = ide::offset(text, &end).unwrap_or(text.len());
                json!(a.hints.iter().filter(|(s,_)| s.file == 0 && s.bytes.start >= lo && s.bytes.start <= hi)
                    .map(|(s,label)| json!({"position":ide::position(text,s.bytes.start),"label":label,"kind":1}))
                    .collect::<Vec<_>>())
            }
            "verum/counterexamples" => json!(
                a.issues
                    .iter()
                    .filter_map(|i| i.model.as_ref().map(|m| {
                        let assignments = m
                            .split_once(": ")
                            .map(|(_, tail)| {
                                tail.split(", ")
                                    .filter_map(|pair| pair.split_once(" = "))
                                    .map(|(name, value)| json!({"name":name,"value":value}))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        json!({"message":m,"code":i.diagnostic.code,"assignments":assignments})
                    }))
                    .collect::<Vec<_>>()
            ),
            _ => return Err(format!("unknown method {method}")),
        })
    }
}

pub fn serve() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut server = Server {
        open: BTreeMap::new(),
        uris: BTreeMap::new(),
        analyses: BTreeMap::new(),
        shutdown: false,
    };
    while let Some(message) = read_message(&mut input)? {
        let method = message["method"].as_str().unwrap_or("");
        let params = &message["params"];
        if method == "exit" {
            break;
        }
        if let Some(id) = message.get("id") {
            let response = if server.shutdown {
                Err("server has shut down".to_owned())
            } else {
                server.request(method, params)
            };
            if method == "shutdown" {
                server.shutdown = true;
            }
            let response = match response {
                Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
                Err(message) => {
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":message}})
                }
            };
            send(&mut out, response)?;
        } else {
            match method {
                "textDocument/didOpen" | "textDocument/didChange" => {
                    let doc = &params["textDocument"];
                    let p = doc["uri"].as_str().and_then(path);
                    let text = if method == "textDocument/didOpen" {
                        doc["text"].as_str()
                    } else {
                        params["contentChanges"]
                            .as_array()
                            .and_then(|v| v.last())
                            .filter(|v| v.get("range").is_none())
                            .and_then(|v| v["text"].as_str())
                    };
                    if let (Some(p), Some(text)) = (p, text) {
                        if method == "textDocument/didOpen"
                            && let Some(original) = doc["uri"].as_str()
                        {
                            server.uris.insert(p.clone(), original.to_owned());
                        }
                        server.open.insert(p, text.to_owned());
                        server.refresh(&mut out)?;
                    }
                }
                "textDocument/didClose" => {
                    if let Some(p) = params["textDocument"]["uri"].as_str().and_then(path) {
                        server.open.remove(&p);
                        let original = server.uris.remove(&p).unwrap_or_else(|| uri(&p));
                        send(
                            &mut out,
                            json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics",
                            "params":{"uri":original,"diagnostics":[]}}),
                        )?;
                        server.refresh(&mut out)?;
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_uses_byte_lengths_and_round_trips() {
        let mut bytes = Vec::new();
        let msg = json!({"jsonrpc":"2.0","id":1,"result":"🍎"});
        send(&mut bytes, msg.clone()).unwrap();
        assert_eq!(
            read_message(&mut io::Cursor::new(bytes)).unwrap(),
            Some(msg)
        );
    }

    #[test]
    fn uri_round_trip_and_invalid_escape() {
        let p = Path::new("/tmp/π space.vrm");
        assert_eq!(path(&uri(p)).as_deref(), Some(p));
        assert!(path("file:///tmp/%XX").is_none());
    }
}
