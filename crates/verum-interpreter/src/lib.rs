//! Reference execution of typed Verum MIR. No frontend or native backend calls.

mod arithmetic;

use std::{
    borrow::Cow,
    io::{self, Write},
};

use verum_diagnostics::{Diagnostic, Span};
use verum_mir::{
    BlockId, Callee, Function, Operation, Program, Projection, Slot, Terminator, Value,
};

pub const MAX_FRAMES: usize = 4096;

fn diagnostic(
    span: Span,
    code: &'static str,
    message: impl Into<Cow<'static, str>>,
    help: &'static str,
) -> Diagnostic {
    Diagnostic {
        span,
        code,
        message: message.into(),
        help,
    }
}

struct Frame<'a> {
    base: usize,
    function: &'a Function,
    slots: Vec<Option<Value>>,
    block: BlockId,
    next: usize,
    /// Destination in the caller. Only main's initial frame has no caller.
    return_to: Option<Slot>,
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        if self.function.asynchronous {
            verum_runtime::tasks::vr1_async_leave();
        }
    }
}
impl<'a> Frame<'a> {
    fn new(function: &'a Function, return_to: Option<Slot>) -> Self {
        if function.asynchronous {
            verum_runtime::tasks::vr1_async_enter();
        }
        Self {
            base: 0,
            function,
            slots: vec![None; function.locals.len()],
            block: BlockId(0),
            next: 0,
            return_to,
        }
    }

    fn store(&mut self, s: Slot, v: Value, heap: &mut verum_runtime::gc::Heap) {
        if self.function.locals[s.0].ty == verum_mir::Type::Gc {
            let Value::Int(id) = v else { unreachable!() };
            heap.root(self.base + s.0, id as i64);
        }
        self.slots[s.0] = Some(v);
    }
    fn read(&self, slot: Slot) -> &Value {
        self.slots[slot.0]
            .as_ref()
            .expect("MIR reads only initialized slots")
    }

    fn index(&self, at: Projection, span: Span) -> Result<usize, Diagnostic> {
        match at {
            Projection::Field(i) => Ok(i),
            Projection::Index { slot, len } => {
                let Value::Int(n) = self.read(slot) else {
                    unreachable!("i32 index")
                };
                if (0..len as i128).contains(n) {
                    Ok(*n as usize)
                } else {
                    Err(diagnostic(
                        span,
                        "E0306",
                        format!("index {n} outside array of length {len}"),
                        "check the array index",
                    ))
                }
            }
        }
    }
    fn jump(&mut self, target: BlockId) {
        self.block = target;
        self.next = 0;
    }

    fn print(&self, args: &[Slot], out: &mut impl Write) -> io::Result<()> {
        for (i, &slot) in args.iter().enumerate() {
            if i > 0 {
                out.write_all(b" ")?;
            }
            match self.read(slot) {
                Value::Int(n) => write!(out, "{n}")?,
                Value::F32(n) => write!(out, "{n}")?,
                Value::F64(n) => write!(out, "{n}")?,
                Value::Bool(b) => write!(out, "{b}")?,
                Value::String(s) => out.write_all(s.as_bytes())?,
                Value::Unit | Value::Aggregate(_) => unreachable!("Unit is not printable"),
            }
        }
        writeln!(out)
    }
}

/// Start at `main`. Each instruction and each terminator costs one step.
/// Output before a trap is retained. The caller owns and flushes the writer.
pub fn run(
    program: &Program,
    output: &mut impl Write,
    mut max_steps: Option<u64>,
) -> Result<(), Diagnostic> {
    let main = program
        .functions()
        .iter()
        .find(|f| f.name == "main")
        .ok_or_else(|| {
            diagnostic(
                program.span(),
                "E0300",
                "missing entry point",
                "define fn main() to run this file",
            )
        })?;
    let gc_error = |span, msg: &'static str| {
        diagnostic(span, "E0307", msg, "check managed edges and heap limits")
    };
    let mut heap = verum_runtime::gc::Heap::default();
    let mut stack = vec![Frame::new(main, None)];
    heap.enter(main.locals.len())
        .map_err(|msg| gc_error(main.span, msg))?;

    loop {
        let depth = stack.len();
        let frame = stack.last_mut().unwrap();
        let block = &frame.function.blocks[frame.block.0];
        let instruction = block.instructions.get(frame.next);
        if let Some(remaining) = &mut max_steps {
            if *remaining == 0 {
                let span = instruction.map_or(block.end_span, |inst| inst.span);
                return Err(diagnostic(
                    span,
                    "E0304",
                    "interpreter step limit reached",
                    "check for nontermination or increase --max-steps",
                ));
            }
            *remaining -= 1;
        }

        if let Some(inst) = instruction {
            // A suspended caller resumes immediately after the call.
            frame.next += 1;
            let dst = inst.destination;
            let result = match &inst.operation {
                Operation::Pack { size, parts, .. } => {
                    let mut values = vec![Value::Unit; *size];
                    for &(i, s) in parts {
                        values[i] = frame.read(s).clone();
                    }
                    Value::Aggregate(values)
                }
                Operation::Read(src, at) => {
                    let i = frame.index(*at, inst.span)?;
                    let Value::Aggregate(items) = frame.read(*src) else {
                        unreachable!("checked value")
                    };
                    items[i].clone()
                }
                Operation::Write(src, at, value) => {
                    let i = frame.index(*at, inst.span)?;
                    let replacement = frame.read(*value).clone();
                    let Some(Value::Aggregate(items)) = &mut frame.slots[src.0] else {
                        unreachable!("checked update")
                    };
                    items[i] = replacement;
                    continue;
                }
                Operation::Constant(value) => value.clone(),
                Operation::Copy(src) => frame.read(*src).clone(),
                Operation::Unary(op, src) => {
                    let ty = frame.function.locals[src.0].ty;
                    arithmetic::unary(*op, ty, frame.read(*src), inst.span)?
                }
                Operation::Binary(op, a, b) => {
                    let ty = frame.function.locals[a.0].ty;
                    arithmetic::binary(*op, ty, frame.read(*a), frame.read(*b), inst.span)?
                }
                Operation::Call(Callee::Builtin(op), args) => {
                    let name = Callee::builtin_name(*op);
                    if !name.starts_with("gc_") {
                        use verum_runtime::standard::{Output, apply};
                        let mut strings = ["", ""];
                        let mut n = 0;
                        for (i, &s) in args.iter().enumerate() {
                            match frame.read(s) {
                                Value::Int(v) => n = *v as i64,
                                Value::Bool(v) => n = i64::from(*v),
                                Value::String(v) => strings[i] = v,
                                _ => unreachable!(),
                            }
                        }
                        if name == "key_string" && matches!(frame.read(args[0]), Value::String(_)) {
                            frame.read(args[0]).clone()
                        } else {
                            match apply(name, strings[0], strings[1], n) {
                                Output::Text(t) => Value::String(t.into()),
                                Output::Number(v)
                                    if frame.function.locals[dst.0].ty == verum_mir::Type::Bool =>
                                {
                                    Value::Bool(v != 0)
                                }
                                Output::Number(v) => Value::Int(v.into()),
                            }
                        }
                    } else {
                        let mut values = [0i64; 2];
                        for (v, &s) in values.iter_mut().zip(args) {
                            let Value::Int(i) = frame.read(s) else {
                                unreachable!()
                            };
                            *v = *i as i64;
                        }
                        let result = heap
                            .apply(*op as u32, values[0], values[1])
                            .map_err(|msg| gc_error(inst.span, msg))?;
                        if frame.function.locals[dst.0].ty == verum_mir::Type::Unit {
                            Value::Unit
                        } else {
                            Value::Int(result.into())
                        }
                    }
                }
                Operation::Call(Callee::Println, args) => {
                    frame.print(args, output).map_err(|err| {
                        diagnostic(
                            inst.span,
                            "E0305",
                            format!("output failed: {err}"),
                            "check the output destination",
                        )
                    })?;
                    Value::Unit
                }
                Operation::Call(Callee::Function(id), args) => {
                    if depth >= MAX_FRAMES {
                        return Err(diagnostic(
                            inst.span,
                            "E0303",
                            "interpreter call depth exceeded",
                            "check the recursion base case or use a loop",
                        ));
                    }
                    let mut callee = Frame::new(&program.functions()[*id], Some(dst));
                    callee.base = heap
                        .enter(callee.slots.len())
                        .map_err(|msg| gc_error(inst.span, msg))?;
                    for (i, &arg) in args.iter().enumerate() {
                        callee.store(Slot(i), frame.read(arg).clone(), &mut heap);
                    }
                    stack.push(callee);
                    continue;
                }
            };
            frame.store(dst, result, &mut heap);
            continue;
        }

        match block.end {
            Terminator::Jump(to) => frame.jump(to),
            Terminator::Branch { condition, yes, no } => {
                let Value::Bool(test) = frame.read(condition) else {
                    unreachable!("boolean branch")
                };
                frame.jump(if *test { yes } else { no });
            }
            Terminator::Return(slot) => {
                let Some(dst) = frame.return_to else {
                    return Ok(());
                };
                let value = slot.map_or(Value::Unit, |s| frame.read(s).clone());
                heap.leave(frame.base);
                stack.pop();
                stack.last_mut().unwrap().store(dst, value, &mut heap);
            }
        }
    }
}
