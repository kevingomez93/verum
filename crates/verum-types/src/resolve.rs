use std::collections::BTreeMap;

use verum_ast::{Block, Expr, Expression, Name, Program, Statement, Stmt};
use verum_diagnostics::{Diagnostic, Span};

use crate::{Callee, Local, LocalId, Resolved, Signature, Type, error, ungroup};

use crate::catalog::{Catalog, qualified};
use verum_ast::Ty;

fn annotation(
    t: &Ty,
    module: &str,
    vars: &[Name],
    catalog: &mut Catalog,
    errors: &mut Vec<Diagnostic>,
) -> Type {
    if module.is_empty()
        && t.args.is_empty()
        && let Some(&(_, base)) = catalog.aliases.get(&t.value)
    {
        return base;
    }
    catalog.annotation(t, module, vars).unwrap_or_else(|e| {
        errors.push(e);
        Type::Unit
    })
}
pub(super) fn resolve<'a>(
    program: &'a Program,
    errors: &mut Vec<Diagnostic>,
    catalog: &mut Catalog,
) -> Resolved<'a> {
    let mut functions = BTreeMap::from([("println".to_owned(), Callee::Println)]);
    for (op, (name, _, _)) in crate::BUILTINS.iter().enumerate() {
        functions.insert(name.to_string(), Callee::Builtin(op));
    }
    let mut signatures = Vec::new();
    for (index, node) in program.functions.iter().enumerate() {
        let f = &node.value;
        let name = qualified(&f.module, &f.name.value);
        if functions
            .insert(name.clone(), Callee::Function(index))
            .is_some()
        {
            errors.push(error(
                f.name.span,
                "E0201",
                format!("duplicate function '{name}'"),
                "choose a unique name, including the built-in println",
            ));
        }
        let params: Vec<_> = f
            .params
            .iter()
            .map(|p| annotation(&p.value.ty, &f.module, &f.generics, catalog, errors))
            .collect();
        let result = f.result.as_ref().map_or(Type::Unit, |t| {
            annotation(t, &f.module, &f.generics, catalog, errors)
        });
        if name == "main" && (!f.generics.is_empty() || !params.is_empty() || result != Type::Unit)
        {
            errors.push(error(
                f.name.span,
                "E0206",
                "invalid main signature",
                "declare fn main() with no parameters and a Unit result",
            ));
        }
        signatures.push(Signature { params, result });
    }

    let aliases = catalog.aliases.clone();
    let mut r = Resolver {
        asynchronous: false,
        functions,
        catalog,
        module: "",
        vars: &[],
        scopes: Vec::new(),
        errors,
        hir: Resolved {
            program,
            signatures,
            aliases,
            locals: Vec::new(),
            names: BTreeMap::new(),
            calls: BTreeMap::new(),
            call_targets: BTreeMap::new(),
            constructors: BTreeMap::new(),
            explicit: BTreeMap::new(),
            patterns: BTreeMap::new(),
        },
    };
    for (index, node) in program.functions.iter().enumerate() {
        let f = &node.value;
        r.asynchronous = f.asynchronous;
        r.module = &f.module;
        r.vars = &f.generics;
        r.scopes.push(BTreeMap::new());
        for (i, p) in f.params.iter().enumerate() {
            let ty = r.hir.signatures[index].params[i];
            r.bind(&p.value.name, false, Some(ty), Some(&p.value.ty));
        }
        // Parameters and outermost function locals share a scope.
        for stmt in &f.body.value {
            r.statement(stmt);
        }
        r.scopes.pop();
    }
    r.hir
}

struct Resolver<'a, 'e> {
    asynchronous: bool,
    functions: BTreeMap<String, Callee>,
    catalog: &'e mut Catalog,
    module: &'a str,
    vars: &'a [Name],
    scopes: Vec<BTreeMap<&'a str, LocalId>>,
    errors: &'e mut Vec<Diagnostic>,
    hir: Resolved<'a>,
}

impl<'a> Resolver<'a, '_> {
    fn bind(
        &mut self,
        name: &'a Name,
        mutable: bool,
        annotation: Option<Type>,
        source: Option<&Ty>,
    ) {
        let id = LocalId(self.hir.locals.len());
        if self
            .scopes
            .last_mut()
            .unwrap()
            .insert(&name.value, id)
            .is_some()
        {
            self.errors.push(error(
                name.span,
                "E0201",
                format!("duplicate binding '{}'", name.value),
                "rename this binding or introduce a nested block",
            ));
        }
        self.hir.locals.push(Local {
            declaration: name.span,
            refinement: source
                .filter(|_| self.module.is_empty())
                .and_then(|t| self.catalog.aliases.get(&t.value))
                .map(|a| a.0),
            mutable,
            annotation,
        });
        self.hir.names.insert(name.span, id);
    }

    fn local(&self, name: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn reference(&mut self, name: &str, span: Span) {
        if let Some(id) = self.local(name) {
            self.hir.names.insert(span, id);
        } else if self.functions.contains_key(name) {
            self.errors.push(error(
                span,
                "E0205",
                format!("function '{name}' used as a variable"),
                "functions can only be used as call targets",
            ));
        } else {
            self.errors.push(error(
                span,
                "E0202",
                format!("unknown variable '{name}'"),
                "declare the variable before use in this scope",
            ));
        }
    }

    fn block(&mut self, block: &'a Block) {
        self.scopes.push(BTreeMap::new());
        for stmt in &block.value {
            self.statement(stmt);
        }
        self.scopes.pop();
    }

    fn statement(&mut self, stmt: &'a Stmt) {
        match &stmt.value {
            Statement::Specification(_) => {}
            Statement::Let {
                mutable,
                name,
                ty,
                init,
            } => {
                if let Some(expr) = init {
                    self.expr(expr);
                }
                let base = ty
                    .as_ref()
                    .map(|ty| annotation(ty, self.module, self.vars, self.catalog, self.errors));
                self.bind(name, *mutable, base, ty.as_ref());
            }
            Statement::Update { target, value, .. } => {
                self.expr(target);
                self.expr(value);
                let mut root = target.as_ref();
                while let Expression::Field(x, _) | Expression::Index(x, _) = &root.value {
                    root = x;
                }
                match self.hir.names.get(&root.span) {
                    Some(id) if self.hir.locals[id.0].mutable => (),
                    _ => self.errors.push(error(
                        root.span,
                        "E0220",
                        "update requires a mutable local",
                        "use let mut on the root binding",
                    )),
                }
            }
            Statement::Assign { target, value, .. } => {
                self.reference(&target.value, target.span);
                self.expr(value);
            }
            Statement::Return(Some(e)) | Statement::Expr(e) => self.expr(e),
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

    fn types(&mut self, span: Span, types: &[Ty]) {
        if !types.is_empty() {
            let args = types
                .iter()
                .map(|t| {
                    self.catalog
                        .annotation(t, self.module, self.vars)
                        .unwrap_or_else(|e| {
                            self.errors.push(e);
                            Type::Unit
                        })
                })
                .collect();
            self.hir.explicit.insert(span, args);
        }
    }

    fn variant(&mut self, raw: &str, span: Span) -> bool {
        let path = match raw {
            "Some" | "None" => format!("Option::{raw}"),
            "Ok" | "Err" => format!("Result::{raw}"),
            _ => self.catalog.path(self.module, raw),
        };
        let Some((base, variant)) = path.rsplit_once("::") else {
            return false;
        };
        match self.catalog.template(base, span) {
            Ok(t) => {
                if let Some(i) = self
                    .catalog
                    .get(t)
                    .variants
                    .iter()
                    .position(|v| v.name == variant)
                {
                    self.hir.constructors.insert(span, (t, Some(i)));
                } else {
                    self.errors.push(error(
                        span,
                        "E0243",
                        format!("unknown variant '{path}'"),
                        "use a variant declared by the enum",
                    ));
                }
                true
            }
            Err(_) => false,
        }
    }

    fn expr(&mut self, expr: &'a Expr) {
        match &expr.value {
            Expression::Name(name) | Expression::Applied(name, _) => {
                if let Expression::Applied(_, types) = &expr.value {
                    self.types(expr.span, types);
                }
                if self.local(name).is_some() || !self.variant(name, expr.span) {
                    if matches!(expr.value, Expression::Applied(..)) {
                        self.errors.push(error(
                            expr.span,
                            "E0204",
                            "expected a generic call",
                            "apply the function to arguments",
                        ));
                    } else {
                        self.reference(name, expr.span);
                    }
                }
            }
            Expression::Record {
                name,
                types,
                fields,
            } => {
                self.types(expr.span, types);
                let key = self.catalog.path(self.module, &name.value);
                match self.catalog.template(&key, name.span) {
                    Ok(t) => {
                        self.hir.constructors.insert(expr.span, (t, None));
                    }
                    Err(e) => self.errors.push(e),
                }
                for (_, v) in fields {
                    self.expr(v);
                }
            }
            Expression::Array(xs) => {
                for x in xs {
                    self.expr(x);
                }
            }
            Expression::Field(x, _) => self.expr(x),
            Expression::Index(x, i) => {
                self.expr(x);
                self.expr(i);
            }
            Expression::Match(x, arms) => {
                self.expr(x);
                for a in arms {
                    self.scopes.push(BTreeMap::new());
                    let path = self.catalog.path(self.module, &a.pattern.value);
                    self.hir.patterns.insert(a.pattern.span, path);
                    for n in &a.bindings {
                        if n.value != "_" {
                            self.bind(n, false, None, None);
                        }
                    }
                    self.expr(&a.body);
                    self.scopes.pop();
                }
            }
            Expression::Group(inner) | Expression::Unary { operand: inner, .. } => self.expr(inner),
            Expression::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            Expression::Call {
                callee,
                args,
                awaited,
            } => {
                let target = ungroup(callee);
                match &target.value {
                    Expression::Name(name) | Expression::Applied(name, _)
                        if self.local(name).is_none() =>
                    {
                        if let Expression::Applied(_, types) = &target.value {
                            self.types(expr.span, types);
                        }
                        let key = self.catalog.path(self.module, name);
                        if let Some(&id) = self.functions.get(&key) {
                            let (must_wait, requires_scope) = match id {
                                Callee::Function(i) => {
                                    let a = self.hir.program.functions[i].value.asynchronous;
                                    (a, a)
                                }
                                Callee::Builtin(op) => {
                                    let n = Callee::builtin_name(op);
                                    (
                                        matches!(n, "async_join" | "async_receive"),
                                        n.starts_with("async_"),
                                    )
                                }
                                Callee::Println => (false, false),
                            };
                            if must_wait != *awaited || requires_scope && !self.asynchronous {
                                self.errors.push(error(expr.span,"E0254","invalid asynchronous call","use await for async functions, async_join and async_receive inside async fn"));
                            }
                            self.hir.calls.insert(expr.span, id);
                            self.hir.call_targets.insert(expr.span, target.span);
                            let expected = match id {
                                Callee::Function(i) => {
                                    let count = self.hir.signatures[i].params.len();
                                    (args.len() != count).then(|| match count {
                                        1 => "1 argument".to_owned(),
                                        _ => format!("{count} arguments"),
                                    })
                                }
                                Callee::Builtin(op) => {
                                    let n = crate::BUILTINS[op].1.len();
                                    (n != args.len()).then(|| format!("{n} arguments"))
                                }
                                Callee::Println => {
                                    args.is_empty().then(|| "at least 1 argument".to_owned())
                                }
                            };
                            if let Some(expected) = expected {
                                self.errors.push(error(
                                    expr.span,
                                    "E0207",
                                    format!("'{name}' expects {expected}, found {}", args.len()),
                                    "check the number of arguments in this call",
                                ));
                            }
                        } else if *awaited || !self.variant(name, expr.span) {
                            self.errors.push(error(
                                target.span,
                                "E0203",
                                format!("unknown function '{name}'"),
                                "declare this function or correct its name",
                            ));
                        }
                    }
                    _ => self.errors.push(error(
                        callee.span,
                        "E0204",
                        "expression is not callable",
                        "call a declared function by name",
                    )),
                }
                for arg in args {
                    self.expr(arg);
                }
            }
            _ => {}
        }
    }
}
