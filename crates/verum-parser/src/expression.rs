use verum_ast::{BinaryOp, Expr, Expression, Node, UnaryOp};

use super::{K, Parser, Result};

const PREFIX: u8 = 7;
const CALL: u8 = 8;

fn infix(kind: &K) -> Option<(u8, BinaryOp)> {
    use BinaryOp::*;
    Some(match kind {
        K::OrOr => (1, Or),
        K::AndAnd => (2, And),
        K::EqualEqual => (3, Equal),
        K::BangEqual => (3, NotEqual),
        K::Less => (4, Less),
        K::LessEqual => (4, LessEqual),
        K::Greater => (4, Greater),
        K::GreaterEqual => (4, GreaterEqual),
        K::Plus => (5, Add),
        K::Minus => (5, Subtract),
        K::Star => (6, Multiply),
        K::Slash => (6, Divide),
        K::Percent => (6, Remainder),
        _ => return None,
    })
}

impl Parser<'_> {
    pub(super) fn expression(&mut self) -> Result<Expr> {
        self.pratt(0, 1).map(|(expr, _)| expr)
    }

    /// Bound both parser recursion and tree height. A long left-associative
    /// chain grows the tree even though it uses little parser stack.
    fn pratt(&mut self, min_power: u8, depth: usize) -> Result<(Expr, usize)> {
        self.check_depth(depth)?;
        let start = self.pos;
        let (mut left, mut height) = self.prefix(depth)?;
        loop {
            if CALL >= min_power && self.take(K::LeftParen) {
                let args = self.list(|p| {
                    let (arg, arg_height) = p.pratt(0, depth + 1)?;
                    height = height.max(arg_height);
                    Ok(arg)
                })?;
                left = self.node(
                    start,
                    Expression::Call {
                        awaited: false,
                        callee: Box::new(left),
                        args,
                    },
                );
                height += 1;
            } else if self.take(K::Dot) {
                let name = self.name()?;
                left = self.node(start, Expression::Field(Box::new(left), name));
                height += 1;
            } else if self.take(K::LeftBracket) {
                let (index, h) = self.pratt(0, depth + 1)?;
                self.expect(K::RightBracket, "expected ']'", "close the index")?;
                left = self.node(start, Expression::Index(Box::new(left), Box::new(index)));
                height = height.max(h) + 1;
            } else if let Some((power, value)) = infix(self.kind()) {
                if power < min_power {
                    break;
                }
                let op = Node {
                    span: self.current().span,
                    value,
                };
                self.pos += 1;
                // Equal binding power stays in the outer loop (left association).
                let (right, rhs_height) = self.pratt(power + 1, depth + 1)?;
                height = 1 + height.max(rhs_height);
                left = self.node(
                    start,
                    Expression::Binary {
                        left: Box::new(left),
                        op,
                        right: Box::new(right),
                    },
                );
            } else {
                break;
            }
            self.check_depth(height)?;
        }
        Ok((left, height))
    }

    fn compound(&mut self, depth: usize, height: &mut usize) -> Result<Expression> {
        let mut child = |p: &mut Self| -> Result<Expr> {
            let (v, h) = p.pratt(0, depth + 1)?;
            *height = (*height).max(h + 1);
            Ok(v)
        };
        if self.take(K::LeftBracket) {
            let mut items = vec![];
            while !self.at(K::RightBracket) {
                items.push(child(self)?);
                if !self.take(K::Comma) {
                    break;
                }
            }
            self.expect(K::RightBracket, "expected ',' or ']'", "close the array")?;
            return Ok(Expression::Array(items));
        }
        if self.take(K::Match) {
            let subject = Box::new(child(self)?);
            self.expect(K::LeftBrace, "expected '{'", "open the match arms")?;
            let mut arms = vec![];
            while !self.at(K::RightBrace) {
                let pattern = if let K::Boolean(_) = self.kind() {
                    let n = Node {
                        span: self.current().span,
                        value: self.spelling(),
                    };
                    self.pos += 1;
                    n
                } else {
                    self.path()?
                };
                let bindings = if self.take(K::LeftParen) {
                    self.list(Self::name)?
                } else {
                    vec![]
                };
                self.expect(
                    K::FatArrow,
                    "expected '=>'",
                    "provide a pattern and expression",
                )?;
                arms.push(verum_ast::Arm {
                    pattern,
                    bindings,
                    body: child(self)?,
                });
                if !self.take(K::Comma) {
                    break;
                }
            }
            self.expect(K::RightBrace, "expected ',' or '}'", "close the match")?;
            return Ok(Expression::Match(subject, arms));
        }
        let mut name = self.path()?;
        let mut types = vec![];
        if self.take(K::ColonColon) {
            types = self.types(depth)?;
            if self.take(K::ColonColon) {
                name.value.push_str("::");
                name.value.push_str(&self.name()?.value);
            }
        } else if self.at(K::Less) {
            // Speculate only on a type list followed by a call or record.
            let before = self.pos;
            self.probing_types = true;
            let candidate = self.types(depth);
            self.probing_types = false;
            if let Ok(args) = candidate
                && matches!(self.kind(), K::LeftParen | K::LeftBrace)
            {
                types = args;
            } else {
                self.pos = before;
            }
        }
        if self.at(K::LeftBrace)
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|t| t.kind == K::Identifier)
            && self
                .tokens
                .get(self.pos + 2)
                .is_some_and(|t| t.kind == K::Colon)
        {
            self.pos += 1;
            let mut fields = vec![];
            while !self.at(K::RightBrace) {
                let field = self.name()?;
                self.expect(K::Colon, "expected ':'", "give a field value")?;
                fields.push((field, child(self)?));
                if !self.take(K::Comma) {
                    break;
                }
            }
            self.expect(
                K::RightBrace,
                "expected ',' or '}'",
                "close the struct literal",
            )?;
            Ok(Expression::Record {
                name,
                types,
                fields,
            })
        } else if types.is_empty() {
            Ok(Expression::Name(name.value))
        } else {
            Ok(Expression::Applied(name.value, types))
        }
    }

    fn prefix(&mut self, depth: usize) -> Result<(Expr, usize)> {
        let start = self.pos;
        let mut height = 1;
        let value = match self.kind() {
            K::Identifier | K::Match | K::LeftBracket => self.compound(depth, &mut height)?,
            K::SelfValue => Expression::Name("self".into()),
            K::Integer => Expression::Integer(self.spelling()),
            K::Float => Expression::Float(self.spelling()),
            K::Boolean(b) => Expression::Boolean(*b),
            K::String(s) => Expression::String(s.clone()),
            K::LeftParen => {
                self.pos += 1;
                let (inner, inner_height) = self.pratt(0, depth + 1)?;
                self.expect(
                    K::RightParen,
                    "expected ')'",
                    "close the grouped expression",
                )?;
                height += inner_height;
                Expression::Group(Box::new(inner))
            }
            K::Await => {
                self.pos += 1;
                let (inner, h) = self.pratt(PREFIX, depth + 1)?;
                height += h;
                let Expression::Call {
                    callee,
                    args,
                    awaited: false,
                } = inner.value
                else {
                    return Err(self.error(
                        "E0103",
                        "await requires a call",
                        "write await f(arguments)",
                    ));
                };
                Expression::Call {
                    callee,
                    args,
                    awaited: true,
                }
            }
            K::Plus | K::Minus | K::Bang => {
                let value = match self.kind() {
                    K::Plus => UnaryOp::Positive,
                    K::Minus => UnaryOp::Negate,
                    _ => UnaryOp::Not,
                };
                let op = Node {
                    span: self.current().span,
                    value,
                };
                self.pos += 1;
                let (operand, inner_height) = self.pratt(PREFIX, depth + 1)?;
                height += inner_height;
                Expression::Unary {
                    op,
                    operand: Box::new(operand),
                }
            }
            _ => {
                return Err(self.error(
                    "E0103",
                    "expected an expression",
                    "provide a literal, name, unary expression or parenthesized expression",
                ));
            }
        };
        if self.pos == start {
            self.pos += 1;
        }
        self.check_depth(height)?;
        Ok((self.node(start, value), height))
    }
}
