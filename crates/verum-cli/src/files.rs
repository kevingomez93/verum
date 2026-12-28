//! Root modules are explicit sibling files. Preserve file-relative spans.
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use verum_diagnostics::{Diagnostic, FileId, SourceFile};
use verum_lexer::lex;
use verum_parser::{Parsed, parse};

pub(super) fn load(path: &Path, root: &mut Parsed) -> io::Result<Vec<(PathBuf, SourceFile)>> {
    let mut files = vec![];
    for m in &mut root.program.modules {
        if !m.external {
            continue;
        }
        let name = &m.name.value;
        let source = path.with_file_name(format!("{name}.vrm"));
        let text = fs::read_to_string(&source)
            .or_else(|e| {
                if name == "std" && e.kind() == io::ErrorKind::NotFound {
                    Ok(include_str!("../../../stdlib/std.vrm").to_owned())
                } else {
                    Err(e)
                }
            })
            .map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!("[E0250] cannot read module {}: {e}", source.display()),
                )
            })?;
        let file = SourceFile::new(FileId(files.len() as u32 + 1), text);
        let mut part = parse(&file, &lex(&file));
        root.errors.append(&mut part.errors);
        if let Some(alias) = part.program.refinements.first() {
            root.errors.push(Diagnostic {
                span: alias.name.span,
                code: "E0250",
                message: "module refinement".into(),
                help: "declare refinements at the root",
            });
        }
        if let Some(child) = part.program.modules.first() {
            root.errors.push(Diagnostic {
                span: child.name.span,
                code: "E0250",
                message: "nested module declaration".into(),
                help: "declare sibling modules in the entry file",
            });
        }
        for f in &mut part.program.functions {
            f.value.module = name.clone();
        }
        for d in &mut part.program.data {
            d.module = name.clone();
        }
        for (module, _) in &mut part.program.imports {
            *module = name.clone();
        }
        root.program.imports.append(&mut part.program.imports);
        root.program.data.append(&mut part.program.data);
        root.program.functions.append(&mut part.program.functions);
        m.external = false;
        files.push((source, file));
    }
    Ok(files)
}
