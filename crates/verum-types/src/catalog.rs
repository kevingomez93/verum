//! Single compilation unit, nominal type interning and finite inline layouts.
use crate::{Type, error};
use std::collections::{BTreeMap, BTreeSet};
use verum_ast::{Data, Name, Program, Ty};
use verum_diagnostics::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    pub fields: std::ops::Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub name: String,
    pub args: Vec<Type>,
    pub fields: Vec<(String, Type)>,
    pub variants: Vec<Variant>,
    pub length: Option<usize>,
    size: usize,
    depth: usize,
}

impl Layout {
    pub fn arity(&self) -> usize {
        self.length.unwrap_or(self.fields.len())
    }
}

#[derive(Default)]
pub(super) struct Catalog {
    pub layouts: Vec<Layout>,
    pub aliases: BTreeMap<String, (usize, Type)>,
    ids: BTreeMap<(String, Vec<Type>), usize>,
    definitions: BTreeMap<String, Data>,
    imports: BTreeMap<(String, String), String>,
    active: BTreeSet<String>,
}

pub(super) fn primitive(s: &str) -> Option<Type> {
    use Type::*;
    Some(match s {
        "i8" => I8,
        "i16" => I16,
        "i32" => I32,
        "i64" => I64,
        "u8" => U8,
        "u16" => U16,
        "u32" => U32,
        "u64" => U64,
        "f32" => F32,
        "f64" => F64,
        "String" => String,
        "Gc" => Gc,
        "Unit" => Unit,
        "bool" => Bool,
        _ => return None,
    })
}

pub(super) fn qualified(module: &str, name: &str) -> String {
    if module.is_empty() {
        name.into()
    } else {
        format!("{module}::{name}")
    }
}

pub(super) fn validate_names<'a>(
    names: impl Iterator<Item = &'a Name>,
    errors: &mut Vec<Diagnostic>,
) {
    let mut seen = BTreeSet::new();
    for n in names {
        if !seen.insert(&n.value) {
            errors.push(error(
                n.span,
                "E0201",
                format!("duplicate name '{}'", n.value),
                "use a distinct name",
            ));
        }
    }
}

// Total, structurally recursive evaluation. No names, calls or negative values.
fn natural(t: &Ty) -> Result<u32, Diagnostic> {
    let value = match (t.value.as_str(), t.args.as_slice()) {
        ("+", [x, y]) => natural(x)?.checked_add(natural(y)?),
        ("*", [x, y]) => natural(x)?.checked_mul(natural(y)?),
        (_, [])
            if t.length.is_none() && t.value.as_bytes().first().is_some_and(u8::is_ascii_digit) =>
        {
            crate::magnitude(&t.value).and_then(|n| n.try_into().ok())
        }
        _ => None,
    };
    value.ok_or_else(|| {
        error(
            t.span,
            "E0260",
            "invalid or overflowing natural index",
            "use closed u32 sums and products",
        )
    })
}

impl Catalog {
    pub fn new(p: &Program, errors: &mut Vec<Diagnostic>) -> Self {
        let mut c = Self::default();
        validate_names(p.modules.iter().map(|m| &m.name), errors);
        for m in &p.modules {
            if m.external {
                errors.push(error(
                    m.name.span,
                    "E0250",
                    "unloaded module",
                    "load the sibling .vrm file before checking",
                ));
            }
        }
        let mut symbols = BTreeSet::new();
        for f in &p.functions {
            symbols.insert(qualified(&f.value.module, &f.value.name.value));
            validate_names(f.value.generics.iter(), errors);
        }
        for d in &p.data {
            let key = qualified(&d.module, &d.name.value);
            if primitive(&d.name.value).is_some()
                || matches!(d.name.value.as_str(), "Option" | "Result")
                || !symbols.insert(key.clone())
            {
                errors.push(error(
                    d.name.span,
                    "E0201",
                    format!("duplicate or reserved type '{key}'"),
                    "choose a unique type name",
                ));
            }
            if d.members.is_empty() {
                errors.push(error(
                    d.name.span,
                    "E0240",
                    "empty type declaration",
                    "provide at least one field or variant",
                ));
            }
            validate_names(d.generics.iter(), errors);
            validate_names(d.members.iter().map(|x| &x.0), errors);
            c.definitions.insert(key, d.clone());
        }
        for (i, alias) in p.refinements.iter().enumerate() {
            let name = &alias.name.value;
            if primitive(name).is_some()
                || matches!(name.as_str(), "Option" | "Result" | "println")
                || !symbols.insert(name.clone())
            {
                errors.push(error(
                    alias.name.span,
                    "E0201",
                    format!("duplicate or reserved type '{name}'"),
                    "use a unique refinement name",
                ));
            }
            match primitive(&alias.base.value) {
                Some(ty)
                    if alias.base.args.is_empty()
                        && (ty.bounds().is_some() || ty == Type::Bool) =>
                {
                    c.aliases.insert(name.clone(), (i, ty));
                }
                _ => errors.push(error(
                    alias.base.span,
                    "E0400",
                    "Unsupported refinement base",
                    "use an integer or bool",
                )),
            }
        }
        for (module, path) in &p.imports {
            let short = path.value.rsplit("::").next().unwrap();
            if !path.value.contains("::") || !symbols.contains(&path.value) {
                errors.push(error(
                    path.span,
                    "E0250",
                    format!("unknown import '{}'", path.value),
                    "import a declared module item",
                ));
            } else if symbols.contains(&qualified(module, short))
                || short == "println"
                || c.imports
                    .insert((module.clone(), short.into()), path.value.clone())
                    .is_some()
            {
                errors.push(error(
                    path.span,
                    "E0251",
                    format!("ambiguous import '{short}'"),
                    "remove the conflicting import",
                ));
            }
        }
        for d in &p.data {
            let key = qualified(&d.module, &d.name.value);
            if let Err(e) = c.template(&key, d.name.span) {
                errors.push(e);
            }
        }
        c
    }

    pub fn path(&self, module: &str, raw: &str) -> String {
        let (head, tail) = raw.split_once("::").unwrap_or((raw, ""));
        if let Some(path) = self.imports.get(&(module.into(), head.into())) {
            if tail.is_empty() {
                return path.clone();
            }
            return format!("{path}::{tail}");
        }
        if crate::BUILTINS.iter().any(|entry| entry.0 == head)
            || matches!(head, "Option" | "Result" | "println")
            || raw.contains("::") && !self.definitions.contains_key(&qualified(module, head))
        {
            return raw.into();
        }
        qualified(module, raw)
    }

    pub fn annotation(&mut self, t: &Ty, module: &str, vars: &[Name]) -> Result<Type, Diagnostic> {
        if !self.definitions.contains_key(&self.path(module, &t.value)) {
            match (t.value.as_str(), t.args.as_slice()) {
                ("Fin", [n]) => return Ok(Type::Fin(natural(n)?)),
                ("Eq", [x, y]) => return Ok(Type::Equal(natural(x)?, natural(y)?)),
                ("Vector", [elem, n]) => {
                    let ty = self.annotation(elem, module, vars)?;
                    return self.array(ty, natural(n)? as usize, t.span);
                }
                ("Matrix", [elem, r, c]) => {
                    let ty = self.annotation(elem, module, vars)?;
                    let row = self.array(ty, natural(c)? as usize, t.span)?;
                    return self.array(row, natural(r)? as usize, t.span);
                }
                _ => {}
            }
        }
        let args = t
            .args
            .iter()
            .map(|a| self.annotation(a, module, vars))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(n) = t.length {
            return self.array(args[0], n, t.span);
        }
        if let Some(ty) = vars
            .iter()
            .position(|v| v.value == t.value)
            .map(Type::Param)
            .or_else(|| primitive(&t.value))
        {
            if !args.is_empty() {
                return Err(error(
                    t.span,
                    "E0241",
                    "unexpected type arguments",
                    "remove the type arguments",
                ));
            }
            return Ok(ty);
        }
        let key = self.path(module, &t.value);
        let template = self.template(&key, t.span)?;
        self.instantiate(template, &args, t.span)
    }

    pub fn describe(&self, t: Type) -> String {
        fn show(c: &Catalog, t: Type, budget: &mut usize) -> String {
            if *budget == 0 {
                return "…".into();
            }
            *budget -= 1;
            let Type::Aggregate(id) = t else {
                return t.to_string();
            };
            let layout = &c.layouts[id];
            if let Some(n) = layout.length {
                return format!("[{}; {n}]", show(c, layout.args[0], budget));
            }
            if layout.args.is_empty() {
                return layout.name.clone();
            }
            let args = layout
                .args
                .iter()
                .map(|&a| show(c, a, budget))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{}<{args}>", layout.name)
        }
        show(self, t, &mut 64)
    }
    pub fn get(&self, t: Type) -> &Layout {
        let Type::Aggregate(i) = t else {
            unreachable!("aggregate layout")
        };
        &self.layouts[i]
    }

    pub fn template(&mut self, key: &str, span: Span) -> Result<Type, Diagnostic> {
        let arity = match key {
            "Option" => 1,
            "Result" => 2,
            _ => self
                .definitions
                .get(key)
                .ok_or_else(|| {
                    error(
                        span,
                        "E0200",
                        format!("unknown type '{key}'"),
                        "use a primitive type such as i32, bool, String or Unit",
                    )
                })?
                .generics
                .len(),
        };
        let args = (0..arity).map(Type::Param).collect::<Vec<_>>();
        if let Some(id) = self.ids.get(&(key.into(), args.clone())) {
            return Ok(Type::Aggregate(*id));
        }
        if self.active.len() >= 48 || !self.active.insert(key.into()) {
            return Err(error(
                span,
                "E0242",
                format!("recursive or excessive value layout '{key}'"),
                "use finite, nonrecursive fields",
            ));
        }
        let result = self.define(key, args, span);
        self.active.remove(key);
        result
    }

    fn define(&mut self, key: &str, args: Vec<Type>, span: Span) -> Result<Type, Diagnostic> {
        let mut fields = vec![];
        let mut variants = vec![];
        if matches!(key, "Option" | "Result") {
            fields.push(("tag".into(), Type::I32));
            fields.push(("".into(), args[0]));
            if key == "Option" {
                variants.push(Variant {
                    name: "Some".into(),
                    fields: 1..2,
                });
                variants.push(Variant {
                    name: "None".into(),
                    fields: 2..2,
                });
            } else {
                fields.push(("".into(), args[1]));
                variants.push(Variant {
                    name: "Ok".into(),
                    fields: 1..2,
                });
                variants.push(Variant {
                    name: "Err".into(),
                    fields: 2..3,
                });
            }
        } else {
            let d = self.definitions[key].clone();
            if d.is_enum {
                fields.push(("tag".into(), Type::I32));
            }
            for (n, ts) in d.members {
                let start = fields.len();
                for t in ts {
                    fields.push((
                        n.value.clone(),
                        self.annotation(&t, &d.module, &d.generics)?,
                    ));
                }
                if d.is_enum {
                    variants.push(Variant {
                        name: n.value,
                        fields: start..fields.len(),
                    });
                }
            }
        }
        self.intern(
            Layout {
                name: key.into(),
                args,
                fields,
                variants,
                length: None,
                size: 0,
                depth: 0,
            },
            span,
        )
    }

    fn intern(&mut self, mut layout: Layout, span: Span) -> Result<Type, Diagnostic> {
        let key = (layout.name.clone(), layout.args.clone());
        if let Some(&id) = self.ids.get(&key) {
            return Ok(Type::Aggregate(id));
        }
        let mut size = 0usize;
        let mut depth = 1;
        for &t in layout.args.iter().chain(layout.fields.iter().map(|x| &x.1)) {
            if let Type::Aggregate(i) = t {
                depth = depth.max(1 + self.layouts[i].depth);
            }
        }
        let width = |t: Type| match t {
            Type::Aggregate(i) => self.layouts[i].size,
            _ => 1,
        };
        if let Some(n) = layout.length {
            size = n.saturating_mul(width(layout.args[0]));
        } else {
            for (_, t) in &layout.fields {
                size = size.saturating_add(width(*t));
            }
        }
        if size > 65536 || depth > 48 || self.layouts.len() >= 16384 {
            return Err(error(
                span,
                "E0242",
                "value layout limit exceeded",
                "reduce the size or nesting of this value",
            ));
        }
        layout.size = size.max(1);
        layout.depth = depth;
        let id = self.layouts.len();
        self.ids.insert(key, id);
        self.layouts.push(layout);
        Ok(Type::Aggregate(id))
    }

    pub fn array(&mut self, elem: Type, n: usize, span: Span) -> Result<Type, Diagnostic> {
        self.intern(
            Layout {
                name: format!("[_;{n}]"),
                args: vec![elem],
                fields: vec![],
                variants: vec![],
                length: Some(n),
                size: 0,
                depth: 0,
            },
            span,
        )
    }

    pub fn instantiate(&mut self, t: Type, args: &[Type], span: Span) -> Result<Type, Diagnostic> {
        if self.get(t).args.len() != args.len() {
            return Err(error(
                span,
                "E0241",
                format!(
                    "expected {} type arguments, found {}",
                    self.get(t).args.len(),
                    args.len()
                ),
                "check the generic parameter list",
            ));
        }
        self.sub(t, args, span)
    }

    pub fn sub(&mut self, t: Type, args: &[Type], span: Span) -> Result<Type, Diagnostic> {
        match t {
            Type::Param(i) => Ok(args[i]),
            Type::Aggregate(i) => {
                let mut layout = self.layouts[i].clone();
                for a in &mut layout.args {
                    *a = self.sub(*a, args, span)?;
                }
                if let Some(id) = self.ids.get(&(layout.name.clone(), layout.args.clone())) {
                    return Ok(Type::Aggregate(*id));
                }
                for (_, field) in &mut layout.fields {
                    *field = self.sub(*field, args, span)?;
                }
                self.intern(layout, span)
            }
            _ => Ok(t),
        }
    }
}
