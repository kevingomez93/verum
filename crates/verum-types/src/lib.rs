//! Resolution, checking and specialization for a Verum compilation unit.

mod arithmetic;
mod catalog;
mod specialize;
pub use catalog::{Layout, Variant};
pub use specialize::Instance;
mod flow;
mod infer;
mod resolve;
mod unify;

pub use arithmetic::magnitude;

use std::{borrow::Cow, collections::BTreeMap, fmt};

use verum_ast::{Expr, Expression, Program};
use verum_diagnostics::{Diagnostic, Span};
use verum_parser::Parsed;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Type {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
    Bool,
    String,
    Gc,
    Unit,
    Fin(u32),
    Equal(u32, u32),
    Param(usize),
    Aggregate(usize),
}

impl Type {
    pub fn scalar(name: &str) -> Option<Self> {
        catalog::primitive(name).filter(|t| t.bounds().is_some() || *t == Type::Bool)
    }
    pub fn integer_limits(name: &str) -> Option<(i128, i128)> {
        catalog::primitive(name)?.bounds()
    }

    pub fn bounds(self) -> Option<(i128, i128)> {
        let (signed, bits) = match self {
            Self::I8 => (true, 8),
            Self::I16 => (true, 16),
            Self::I32 => (true, 32),
            Self::I64 => (true, 64),
            Self::U8 => (false, 8),
            Self::U16 => (false, 16),
            Self::U32 => (false, 32),
            Self::U64 => (false, 64),
            _ => return None,
        };
        let limit = 1_i128 << (bits - i32::from(signed));
        Some((if signed { -limit } else { 0 }, limit - 1))
    }

    fn float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fin(n) => write!(f, "Fin<{n}>"),
            Self::Equal(a, b) => write!(f, "Eq<{a}, {b}>"),
            Self::Param(i) => write!(f, "T{i}"),
            Self::Aggregate(i) => write!(f, "A{i}"),
            Self::Gc | Self::String | Self::Unit => write!(f, "{self:?}"),
            _ => f.write_str(&format!("{self:?}").to_ascii_lowercase()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callee {
    /// Source-order index in Program::functions and Resolved::signatures.
    Function(usize),
    Println,
    Builtin(usize),
}
pub const BUILTINS: &[(&str, &[Type], Type)] = &[
    ("gc_new", &[Type::I64], Type::Gc),
    ("gc_value", &[Type::Gc], Type::I64),
    ("gc_link", &[Type::Gc, Type::Gc], Type::Unit),
    ("gc_next", &[Type::Gc], Type::Gc),
    ("gc_collect", &[], Type::Unit),
    ("gc_live", &[], Type::I64),
    ("gc_collections", &[], Type::I64),
    ("key_string", &[Type::Param(0)], Type::String),
    ("hash_code", &[Type::String], Type::I32),
    ("concat", &[Type::String, Type::String], Type::String),
    ("byte_len", &[Type::String], Type::I64),
    ("char_count", &[Type::String], Type::I64),
    ("int_string", &[Type::I64], Type::String),
    ("json_quote", &[Type::String], Type::String),
    ("json_field", &[Type::String, Type::String], Type::String),
    ("json_text", &[Type::String], Type::String),
    ("json_number", &[Type::String], Type::I64),
    ("json_encode", &[Type::String], Type::String),
    ("file_read", &[Type::String], Type::String),
    ("file_write", &[Type::String, Type::String], Type::Bool),
    ("environment", &[Type::String], Type::String),
    ("unix_seconds", &[], Type::I64),
    ("integer_sqrt", &[Type::I64], Type::I64),
    ("log_info", &[Type::String], Type::Bool),
    ("async_set", &[Type::String], Type::Bool),
    ("async_get", &[], Type::String),
    ("async_after", &[Type::I64], Type::I64),
    ("async_read", &[Type::String], Type::I64),
    ("async_join", &[Type::I64], Type::String),
    ("async_cancel", &[Type::I64], Type::Bool),
    ("async_channel", &[], Type::I64),
    ("async_send", &[Type::String, Type::I64], Type::I64),
    ("async_receive", &[Type::I64], Type::String),
    ("http_listen", &[Type::String], Type::String),
    ("http_next", &[], Type::Bool),
    ("http_route", &[Type::String, Type::String], Type::Bool),
    ("http_param", &[Type::String], Type::String),
    ("http_query", &[Type::String], Type::String),
    ("http_header", &[Type::String], Type::String),
    ("http_body", &[], Type::String),
    ("http_set_header", &[Type::String, Type::String], Type::Bool),
    ("http_respond", &[Type::String, Type::I64], Type::Bool),
    ("http_stop", &[], Type::Bool),
    ("refl", &[], Type::Unit),
    ("last_ok", &[], Type::Bool),
    ("last_error", &[], Type::String),
    ("stdin_line", &[], Type::String),
    ("pg_query", &[Type::String, Type::String], Type::String),
    ("csv_field", &[Type::String, Type::I64], Type::String),
];
impl Callee {
    pub fn builtin_name(op: usize) -> &'static str {
        BUILTINS[op].0
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Signature {
    pub params: Vec<Type>,
    pub result: Type,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Local {
    pub declaration: Span,
    pub mutable: bool,
    pub annotation: Option<Type>,
    pub refinement: Option<usize>,
}

/// Resolved HIR reuses the original syntax with source-keyed side tables.
/// Every span belongs to this one immutable program snapshot.
#[derive(Debug, PartialEq, Eq)]
pub struct Resolved<'a> {
    pub program: &'a Program,
    pub signatures: Vec<Signature>,
    /// Root scalar aliases, indexed into the source refinement declarations.
    pub aliases: BTreeMap<String, (usize, Type)>,
    pub locals: Vec<Local>,
    /// Parameters, bindings, references and assignment targets.
    pub names: BTreeMap<Span, LocalId>,
    /// Call expression span to its statically resolved target.
    pub calls: BTreeMap<Span, Callee>,
    /// Call expression to the ungrouped callee syntax span.
    pub call_targets: BTreeMap<Span, Span>,
    pub constructors: BTreeMap<Span, (Type, Option<usize>)>,
    pub explicit: BTreeMap<Span, Vec<Type>>,
    pub patterns: BTreeMap<Span, String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TypedProgram<'a> {
    pub resolved: Resolved<'a>,
    pub layouts: Vec<Layout>,
    pub projections: BTreeMap<Span, usize>,
    pub arguments: BTreeMap<Span, Vec<Type>>,
    pub instances: Vec<Instance>,
    /// Indexed by LocalId.
    pub local_types: Vec<Type>,
    /// Value expressions only. Direct callees are symbols in the call table.
    pub expression_types: BTreeMap<Span, Type>,
}

/// Do not pass recovered syntax or incomplete symbol tables to later stages.
pub fn check(parsed: &Parsed) -> Result<TypedProgram<'_>, Vec<Diagnostic>> {
    if !parsed.errors.is_empty() {
        return Err(parsed.errors.clone());
    }
    let mut errors = Vec::new();
    let mut catalog = catalog::Catalog::new(&parsed.program, &mut errors);
    let resolved = resolve::resolve(&parsed.program, &mut errors, &mut catalog);
    if errors.is_empty() {
        flow::validate(&resolved, &mut errors);
        let before = errors.len();
        let mut typed = infer::infer(resolved, &mut errors, &mut catalog);
        if before == errors.len() {
            arithmetic::validate(&typed, &mut errors);
        }
        if errors.is_empty() {
            catalog.layouts = std::mem::take(&mut typed.layouts);
            specialize::expand(&mut typed, &mut catalog).map_err(|e| vec![e])?;
            typed.layouts = catalog.layouts;
            if typed
                .layouts
                .iter()
                .any(|l| l.args.contains(&Type::Gc) || l.fields.iter().any(|f| f.1 == Type::Gc))
            {
                return Err(vec![error(
                    parsed.program.span,
                    "E0252",
                    "managed aggregate fields are unsupported",
                    "keep Gc references in direct locals or parameters",
                )]);
            }
            return Ok(typed);
        }
    }
    errors.sort_by_key(|d| (d.span, d.code));
    Err(errors)
}

fn error(
    span: Span,
    code: &'static str,
    message: impl Into<Cow<'static, str>>,
    help: &'static str,
) -> Diagnostic {
    Diagnostic {
        span,
        code,
        message: message.into(),
        help,
    }
}

fn ungroup(mut expr: &Expr) -> &Expr {
    while let Expression::Group(inner) = &expr.value {
        expr = inner;
    }
    expr
}
