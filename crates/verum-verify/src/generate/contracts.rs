//! Inductive summaries and proof-only checkpoints. No runtime operations
//! may observe a ghost value, lemma application or havoced symbol.
use super::*;
use mir::{Binding, Event, Point};
use verum_ast::{LoopContract, Specification};

#[derive(Clone)]
pub(super) struct Active {
    origin: (usize, usize, usize),
    before: Vec<(String, Term)>,
    measure: Term,
}

fn visible<'a>(frame: &Frame, point: &'a Point) -> Vec<(&'a str, Term)> {
    point
        .scope
        .iter()
        .filter_map(|(name, b)| {
            let t = match b {
                Binding::Local(slot) => match frame.slots[slot.0] {
                    Symbol::Scalar(t) => t,
                    _ => return None,
                },
                Binding::Ghost(span) => *frame.ghosts.get(span)?,
            };
            Some((name.as_str(), t))
        })
        .collect()
}

fn snapshot(values: &[(String, Term)]) -> Vec<(&str, Term)> {
    values.iter().map(|(name, v)| (name.as_str(), *v)).collect()
}

impl Generator<'_> {
    pub(super) fn nonnegative(&mut self, value: Term, span: Span) -> Result<()> {
        let Sort::Bits(width, signed) = value.sort else {
            return Err(unsupported(span, "decreases requires an integer"));
        };
        let zero = self.vcs.graph.integer(0, Sort::Bits(1, signed));
        let zero = self.vcs.graph.widen(zero, width, signed);
        let goal = self.vcs.graph.binary(B::GreaterEqual, value, zero);
        self.require(span, "nonnegative measure", goal, []);
        Ok(())
    }

    pub(super) fn decrease(&mut self, after: Term, before: Term, span: Span) -> Result<()> {
        if after.sort != before.sort || matches!(after.sort, Sort::Bool) {
            return Err(unsupported(span, "inconsistent decreases expressions"));
        }
        let goal = self.vcs.graph.binary(B::Less, after, before);
        self.require(span, "strict decrease", goal, []);
        Ok(())
    }

    pub(super) fn summary(&mut self, callee: &Frame, span: Span) -> Result<Symbol> {
        let id = callee.function;
        let f = &self.typed.resolved.program.functions[id].value;
        let ty = self.mir.functions()[id].result;
        let mut env = callee.env(f);
        let old = env.clone();
        let result = if ty == Type::Unit {
            Symbol::Unit
        } else {
            let name = format!("{}@{}", f.name.value, span.range().start);
            let result = self.input(&name, ty, span)?;
            if let Symbol::Scalar(x) = result {
                env.push(("result", x));
            }
            if f.module.is_empty()
                && let Some(t) = &f.result
                && let Some(&(index, _)) = self.typed.resolved.aliases.get(&t.value)
            {
                self.refinement(index, &result, span, false)?;
            }
            result
        };
        for e in &f.ensures {
            let goal = self.vcs.graph.predicate(
                e,
                &env,
                Context {
                    typed: Some(self.typed),
                    old: Some(&old),
                },
            )?;
            self.guard = self.vcs.graph.binary(B::And, self.guard, goal);
        }
        Ok(result)
    }

    // Materializing a mathematical term at a machine type needs an exact
    // round trip, including when the source and target differ in signedness.
    fn materialize(&mut self, x: Term, ty: Type, span: Span) -> Result<Term> {
        let invalid = || unsupported(span, "expected matching scalar types");
        let sort = Sort::machine(ty).ok_or_else(invalid)?;
        if x.sort == sort {
            return Ok(x);
        }
        let (Sort::Bits(a, s), Sort::Bits(b, t)) = (x.sort, sort) else {
            return Err(invalid());
        };
        let w = (a + u32::from(!s)).max(b + u32::from(!t));
        let g = &mut self.vcs.graph;
        let exact = g.widen(x, w, true);
        let narrow = g.push(sort, Node::Low(exact));
        let restored = g.widen(narrow, w, true);
        let fits = g.binary(B::Equal, exact, restored);
        self.require(span, "proof value range", fits, []);
        Ok(narrow)
    }

    fn statement(&mut self, frame: &mut Frame, p: &Point, spec: &Specification) -> Result<()> {
        let functions = &self.typed.resolved.program.functions;
        let f = &functions[frame.function].value;
        let env = visible(frame, p);
        let old = frame
            .loops
            .last()
            .map_or_else(|| frame.env(f), |l| snapshot(&l.before));
        let cx = Context {
            typed: Some(self.typed),
            old: Some(&old),
        };
        match spec {
            Specification::Assert(expr) => {
                let goal = self.vcs.graph.predicate(expr, &env, cx)?;
                self.require(expr.span, "assertion", goal, []);
            }
            Specification::Ghost(name, ty, expr) => {
                if p.scope.contains_key(&name.value) {
                    return Err(unsupported(
                        name.span,
                        "ghost binding would shadow a visible name",
                    ));
                }
                let mut value = self.vcs.graph.spec(expr, &env, cx)?;
                if let Some(ty) = ty {
                    let scalar = Type::scalar(&ty.value).ok_or_else(|| {
                        unsupported(ty.span, "ghost type must be an integer or bool")
                    })?;
                    value = self.materialize(value, scalar, expr.span)?;
                }
                frame.ghosts.insert(name.span, value);
            }
            Specification::Proof(name, args) => {
                let Some((id, lemma)) = functions
                    .iter()
                    .enumerate()
                    .find(|(_, n)| n.value.proof && n.value.name.value == name.value)
                else {
                    return Err(unsupported(name.span, "expected a proof function"));
                };
                if f.proof && id >= frame.function {
                    return Err(unsupported(name.span, "lemmas can use only earlier lemmas"));
                }
                if args.len() != lemma.value.params.len() {
                    return Err(unsupported(name.span, "incorrect lemma argument count"));
                }
                let mut values = vec![];
                for (expr, &ty) in args.iter().zip(&self.typed.resolved.signatures[id].params) {
                    let t = self.vcs.graph.spec(expr, &env, cx)?;
                    values.push(Symbol::Scalar(self.materialize(t, ty, expr.span)?));
                }
                let callee = self.enter(id, values, p.span, true)?;
                self.summary(&callee, p.span)?;
            }
        }
        Ok(())
    }

    fn invariants(
        &mut self,
        frame: &Frame,
        point: &Point,
        c: &LoopContract,
        before: &[(String, Term)],
        kind: Option<&'static str>,
    ) -> Result<()> {
        let env = visible(frame, point);
        let old = snapshot(before);
        for e in &c.invariants {
            let condition = self.vcs.graph.predicate(
                e,
                &env,
                Context {
                    typed: Some(self.typed),
                    old: Some(&old),
                },
            )?;
            if let Some(label) = kind {
                self.require(e.span, label, condition, []);
            } else {
                self.guard = self.vcs.graph.binary(B::And, self.guard, condition);
            }
        }
        Ok(())
    }

    fn measure(
        &mut self,
        frame: &Frame,
        p: &Point,
        c: &LoopContract,
        before: &[(String, Term)],
    ) -> Result<Term> {
        let e = c
            .decreases
            .as_ref()
            .ok_or_else(|| unsupported(p.span, "loop requires decreases"))?;
        self.vcs.graph.spec(
            e,
            &visible(frame, p),
            Context {
                typed: Some(self.typed),
                old: Some(&snapshot(before)),
            },
        )
    }

    // true closes the path at a verified back edge. The loop exit is explored
    // separately from the arbitrary invariant state under the negated test.
    pub(super) fn event(&mut self, frame: &mut Frame, idx: usize, p: &Point) -> Result<bool> {
        match &p.event {
            Event::Spec(spec) => self.statement(frame, p, spec)?,
            Event::LoopStart(c, writes) => {
                let before = visible(frame, p)
                    .into_iter()
                    .map(|(name, t)| (name.to_owned(), t))
                    .collect::<Vec<_>>();
                self.invariants(frame, p, c, &before, Some("invariant initialization"))?;
                let func = &self.mir.functions()[frame.function];
                for slot in writes {
                    // Skip slots declared inside the loop. They have no value
                    // at entry and receive their definitions in the body.
                    if matches!(frame.slots[slot.0], Symbol::Empty) {
                        continue;
                    }
                    let local = &func.locals[slot.0];
                    let name = p
                        .scope
                        .iter()
                        .find_map(|(k, b)| matches!(b,Binding::Local(s) if s==slot).then_some(k))
                        .ok_or_else(|| unsupported(p.span, "write to out-of-scope loop local"))?;
                    let fresh = self.input(
                        &format!("{name}@loop{}", p.span.range().start),
                        local.ty,
                        p.span,
                    )?;
                    if let Some(b) = local.binding
                        && let Some(index) = self.typed.resolved.locals[b.0].refinement
                    {
                        self.refinement(index, &fresh, p.span, false)?;
                    }
                    frame.slots[slot.0] = fresh;
                }
                self.invariants(frame, p, c, &before, None)?;
                let measure = self.measure(frame, p, c, &before)?;
                frame.loops.push(Active {
                    origin: (frame.block, frame.pc, idx),
                    before,
                    measure,
                });
            }
            Event::LoopExit => {
                frame
                    .loops
                    .pop()
                    .ok_or_else(|| unsupported(p.span, "missing loop scope"))?;
            }
            Event::LoopBody | Event::BackEdge => {
                let active = frame
                    .loops
                    .last()
                    .ok_or_else(|| unsupported(p.span, "missing loop scope"))?;
                let (block, pc, i) = active.origin;
                let start = &self.mir.functions()[frame.function].points[&(block, pc)][i];
                let Event::LoopStart(c, _) = &start.event else {
                    unreachable!()
                };
                let span = c.decreases.as_ref().unwrap().span;
                if matches!(p.event, Event::LoopBody) {
                    self.nonnegative(active.measure, span)?;
                } else {
                    self.invariants(
                        frame,
                        start,
                        c,
                        &active.before,
                        Some("invariant preservation"),
                    )?;
                    let next = self.measure(frame, start, c, &active.before)?;
                    self.decrease(next, active.measure, span)?;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
