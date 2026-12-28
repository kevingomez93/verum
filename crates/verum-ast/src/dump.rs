use std::fmt::{self, Display, Formatter};

use super::*;

fn path(module: &str, name: &str) -> String {
    if module.is_empty() {
        name.into()
    } else {
        format!("{module}::{name}")
    }
}

/// A deterministic tree with original byte ranges, grouped by declaration kind.
impl Display for Program {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        line(f, 0, self.span, "Program")?;
        for m in &self.modules {
            line(f, 1, m.name.span, format_args!("Module {}", m.name.value))?;
        }
        for (_, path) in &self.imports {
            line(f, 1, path.span, format_args!("Use {}", path.value))?;
        }
        for r in &self.refinements {
            line(
                f,
                1,
                r.name.span,
                format_args!("Refinement {}: {}", r.name.value, r.base),
            )?;
            expression(f, 2, &r.predicate)?;
        }
        for data in &self.data {
            let kind = if data.is_enum { "Enum" } else { "Struct" };
            line(
                f,
                1,
                data.name.span,
                format_args!("{kind} {}", path(&data.module, &data.name.value)),
            )?;
            for g in &data.generics {
                line(f, 2, g.span, format_args!("Generic {}", g.value))?;
            }
            for (name, types) in &data.members {
                line(
                    f,
                    2,
                    name.span,
                    format_args!(
                        "Member {} {}",
                        name.value,
                        types
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )?;
            }
        }
        for func in &self.functions {
            let Function {
                name,
                params,
                result,
                body,
                generics,
                ..
            } = &func.value;
            line(
                f,
                1,
                func.span,
                format_args!(
                    "{}Function {}",
                    if func.value.asynchronous {
                        "Async "
                    } else if func.value.pure {
                        "Pure "
                    } else if func.value.proof {
                        "Proof "
                    } else {
                        ""
                    },
                    path(&func.value.module, &name.value)
                ),
            )?;
            for g in generics {
                line(f, 2, g.span, format_args!("Generic {}", g.value))?;
            }
            for param in params {
                let Parameter { name, ty } = &param.value;
                line(
                    f,
                    2,
                    param.span,
                    format_args!("Param {}: {}", name.value, ty),
                )?;
            }
            if let Some(ty) = result {
                line(f, 2, ty.span, format_args!("ReturnType {}", ty))?;
            }
            for (tag, conditions) in [
                ("Requires", &func.value.requires),
                ("Ensures", &func.value.ensures),
            ] {
                for e in conditions {
                    line(f, 2, e.span, tag)?;
                    expression(f, 3, e)?;
                }
            }
            if let Some(e) = &func.value.decreases {
                line(f, 2, e.span, "Decreases")?;
                expression(f, 3, e)?;
            }
            block(f, 2, body)?;
        }
        Ok(())
    }
}

fn line(f: &mut Formatter<'_>, depth: usize, span: Span, label: impl Display) -> fmt::Result {
    writeln!(
        f,
        "{:indent$}{label}  @{:?}",
        "",
        span.range(),
        indent = 2 * depth
    )
}

fn block(f: &mut Formatter<'_>, depth: usize, body: &Block) -> fmt::Result {
    line(f, depth, body.span, "Block")?;
    for stmt in &body.value {
        statement(f, depth + 1, stmt)?;
    }
    Ok(())
}

fn statement(f: &mut Formatter<'_>, d: usize, stmt: &Stmt) -> fmt::Result {
    use Statement::*;
    let span = stmt.span;
    match &stmt.value {
        Let {
            mutable,
            name,
            ty,
            init,
        } => {
            let prefix = if *mutable { "mut " } else { "" };
            line(f, d, span, format_args!("Let {prefix}{}", name.value))?;
            if let Some(ty) = ty {
                line(f, d + 1, ty.span, format_args!("Type {}", ty))?;
            }
            if let Some(expr) = init {
                expression(f, d + 1, expr)?;
            }
        }
        Assign { target, op, value } => {
            line(
                f,
                d,
                span,
                format_args!("Assign {} {:?}", target.value, op.value),
            )?;
            expression(f, d + 1, value)?;
        }
        Update { target, op, value } => {
            line(f, d, span, format_args!("Update {:?}", op.value))?;
            expression(f, d + 1, target)?;
            expression(f, d + 1, value)?;
        }
        Return(value) => {
            line(f, d, span, "Return")?;
            if let Some(expr) = value {
                expression(f, d + 1, expr)?;
            }
        }
        Expr(expr) => {
            line(f, d, span, "ExprStmt")?;
            expression(f, d + 1, expr)?;
        }
        Block(body) => block(f, d, body)?,
        If {
            condition,
            then_block,
            else_branch,
        } => {
            line(f, d, span, "If")?;
            expression(f, d + 1, condition)?;
            block(f, d + 1, then_block)?;
            if let Some(branch) = else_branch {
                line(f, d + 1, branch.span, "Else")?;
                statement(f, d + 2, branch)?;
            }
        }
        Specification(s) => match s {
            crate::Specification::Assert(x) => {
                line(f, d, span, "Assert")?;
                expression(f, d + 1, x)?;
            }
            crate::Specification::Ghost(n, ty, x) => {
                line(f, d, span, format_args!("Ghost {}", n.value))?;
                if let Some(ty) = ty {
                    line(f, d + 1, ty.span, format_args!("Type {}", ty.value))?;
                }
                expression(f, d + 1, x)?;
            }
            crate::Specification::Proof(n, args) => {
                line(f, d, span, format_args!("ProofCall {}", n.value))?;
                for arg in args {
                    expression(f, d + 1, arg)?;
                }
            }
        },
        While {
            condition,
            body,
            contract,
        } => {
            line(f, d, span, "While")?;
            expression(f, d + 1, condition)?;
            if let Some(c) = contract {
                for e in &c.invariants {
                    line(f, d + 1, e.span, "Invariant")?;
                    expression(f, d + 2, e)?;
                }
                if let Some(e) = &c.decreases {
                    line(f, d + 1, e.span, "Decreases")?;
                    expression(f, d + 2, e)?;
                }
            }
            block(f, d + 1, body)?;
        }
    }
    Ok(())
}

fn expression(f: &mut Formatter<'_>, d: usize, expr: &Expr) -> fmt::Result {
    use Expression::*;
    let span = expr.span;
    match &expr.value {
        Applied(name, types) => line(
            f,
            d,
            span,
            format_args!(
                "Apply {name}<{}>",
                types
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
        Record {
            name,
            fields,
            types,
        } => {
            line(f, d, span, format_args!("Record {}", name.value))?;
            for ty in types {
                line(f, d + 1, ty.span, format_args!("TypeArg {ty}"))?;
            }
            for (n, v) in fields {
                line(f, d + 1, n.span, &n.value)?;
                expression(f, d + 2, v)?;
            }
            Ok(())
        }
        Array(items) => {
            line(f, d, span, "Array")?;
            for item in items {
                expression(f, d + 1, item)?;
            }
            Ok(())
        }
        Field(x, n) => {
            line(f, d, span, format_args!("Field {}", n.value))?;
            expression(f, d + 1, x)
        }
        Index(x, i) => {
            line(f, d, span, "Index")?;
            expression(f, d + 1, x)?;
            expression(f, d + 1, i)
        }
        Match(x, arms) => {
            line(f, d, span, "Match")?;
            expression(f, d + 1, x)?;
            for a in arms {
                line(
                    f,
                    d + 1,
                    a.pattern.span,
                    format_args!("Pattern {}", a.pattern.value),
                )?;
                for n in &a.bindings {
                    line(f, d + 2, n.span, &n.value)?;
                }
                expression(f, d + 2, &a.body)?;
            }
            Ok(())
        }
        Name(name) => line(f, d, span, format_args!("Name {name}")),
        Integer(n) => line(f, d, span, format_args!("Integer {n}")),
        Float(n) => line(f, d, span, format_args!("Float {n}")),
        Boolean(b) => line(f, d, span, format_args!("Boolean {b}")),
        String(s) => line(f, d, span, format_args!("String {s:?}")),
        Group(inner) => {
            line(f, d, span, "Group")?;
            expression(f, d + 1, inner)
        }
        Call {
            callee,
            args,
            awaited,
        } => {
            line(f, d, span, if *awaited { "AwaitCall" } else { "Call" })?;
            expression(f, d + 1, callee)?;
            for arg in args {
                expression(f, d + 1, arg)?;
            }
            Ok(())
        }
        Unary { op, operand } => {
            line(f, d, span, format_args!("Unary {:?}", op.value))?;
            expression(f, d + 1, operand)
        }
        Binary { left, op, right } => {
            line(f, d, span, format_args!("Binary {:?}", op.value))?;
            expression(f, d + 1, left)?;
            expression(f, d + 1, right)
        }
    }
}
