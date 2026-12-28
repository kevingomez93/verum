use super::*;
use std::collections::BTreeSet;
use verum_ast::{Arm, Name};

impl Context<'_, '_> {
    fn issue(
        &mut self,
        span: Span,
        code: &'static str,
        message: impl Into<std::borrow::Cow<'static, str>>,
    ) {
        self.errors.push(error(
            span,
            code,
            message,
            "check the declared type, members and type arguments",
        ));
    }
    fn concrete(&mut self, x: &Expr) -> Type {
        let term = self.expr(x);
        self.solver.finish(term)
    }

    fn deduce(&self, formal: Type, actual: Type, vars: &mut [Option<Type>]) {
        match (formal, actual) {
            (Type::Param(i), _) => {
                vars[i].get_or_insert(actual);
            }
            (Type::Aggregate(_), Type::Aggregate(_)) => {
                let a = self.catalog.get(formal);
                let b = self.catalog.get(actual);
                if a.name == b.name {
                    for (&x, &y) in a.args.iter().zip(&b.args) {
                        self.deduce(x, y, vars);
                    }
                }
            }
            _ => (),
        }
    }

    fn known(&self, ty: Type, vars: &[Option<Type>]) -> bool {
        match ty {
            Type::Param(i) => vars[i].is_some(),
            Type::Aggregate(_) => self
                .catalog
                .get(ty)
                .args
                .iter()
                .all(|&t| self.known(t, vars)),
            _ => true,
        }
    }

    fn replace(&mut self, t: Type, args: &[Type], span: Span) -> Type {
        self.catalog.sub(t, args, span).unwrap_or_else(|e| {
            self.errors.push(e);
            Type::Unit
        })
    }

    /// Infer from the result context and arguments, then enforce all
    /// constraints again with the same substitution for each occurrence.
    pub(super) fn apply(
        &mut self,
        span: Span,
        count: usize,
        pairs: Vec<(&Expr, Type)>,
        result: Type,
        want: Option<Type>,
    ) -> Term {
        let mut vars = vec![None; count];
        if let Some(explicit) = self.hir.explicit.get(&span) {
            if explicit.len() != count {
                self.issue(
                    span,
                    "E0241",
                    format!("expected {count} type arguments, found {}", explicit.len()),
                );
            }
            for (slot, &t) in vars.iter_mut().zip(explicit) {
                *slot = Some(t);
            }
        }
        if count == 0 {
            for (v, t) in pairs {
                self.expect(v, Known(t));
            }
            return Known(result);
        }
        if let Some(target) = want {
            self.deduce(result, target, &mut vars);
        }
        let mut checked = vec![];
        for (expr, t) in pairs {
            let expected = if self.known(t, &vars) {
                let args = vars
                    .iter()
                    .map(|x| x.unwrap_or(Type::Unit))
                    .collect::<Vec<_>>();
                Some(self.replace(t, &args, span))
            } else {
                None
            };
            let found = self.expr_as(expr, expected);
            let actual = self.solver.finish(found);
            self.deduce(t, actual, &mut vars);
            checked.push((expr.span, t, found));
        }
        let Some(args) = vars.into_iter().collect::<Option<Vec<_>>>() else {
            self.issue(
                span,
                "E0241",
                "cannot infer all type arguments, add a type annotation",
            );
            return Known(Type::Unit);
        };
        for (loc, t, found) in checked {
            let target = self.replace(t, &args, span);
            self.constrain(Known(target), found, loc);
        }
        let output = self.replace(result, &args, span);
        self.arguments.insert(span, args);
        Known(output)
    }

    pub(super) fn construct(
        &mut self,
        expr: &Expr,
        args: &[Expr],
        fields: Option<&[(Name, Expr)]>,
        want: Option<Type>,
    ) -> Term {
        let (t, variant) = self.hir.constructors[&expr.span];
        let layout = self.catalog.get(t).clone();
        let mut pairs = vec![];
        if let Some(tag) = variant {
            let range = layout.variants[tag].fields.clone();
            if range.len() != args.len() {
                self.issue(
                    expr.span,
                    "E0243",
                    format!(
                        "variant expects {} values, found {}",
                        range.len(),
                        args.len()
                    ),
                );
            }
            self.projections.insert(expr.span, tag);
            for (arg, i) in args.iter().zip(range) {
                pairs.push((arg, layout.fields[i].1));
            }
        } else if let Some(fields) = fields {
            if !layout.variants.is_empty() {
                self.issue(expr.span, "E0243", "expected a struct, found an enum");
                return Known(t);
            }
            let mut seen = BTreeSet::new();
            for (name, v) in fields {
                let Some(i) = layout.fields.iter().position(|f| f.0 == name.value) else {
                    self.issue(
                        name.span,
                        "E0244",
                        format!("unknown field '{}'", name.value),
                    );
                    continue;
                };
                if !seen.insert(i) {
                    self.issue(
                        name.span,
                        "E0244",
                        format!("repeated field '{}'", name.value),
                    );
                }
                self.projections.insert(name.span, i);
                pairs.push((v, layout.fields[i].1));
            }
            for (i, (name, _)) in layout.fields.iter().enumerate() {
                if !seen.contains(&i) {
                    self.issue(expr.span, "E0244", format!("missing field '{name}'"));
                }
            }
        }
        self.apply(expr.span, layout.args.len(), pairs, t, want)
    }

    pub(super) fn array(&mut self, e: &Expr, items: &[Expr], want: Option<Type>) -> Term {
        let mut elem = want.and_then(|t| {
            if matches!(t, Type::Aggregate(_)) && self.catalog.get(t).length.is_some() {
                Some(Known(self.catalog.get(t).args[0]))
            } else {
                None
            }
        });
        for v in items {
            if let Some(t) = elem {
                self.expect(v, t);
            } else {
                elem = Some(self.expr(v));
            }
        }
        let Some(term) = elem else {
            self.issue(e.span, "E0241", "empty array needs an element type");
            return Known(Type::Unit);
        };
        let t = self.solver.finish(term);
        self.constrain(Known(t), term, e.span);
        match self.catalog.array(t, items.len(), e.span) {
            Ok(ty) => Known(ty),
            Err(err) => {
                self.errors.push(err);
                Known(Type::Unit)
            }
        }
    }

    pub(super) fn index(&mut self, base: &Expr, index: &Expr) -> Term {
        let t = self.concrete(base);
        let i = self.expr_as(index, Some(Type::I32));
        if let Known(Type::Fin(n)) = i {
            if !matches!(t, Type::Aggregate(_)) || self.catalog.get(t).length != Some(n as usize) {
                self.issue(
                    index.span,
                    "E0261",
                    "Fin bound must equal the vector length",
                );
            }
        } else {
            self.constrain(Known(Type::I32), i, index.span);
        }
        if matches!(t, Type::Aggregate(_)) && self.catalog.get(t).length.is_some() {
            return Known(self.catalog.get(t).args[0]);
        }
        self.issue(base.span, "E0248", "indexing requires an array");
        Known(Type::Unit)
    }

    pub(super) fn field(&mut self, e: &Expr, base: &Expr, field: &Name) -> Term {
        let t = self.concrete(base);
        if let Type::Aggregate(_) = t {
            let l = self.catalog.get(t);
            if l.variants.is_empty()
                && let Some(i) = l.fields.iter().position(|f| f.0 == field.value)
            {
                self.projections.insert(e.span, i);
                return Known(l.fields[i].1);
            }
        }
        self.issue(
            field.span,
            "E0244",
            format!("no struct field '{}'", field.value),
        );
        Known(Type::Unit)
    }

    pub(super) fn matching(
        &mut self,
        e: &Expr,
        x: &Expr,
        arms: &[Arm],
        want: Option<Type>,
    ) -> Term {
        let subject = self.concrete(x);
        let mut cases = vec![];
        let mut prefix = String::new();
        if subject == Type::Bool {
            cases.push(("false".to_owned(), vec![]));
            cases.push(("true".to_owned(), vec![]));
        } else if matches!(subject, Type::Aggregate(_)) {
            let l = self.catalog.get(subject);
            prefix = l.name.clone();
            for v in &l.variants {
                cases.push((
                    v.name.clone(),
                    v.fields.clone().map(|i| (i, l.fields[i].1)).collect(),
                ));
            }
        }
        if cases.is_empty() {
            self.issue(x.span, "E0245", "match requires an enum or bool");
            return Known(Type::Unit);
        }
        let mut covered = BTreeSet::new();
        let mut output = want.map(Known);
        for a in arms {
            let p = &a.pattern;
            if covered.len() == cases.len() {
                self.issue(p.span, "E0247", "unreachable match arm");
            }
            if p.value == "_" {
                if !a.bindings.is_empty() {
                    self.issue(p.span, "E0245", "wildcard cannot bind payloads");
                }
                covered.extend(0..cases.len());
            } else {
                let name = &self.hir.patterns[&p.span];
                let variant = if p.value.contains("::") {
                    name.rsplit_once("::")
                        .filter(|(base, _)| *base == prefix)
                        .map_or("", |(_, v)| v)
                } else {
                    p.value.as_str()
                };
                if let Some(i) = cases.iter().position(|c| c.0 == variant) {
                    if !covered.insert(i) {
                        self.issue(p.span, "E0247", "duplicate match arm");
                    }
                    self.projections.insert(p.span, i);
                    if cases[i].1.len() != a.bindings.len() {
                        self.issue(p.span, "E0245", "wrong number of pattern bindings");
                    }
                    for (n, &(field, ty)) in a.bindings.iter().zip(&cases[i].1) {
                        if n.value != "_" {
                            self.locals[self.hir.names[&n.span].0] = Some(Known(ty));
                            self.projections.insert(n.span, field);
                        }
                    }
                } else {
                    self.issue(p.span, "E0245", format!("invalid pattern '{}'", p.value));
                }
            }
            if let Some(t) = output {
                self.expect(&a.body, t);
            } else {
                output = Some(self.expr(&a.body));
            }
        }
        if covered.len() != cases.len() {
            let missing = cases
                .iter()
                .enumerate()
                .filter(|(i, _)| !covered.contains(i))
                .map(|(_, c)| c.0.as_str())
                .collect::<Vec<_>>();
            self.issue(
                e.span,
                "E0246",
                format!("non-exhaustive match, missing {}", missing.join(", ")),
            );
        }
        output.unwrap_or(Known(Type::Unit))
    }
}
