use super::{Emitter, Type, llvm, signed};
use std::fmt::Write;
use verum_diagnostics::Span;
use verum_mir::{BinaryOp, UnaryOp};

impl Emitter {
    pub(super) fn guard(&mut self, invalid: String, code: u32, span: Span) {
        let id = self.id();
        let range = span.range();
        let trap = match span.file().0 {
            0 => format!("vr1_trap(i32 {code}"),
            id => format!("vr1_file_trap(i32 {code}, i32 {id}"),
        };
        writeln!(
            self.body,
            "  br i1 {invalid}, label %trap{id}, label %ok{id}
trap{id}:
  call void @{trap}, i64 {}, i64 {})
  unreachable
ok{id}:",
            range.start, range.end
        )
        .unwrap();
    }

    pub(super) fn unary(&mut self, op: UnaryOp, ty: Type, a: &str, span: Span) -> String {
        match op {
            UnaryOp::Positive => a.to_owned(),
            UnaryOp::Not => self.value(format!("xor i1 {a}, true")),
            UnaryOp::Negate if ty.bounds().is_some() => {
                self.binary(BinaryOp::Subtract, ty, "0", a, span)
            }
            UnaryOp::Negate => self.value(format!("fneg {} {a}", llvm(ty))),
        }
    }

    pub(super) fn binary(
        &mut self,
        op: BinaryOp,
        ty: Type,
        a: &str,
        b: &str,
        span: Span,
    ) -> String {
        use BinaryOp::*;
        let t = llvm(ty);
        if matches!(ty, Type::F32 | Type::F64) {
            let opcode = match op {
                Add => "fadd",
                Subtract => "fsub",
                Multiply => "fmul",
                Divide => "fdiv",
                Less => "fcmp olt",
                LessEqual => "fcmp ole",
                Greater => "fcmp ogt",
                GreaterEqual => "fcmp oge",
                Equal => "fcmp oeq",
                NotEqual => "fcmp une",
                _ => unreachable!("checked float operator"),
            };
            return self.value(format!("{opcode} {t} {a}, {b}"));
        }
        let prefix = if signed(ty) { "s" } else { "u" };
        match op {
            Equal | NotEqual => {
                let pred = if op == Equal { "eq" } else { "ne" };
                if ty == Type::String {
                    let nx = self.value(format!("extractvalue {t} {a}, 1"));
                    let ny = self.value(format!("extractvalue {t} {b}, 1"));
                    let x = self.value(format!("extractvalue {t} {a}, 0"));
                    let y = self.value(format!("extractvalue {t} {b}, 0"));
                    let eq = self.value(format!(
                        "call i32 @vr1_equal(ptr {x},i64 {nx},ptr {y},i64 {ny})"
                    ));
                    self.value(format!("icmp {pred} i32 {eq}, 1"))
                } else {
                    self.value(format!("icmp {pred} {t} {a}, {b}"))
                }
            }
            Less | LessEqual | Greater | GreaterEqual => {
                let pred = match op {
                    Less => "lt",
                    LessEqual => "le",
                    Greater => "gt",
                    _ => "ge",
                };
                self.value(format!("icmp {prefix}{pred} {t} {a}, {b}"))
            }
            Add | Subtract | Multiply => {
                let opcode = match op {
                    Add => "add",
                    Subtract => "sub",
                    _ => "mul",
                };
                let name = format!("@llvm.{prefix}{opcode}.with.overflow.{t}");
                let pair = format!("{{ {t}, i1 }}");
                self.intrinsics
                    .insert(format!("declare {pair} {name}({t}, {t})"));
                let result = self.value(format!("call {pair} {name}({t} {a}, {t} {b})"));
                let overflow = self.value(format!("extractvalue {pair} {result}, 1"));
                self.guard(overflow, 301, span);
                self.value(format!("extractvalue {pair} {result}, 0"))
            }
            Divide | Remainder => {
                // Both bad cases must branch away BEFORE the LLVM instruction.
                let zero = self.value(format!("icmp eq {t} {b}, 0"));
                self.guard(zero, 302, span);
                if signed(ty) {
                    let min = ty.bounds().unwrap().0;
                    let lhs = self.value(format!("icmp eq {t} {a}, {min}"));
                    let rhs = self.value(format!("icmp eq {t} {b}, -1"));
                    let overflow = self.value(format!("and i1 {lhs}, {rhs}"));
                    self.guard(overflow, 301, span);
                }
                let opcode = if op == Divide { "div" } else { "rem" };
                self.value(format!("{prefix}{opcode} {t} {a}, {b}"))
            }
            And | Or => unreachable!("logical operators are MIR branches"),
        }
    }
}
