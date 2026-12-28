//! Intern one reachable function per (definition, concrete arguments) pair.
use crate::{Callee, Type, TypedProgram, catalog::Catalog, error};
use std::collections::BTreeMap;
use verum_diagnostics::{Diagnostic, Span};

#[derive(Debug, PartialEq, Eq)]
pub struct Instance {
    pub source: usize,
    pub name: String,
    pub types: BTreeMap<Type, Type>,
    pub calls: BTreeMap<Span, usize>,
}
impl Instance {
    pub fn ty(&self, t: Type) -> Type {
        self.types.get(&t).copied().unwrap_or(t)
    }
}

pub(super) fn expand(
    typed: &mut TypedProgram<'_>,
    catalog: &mut Catalog,
) -> Result<(), Diagnostic> {
    let hir = &typed.resolved;
    let functions = &hir.program.functions;
    let mut keys = Vec::new();
    let mut ids = BTreeMap::new();
    for (i, f) in functions.iter().enumerate() {
        if f.value.generics.is_empty() {
            ids.insert((i, vec![]), keys.len());
            keys.push((i, vec![]));
        }
    }
    while let Some((i, args)) = keys.get(typed.instances.len()).cloned() {
        let f = &functions[i];
        let contains =
            |s: Span| s.file() == f.span.file() && f.span.range().contains(&s.range().start);
        let mut types = BTreeMap::new();
        let mut name = crate::catalog::qualified(&f.value.module, &f.value.name.value);
        if !args.is_empty() {
            name += &format!(
                "<{}>",
                args.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            );
            let locals = hir
                .locals
                .iter()
                .zip(&typed.local_types)
                .filter(|(l, _)| contains(l.declaration))
                .map(|(_, t)| *t);
            let values = typed
                .expression_types
                .iter()
                .filter(|(s, _)| contains(**s))
                .map(|(_, t)| *t);
            for t in locals.chain(values).chain([hir.signatures[i].result]) {
                if let std::collections::btree_map::Entry::Vacant(entry) = types.entry(t) {
                    entry.insert(catalog.sub(t, &args, f.span)?);
                }
            }
        }
        let mut calls = BTreeMap::new();
        for (&span, &callee) in hir.calls.range(f.span..).take_while(|(s, _)| contains(**s)) {
            if let Callee::Builtin(op) = callee
                && Callee::builtin_name(op) == "key_string"
            {
                let k = catalog.sub(typed.arguments[&span][0], &args, span)?;
                if k.bounds().is_none() && !matches!(k, Type::String | Type::Bool) {
                    return Err(error(
                        span,
                        "E0251",
                        "unsupported hash key",
                        "use an integer, bool or String",
                    ));
                }
            }
            let Callee::Function(target) = callee else {
                continue;
            };
            let mut concrete = vec![];
            if let Some(params) = typed.arguments.get(&span) {
                for &param in params {
                    concrete.push(catalog.sub(param, &args, span)?);
                }
            }
            let key = (target, concrete);
            let id = if let Some(&id) = ids.get(&key) {
                id
            } else {
                if keys.len() >= functions.len() + 1024 {
                    return Err(error(
                        span,
                        "E0249",
                        "generic expansion limit exceeded",
                        "avoid recursively expanding type arguments",
                    ));
                }
                let n = keys.len();
                keys.push(key.clone());
                ids.insert(key, n);
                n
            };
            calls.insert(span, id);
        }
        typed.instances.push(Instance {
            source: i,
            name,
            types,
            calls,
        });
    }
    Ok(())
}
