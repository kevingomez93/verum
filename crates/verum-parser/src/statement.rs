use verum_ast::{AssignOp, Block, Expression, LoopContract, Node, Specification, Statement, Stmt};

use super::{K, Parser, Result};

impl Parser<'_> {
    pub(super) fn block(&mut self, depth: usize) -> Result<Block> {
        let start = self.pos;
        self.expect(K::LeftBrace, "expected '{'", "open the block with '{'")?;
        let mut statements = Vec::new();
        while !matches!(self.kind(), K::RightBrace | K::Eof | K::Fn) {
            let before = self.pos;
            match self.statement(depth + 1) {
                Ok(stmt) => statements.push(stmt),
                Err(error) => {
                    // Unwind on a missing brace or excessive nesting rather than
                    // repeating the same failure at every enclosing block.
                    if error.code == "E0106" || matches!(self.kind(), K::Fn | K::Eof) {
                        return Err(error);
                    }
                    self.errors.push(error);
                    self.synchronize(before);
                }
            }
        }
        self.expect(
            K::RightBrace,
            "expected '}'",
            "close the preceding block with '}'",
        )?;
        Ok(self.node(start, statements))
    }

    fn synchronize(&mut self, before: usize) {
        // Leave the closing brace and the next declaration to their owners.
        // When a statement consumed nothing, always discard at least one token.
        loop {
            match self.kind() {
                K::Eof | K::Fn | K::RightBrace => return,
                K::Let | K::Return | K::While | K::If | K::LeftBrace | K::Identifier
                    if self.pos > before =>
                {
                    return;
                }
                K::Semicolon => {
                    self.pos += 1;
                    return;
                }
                _ => self.pos += 1,
            }
        }
    }

    fn statement(&mut self, depth: usize) -> Result<Stmt> {
        self.check_depth(depth)?;
        let start = self.pos;
        let value = match self.kind() {
            K::LeftBrace => Statement::Block(self.block(depth)?),
            K::If => {
                self.pos += 1;
                let condition = self.expression()?;
                let then_block = self.block(depth)?;
                let else_branch = if self.take(K::Else) {
                    if !matches!(self.kind(), K::LeftBrace | K::If) {
                        return Err(self.error(
                            "E0101",
                            "expected 'if' or '{' after 'else'",
                            "use 'else if' or a braced block",
                        ));
                    }
                    Some(Box::new(self.statement(depth + 1)?))
                } else {
                    None
                };
                Statement::If {
                    condition,
                    then_block,
                    else_branch,
                }
            }
            K::While => {
                self.pos += 1;
                let condition = self.expression()?;
                let mut invariants = vec![];
                while self.take(K::Invariant) {
                    invariants.push(self.expression()?);
                }
                let decreases = self
                    .take(K::Decreases)
                    .then(|| self.expression())
                    .transpose()?;
                let contract = (!invariants.is_empty() || decreases.is_some()).then(|| {
                    Box::new(LoopContract {
                        invariants,
                        decreases,
                    })
                });
                let body = self.block(depth)?;
                Statement::While {
                    condition,
                    body,
                    contract,
                }
            }
            _ => {
                let simple = self.simple_statement()?;
                if self.at(K::RightBrace)
                    && let Statement::Expr(expr) = &simple
                    && matches!(expr.value, Expression::Match(..))
                {
                    return Ok(self.node(start, Statement::Return(Some(expr.clone()))));
                }
                if !self.take(K::Semicolon) {
                    let end = self.tokens[self.pos - 1].span.range().end;
                    let mut error =
                        self.error("E0101", "expected ';' after statement", "insert ';' here");
                    error.span = self.file.span(end..end).unwrap();
                    return Err(error);
                }
                simple
            }
        };
        Ok(self.node(start, value))
    }

    fn simple_statement(&mut self) -> Result<Statement> {
        if self.take(K::Assert) {
            return Ok(Statement::Specification(Specification::Assert(
                self.expression()?,
            )));
        }
        if self.take(K::Ghost) {
            self.expect(
                K::Let,
                "expected 'let'",
                "use 'ghost let name = expression;'",
            )?;
            let name = self.name()?;
            let ty = self.take(K::Colon).then(|| self.name()).transpose()?;
            self.expect(K::Equal, "expected '='", "initialize this ghost binding")?;
            return Ok(Statement::Specification(Specification::Ghost(
                name,
                ty,
                self.expression()?,
            )));
        }
        if self.take(K::Proof) {
            let name = self.name()?;
            self.expect(K::LeftParen, "expected '('", "supply the lemma arguments")?;
            return Ok(Statement::Specification(Specification::Proof(
                name,
                self.list(Self::expression)?,
            )));
        }
        if self.take(K::Let) {
            let mutable = self.take(K::Mut);
            let name = self.name()?;
            let ty = self.take(K::Colon).then(|| self.ty(1)).transpose()?;
            let init = self.take(K::Equal).then(|| self.expression()).transpose()?;
            if ty.is_none() && init.is_none() {
                return Err(self.error(
                    "E0104",
                    "incomplete binding",
                    "provide a type after ':' or an initializer after '='",
                ));
            }
            return Ok(Statement::Let {
                mutable,
                name,
                ty,
                init,
            });
        }
        if self.take(K::Return) {
            let value = if self.at(K::Semicolon) {
                None
            } else {
                Some(self.expression()?)
            };
            return Ok(Statement::Return(value));
        }

        let left = self.expression()?;
        let op = match self.kind() {
            K::Equal => AssignOp::Set,
            K::PlusEqual => AssignOp::Add,
            K::MinusEqual => AssignOp::Subtract,
            K::StarEqual => AssignOp::Multiply,
            K::SlashEqual => AssignOp::Divide,
            K::PercentEqual => AssignOp::Remainder,
            _ => return Ok(Statement::Expr(left)),
        };
        if matches!(left.value, Expression::Field(..) | Expression::Index(..)) {
            let op = Node {
                span: self.current().span,
                value: op,
            };
            self.pos += 1;
            return Ok(Statement::Update {
                target: Box::new(left),
                op,
                value: self.expression()?,
            });
        }
        let Expression::Name(name) = left.value else {
            return Err(self.error(
                "E0105",
                "invalid assignment target",
                "assign to a variable name",
            ));
        };
        let target = Node {
            span: left.span,
            value: name,
        };
        let op = Node {
            span: self.current().span,
            value: op,
        };
        self.pos += 1;
        let value = self.expression()?;
        Ok(Statement::Assign { target, op, value })
    }
}
