//! Verification of typed MIR with inductive loop and function contracts. Only Proven authorizes a required goal.
mod generate;
mod logic;
mod policy;
mod smt;
mod solver;
pub use generate::generate;
use logic::{Graph, Term};
pub use solver::Z3;
use verum_diagnostics::{Diagnostic, Span};

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Proven,
    Disproven(String),
    Unknown(String),
    Timeout,
    Unsupported(String),
}

impl Outcome {
    pub fn diagnostic(self, span: Span, kind: &str) -> Option<Diagnostic> {
        let (code, reason) = match self {
            Self::Proven => return None,
            Self::Disproven(model) => ("E0401", format!("Disproven ({model})")),
            Self::Unknown(reason) => ("E0402", format!("Unknown ({reason})")),
            Self::Timeout => ("E0403", "Timeout".into()),
            Self::Unsupported(reason) => ("E0400", format!("Unsupported ({reason})")),
        };
        Some(Diagnostic {
            code,
            span,
            message: format!("{kind}: {reason}").into(),
            help: "check the predicate, path conditions and verification limits",
        })
    }
}

fn unsupported(span: Span, reason: &str) -> Diagnostic {
    Outcome::Unsupported(reason.to_string())
        .diagnostic(span, "verification")
        .unwrap()
}

type Result<T> = std::result::Result<T, Diagnostic>;

pub struct Obligation {
    pub span: Span,
    pub kind: &'static str,
    guard: Term,
    goal: Term,
    witnesses: Vec<(String, Term)>,
    input_count: usize,
}

#[derive(Default)]
pub struct Conditions {
    graph: Graph,
    inputs: Vec<(String, Term)>,
    pub obligations: Vec<Obligation>,
}

pub trait Solver {
    fn check(&self, conditions: &Conditions, obligation: &Obligation) -> Outcome;
}

pub fn annotated(typed: &verum_types::TypedProgram<'_>) -> bool {
    let p = typed.resolved.program;
    !p.refinements.is_empty() || p.functions.iter().any(|f| policy::annotated(&f.value))
}
