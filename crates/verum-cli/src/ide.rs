//! Editor analysis derived from the same checked source snapshots as the CLI.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ops::Range,
    path::{Path, PathBuf},
};
use verum_diagnostics::{Diagnostic, FileId, SourceFile, Span};
use verum_lexer::{Token, TokenKind as K, lex};
use verum_types::{Callee, Type};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub file: usize,
    pub bytes: Range<usize>,
}

impl From<Span> for Site {
    fn from(span: Span) -> Self {
        Self {
            file: span.file().0 as usize,
            bytes: span.range(),
        }
    }
}

#[derive(Debug)]
pub struct Symbol {
    pub key: String,
    pub name: String,
    pub detail: String,
    pub definition: Option<Site>,
    pub occurrences: Vec<Site>,
    pub renameable: bool,
    pub visibility: Option<Range<usize>>,
}

#[derive(Debug)]
pub struct Issue {
    pub diagnostic: Diagnostic,
    pub model: Option<String>,
}

#[derive(Default)]
pub struct Analysis {
    pub files: Vec<(PathBuf, String)>,
    pub symbols: Vec<Symbol>,
    pub issues: Vec<Issue>,
    pub hints: Vec<(Site, String)>,
    pub fingerprint: Option<String>,
}

fn target_name(tokens: &[Token], span: Span) -> Option<Span> {
    let mut iter = tokens.iter().filter(|t| {
        let r = t.span.range();
        r.start >= span.range().start && r.end <= span.range().end
    });
    let mut name = iter.find(|t| t.kind == K::Identifier)?.span;
    while let Some(t) = iter.next() {
        if t.kind != K::ColonColon {
            break;
        }
        let Some(next) = iter.next() else {
            break;
        };
        if next.kind != K::Identifier {
            break;
        }
        name = next.span;
    }
    Some(name)
}

fn scopes(block: &verum_ast::Block, out: &mut BTreeMap<Span, Range<usize>>) {
    fn statement(stmt: &verum_ast::Stmt, end: usize, out: &mut BTreeMap<Span, Range<usize>>) {
        use verum_ast::Statement::*;
        match &stmt.value {
            Let { name, .. } => {
                out.insert(name.span, name.span.range().end..end);
            }
            Block(b) => scopes(b, out),
            If {
                then_block,
                else_branch,
                ..
            } => {
                scopes(then_block, out);
                if let Some(b) = else_branch {
                    statement(b, end, out);
                }
            }
            While { body, .. } => scopes(body, out),
            _ => {}
        }
    }
    for stmt in &block.value {
        statement(stmt, block.span.range().end, out);
    }
}

fn doc_comment(text: &str, start: usize) -> String {
    let line_start = text[..start].rfind('\n').map_or(0, |n| n + 1);
    let mut lines = Vec::new();
    for line in text[..line_start].lines().rev() {
        let Some(doc) = line.trim_start().strip_prefix("///") else {
            break;
        };
        lines.push(doc.trim().to_owned());
    }
    lines.reverse();
    lines.join("\n")
}

fn builtin_doc(name: &str) -> &'static str {
    match name {
        "println" => "Print values followed by a newline.",
        "gc_collect" => "Run a complete garbage collection.",
        "byte_len" => "Return the UTF-8 byte length of a string.",
        "char_count" => "Count Unicode scalar values in a string.",
        "json_number" => "Decode a JSON integer as i64. Check last_ok() immediately.",
        "json_text" => "Decode a JSON string. Check last_ok() immediately.",
        "last_ok" => "Return whether the most recent standard operation succeeded.",
        "last_error" => "Return the most recent standard operation error message.",
        "async_join" => "Await and consume a job handle in an async function.",
        "http_respond" => "Complete the active HTTP request with a body and status.",
        _ => "Built-in Verum operation.",
    }
}

pub fn analyze(
    path: &Path,
    text: &str,
    open: &BTreeMap<PathBuf, String>,
    verify: bool,
) -> Analysis {
    let mut a = Analysis {
        files: vec![(path.to_owned(), text.to_owned())],
        ..Analysis::default()
    };
    let root = SourceFile::new(FileId(0), text);
    let lexed = lex(&root);
    let mut parsed = verum_parser::parse(&root, &lexed);
    if !parsed.errors.is_empty() {
        a.issues = parsed
            .errors
            .into_iter()
            .map(|diagnostic| Issue {
                diagnostic,
                model: None,
            })
            .collect();
        return a;
    }
    let graph = crate::package::Graph::for_editor(path.parent().unwrap_or(Path::new(".")));
    let modules = graph.and_then(|graph| {
        crate::files::load_graph(path, &mut parsed, graph, |p| {
            open.get(p)
                .cloned()
                .or_else(|| p.canonicalize().ok().and_then(|p| open.get(&p).cloned()))
        })
    });
    match modules {
        Ok(files) => a
            .files
            .extend(files.into_iter().map(|(p, f)| (p, f.text().to_owned()))),
        Err(e) => {
            a.issues.push(Issue {
                diagnostic: Diagnostic {
                    span: root.span(0..0).unwrap(),
                    code: "E0250",
                    message: e.to_string().into(),
                    help: "check module paths and package locks",
                },
                model: None,
            });
            return a;
        }
    }
    let typed = match verum_types::check(&parsed) {
        Ok(t) => t,
        Err(errors) => {
            a.issues = errors
                .into_iter()
                .map(|diagnostic| Issue {
                    diagnostic,
                    model: None,
                })
                .collect();
            return a;
        }
    };
    let sources: Vec<_> = a
        .files
        .iter()
        .enumerate()
        .map(|(i, (_, s))| SourceFile::new(FileId(i as u32), s))
        .collect();
    let tokens: Vec<_> = sources.iter().map(lex).collect();
    let mut symbols: BTreeMap<String, Symbol> = BTreeMap::new();
    let mut visibility = BTreeMap::new();
    for f in &typed.resolved.program.functions {
        scopes(&f.value.body, &mut visibility);
        for param in &f.value.params {
            visibility.insert(param.value.name.span, f.span.range());
        }
    }
    for (id, local) in typed.resolved.locals.iter().enumerate() {
        let site = Site::from(local.declaration);
        let name = sources[site.file]
            .slice(local.declaration)
            .unwrap_or("")
            .to_owned();
        let ty = typed.local_types[id];
        let key = format!("l{id}");
        if local.annotation.is_none() && ty != Type::Unit {
            a.hints.push((
                Site {
                    file: site.file,
                    bytes: site.bytes.end..site.bytes.end,
                },
                format!(": {ty}"),
            ));
        }
        symbols.insert(
            key.clone(),
            Symbol {
                key,
                name,
                detail: format!(
                    "{}{}: {ty}",
                    if local.mutable { "mut " } else { "" },
                    sources[site.file].slice(local.declaration).unwrap_or("")
                ),
                definition: Some(site),
                occurrences: vec![],
                renameable: true,
                visibility: visibility.get(&local.declaration).cloned(),
            },
        );
    }
    for (id, f) in typed.resolved.program.functions.iter().enumerate() {
        let sig = &typed.resolved.signatures[id];
        let params = f
            .value
            .params
            .iter()
            .zip(&sig.params)
            .map(|(p, t)| format!("{}: {t}", p.value.name.value))
            .collect::<Vec<_>>()
            .join(", ");
        let key = format!("f{id}");
        let name = &f.value.name.value;
        let site = Site::from(f.value.name.span);
        let documentation = doc_comment(&a.files[site.file].1, site.bytes.start);
        symbols.insert(
            key.clone(),
            Symbol {
                key,
                name: name.clone(),
                detail: format!(
                    "{}fn {name}({params}) -> {}\n{documentation}",
                    if f.value.asynchronous { "async " } else { "" },
                    sig.result
                ),
                definition: Some(site.clone()),
                occurrences: vec![site.clone()],
                renameable: site.file == 0
                    && f.value.module.is_empty()
                    && !f.value.proof
                    && name != "main",
                visibility: None,
            },
        );
    }
    for (span, id) in &typed.resolved.names {
        if let Some(symbol) = symbols.get_mut(&format!("l{}", id.0)) {
            symbol.occurrences.push((*span).into());
        }
    }
    for (span, callee) in &typed.resolved.calls {
        let target = typed.resolved.call_targets[span];
        let file = target.file().0 as usize;
        let Some(name_span) = target_name(&tokens[file].tokens, target) else {
            continue;
        };
        let key = match *callee {
            Callee::Function(id) => format!("f{id}"),
            Callee::Println => "println".to_owned(),
            Callee::Builtin(id) => format!("b{id}"),
        };
        let symbol = symbols.entry(key.clone()).or_insert_with(|| {
            let detail = match *callee {
                Callee::Println => {
                    format!("fn println(values...) -> Unit\n{}", builtin_doc("println"))
                }
                Callee::Builtin(id) => {
                    let (name, params, result) = verum_types::BUILTINS[id];
                    format!(
                        "fn {name}({}) -> {result}\n{}",
                        params
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(", "),
                        builtin_doc(name)
                    )
                }
                Callee::Function(_) => unreachable!(),
            };
            Symbol {
                key,
                name: sources[file].slice(name_span).unwrap_or("").to_owned(),
                detail,
                definition: None,
                occurrences: vec![],
                renameable: false,
                visibility: None,
            }
        });
        symbol.occurrences.push(name_span.into());
    }
    for symbol in symbols.values_mut() {
        symbol
            .occurrences
            .sort_by_key(|s| (s.file, s.bytes.start, s.bytes.end));
        symbol.occurrences.dedup();
        symbol.renameable &= symbol.occurrences.iter().all(|s| s.file == 0);
    }
    a.symbols = symbols.into_values().collect();
    // IDs are assigned in source order. Comparing the resolution sequence
    // after an edit detects accidental capture and changes in call targets.
    a.fingerprint = Some(format!(
        "{:?}|{:?}",
        typed.resolved.names.values().collect::<Vec<_>>(),
        typed.resolved.calls.values().collect::<Vec<_>>()
    ));
    if verify && verum_verify::annotated(&typed) {
        match verum_verify::generate(&typed) {
            Err(diagnostic) => a.issues.push(Issue {
                diagnostic,
                model: None,
            }),
            Ok((_, groups)) => {
                let solver = verum_verify::Z3 { timeout_ms: 1000 };
                for group in &groups {
                    for vc in &group.obligations {
                        let outcome = verum_verify::Solver::check(&solver, group, vc);
                        let model = match &outcome {
                            verum_verify::Outcome::Disproven(model) => Some(model.clone()),
                            _ => None,
                        };
                        if let Some(diagnostic) = outcome.diagnostic(vc.span, vc.kind) {
                            a.issues.push(Issue { diagnostic, model });
                        }
                    }
                }
            }
        }
    }
    a
}

pub fn symbol_at(a: &Analysis, offset: usize) -> Option<&Symbol> {
    a.symbols.iter().find(|s| {
        s.occurrences
            .iter()
            .any(|p| p.file == 0 && p.bytes.contains(&offset))
    })
}

pub fn valid_identifier(name: &str) -> bool {
    let file = SourceFile::new(FileId(0), name);
    let l = lex(&file);
    l.errors.is_empty()
        && l.tokens.len() == 2
        && l.tokens[0].kind == K::Identifier
        && l.tokens[0].span.range() == (0..name.len())
}

pub fn position(text: &str, byte: usize) -> Value {
    let prefix = &text[..byte.min(text.len())];
    let line = prefix.bytes().filter(|b| *b == b'\n').count();
    let tail = prefix.rsplit_once('\n').map_or(prefix, |(_, t)| t);
    json!({"line": line, "character": tail.encode_utf16().count()})
}

pub fn offset(text: &str, pos: &Value) -> Option<usize> {
    let line = usize::try_from(pos["line"].as_u64()?).ok()?;
    let col = usize::try_from(pos["character"].as_u64()?).ok()?;
    let mut start = 0;
    for _ in 0..line {
        start += text.get(start..)?.find('\n')? + 1;
    }
    let content = text.get(start..)?.split(['\r', '\n']).next()?;
    let mut units = 0;
    for (i, ch) in content.char_indices() {
        if units == col {
            return Some(start + i);
        }
        units += ch.len_utf16();
        if units > col {
            return None;
        }
    }
    (units == col).then_some(start + content.len())
}

pub fn range(text: &str, bytes: Range<usize>) -> Value {
    json!({"start": position(text, bytes.start), "end": position(text, bytes.end)})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_positions_reject_split_surrogates() {
        let s = "π🍎x\r\nz";
        assert_eq!(position(s, 6), json!({"line":0,"character":3}));
        assert_eq!(offset(s, &json!({"line":0,"character":2})), None);
        assert_eq!(offset(s, &json!({"line":1,"character":1})), Some(s.len()));
    }

    #[test]
    fn identifier_validation_uses_lexer() {
        assert!(valid_identifier("π_2"));
        assert!(!valid_identifier("let"));
        assert!(!valid_identifier("a b"));
    }
}
