mod values;
use std::collections::BTreeMap;

use verum_ast::{AssignOp, Block, Expr, Expression, Name, Statement, Stmt};
use verum_types::{TypedProgram, magnitude};

use super::*;

/// The returned graph owns its data and does not require the AST to execute.
pub fn lower(typed: &TypedProgram<'_>) -> Program {
    build(typed, false)
}

pub fn lower_for_verification(typed: &TypedProgram<'_>) -> Program {
    build(typed, true)
}

fn build(typed: &TypedProgram<'_>, verify: bool) -> Program {
    let source = typed.resolved.program;
    let functions = typed
        .instances
        .iter()
        .map(|instance| {
            let f = &source.functions[instance.source];
            let sig = &typed.resolved.signatures[instance.source];
            let mut b = Builder {
                typed,
                verify,
                scope: BTreeMap::new(),
                points: Points::new(),
                writes: vec![],
                instance,
                locals: Vec::new(),
                bindings: BTreeMap::new(),
                blocks: vec![None],
                current: Some(BlockId(0)),
                instructions: Vec::new(),
            };
            for p in &f.value.params {
                b.bind(&p.value.name);
            }
            b.body(&f.value.body);
            if b.current.is_some() {
                assert_eq!(sig.result, Type::Unit, "checker requires complete returns");
                b.end(Terminator::Return(None), f.value.body.span);
            }
            Function {
                asynchronous: f.value.asynchronous,
                proof: f.value.proof,
                points: b.points,
                name: instance.name.clone(),
                span: f.span,
                arity: sig.params.len(),
                result: instance.ty(sig.result),
                locals: b.locals,
                blocks: b
                    .blocks
                    .into_iter()
                    .map(|block| block.expect("all blocks terminated"))
                    .collect(),
            }
        })
        .collect();
    Program {
        span: source.span,
        layouts: typed.layouts.clone(),
        functions,
    }
}

struct Builder<'a> {
    verify: bool,
    scope: BTreeMap<String, Binding>,
    points: Points,
    writes: Vec<Slot>,
    typed: &'a TypedProgram<'a>,
    instance: &'a verum_types::Instance,
    locals: Vec<Local>,
    bindings: BTreeMap<LocalId, Slot>,
    blocks: Vec<Option<BasicBlock>>,
    current: Option<BlockId>,
    instructions: Vec<Instruction>,
}

impl Builder<'_> {
    fn reserve(&mut self) -> BlockId {
        let id = BlockId(self.blocks.len());
        self.blocks.push(None);
        id
    }

    fn end(&mut self, end: Terminator, end_span: Span) {
        let id = self.current.take().expect("an open basic block");
        self.blocks[id.0] = Some(BasicBlock {
            instructions: std::mem::take(&mut self.instructions),
            end,
            end_span,
        });
    }

    fn jump(&mut self, to: BlockId, span: Span) {
        self.end(Terminator::Jump(to), span);
    }

    fn slot(&mut self, ty: Type, span: Span, binding: Option<LocalId>) -> Slot {
        let id = Slot(self.locals.len());
        self.locals.push(Local { ty, span, binding });
        id
    }

    fn bind(&mut self, name: &Name) -> Slot {
        let id = self.typed.resolved.names[&name.span];
        let slot = self.slot(
            self.instance.ty(self.typed.local_types[id.0]),
            name.span,
            Some(id),
        );
        if self.verify {
            self.scope.insert(name.value.clone(), Binding::Local(slot));
        }
        self.bindings.insert(id, slot);
        slot
    }

    fn local(&self, span: Span) -> Slot {
        self.bindings[&self.typed.resolved.names[&span]]
    }

    fn emit(&mut self, destination: Slot, operation: Operation, span: Span) {
        if self.verify && self.locals[destination.0].binding.is_some() {
            self.writes.push(destination);
        }
        self.instructions.push(Instruction {
            destination,
            operation,
            span,
        });
    }

    fn point(&mut self, event: Event, span: Span) {
        let pos = (self.current.unwrap().0, self.instructions.len());
        self.points.entry(pos).or_default().push(Point {
            event,
            span,
            scope: self.scope.clone(),
        });
    }

    fn body(&mut self, body: &Block) {
        let outer = self.scope.clone();
        for stmt in &body.value {
            self.statement(stmt);
        }
        self.scope = outer;
    }

    fn statement(&mut self, stmt: &Stmt) {
        match &stmt.value {
            Statement::Specification(spec) => {
                if self.verify {
                    self.point(Event::Spec(spec.clone()), stmt.span);
                    if let verum_ast::Specification::Ghost(n, ..) = spec {
                        self.scope.insert(n.value.clone(), Binding::Ghost(n.span));
                    }
                }
            }
            Statement::Let { name, init, .. } => {
                let dst = self.bind(name);
                if let Some(expr) = init {
                    let src = self.expr(expr);
                    self.emit(dst, Operation::Copy(src), name.span);
                }
            }
            Statement::Update { target, op, value } => self.update(target, op, value),
            Statement::Assign { target, op, value } => {
                let dst = self.local(target.span);
                let rhs = self.expr(value);
                let operation = match op.value {
                    AssignOp::Set => Operation::Copy(rhs),
                    AssignOp::Add => Operation::Binary(BinaryOp::Add, dst, rhs),
                    AssignOp::Subtract => Operation::Binary(BinaryOp::Subtract, dst, rhs),
                    AssignOp::Multiply => Operation::Binary(BinaryOp::Multiply, dst, rhs),
                    AssignOp::Divide => Operation::Binary(BinaryOp::Divide, dst, rhs),
                    AssignOp::Remainder => Operation::Binary(BinaryOp::Remainder, dst, rhs),
                };
                self.emit(dst, operation, op.span);
            }
            Statement::Expr(expr) => {
                self.expr(expr);
            }
            Statement::Return(value) => {
                let slot = value.as_ref().map(|e| self.expr(e));
                self.end(Terminator::Return(slot), stmt.span);
            }
            Statement::Block(body) => self.body(body),
            Statement::If {
                condition,
                then_block,
                else_branch,
            } => {
                self.conditional(condition, then_block, else_branch.as_deref());
            }
            Statement::While {
                condition,
                body,
                contract,
            } => self.while_loop(condition, body, contract.as_deref()),
        }
    }

    fn conditional(&mut self, test: &Expr, then_block: &Block, otherwise: Option<&Stmt>) {
        // Match the checker's literal fallthrough rules, including non-Unit
        // functions ending with 'if true { return ...; }'.
        if let Expression::Boolean(b) = ungroup(test) {
            if *b {
                self.body(then_block);
            } else if let Some(stmt) = otherwise {
                self.statement(stmt);
            }
            return;
        }
        let condition = self.expr(test);
        let yes = self.reserve();
        let no = self.reserve();
        self.end(Terminator::Branch { condition, yes, no }, test.span);
        self.current = Some(yes);
        self.body(then_block);
        // Reuse the false target as the join if there is no else clause.
        let join = self.current.map(|_| {
            let target = if otherwise.is_some() {
                self.reserve()
            } else {
                no
            };
            self.jump(target, then_block.span);
            target
        });
        self.current = Some(no);
        if let Some(stmt) = otherwise {
            self.statement(stmt);
            if let Some(target) = join {
                if self.current.is_some() {
                    self.jump(target, stmt.span);
                }
                self.current = Some(target);
            }
        }
    }

    fn while_loop(
        &mut self,
        test: &Expr,
        body: &Block,
        contract: Option<&verum_ast::LoopContract>,
    ) {
        let contract = contract.filter(|_| self.verify);
        if contract.is_none() && matches!(ungroup(test), Expression::Boolean(false)) {
            return;
        }
        let preheader = (self.current.unwrap().0, self.instructions.len());
        let from = self.writes.len();
        let header = self.reserve();
        self.jump(header, test.span);
        self.current = Some(header);
        let exit = if matches!(ungroup(test), Expression::Boolean(true)) {
            None
        } else {
            let condition = self.expr(test);
            let yes = self.reserve();
            let no = self.reserve();
            self.end(Terminator::Branch { condition, yes, no }, test.span);
            self.current = Some(yes);
            Some(no)
        };
        if contract.is_some() {
            self.point(Event::LoopBody, test.span);
        }
        self.body(body);
        if let Some(c) = contract {
            let mut writes = self.writes[from..].to_vec();
            writes.sort_by_key(|s| s.0);
            writes.dedup();
            self.points.entry(preheader).or_default().push(Point {
                event: Event::LoopStart(Box::new(c.clone()), writes),
                span: test.span,
                scope: self.scope.clone(),
            });
            if self.current.is_some() {
                self.point(Event::BackEdge, body.span);
            }
        }
        if self.current.is_some() {
            self.jump(header, body.span);
        }
        self.current = exit;
        if contract.is_some() && exit.is_some() {
            self.point(Event::LoopExit, test.span);
        }
    }

    fn expr(&mut self, expr: &Expr) -> Slot {
        use Expression::*;
        let ty = self.instance.ty(self.typed.expression_types[&expr.span]);
        let (operation, span) = match &expr.value {
            Name(_) | Applied(..) | Call { .. }
                if self.typed.resolved.constructors.contains_key(&expr.span) =>
            {
                let tag = self.typed.projections[&expr.span];
                let layout = self.layout(ty);
                let (size, range) = (layout.arity(), layout.variants[tag].fields.clone());
                let mut parts = vec![(
                    0,
                    self.temp(
                        Type::I32,
                        Operation::Constant(Value::Int(tag as i128)),
                        expr.span,
                    ),
                )];
                if let Call { args, .. } = &expr.value {
                    for (idx, x) in range.zip(args) {
                        parts.push((idx, self.expr(x)));
                    }
                }
                (
                    Operation::Pack {
                        size,
                        array: false,
                        parts,
                    },
                    expr.span,
                )
            }
            Name(_) | Applied(..) => return self.local(expr.span),
            Record { fields, .. } => {
                let parts = fields
                    .iter()
                    .map(|(name, x)| (self.typed.projections[&name.span], self.expr(x)))
                    .collect();
                (
                    Operation::Pack {
                        size: fields.len(),
                        array: false,
                        parts,
                    },
                    expr.span,
                )
            }
            Array(items) => {
                let parts = items
                    .iter()
                    .enumerate()
                    .map(|(i, x)| (i, self.expr(x)))
                    .collect();
                (
                    Operation::Pack {
                        size: items.len(),
                        array: true,
                        parts,
                    },
                    expr.span,
                )
            }
            Match(subject, arms) => return self.match_value(subject, arms, ty, expr.span),
            Field(base, _) | Index(base, _) => {
                let src = self.expr(base);
                let (at, span) = self.projection(expr, src);
                (Operation::Read(src, at), span)
            }
            Group(inner) => return self.expr(inner),
            Integer(raw) => (
                Operation::Constant(Value::Int(magnitude(raw).unwrap())),
                expr.span,
            ),
            Float(raw) => {
                let digits = raw.replace('_', "");
                let value = match ty {
                    Type::F32 => Value::F32(digits.parse().unwrap()),
                    Type::F64 => Value::F64(digits.parse().unwrap()),
                    _ => unreachable!("checked float"),
                };
                (Operation::Constant(value), expr.span)
            }
            String(text) => (
                Operation::Constant(Value::String(text.as_str().into())),
                expr.span,
            ),
            Boolean(b) => (Operation::Constant(Value::Bool(*b)), expr.span),
            Unary { op, operand } => {
                // The positive magnitude of a signed minimum cannot inhabit its slot.
                if op.value == UnaryOp::Negate
                    && let Integer(raw) = ungroup(operand)
                {
                    (
                        Operation::Constant(Value::Int(-magnitude(raw).unwrap())),
                        expr.span,
                    )
                } else {
                    (Operation::Unary(op.value, self.expr(operand)), op.span)
                }
            }
            Binary { left, op, right } => {
                let lhs = self.expr(left);
                if matches!(op.value, BinaryOp::And | BinaryOp::Or) {
                    return self.short_circuit(lhs, op.value, right, op.span);
                }
                let rhs = self.expr(right);
                (Operation::Binary(op.value, lhs, rhs), op.span)
            }
            Call { .. } if matches!(self.typed.resolved.calls[&expr.span],Callee::Builtin(op) if Callee::builtin_name(op)=="refl") => {
                (Operation::Constant(Value::Unit), expr.span)
            }
            Call { args, .. } => {
                let target = match self.typed.resolved.calls[&expr.span] {
                    c @ (Callee::Builtin(_) | Callee::Println) => c,
                    Callee::Function(_) => Callee::Function(self.instance.calls[&expr.span]),
                };
                let args = args.iter().map(|arg| self.expr(arg)).collect();
                (Operation::Call(target, args), expr.span)
            }
        };
        let dst = self.slot(ty, expr.span, None);
        self.emit(dst, operation, span);
        dst
    }

    fn short_circuit(&mut self, lhs: Slot, op: BinaryOp, right: &Expr, span: Span) -> Slot {
        let result = self.slot(Type::Bool, span, None);
        self.emit(result, Operation::Copy(lhs), span);
        let rhs = self.reserve();
        let join = self.reserve();
        let (yes, no) = if op == BinaryOp::And {
            (rhs, join)
        } else {
            (join, rhs)
        };
        self.end(
            Terminator::Branch {
                condition: lhs,
                yes,
                no,
            },
            span,
        );
        self.current = Some(rhs);
        let value = self.expr(right);
        self.emit(result, Operation::Copy(value), right.span);
        self.jump(join, right.span);
        self.current = Some(join);
        result
    }
}

fn ungroup(mut expr: &Expr) -> &Expression {
    while let Expression::Group(inner) = &expr.value {
        expr = inner;
    }
    &expr.value
}
