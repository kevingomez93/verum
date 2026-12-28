use std::fmt::{self, Display, Formatter};

use super::*;

impl Display for Slot {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "%{}", self.0)
    }
}

impl Display for Program {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for (i, l) in self.concrete_layouts() {
            write!(f, "type A{i} = ")?;
            if let Some(n) = l.length {
                writeln!(f, "[{}; {n}]", l.args[0])?;
                continue;
            }
            write!(f, "{}", l.name)?;
            if !l.args.is_empty() {
                write!(
                    f,
                    "<{}>",
                    l.args
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )?;
            }
            if l.variants.is_empty() {
                writeln!(
                    f,
                    " {{ {} }}",
                    l.fields
                        .iter()
                        .map(|(n, t)| format!("{n}: {t}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )?;
            } else {
                for (tag, v) in l.variants.iter().enumerate() {
                    write!(
                        f,
                        " {tag}:{}({})",
                        v.name,
                        v.fields
                            .clone()
                            .map(|i| l.fields[i].1.to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )?;
                }
                writeln!(f)?;
            }
        }
        for (index, function) in self.functions.iter().enumerate() {
            if index != 0 {
                writeln!(f)?;
            }
            if function.asynchronous {
                write!(f, "async ")?;
            }
            write!(f, "fn {}(", function.name)?;
            for i in 0..function.arity {
                if i != 0 {
                    write!(f, ", ")?;
                }
                write!(f, "%{i}: {}", function.locals[i].ty)?;
            }
            writeln!(f, ") -> {} {{", function.result)?;
            for (i, local) in function.locals.iter().enumerate().skip(function.arity) {
                write!(f, "  %{i}: {}", local.ty)?;
                if let Some(id) = local.binding {
                    write!(f, "  local#{}", id.0)?;
                }
                writeln!(f)?;
            }
            for (i, block) in function.blocks.iter().enumerate() {
                writeln!(f, "  bb{i}:")?;
                for inst in &block.instructions {
                    write!(f, "    {} = ", inst.destination)?;
                    match &inst.operation {
                        op @ (Operation::Pack { .. }
                        | Operation::Read(..)
                        | Operation::Write(..)) => write!(f, "{op:?}")?,
                        Operation::Constant(value) => write!(f, "const {value:?}")?,
                        Operation::Copy(src) => write!(f, "copy {src}")?,
                        Operation::Unary(op, src) => write!(f, "{op:?} {src}")?,
                        Operation::Binary(op, a, b) => write!(f, "{op:?} {a}, {b}")?,
                        Operation::Call(callee, args) => {
                            let name = match callee {
                                Callee::Function(id) => &self.functions[*id].name,
                                Callee::Println => "println",
                                Callee::Builtin(op) => Callee::builtin_name(*op),
                            };
                            write!(f, "call {name}(")?;
                            for (i, arg) in args.iter().enumerate() {
                                if i != 0 {
                                    write!(f, ", ")?;
                                }
                                write!(f, "{arg}")?;
                            }
                            write!(f, ")")?;
                        }
                    }
                    writeln!(f, "  @{:?}", inst.span.range())?;
                }
                match block.end {
                    Terminator::Jump(to) => writeln!(f, "    jump bb{}", to.0)?,
                    Terminator::Branch { condition, yes, no } => {
                        writeln!(f, "    branch {condition}, bb{}, bb{}", yes.0, no.0)?
                    }
                    Terminator::Return(Some(value)) => writeln!(f, "    return {value}")?,
                    Terminator::Return(None) => writeln!(f, "    return")?,
                }
            }
            writeln!(f, "}}")?;
        }
        Ok(())
    }
}
