//! Definite assignment and normal control-flow exits. A branch that
//! returns or diverges cannot contribute an uninitialized fallthrough path.

use std::collections::BTreeMap;

use verum_ast::{AssignOp, Block, Expr, Expression, Name, Statement, Stmt};
use verum_diagnostics::{Diagnostic, Span};

use crate::{LocalId, Resolved, Type, error, ungroup};

#[derive(Clone, Copy)]
struct Fact {
    // All incoming paths initialized this variable.
    definite: bool,
    // At least one incoming path wrote it. Retain a location for loop errors.
    written: Option<Span>,
}

impl Fact {
    fn new(written: Option<Span>) -> Self {
        Self {
            definite: written.is_some(),
            written,
        }
    }
}

type State = BTreeMap<LocalId, Fact>;

fn intersect(state: &mut State, other: &State) {
    for (id, fact) in state {
        fact.definite &= other[id].definite;
        fact.written = fact.written.or(other[id].written);
    }
}

fn literal(condition: &Expr) -> Option<bool> {
    match &ungroup(condition).value {
        Expression::Boolean(b) => Some(*b),
        _ => None,
    }
}

pub(super) fn validate(hir: &Resolved<'_>, errors: &mut Vec<Diagnostic>) {
    let mut flow = Flow { hir, errors };
    for (f, sig) in hir.program.functions.iter().zip(&hir.signatures) {
        let mut state = State::new();
        for param in &f.value.params {
            let span = param.value.name.span;
            state.insert(hir.names[&span], Fact::new(Some(span)));
        }
        if flow.block(&f.value.body, &mut state) && sig.result != Type::Unit {
            flow.errors.push(error(
                f.value.name.span,
                "E0222",
                format!(
                    "'{}' can finish without returning {}",
                    f.value.name.value, sig.result
                ),
                "return a value on every path that reaches the end of this function",
            ));
        }
    }
}

struct Flow<'a, 'e> {
    hir: &'a Resolved<'a>,
    errors: &'e mut Vec<Diagnostic>,
}

impl Flow<'_, '_> {
    fn read(&mut self, span: Span, name: &str, state: &State) {
        if !state[&self.hir.names[&span]].definite {
            self.errors.push(error(
                span,
                "E0221",
                format!("'{name}' may be uninitialized"),
                "assign a value on every path before reading it",
            ));
        }
    }

    fn expr(&mut self, expr: &Expr, state: &State) {
        match &expr.value {
            Expression::Name(name) if !self.hir.constructors.contains_key(&expr.span) => {
                self.read(expr.span, name, state)
            }
            Expression::Field(x, _) => self.expr(x, state),
            Expression::Index(x, i) => {
                self.expr(x, state);
                self.expr(i, state);
            }
            Expression::Array(xs) => {
                for x in xs {
                    self.expr(x, state);
                }
            }
            Expression::Record { fields, .. } => {
                for (_, x) in fields {
                    self.expr(x, state);
                }
            }
            Expression::Match(x, arms) => {
                self.expr(x, state);
                for a in arms {
                    let mut branch = state.clone();
                    for n in &a.bindings {
                        if n.value != "_" {
                            branch.insert(self.hir.names[&n.span], Fact::new(Some(n.span)));
                        }
                    }
                    self.expr(&a.body, &branch);
                }
            }
            Expression::Group(e) | Expression::Unary { operand: e, .. } => self.expr(e, state),
            Expression::Call { args, .. } => {
                for arg in args {
                    self.expr(arg, state);
                }
            }
            Expression::Binary { left, right, .. } => {
                self.expr(left, state);
                self.expr(right, state);
            }
            _ => {}
        }
    }

    fn assign(&mut self, target: &Name, op: AssignOp, state: &mut State) {
        let id = self.hir.names[&target.span];
        if op != AssignOp::Set {
            self.read(target.span, &target.value, state);
        }
        if !self.hir.locals[id.0].mutable && state[&id].written.is_some() {
            self.errors.push(error(
                target.span,
                "E0220",
                format!("cannot reassign immutable '{}'", target.value),
                "use 'let mut' for a variable that changes or copy the parameter into a mutable local",
            ));
        }
        state.insert(id, Fact::new(Some(target.span)));
    }

    /// Return whether execution can continue past this block.
    fn block(&mut self, block: &Block, state: &mut State) -> bool {
        let mut live = true;
        for stmt in &block.value {
            if !live {
                self.errors.push(error(
                    stmt.span,
                    "E0223",
                    "unreachable statement",
                    "remove this statement or move it before the terminating control flow",
                ));
                break;
            }
            live = self.statement(stmt, state);
        }
        for stmt in &block.value {
            if let Statement::Let { name, .. } = &stmt.value {
                state.remove(&self.hir.names[&name.span]);
            }
        }
        live
    }

    fn statement(&mut self, stmt: &Stmt, state: &mut State) -> bool {
        match &stmt.value {
            Statement::Specification(_) => {}
            Statement::Let { name, init, .. } => {
                if let Some(expr) = init {
                    self.expr(expr, state);
                }
                state.insert(
                    self.hir.names[&name.span],
                    Fact::new(init.as_ref().map(|_| name.span)),
                );
            }
            Statement::Update { target, value, .. } => {
                self.expr(target, state);
                self.expr(value, state);
            }
            Statement::Assign { target, op, value } => {
                self.expr(value, state);
                self.assign(target, op.value, state);
            }
            Statement::Expr(expr) => self.expr(expr, state),
            Statement::Return(value) => {
                if let Some(expr) = value {
                    self.expr(expr, state);
                }
                return false;
            }
            Statement::Block(block) => return self.block(block, state),
            Statement::If {
                condition,
                then_block,
                else_branch,
            } => {
                self.expr(condition, state);
                let mut alternate = state.clone();
                let then_live = self.block(then_block, state) && literal(condition) != Some(false);
                let else_live = else_branch
                    .as_ref()
                    .is_none_or(|branch| self.statement(branch, &mut alternate))
                    && literal(condition) != Some(true);
                if then_live && else_live {
                    intersect(state, &alternate);
                } else if else_live {
                    *state = alternate;
                }
                return then_live || else_live;
            }
            Statement::While {
                condition, body, ..
            } => {
                self.expr(condition, state);
                let mut after = state.clone();
                if self.block(body, &mut after) && literal(condition) != Some(false) {
                    // A write reaching the back edge can run again. Locals declared
                    // in the loop have already left scope and start fresh next time.
                    for (id, fact) in &after {
                        if let Some(write) = fact.written
                            && state[id].written.is_none()
                            && !self.hir.locals[id.0].mutable
                        {
                            self.errors.push(error(
                                write,
                                "E0220",
                                "loop can reassign an immutable binding",
                                "declare the binding inside the loop or use 'let mut'",
                            ));
                        }
                    }
                    intersect(state, &after);
                }
                // No break statement exists in the Phase 2 grammar.
                return literal(condition) != Some(true);
            }
        }
        true
    }
}
