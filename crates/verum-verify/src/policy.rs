//! Check the whole unit before allowing any contract to stand for a body.
use super::{Result, unsupported};
use verum_ast::{Function, Statement as S, Stmt};
use verum_mir::{Callee, Event, Program, Type};
use verum_types::TypedProgram;

pub fn count(stmt: &Stmt) -> usize {
    let block = |b: &verum_ast::Block| b.value.iter().map(count).sum::<usize>();
    match &stmt.value {
        S::Specification(_) => 1,
        S::Block(b) => block(b),
        S::If {
            then_block,
            else_branch,
            ..
        } => block(then_block) + else_branch.as_deref().map_or(0, count),
        S::While { contract, body, .. } => usize::from(contract.is_some()) + block(body),
        _ => 0,
    }
}

pub fn annotated(f: &Function) -> bool {
    f.proof
        || f.pure
        || f.decreases.is_some()
        || !f.requires.is_empty()
        || !f.ensures.is_empty()
        || f.body.value.iter().any(|s| count(s) > 0)
}

pub fn validate(typed: &TypedProgram<'_>, mir: &Program) -> Result<()> {
    let functions = &typed.resolved.program.functions;
    let mut edges = vec![vec![]; functions.len()];
    let mut incoming = vec![0usize; functions.len()];
    for (i, node) in functions.iter().enumerate() {
        let f = &node.value;
        let lowered = &mir.functions()[i];
        if f.proof
            && (!f.module.is_empty()
                || f.name.value == "main"
                || f.ensures.is_empty()
                || lowered.result != Type::Unit
                || f.decreases.is_some()
                || f.body
                    .value
                    .iter()
                    .any(|s| !matches!(s.value, S::Specification(_))))
        {
            return Err(unsupported(
                node.span,
                "a proof function must be a root Unit lemma with ensures and only proof statements",
            ));
        }
        let points = lowered
            .points
            .values()
            .flatten()
            .filter(|p| matches!(p.event, Event::LoopStart(..) | Event::Spec(_)))
            .count();
        if points != f.body.value.iter().map(count).sum::<usize>() {
            return Err(unsupported(
                node.span,
                "proof statement in a statically discarded branch",
            ));
        }
        // Consult resolved calls, including those removed by literal folding.
        for (&span, callee) in &typed.resolved.calls {
            if span.file() != node.span.file() || !node.span.range().contains(&span.range().start) {
                continue;
            }
            let Callee::Function(j) = *callee else {
                if f.pure {
                    return Err(unsupported(span, "I/O in pure function"));
                }
                continue;
            };
            let target = &functions[j].value;
            if target.proof {
                return Err(unsupported(
                    span,
                    "call a lemma with 'proof name(arguments);'",
                ));
            }
            if f.pure && !target.pure {
                return Err(unsupported(
                    span,
                    "pure functions can only call pure functions",
                ));
            }
            if j == i {
                if f.decreases.is_none() || f.ensures.is_empty() {
                    return Err(unsupported(span, "recursion needs ensures and decreases"));
                }
            } else {
                edges[i].push(j);
                incoming[j] += 1;
            }
        }
    }
    let mut ready = (0..incoming.len())
        .filter(|&i| incoming[i] == 0)
        .collect::<Vec<_>>();
    while let Some(i) = ready.pop() {
        for &j in &edges[i] {
            incoming[j] -= 1;
            if incoming[j] == 0 {
                ready.push(j);
            }
        }
    }
    if let Some(i) = incoming.iter().position(|&n| n > 0) {
        return Err(unsupported(
            functions[i].span,
            "mutually recursive contracts",
        ));
    }
    Ok(())
}
