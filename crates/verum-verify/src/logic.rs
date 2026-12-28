//! Solver-independent acyclic term graph. Machine widths and signedness are
//! explicit. Logical arithmetic widens before every operation.
use super::{Result, unsupported};
use verum_ast::{BinaryOp as B, Expr, Expression as E, UnaryOp as U};
use verum_types::{Type, TypedProgram, magnitude};

pub type Env<'a> = &'a [(&'a str, Term)];

#[derive(Clone, Copy, Default)]
pub struct Context<'a> {
    pub old: Option<Env<'a>>,
    pub typed: Option<&'a TypedProgram<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Bool,
    Bits(u32, bool),
}

impl Sort {
    pub fn machine(t: Type) -> Option<Self> {
        if t == Type::Bool {
            return Some(Self::Bool);
        }
        let (min, max) = t.bounds()?;
        Some(Self::Bits(
            128 - max.leading_zeros() + u32::from(min < 0),
            min < 0,
        ))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Term {
    pub id: usize,
    pub sort: Sort,
}

#[derive(Clone, Copy)]
pub enum Node {
    Input,
    Boolean(bool),
    Integer(u128),
    Extend(Term),
    Low(Term),
    Unary(U, Term),
    Binary(B, Term, Term),
    Select(Term, Term, Term),
}

#[derive(Default)]
pub struct Graph(pub Vec<(Sort, Node)>);

impl Graph {
    pub fn push(&mut self, sort: Sort, node: Node) -> Term {
        let id = self.0.len();
        self.0.push((sort, node));
        Term { id, sort }
    }
    pub fn boolean(&mut self, b: bool) -> Term {
        self.push(Sort::Bool, Node::Boolean(b))
    }
    pub fn integer(&mut self, x: i128, sort: Sort) -> Term {
        let Sort::Bits(w, _) = sort else {
            unreachable!()
        };
        // Literal nodes are at most 128 bits. Only derived terms can be wider.
        let mask = u128::MAX >> (128 - w);
        self.push(sort, Node::Integer(x as u128 & mask))
    }
    pub fn not(&mut self, x: Term) -> Term {
        self.push(Sort::Bool, Node::Unary(U::Not, x))
    }
    pub fn binary(&mut self, op: B, x: Term, y: Term) -> Term {
        debug_assert_eq!(x.sort, y.sort);
        let sort = match op {
            B::Add | B::Subtract | B::Multiply | B::Divide | B::Remainder => x.sort,
            _ => Sort::Bool,
        };
        self.push(sort, Node::Binary(op, x, y))
    }
    pub fn widen(&mut self, x: Term, width: u32, signed: bool) -> Term {
        let sort = Sort::Bits(width, signed);
        if sort == x.sort {
            x
        } else {
            self.push(sort, Node::Extend(x))
        }
    }
    fn argument(&mut self, arg: &Expr, t: Term, ty: Type) -> Result<Term> {
        let bad = || unsupported(arg.span, "expected an argument of the declared scalar type");
        let sort = Sort::machine(ty).ok_or_else(bad)?;
        if let E::Integer(raw) = &arg.value {
            let n = magnitude(raw).ok_or_else(bad)?;
            let (_, max) = ty.bounds().ok_or_else(bad)?;
            if n <= max {
                return Ok(self.integer(n, sort));
            }
            return Err(bad());
        }
        if let E::Unary { op, operand } = &arg.value
            && op.value == U::Negate
            && let E::Integer(raw) = &operand.value
        {
            let n = -magnitude(raw).ok_or_else(bad)?;
            let (min, _) = ty.bounds().ok_or_else(bad)?;
            if n >= min {
                return Ok(self.integer(n, sort));
            }
            return Err(bad());
        }
        if t.sort != sort {
            return Err(bad());
        }
        Ok(t)
    }
    pub fn predicate(&mut self, e: &Expr, env: Env, cx: Context) -> Result<Term> {
        let t = self.spec(e, env, cx)?;
        if t.sort != Sort::Bool {
            return Err(unsupported(e.span, "a predicate must be boolean"));
        }
        Ok(t)
    }
    pub fn spec(&mut self, e: &Expr, env: Env, cx: Context) -> Result<Term> {
        let bad = || unsupported(e.span, "invalid or unsupported predicate expression");
        let signed_width = |x: Term| match x.sort {
            Sort::Bits(w, s) => Ok(w + u32::from(!s)),
            _ => Err(bad()),
        };
        let term = match &e.value {
            E::Name(n) if n.contains("::") => {
                let (ty, limit) = n.split_once("::").ok_or_else(bad)?;
                let (low, high) = Type::integer_limits(ty).ok_or_else(bad)?;
                let v = match limit {
                    "MIN" => low,
                    "MAX" => high,
                    _ => return Err(bad()),
                };
                self.integer(v, Sort::Bits(65, true))
            }
            E::Name(n) => env
                .iter()
                .find(|(name, _)| *name == n)
                .map(|p| p.1)
                .ok_or_else(|| unsupported(e.span, &format!("unknown specification name '{n}'")))?,
            E::Call {
                callee,
                args,
                awaited: false,
            } => {
                let E::Name(name) = &callee.value else {
                    return Err(bad());
                };
                if name == "old" {
                    let [arg] = args.as_slice() else {
                        return Err(bad());
                    };
                    return self.spec(arg, cx.old.ok_or_else(bad)?, Context { old: None, ..cx });
                }
                // Only total, single-expression, non-recursive definitions may
                // expand inside logic. Their machine safety is proved separately.
                let typed = cx.typed.ok_or_else(bad)?;
                let (id, fun) = typed
                    .resolved
                    .program
                    .functions
                    .iter()
                    .enumerate()
                    .find(|(_, f)| {
                        f.value.module.is_empty() && f.value.pure && &f.value.name.value == name
                    })
                    .ok_or_else(|| unsupported(e.span, "expected a root pure function"))?;
                let f = &fun.value;
                let [stmt] = f.body.value.as_slice() else {
                    return Err(bad());
                };
                let verum_ast::Statement::Return(Some(expr)) = &stmt.value else {
                    return Err(bad());
                };
                if args.len() != f.params.len() || !f.requires.is_empty() {
                    return Err(bad());
                }
                let mut actual = vec![];
                for ((arg, p), &ty) in args
                    .iter()
                    .zip(&f.params)
                    .zip(&typed.resolved.signatures[id].params)
                {
                    if typed.resolved.aliases.contains_key(&p.value.ty.value) {
                        return Err(bad());
                    }
                    let t = self.spec(arg, env, cx)?;
                    let value = self.argument(arg, t, ty)?;
                    actual.push((p.value.name.value.as_str(), value));
                }
                self.spec(expr, &actual, Context::default())?
            }
            E::Boolean(b) => self.boolean(*b),
            E::Integer(raw) => {
                let v = magnitude(raw).ok_or_else(bad)?;
                self.integer(v, Sort::Bits(129 - v.leading_zeros(), true))
            }
            E::Group(x) => self.spec(x, env, cx)?,
            E::Unary { op, operand } => {
                let x = self.spec(operand, env, cx)?;
                match op.value {
                    U::Not if x.sort == Sort::Bool => self.not(x),
                    U::Positive if x.sort != Sort::Bool => x,
                    U::Negate => {
                        let width = signed_width(x)? + 1;
                        if width > 512 {
                            return Err(unsupported(e.span, "specification exceeds 512 bits"));
                        }
                        let x = self.widen(x, width, true);
                        self.push(x.sort, Node::Unary(U::Negate, x))
                    }
                    _ => return Err(bad()),
                }
            }
            E::Binary { op, left, right } => {
                let a = self.spec(left, env, cx)?;
                let b = self.spec(right, env, cx)?;
                if a.sort == Sort::Bool
                    && b.sort == Sort::Bool
                    && matches!(op.value, B::And | B::Or | B::Equal | B::NotEqual)
                {
                    self.binary(op.value, a, b)
                } else {
                    let (l, r) = (signed_width(a)?, signed_width(b)?);
                    let width = match op.value {
                        B::Add | B::Subtract => l.max(r) + 1,
                        B::Multiply => l + r,
                        B::Divide | B::Remainder | B::And | B::Or => return Err(bad()),
                        _ => l.max(r),
                    };
                    if width > 512 {
                        return Err(unsupported(e.span, "specification exceeds 512 bits"));
                    }
                    let a = self.widen(a, width, true);
                    let b = self.widen(b, width, true);
                    self.binary(op.value, a, b)
                }
            }
            _ => return Err(bad()),
        };
        Ok(term)
    }
}
