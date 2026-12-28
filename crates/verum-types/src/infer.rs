use std::collections::BTreeMap;

use verum_ast::{AssignOp, BinaryOp, Block, Expr, Expression, Statement, Stmt, UnaryOp};
use verum_diagnostics::{Diagnostic, Span};

mod values;
use crate::catalog::Catalog;
use crate::unify::{Term, Term::Known, Unifier};
use crate::{Callee, Resolved, Type, TypedProgram, error};

pub(super) fn infer<'a>(
    resolved: Resolved<'a>,
    errors: &mut Vec<Diagnostic>,
    catalog: &mut Catalog,
) -> TypedProgram<'a> {
    let mut ctx = Context {
        hir: &resolved,
        catalog,
        projections: BTreeMap::new(),
        arguments: BTreeMap::new(),
        solver: Unifier::default(),
        errors,
        locals: resolved
            .locals
            .iter()
            .map(|l| l.annotation.map(Known))
            .collect(),
        expressions: BTreeMap::new(),
        requirements: Vec::new(),
    };
    for (f, sig) in resolved.program.functions.iter().zip(&resolved.signatures) {
        ctx.block(&f.value.body, sig.result);
    }
    // Unsigned negation, for example, might become apparent only at a later use.
    for (span, term, rule) in ctx.requirements {
        let ty = ctx.solver.finish(term);
        let valid = match rule {
            Rule::Number => ty.bounds().is_some() || ty.float(),
            Rule::Signed => ty.bounds().is_some_and(|(lo, _)| lo < 0) || ty.float(),
            Rule::Integer => ty.bounds().is_some(),
            Rule::Printable => !matches!(
                ty,
                Type::Unit
                    | Type::Gc
                    | Type::Aggregate(_)
                    | Type::Param(_)
                    | Type::Equal(..)
                    | Type::Fin(_)
            ),
            Rule::Comparable => !matches!(
                ty,
                Type::Gc | Type::Aggregate(_) | Type::Param(_) | Type::Equal(..) | Type::Fin(_)
            ),
        };
        if !valid {
            let (code, message, help) = match rule {
                Rule::Comparable => (
                    "E0211",
                    "unsupported equality",
                    "compare primitive fields instead",
                ),
                Rule::Number => (
                    "E0211",
                    "expected a numeric operand",
                    "use matching integer or floating-point operands",
                ),
                Rule::Signed => (
                    "E0211",
                    "invalid negation",
                    "negate a signed integer or floating-point value",
                ),
                Rule::Integer => (
                    "E0211",
                    "remainder requires integers",
                    "use integer operands for '%'",
                ),
                Rule::Printable => (
                    "E0212",
                    "expected a printable value",
                    "pass a number, boolean or string to println",
                ),
            };
            ctx.errors
                .push(error(span, code, format!("{message}, found {ty}"), help));
        }
    }
    let local_types = ctx
        .locals
        .into_iter()
        .map(|t| ctx.solver.finish(t.unwrap_or(Known(Type::Unit))))
        .collect();
    let expression_types = ctx
        .expressions
        .into_iter()
        .map(|(s, t)| (s, ctx.solver.finish(t)))
        .collect();
    let layouts = std::mem::take(&mut ctx.catalog.layouts);
    let arguments = ctx.arguments;
    let projections = ctx.projections;
    TypedProgram {
        resolved,
        layouts,
        arguments,
        projections,
        instances: vec![],
        local_types,
        expression_types,
    }
}

enum Rule {
    Number,
    Signed,
    Integer,
    Printable,
    Comparable,
}

struct Context<'a, 'e> {
    hir: &'a Resolved<'a>,
    catalog: &'e mut Catalog,
    projections: BTreeMap<Span, usize>,
    arguments: BTreeMap<Span, Vec<Type>>,
    solver: Unifier,
    locals: Vec<Option<Term>>,
    expressions: BTreeMap<Span, Term>,
    requirements: Vec<(Span, Term, Rule)>,
    errors: &'e mut Vec<Diagnostic>,
}

impl Context<'_, '_> {
    fn constrain(&mut self, expected: Term, found: Term, span: Span) {
        if !self.solver.unify(expected, found) {
            let expected = self.solver.finish(expected);
            let found = self.solver.finish(found);
            self.errors.push(error(
                span,
                "E0210",
                format!(
                    "type mismatch: expected {}, found {}",
                    self.catalog.describe(expected),
                    self.catalog.describe(found)
                ),
                "use a value of the expected type",
            ));
        }
    }

    fn expect(&mut self, expr: &Expr, expected: Term) {
        let found = self.expr_as(
            expr,
            match expected {
                Known(ty) => Some(ty),
                _ => None,
            },
        );
        self.constrain(expected, found, expr.span);
    }

    fn local(&self, span: Span) -> Term {
        self.locals[self.hir.names[&span].0].unwrap_or(Known(Type::Unit))
    }

    fn block(&mut self, block: &Block, result: Type) {
        for stmt in &block.value {
            self.statement(stmt, result);
        }
    }

    fn statement(&mut self, stmt: &Stmt, result: Type) {
        match &stmt.value {
            Statement::Specification(_) => {}
            Statement::Let { name, init, .. } => {
                if let Some(expr) = init {
                    let id = self.hir.names[&name.span].0;
                    if let Some(ty) = self.locals[id] {
                        self.expect(expr, ty);
                    } else {
                        self.locals[id] = Some(self.expr(expr));
                    }
                }
            }
            Statement::Update { target, value, op } => {
                let ty = self.expr(target);
                self.expect(value, ty);
                if op.value != AssignOp::Set {
                    self.requirements.push((
                        op.span,
                        ty,
                        if op.value == AssignOp::Remainder {
                            Rule::Integer
                        } else {
                            Rule::Number
                        },
                    ));
                }
            }
            Statement::Assign { target, value, op } => {
                let ty = self.local(target.span);
                self.expect(value, ty);
                if op.value != AssignOp::Set {
                    let rule = if op.value == AssignOp::Remainder {
                        Rule::Integer
                    } else {
                        Rule::Number
                    };
                    self.requirements.push((op.span, ty, rule));
                }
            }
            Statement::Return(Some(expr)) => self.expect(expr, Known(result)),
            Statement::Return(None) => self.constrain(Known(result), Known(Type::Unit), stmt.span),
            Statement::Expr(expr) => {
                self.expr(expr);
            }
            Statement::Block(block) => self.block(block, result),
            Statement::If {
                condition,
                then_block,
                else_branch,
            } => {
                self.expect(condition, Known(Type::Bool));
                self.block(then_block, result);
                if let Some(branch) = else_branch {
                    self.statement(branch, result);
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                self.expect(condition, Known(Type::Bool));
                self.block(body, result);
            }
        }
    }

    fn expr(&mut self, expr: &Expr) -> Term {
        self.expr_as(expr, None)
    }
    fn expr_as(&mut self, expr: &Expr, want: Option<Type>) -> Term {
        use Expression::*;
        let term = match &expr.value {
            Integer(_) if matches!(want, Some(Type::Fin(_))) => Known(want.unwrap()),
            Integer(_) => self.solver.literal(false),
            Float(_) => self.solver.literal(true),
            Boolean(_) => Known(Type::Bool),
            String(_) => Known(Type::String),
            Name(_) | Applied(..) | Call { .. }
                if self.hir.constructors.contains_key(&expr.span) =>
            {
                let args = if let Call { args, .. } = &expr.value {
                    args.as_slice()
                } else {
                    &[]
                };
                self.construct(expr, args, None, want)
            }
            Name(_) | Applied(..) => self.local(expr.span),
            Record { fields, .. } => self.construct(expr, &[], Some(fields), want),
            Array(items) => self.array(expr, items, want),
            Index(base, index) => self.index(base, index),
            Field(base, field) => self.field(expr, base, field),
            Match(x, arms) => self.matching(expr, x, arms, want),
            Group(inner) => self.expr_as(inner, want),
            Call { args, .. } => match self.hir.calls[&expr.span] {
                Callee::Builtin(op) if Callee::builtin_name(op) == "refl" => {
                    if let Some(t @ Type::Equal(a, b)) = want
                        && a == b
                        && !self.hir.explicit.contains_key(&expr.span)
                    {
                        Known(t)
                    } else {
                        self.errors.push(error(
                            expr.span,
                            "E0262",
                            "reflexivity needs matching indices",
                            "provide a contextual Eq<N, N> type and no type arguments",
                        ));
                        Known(Type::Unit)
                    }
                }
                Callee::Builtin(op) => {
                    let (_, params, result) = crate::BUILTINS[op];
                    let pairs = args.iter().zip(params.iter().copied()).collect();
                    self.apply(
                        expr.span,
                        usize::from(params == [Type::Param(0)]),
                        pairs,
                        result,
                        want,
                    )
                }
                Callee::Println => {
                    if self.hir.explicit.contains_key(&expr.span) {
                        self.errors.push(error(
                            expr.span,
                            "E0241",
                            "println takes no type arguments",
                            "remove the type arguments",
                        ));
                    }
                    for arg in args {
                        let ty = self.expr(arg);
                        self.requirements.push((arg.span, ty, Rule::Printable));
                    }
                    Known(Type::Unit)
                }
                Callee::Function(index) => {
                    let sig = &self.hir.signatures[index];
                    let count = self.hir.program.functions[index].value.generics.len();
                    let pairs = args.iter().zip(sig.params.iter().copied()).collect();
                    self.apply(expr.span, count, pairs, sig.result, want)
                }
            },
            Unary { op, operand } => {
                let ty = self.expr(operand);
                match op.value {
                    UnaryOp::Not => {
                        self.constrain(Known(Type::Bool), ty, operand.span);
                        Known(Type::Bool)
                    }
                    UnaryOp::Positive | UnaryOp::Negate => {
                        let rule = if op.value == UnaryOp::Negate {
                            Rule::Signed
                        } else {
                            Rule::Number
                        };
                        self.requirements.push((op.span, ty, rule));
                        ty
                    }
                }
            }
            Binary { left, op, right } => {
                use BinaryOp::*;
                let lhs = self.expr(left);
                let rhs = self.expr(right);
                match op.value {
                    And | Or => {
                        self.constrain(Known(Type::Bool), lhs, left.span);
                        self.constrain(Known(Type::Bool), rhs, right.span);
                        Known(Type::Bool)
                    }
                    Equal | NotEqual => {
                        self.requirements.push((op.span, lhs, Rule::Comparable));
                        self.constrain(lhs, rhs, right.span);
                        Known(Type::Bool)
                    }
                    _ => {
                        self.constrain(lhs, rhs, right.span);
                        let rule = if op.value == Remainder {
                            Rule::Integer
                        } else {
                            Rule::Number
                        };
                        self.requirements.push((op.span, lhs, rule));
                        match op.value {
                            Less | LessEqual | Greater | GreaterEqual => Known(Type::Bool),
                            _ => lhs,
                        }
                    }
                }
            }
        };
        self.expressions.insert(expr.span, term);
        term
    }
}
