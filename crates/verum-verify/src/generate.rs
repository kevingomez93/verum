//! Each function is checked for arbitrary inputs satisfying its domain.
//! A contracted call uses its summary after checking its inputs. Every body
//! must independently establish its summary. Unspecified calls are inlined.
use super::{
    Conditions, Obligation, Result,
    logic::{Context, Node, Sort, Term},
    unsupported,
};
use std::{collections::BTreeMap, sync::Arc};
use verum_ast::Function;
use verum_diagnostics::Span;
use verum_mir::{
    self as mir, BinaryOp as B, Callee, Operation as Op, Projection, Slot, Terminator, Type,
    UnaryOp as U, Value,
};
use verum_types::TypedProgram;

#[derive(Clone)]
enum Symbol {
    OpaqueText,
    Scalar(Term),
    Array(Arc<[Term]>),
    Unit,
    Empty,
}
impl Symbol {
    fn scalar(&self, span: Span) -> Result<Term> {
        match self {
            Self::Scalar(t) => Ok(*t),
            _ => Err(unsupported(span, "expected a scalar value")),
        }
    }
}

#[derive(Clone)]
struct Frame {
    ghosts: BTreeMap<Span, Term>,
    loops: Vec<contracts::Active>,
    rank: Option<Term>,
    function: usize,
    block: usize,
    pc: usize,
    visited: Vec<usize>,
    slots: Vec<Symbol>,
}

impl Frame {
    fn jump(&mut self, to: usize, span: Span) -> Result<()> {
        if self.visited.contains(&to) {
            return Err(unsupported(span, "cyclic control flow"));
        }
        self.visited.push(to);
        self.block = to;
        self.pc = 0;
        Ok(())
    }
    fn env<'a>(&self, f: &'a Function) -> Vec<(&'a str, Term)> {
        f.params
            .iter()
            .zip(&self.slots)
            .filter_map(|(p, v)| match v {
                Symbol::Scalar(t) => Some((p.value.name.value.as_str(), *t)),
                _ => None,
            })
            .collect()
    }
}

struct Generator<'a> {
    typed: &'a TypedProgram<'a>,
    mir: &'a mir::Program,
    vcs: Conditions,
    guard: Term,
}

pub fn generate(typed: &TypedProgram<'_>) -> Result<(mir::Program, Vec<Conditions>)> {
    let src = typed.resolved.program;
    if typed
        .expression_types
        .values()
        .chain(&typed.local_types)
        .any(|t| matches!(t, Type::Fin(_) | Type::Equal(..)))
    {
        return Err(unsupported(src.span, "indexed proof terms in SMT scope"));
    }
    for f in &src.functions {
        if f.value
            .body
            .value
            .iter()
            .map(super::policy::count)
            .sum::<usize>()
            > 1024
        {
            return Err(unsupported(f.span, "proof checkpoint limit"));
        }
        if f.value.asynchronous {
            return Err(unsupported(
                f.span,
                "asynchronous execution in verified scope",
            ));
        }
        if !f.value.generics.is_empty() {
            return Err(unsupported(f.span, "generic functions in verified scope"));
        }
        if !f.value.ensures.is_empty()
            && f.value
                .params
                .iter()
                .any(|p| p.value.name.value == "result")
        {
            return Err(unsupported(
                f.span,
                "parameter shadows the postcondition name 'result'",
            ));
        }
    }
    // Check the predicates even if their aliases are never used.
    for alias in &src.refinements {
        let ty = typed.resolved.aliases[&alias.name.value].1;
        let mut graph = super::logic::Graph::default();
        let input = graph.push(Sort::machine(ty).unwrap(), Node::Input);
        graph.predicate(&alias.predicate, &[("self", input)], Context::default())?;
    }
    let mut mir = mir::lower_for_verification(typed);
    super::policy::validate(typed, &mir)?;
    let mut all = vec![];
    for (id, f) in mir.functions().iter().enumerate() {
        let mut vcs = Conditions::default();
        let guard = vcs.graph.boolean(true);
        let mut g = Generator {
            typed,
            mir: &mir,
            vcs,
            guard,
        };
        let mut args = vec![];
        for (p, l) in src.functions[id].value.params.iter().zip(&f.locals) {
            let name = &p.value.name.value;
            args.push(g.input(name, l.ty, l.span)?);
        }
        let frame = g.enter(id, args, f.span, f.name == "main")?;
        g.walk(frame)?;
        if g.vcs.obligations.len() > 1024 || g.vcs.graph.0.len() > 32768 {
            return Err(unsupported(f.span, "symbolic execution limit"));
        }
        all.push(g.vcs);
    }
    mir.erase_proofs()
        .map_err(|s| unsupported(s, "executable call to proof function"))?;
    Ok((mir, all))
}

impl Generator<'_> {
    fn input(&mut self, name: &str, ty: Type, span: Span) -> Result<Symbol> {
        let (n, element) = if let Type::Aggregate(i) = ty {
            let layout = &self.mir.layouts()[i];
            let n = layout
                .length
                .ok_or_else(|| unsupported(span, "non-array aggregate"))?;
            (Some(n), layout.args[0])
        } else {
            (None, ty)
        };
        let sort = Sort::machine(element)
            .ok_or_else(|| unsupported(span, "expected bool or integer input"))?;
        if !(1..=256).contains(&n.unwrap_or(1)) || self.vcs.inputs.len() + n.unwrap_or(1) > 512 {
            return Err(unsupported(span, "input size limit"));
        }
        let mut terms = vec![];
        for i in 0..n.unwrap_or(1) {
            let t = self.vcs.graph.push(sort, Node::Input);
            let label = if n.is_some() {
                format!("{name}[{i}]")
            } else {
                name.to_string()
            };
            self.vcs.inputs.push((label, t));
            terms.push(t);
        }
        Ok(if n.is_some() {
            Symbol::Array(terms.into())
        } else {
            Symbol::Scalar(terms[0])
        })
    }

    fn require<'a>(
        &mut self,
        span: Span,
        kind: &'static str,
        goal: Term,
        witnesses: impl IntoIterator<Item = (&'a str, Term)>,
    ) {
        self.vcs.obligations.push(Obligation {
            span,
            kind,
            guard: self.guard,
            input_count: self.vcs.inputs.len(),
            goal,
            witnesses: witnesses
                .into_iter()
                .map(|(name, t)| (name.to_string(), t))
                .collect(),
        });
        // Subsequent goals are conditional on passing earlier checks. All
        // earlier goals remain mandatory, including the ones used here.
        self.guard = self.vcs.graph.binary(B::And, self.guard, goal);
    }

    fn refinement(&mut self, index: usize, value: &Symbol, span: Span, prove: bool) -> Result<()> {
        let alias = &self.typed.resolved.program.refinements[index];
        let x = value.scalar(span)?;
        let goal =
            self.vcs
                .graph
                .predicate(&alias.predicate, &[("self", x)], Context::default())?;
        if prove {
            self.require(span, "refinement", goal, [("value", x)]);
        } else {
            self.guard = self.vcs.graph.binary(B::And, self.guard, goal);
        }
        Ok(())
    }

    fn enter(
        &mut self,
        id: usize,
        mut args: Vec<Symbol>,
        span: Span,
        prove: bool,
    ) -> Result<Frame> {
        let f = &self.mir.functions()[id];
        if f.locals.len() > 2048 {
            return Err(unsupported(f.span, "function size limit"));
        }
        for (i, v) in args.iter().enumerate() {
            let binding = f.locals[i].binding.unwrap();
            if let Some(index) = self.typed.resolved.locals[binding.0].refinement {
                self.refinement(index, v, span, prove)?;
            }
        }
        args.resize(f.locals.len(), Symbol::Empty);
        let mut frame = Frame {
            ghosts: BTreeMap::new(),
            loops: vec![],
            rank: None,
            function: id,
            slots: args,
            block: 0,
            pc: 0,
            visited: vec![0],
        };
        let source = &self.typed.resolved.program.functions[id].value;
        let env = frame.env(source);
        for e in &source.requires {
            let goal = self.vcs.graph.predicate(
                e,
                &env,
                Context {
                    typed: Some(self.typed),
                    old: Some(&env),
                },
            )?;
            if prove {
                self.require(span, "precondition", goal, env.iter().copied());
            } else {
                self.guard = self.vcs.graph.binary(B::And, self.guard, goal);
            }
        }
        if let Some(rank) = &source.decreases {
            let value = self.vcs.graph.spec(
                rank,
                &env,
                Context {
                    typed: Some(self.typed),
                    old: Some(&env),
                },
            )?;
            self.nonnegative(value, rank.span)?;
            frame.rank = Some(value);
        }
        Ok(frame)
    }

    fn finish(&mut self, frame: &Frame, value: &Symbol, span: Span) -> Result<()> {
        let f = &self.typed.resolved.program.functions[frame.function].value;
        let mut env = frame.env(f);
        let old = env.clone();
        let mut witness = None;
        if let Symbol::Scalar(t) = value {
            env.push(("result", *t));
            witness = Some(("result", *t));
        }
        if f.module.is_empty()
            && let Some(ty) = &f.result
            && let Some(&(index, _)) = self.typed.resolved.aliases.get(&ty.value)
        {
            self.refinement(index, value, span, true)?;
        }
        for e in &f.ensures {
            let goal = self.vcs.graph.predicate(
                e,
                &env,
                Context {
                    typed: Some(self.typed),
                    old: Some(&old),
                },
            )?;
            self.require(e.span, "postcondition", goal, witness);
        }
        Ok(())
    }

    fn walk(&mut self, first: Frame) -> Result<()> {
        let mut pending = vec![(self.guard, vec![first])];
        let mut steps = 0;
        while let Some((path, mut stack)) = pending.pop() {
            self.guard = path;
            while !stack.is_empty() {
                let depth = stack.len();
                let frame = stack.last_mut().unwrap();
                steps += 1;
                let f = &self.mir.functions()[frame.function];
                if steps > 16384
                    || self.vcs.graph.0.len() > 32768
                    || self.vcs.obligations.len() > 1024
                    || pending.len() > 64
                    || depth > 32
                {
                    return Err(unsupported(f.span, "symbolic execution limit"));
                }
                if let Some(points) = f.points.get(&(frame.block, frame.pc)) {
                    let mut cut = false;
                    for (idx, point) in points.iter().enumerate() {
                        if self.vcs.obligations.len() >= 1024 || self.vcs.graph.0.len() >= 32768 {
                            return Err(unsupported(point.span, "symbolic execution limit"));
                        }
                        if self.event(frame, idx, point)? {
                            cut = true;
                            break;
                        }
                    }
                    if cut {
                        break;
                    }
                }
                let block = &f.blocks[frame.block];
                if let Some(ins) = block.instructions.get(frame.pc) {
                    frame.pc += 1;
                    let span = ins.span;
                    if let Op::Call(Callee::Function(id), slots) = &ins.operation {
                        let args = slots.iter().map(|s| frame.slots[s.0].clone()).collect();
                        let callee = self.enter(*id, args, span, true)?;
                        if frame.function == *id {
                            self.decrease(callee.rank.unwrap(), frame.rank.unwrap(), span)?;
                        }
                        if self.typed.resolved.program.functions[*id]
                            .value
                            .ensures
                            .is_empty()
                        {
                            stack.push(callee);
                        } else {
                            frame.slots[ins.destination.0] = self.summary(&callee, span)?;
                        }
                        continue;
                    }
                    let dst = &f.locals[ins.destination.0];
                    let value = self.operation(&frame.slots, &ins.operation, dst.ty, span)?;
                    if let Some(binding) = dst.binding
                        && let Some(index) = self.typed.resolved.locals[binding.0].refinement
                    {
                        self.refinement(index, &value, span, true)?;
                    }
                    frame.slots[ins.destination.0] = value;
                    continue;
                }
                let span = block.end_span;
                match block.end {
                    Terminator::Jump(to) => frame.jump(to.0, span)?,
                    Terminator::Branch { condition, yes, no } => {
                        let test = frame.slots[condition.0].scalar(span)?;
                        let mut other = stack.clone();
                        other.last_mut().unwrap().jump(no.0, span)?;
                        let neg = self.vcs.graph.not(test);
                        pending.push((self.vcs.graph.binary(B::And, self.guard, neg), other));
                        stack.last_mut().unwrap().jump(yes.0, span)?;
                        self.guard = self.vcs.graph.binary(B::And, self.guard, test);
                    }
                    Terminator::Return(slot) => {
                        let value = slot.map_or(Symbol::Unit, |s| frame.slots[s.0].clone());
                        self.finish(frame, &value, span)?;
                        stack.pop();
                        if let Some(parent) = stack.last_mut() {
                            let call = &self.mir.functions()[parent.function].blocks[parent.block]
                                .instructions[parent.pc - 1];
                            // Lowering always places call results in temporaries.
                            parent.slots[call.destination.0] = value;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
mod contracts;
mod operations;
