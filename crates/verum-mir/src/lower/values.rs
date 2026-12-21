use super::*;
use verum_ast::{Arm, Node};

impl Builder<'_> {
    pub(super) fn layout(&self, ty: Type) -> &Layout {
        let Type::Aggregate(id) = ty else {
            unreachable!("checked aggregate")
        };
        &self.typed.layouts[id]
    }

    pub(super) fn temp(&mut self, ty: Type, operation: Operation, span: Span) -> Slot {
        let slot = self.slot(ty, span, None);
        self.emit(slot, operation, span);
        slot
    }

    pub(super) fn projection(&mut self, e: &Expr, src: Slot) -> (Projection, Span) {
        match &e.value {
            Expression::Field(_, name) => (
                Projection::Field(self.typed.projections[&e.span]),
                name.span,
            ),
            Expression::Index(_, i) => {
                let len = self.layout(self.locals[src.0].ty).length.unwrap();
                (
                    Projection::Index {
                        slot: self.expr(i),
                        len,
                    },
                    i.span,
                )
            }
            _ => unreachable!("checked projection"),
        }
    }

    // Evaluate each index exactly once and check it before the RHS. Write
    // nested copies back from the innermost field to the mutable root.
    pub(super) fn update(&mut self, target: &Expr, op: &Node<AssignOp>, value: &Expr) {
        let mut path = vec![];
        let mut x = target;
        while let Expression::Field(base, _) | Expression::Index(base, _) = &x.value {
            path.push(x);
            x = base;
        }
        let mut dst = self.local(x.span);
        let mut parents = vec![];
        for e in path.into_iter().rev() {
            let (at, span) = self.projection(e, dst);
            let ty = self.instance.ty(self.typed.expression_types[&e.span]);
            parents.push((dst, at, span));
            dst = self.temp(ty, Operation::Read(dst, at), span);
        }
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
        for (parent, at, span) in parents.into_iter().rev() {
            self.emit(parent, Operation::Write(parent, at, dst), span);
            dst = parent;
        }
    }

    pub(super) fn match_value(&mut self, x: &Expr, arms: &[Arm], ty: Type, span: Span) -> Slot {
        let subject = self.expr(x);
        let outer = self.scope.clone();
        let boolean = self.locals[subject.0].ty == Type::Bool;
        let tag = if boolean {
            subject
        } else {
            self.temp(
                Type::I32,
                Operation::Read(subject, Projection::Field(0)),
                x.span,
            )
        };
        let result = self.slot(ty, span, None);
        let join = self.reserve();
        for (i, a) in arms.iter().enumerate() {
            // Exhaustiveness makes the last alternative unconditional.
            let next = if i + 1 < arms.len() {
                let loc = a.pattern.span;
                let index = self.typed.projections[&loc];
                let value = if boolean {
                    Value::Bool(index == 1)
                } else {
                    Value::Int(index as i128)
                };
                let expected = self.temp(self.locals[tag.0].ty, Operation::Constant(value), loc);
                let condition = self.temp(
                    Type::Bool,
                    Operation::Binary(BinaryOp::Equal, tag, expected),
                    loc,
                );
                let yes = self.reserve();
                let no = self.reserve();
                self.end(Terminator::Branch { condition, yes, no }, loc);
                self.current = Some(yes);
                Some(no)
            } else {
                None
            };
            for n in &a.bindings {
                if n.value != "_" {
                    let slot = self.bind(n);
                    let field = self.typed.projections[&n.span];
                    self.emit(
                        slot,
                        Operation::Read(subject, Projection::Field(field)),
                        n.span,
                    );
                }
            }
            let value = self.expr(&a.body);
            self.emit(result, Operation::Copy(value), a.body.span);
            self.jump(join, a.body.span);
            self.scope.clone_from(&outer);
            self.current = next;
        }
        self.current = Some(join);
        result
    }
}
