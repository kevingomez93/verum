//! Check constant integer subexpressions with the target type's bounds.
//! A missing value means the operation needs a runtime check or has an error.

use std::collections::BTreeMap;

use verum_ast::{AssignOp, BinaryOp, Block, Expr, Expression, Statement, Stmt, UnaryOp};
use verum_diagnostics::{Diagnostic, Span};

use crate::{LocalId, Type, TypedProgram, error, ungroup};

pub(super) fn validate(typed: &TypedProgram<'_>, errors: &mut Vec<Diagnostic>) {
    let mut ctx = Constants {
        typed,
        errors,
        values: BTreeMap::new(),
    };
    for f in &typed.resolved.program.functions {
        ctx.block(&f.value.body);
    }
}

struct Constants<'a, 'e> {
    typed: &'a TypedProgram<'a>,
    errors: &'e mut Vec<Diagnostic>,
    values: BTreeMap<LocalId, i128>,
}

/// Decode a lexer-validated integer spelling before applying the unary sign.
pub fn magnitude(raw: &str) -> Option<i128> {
    let (digits, base) = match raw.as_bytes() {
        [b'0', b'x', ..] => (&raw[2..], 16),
        [b'0', b'o', ..] => (&raw[2..], 8),
        [b'0', b'b', ..] => (&raw[2..], 2),
        _ => (raw, 10),
    };
    i128::from_str_radix(&digits.replace('_', ""), base).ok()
}

impl Constants<'_, '_> {
    fn block(&mut self, block: &Block) {
        for stmt in &block.value {
            self.statement(stmt);
        }
    }

    fn statement(&mut self, stmt: &Stmt) {
        match &stmt.value {
            Statement::Specification(_) => {}
            Statement::Let {
                mutable,
                name,
                init,
                ..
            } => {
                if let Some(expr) = init
                    && let Some(value) = self.expr(expr)
                    && !mutable
                {
                    self.values
                        .insert(self.typed.resolved.names[&name.span], value);
                }
            }
            Statement::Update { target, op, value } => {
                self.expr(target);
                let rhs = self.expr(value);
                if matches!(op.value, AssignOp::Divide | AssignOp::Remainder) && rhs == Some(0) {
                    self.zero(value.span);
                }
            }
            Statement::Assign { op, value, .. } => {
                let rhs = self.expr(value);
                if matches!(op.value, AssignOp::Divide | AssignOp::Remainder) && rhs == Some(0) {
                    self.zero(value.span);
                }
            }
            Statement::Return(Some(expr)) | Statement::Expr(expr) => {
                self.expr(expr);
            }
            Statement::Return(None) => {}
            Statement::Block(block) => self.block(block),
            Statement::If {
                condition,
                then_block,
                else_branch,
            } => {
                self.expr(condition);
                self.block(then_block);
                if let Some(branch) = else_branch {
                    self.statement(branch);
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                self.expr(condition);
                self.block(body);
            }
        }
    }

    fn zero(&mut self, span: Span) {
        self.errors.push(error(
            span,
            "E0232",
            "integer division or remainder by zero",
            "use a nonzero divisor",
        ));
    }

    fn checked(
        &mut self,
        ty: Type,
        span: Span,
        value: Option<i128>,
        literal: bool,
    ) -> Option<i128> {
        let (lo, hi) = ty.bounds().expect("integer operand");
        if let Some(n) = value
            && (lo..=hi).contains(&n)
        {
            return Some(n);
        }
        let (code, what) = if literal {
            ("E0230", "integer literal out of range")
        } else {
            ("E0231", "constant arithmetic overflow")
        };
        self.errors.push(error(
            span,
            code,
            format!("{what} for {ty} ({lo}..={hi})"),
            "choose a representable value or a wider type",
        ));
        None
    }

    fn expr(&mut self, expr: &Expr) -> Option<i128> {
        let ty = self.typed.expression_types[&expr.span];
        match &expr.value {
            Expression::Name(_) | Expression::Applied(..)
                if self.typed.resolved.constructors.contains_key(&expr.span) =>
            {
                None
            }
            Expression::Record { fields, .. } => {
                for (_, x) in fields {
                    self.expr(x);
                }
                None
            }
            Expression::Array(xs) => {
                for x in xs {
                    self.expr(x);
                }
                None
            }
            Expression::Match(x, arms) => {
                self.expr(x);
                for a in arms {
                    self.expr(&a.body);
                }
                None
            }
            Expression::Field(x, _) => {
                self.expr(x);
                None
            }
            Expression::Index(x, i) => {
                self.expr(x);
                let index = self.expr(i);
                if let Type::Aggregate(id) = self.typed.expression_types[&x.span]
                    && let Some(n) = self.typed.layouts[id].length
                    && let Some(k) = index
                    && !(0..n as i128).contains(&k)
                {
                    self.errors.push(error(
                        i.span,
                        "E0248",
                        format!("index {k} outside array of length {n}"),
                        "use an index within bounds",
                    ));
                }
                None
            }
            Expression::Name(_) | Expression::Applied(..) => self
                .values
                .get(&self.typed.resolved.names[&expr.span])
                .copied(),
            Expression::Integer(raw) if matches!(ty, Type::Fin(_)) => {
                let Type::Fin(limit) = ty else { unreachable!() };
                let value = magnitude(raw).filter(|v| *v < i128::from(limit));
                if value.is_none() {
                    self.errors.push(error(
                        expr.span,
                        "E0261",
                        format!("literal outside Fin<{limit}>"),
                        "use a nonnegative value strictly below the bound",
                    ));
                }
                value
            }
            Expression::Integer(raw) => self.checked(ty, expr.span, magnitude(raw), true),
            Expression::Float(raw) => {
                let digits = raw.replace('_', "");
                let finite = match ty {
                    Type::F32 => digits.parse::<f32>().is_ok_and(f32::is_finite),
                    Type::F64 => digits.parse::<f64>().is_ok_and(f64::is_finite),
                    _ => unreachable!("typed floating-point literal"),
                };
                if !finite {
                    self.errors.push(error(
                        expr.span,
                        "E0230",
                        format!("floating-point literal out of range for {ty}"),
                        "use a finite literal representable in the selected format",
                    ));
                }
                None
            }
            Expression::Group(e) => self.expr(e),
            Expression::Unary { operand, op } => {
                // Check the sign and magnitude together, so -128 fits i8.
                if op.value == UnaryOp::Negate
                    && let Expression::Integer(raw) = &ungroup(operand).value
                {
                    return self.checked(
                        ty,
                        expr.span,
                        magnitude(raw).and_then(i128::checked_neg),
                        true,
                    );
                }
                let n = self.expr(operand)?;
                match op.value {
                    UnaryOp::Negate => self.checked(ty, op.span, n.checked_neg(), false),
                    UnaryOp::Positive => Some(n),
                    UnaryOp::Not => None,
                }
            }
            Expression::Binary { op, left, right } => {
                use BinaryOp::*;
                let lhs = self.expr(left);
                let rhs = self.expr(right);
                if matches!(op.value, Divide | Remainder) && rhs == Some(0) {
                    self.zero(right.span);
                    return None;
                }
                let (a, b) = (lhs?, rhs?);
                let result = match op.value {
                    Add => a.checked_add(b),
                    Subtract => a.checked_sub(b),
                    Multiply => a.checked_mul(b),
                    Divide | Remainder if b == -1 && ty.bounds()?.0 == a => None,
                    Divide => a.checked_div(b),
                    Remainder => a.checked_rem(b),
                    _ => return None,
                };
                self.checked(ty, op.span, result, false)
            }
            Expression::Call { args, .. } => {
                for arg in args {
                    self.expr(arg);
                }
                None
            }
            Expression::String(_) | Expression::Boolean(_) => None,
        }
    }
}
