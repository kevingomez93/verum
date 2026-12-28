use super::*;

impl Generator<'_> {
    pub(super) fn operation(
        &mut self,
        slots: &[Symbol],
        op: &Op,
        ty: Type,
        span: Span,
    ) -> Result<Symbol> {
        let get = |s: Slot| slots[s.0].scalar(span);
        let term = match *op {
            Op::Constant(Value::Int(n)) => self.vcs.graph.integer(n, Sort::machine(ty).unwrap()),
            Op::Constant(Value::String(_)) => return Ok(Symbol::OpaqueText),
            Op::Call(Callee::Builtin(op), _) if !Callee::builtin_name(op).starts_with("gc_") => {
                if ty == Type::String {
                    return Ok(Symbol::OpaqueText);
                }
                return self.input(Callee::builtin_name(op), ty, span);
            }
            Op::Constant(Value::Bool(b)) => self.vcs.graph.boolean(b),
            Op::Copy(s) => return Ok(slots[s.0].clone()),
            Op::Call(Callee::Println, _) => return Ok(Symbol::Unit),
            Op::Unary(U::Positive, s) => get(s)?,
            Op::Unary(U::Not, s) => self.vcs.graph.not(get(s)?),
            Op::Unary(U::Negate, s) => {
                let x = get(s)?;
                let zero = self.vcs.graph.integer(0, x.sort);
                self.arithmetic(B::Subtract, zero, x, span)
            }
            Op::Binary(b, a, c) => self.arithmetic(b, get(a)?, get(c)?, span),
            Op::Pack {
                size,
                array: true,
                ref parts,
            } if (1..=256).contains(&size) => {
                let mut elements = vec![];
                for (i, s) in parts {
                    debug_assert_eq!(elements.len(), *i);
                    elements.push(get(*s)?);
                }
                return Ok(Symbol::Array(elements.into()));
            }
            Op::Read(a, Projection::Index { slot, len })
            | Op::Write(a, Projection::Index { slot, len }, _) => {
                let Symbol::Array(values) = &slots[a.0] else {
                    return Err(unsupported(span, "expected a flat array"));
                };
                let index = get(slot)?;
                // Every index is i32 and small array lengths fit in i32.
                let zero = self.vcs.graph.integer(0, index.sort);
                let n = self.vcs.graph.integer(len as i128, index.sort);
                let low = self.vcs.graph.binary(B::GreaterEqual, index, zero);
                let high = self.vcs.graph.binary(B::Less, index, n);
                let goal = self.vcs.graph.binary(B::And, low, high);
                self.require(span, "array bounds", goal, [("index", index)]);
                let Some(&first) = values.first() else {
                    return Err(unsupported(span, "empty array"));
                };
                let mut selected = first;
                let mut updated = vec![];
                for (i, &v) in values.iter().enumerate() {
                    let k = self.vcs.graph.integer(i as i128, index.sort);
                    let equal = self.vcs.graph.binary(B::Equal, index, k);
                    if let Op::Write(_, _, src) = *op {
                        updated.push(
                            self.vcs
                                .graph
                                .push(v.sort, Node::Select(equal, get(src)?, v)),
                        );
                    } else {
                        selected = self
                            .vcs
                            .graph
                            .push(v.sort, Node::Select(equal, v, selected));
                    }
                }
                if !updated.is_empty() {
                    return Ok(Symbol::Array(updated.into()));
                }
                selected
            }
            _ => {
                return Err(unsupported(
                    span,
                    "operation outside the integer, boolean and flat array fragment",
                ));
            }
        };
        Ok(Symbol::Scalar(term))
    }

    fn arithmetic(&mut self, b: B, x: Term, y: Term, span: Span) -> Term {
        let g = &mut self.vcs.graph;
        let Sort::Bits(w, signed) = x.sort else {
            return g.binary(b, x, y);
        };
        match b {
            B::Add | B::Subtract | B::Multiply => {
                // Test representability by projecting and extending back.
                let wide = if b == B::Multiply { 2 * w } else { w + 1 };
                let a = g.widen(x, wide, signed);
                let c = g.widen(y, wide, signed);
                let exact = g.binary(b, a, c);
                let result = g.push(x.sort, Node::Low(exact));
                let restored = g.widen(result, wide, signed);
                let fits = g.binary(B::Equal, exact, restored);
                self.require(span, "integer overflow", fits, [("left", x), ("right", y)]);
                result
            }
            B::Divide | B::Remainder => {
                let zero = g.integer(0, y.sort);
                let nonzero = g.binary(B::NotEqual, y, zero);
                self.require(span, "division by zero", nonzero, [("divisor", y)]);
                if signed {
                    let g = &mut self.vcs.graph;
                    let min = g.integer(-(1i128 << (w - 1)), x.sort);
                    let minus = g.integer(-1, y.sort);
                    let a = g.binary(B::NotEqual, x, min);
                    let c = g.binary(B::NotEqual, y, minus);
                    let safe = g.binary(B::Or, a, c);
                    self.require(
                        span,
                        "signed division overflow",
                        safe,
                        [("left", x), ("right", y)],
                    );
                }
                self.vcs.graph.binary(b, x, y)
            }
            _ => g.binary(b, x, y),
        }
    }
}
