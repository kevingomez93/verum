//! Typed control-flow graphs produced exclusively from successful static checks.

mod dump;
mod lower;

use std::sync::Arc;

pub use lower::{lower, lower_for_verification};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub enum Binding {
    Local(Slot),
    Ghost(Span),
}

#[derive(Debug)]
pub enum Event {
    Spec(verum_ast::Specification),
    LoopStart(Box<verum_ast::LoopContract>, Vec<Slot>),
    LoopBody,
    BackEdge,
    LoopExit,
}

#[derive(Debug)]
pub struct Point {
    pub event: Event,
    pub span: Span,
    pub scope: BTreeMap<String, Binding>,
}
pub type Points = BTreeMap<(usize, usize), Vec<Point>>;
pub use verum_ast::{BinaryOp, UnaryOp};
use verum_diagnostics::Span;
pub use verum_types::{Callee, Layout, LocalId, Type};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockId(pub usize);

#[derive(Debug)]
pub struct Program {
    span: Span,
    functions: Vec<Function>,
    pub(crate) layouts: Vec<Layout>,
}

impl Program {
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    pub fn layouts(&self) -> &[Layout] {
        &self.layouts
    }
    /// Transitive layouts used by executable code, excluding type templates.
    pub fn concrete_layouts(&self) -> impl Iterator<Item = (usize, &Layout)> {
        let mut pending = Vec::new();
        for f in &self.functions {
            pending.push(f.result);
            pending.extend(f.locals.iter().map(|l| l.ty));
        }
        let mut seen = std::collections::BTreeSet::new();
        while let Some(t) = pending.pop() {
            if let Type::Aggregate(id) = t
                && seen.insert(id)
            {
                let layout = &self.layouts[id];
                pending.extend(layout.args.iter().copied());
                pending.extend(layout.fields.iter().map(|x| x.1));
            }
        }
        seen.into_iter().map(|id| (id, &self.layouts[id]))
    }
    /// Drop verified proof functions and their metadata before execution.
    /// A live call into a removed function is an invalid erasure request.
    pub fn erase_proofs(&mut self) -> Result<(), Span> {
        let mut index = 0;
        let remap = self
            .functions
            .iter()
            .map(|f| {
                if f.proof {
                    None
                } else {
                    index += 1;
                    Some(index - 1)
                }
            })
            .collect::<Vec<_>>();
        for f in &mut self.functions {
            if f.proof {
                continue;
            }
            f.points.clear();
            for i in f.blocks.iter_mut().flat_map(|b| &mut b.instructions) {
                if let Operation::Call(Callee::Function(id), _) = &mut i.operation {
                    *id = remap[*id].ok_or(i.span)?;
                }
            }
        }
        self.functions.retain(|f| !f.proof);
        Ok(())
    }
    pub fn span(&self) -> Span {
        self.span
    }
}

#[derive(Debug)]
pub struct Function {
    pub asynchronous: bool,
    pub proof: bool,
    /// Proof metadata indexed by block and position before an instruction or terminator.
    pub points: Points,
    pub name: String,
    pub span: Span,
    /// Parameters occupy the first `arity` slots in declaration order.
    pub arity: usize,
    pub result: Type,
    pub locals: Vec<Local>,
    /// Execution starts at block zero.
    pub blocks: Vec<BasicBlock>,
}

#[derive(Debug)]
pub struct Local {
    pub ty: Type,
    pub span: Span,
    /// None for compiler temporaries.
    pub binding: Option<LocalId>,
}

#[derive(Debug)]
pub struct BasicBlock {
    pub instructions: Vec<Instruction>,
    pub end: Terminator,
    pub end_span: Span,
}

#[derive(Debug)]
pub struct Instruction {
    pub destination: Slot,
    pub operation: Operation,
    pub span: Span,
}

#[derive(Debug, Clone, Copy)]
pub enum Projection {
    Field(usize),
    Index { slot: Slot, len: usize },
}

#[derive(Debug)]
pub enum Operation {
    Pack {
        size: usize,
        array: bool,
        parts: Vec<(usize, Slot)>,
    },
    Read(Slot, Projection),
    Write(Slot, Projection, Slot),
    Constant(Value),
    Copy(Slot),
    Unary(UnaryOp, Slot),
    /// Integer arithmetic is always checked at the operand width.
    Binary(BinaryOp, Slot, Slot),
    Call(Callee, Vec<Slot>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminator {
    Jump(BlockId),
    Branch {
        condition: Slot,
        yes: BlockId,
        no: BlockId,
    },
    Return(Option<Slot>),
}

/// The slot type determines the width and signedness of an integer.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i128),
    F32(f32),
    F64(f64),
    Bool(bool),
    String(Arc<str>),
    Unit,
    Aggregate(Vec<Value>),
}
