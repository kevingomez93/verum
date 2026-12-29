//! Typed MIR to LLVM assembly. Identifiers come only from numeric IDs.
//! All source string bytes are escaped before insertion into the module.

mod arithmetic;
mod values;

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    io,
};
use verum_mir::{Function, Program, Slot, Terminator, Type};

const ABI: &str = r#"
declare { ptr, i64 } @vr1_std(ptr,i64,ptr,i64,ptr,i64,i64)
declare i32 @vr1_equal(ptr,i64,ptr,i64)
declare void @vr1_text_enter()
declare void @vr1_text_leave()
declare void @vr1_async_enter()
declare void @vr1_async_leave()
declare i64 @vr1_gc_enter(i64)
declare void @vr1_gc_root(i64, i64)
declare void @vr1_gc_leave(i64)
declare i64 @vr1_gc_op(i32, i64, i64)
declare void @vr1_i64(i64)
declare void @vr1_u64(i64)
declare void @vr1_bool(i32)
declare void @vr1_f32(float)
declare void @vr1_f64(double)
declare void @vr1_bytes(ptr, i64)
declare void @vr1_space()
declare void @vr1_newline()
declare void @vr1_trap(i32, i64, i64) noreturn
declare void @vr1_file_trap(i32, i32, i64, i64) noreturn
"#;

fn llvm(t: Type) -> String {
    use Type::*;
    match t {
        I8 | U8 => "i8",
        I16 | U16 => "i16",
        Fin(_) | I32 | U32 => "i32",
        Gc | I64 | U64 => "i64",
        F32 => "float",
        F64 => "double",
        Equal(..) | Bool | Unit => "i1",
        String => "{ ptr, i64 }",
        Aggregate(id) => return format!("%A{id}"),
        Param(_) => unreachable!("all generic parameters specialized"),
    }
    .into()
}

fn signed(t: Type) -> bool {
    matches!(t, Type::I8 | Type::I16 | Type::I32 | Type::I64)
}

#[derive(Default)]
struct Emitter {
    library: bool,
    body: String,
    literals: BTreeMap<String, usize>,
    intrinsics: BTreeSet<String>,
    next: usize,
}

pub(super) fn lower(program: &Program, library: bool) -> io::Result<String> {
    let main = program.functions().iter().position(|f| f.name == "main");
    if !library && main.is_none() {
        return Err(io::Error::other(
            "[E0300] missing entry point: define fn main()",
        ));
    }
    let mut e = Emitter {
        library,
        ..Emitter::default()
    };
    for (index, f) in program.functions().iter().enumerate() {
        e.function(index, f);
    }
    if !library {
        let main = main.unwrap();
        writeln!(
            e.body,
            "define i32 @main() {{\n  call i1 @v{main}()\n  ret i32 0\n}}"
        )
        .unwrap();
    }
    let mut module = String::from(ABI);
    // Emit only concrete layouts reachable from executable functions.
    for (id, l) in program.concrete_layouts() {
        let body = if let Some(n) = l.length {
            format!("[{n} x {}]", llvm(l.args[0]))
        } else {
            l.fields
                .iter()
                .map(|&(_, t)| llvm(t))
                .collect::<Vec<_>>()
                .join(", ")
        };
        writeln!(module, "%A{id} = type {{ {body} }}").unwrap();
    }
    for decl in e.intrinsics {
        writeln!(module, "{decl}").unwrap();
    }
    for (text, id) in e.literals {
        // Keep a distinct address per decoded value, including the empty
        // string. The sentinel is outside the length passed to vr1_bytes.
        write!(
            module,
            "@str{id} = private constant [{} x i8] c\"",
            text.len() + 1
        )
        .unwrap();
        for byte in text.bytes() {
            write!(module, "\\{byte:02X}").unwrap();
        }
        module.push_str("\\00\"\n");
    }
    module.push_str(&e.body);
    Ok(module)
}

impl Emitter {
    fn id(&mut self) -> usize {
        let id = self.next;
        self.next += 1;
        id
    }

    fn value(&mut self, expr: String) -> String {
        let id = self.id();
        writeln!(self.body, "  %t{id} = {expr}").unwrap();
        format!("%t{id}")
    }

    fn load(&mut self, f: &Function, s: Slot) -> String {
        self.value(format!("load {}, ptr %s{}", llvm(f.locals[s.0].ty), s.0))
    }

    fn function(&mut self, index: usize, f: &Function) {
        let ret = llvm(f.result);
        let params = (0..f.arity)
            .map(|i| format!("{} %p{i}", llvm(f.locals[i].ty)))
            .collect::<Vec<_>>();
        writeln!(
            self.body,
            "define {linkage}{ret} @v{index}({}) {{\nentry:",
            params.join(", "),
            linkage = if self.library { "" } else { "internal " },
        )
        .unwrap();
        if f.asynchronous {
            self.body.push_str("  call void @vr1_async_enter()\n");
        }
        // Returning text or an aggregate can transfer an inner string pointer.
        // Such calls allocate directly into the surrounding pool (ADR 0015).
        let text_scope = !matches!(f.result, Type::String | Type::Aggregate(_))
            && f.locals
                .iter()
                .any(|l| matches!(l.ty, Type::String | Type::Aggregate(_)));
        if text_scope {
            self.body.push_str("  call void @vr1_text_enter()\n");
        }
        let managed = f.locals.iter().any(|l| l.ty == Type::Gc);
        if managed {
            writeln!(
                self.body,
                "  %base = call i64 @vr1_gc_enter(i64 {})",
                f.locals.len()
            )
            .unwrap();
        }
        // One allocation per slot in the prologue, never on a loop back edge.
        for (i, local) in f.locals.iter().enumerate() {
            let ty = llvm(local.ty);
            writeln!(self.body, "  %s{i} = alloca {ty}").unwrap();
            if local.ty == Type::Gc {
                writeln!(self.body, "  %root{i} = add i64 %base, {i}").unwrap();
                if i < f.arity {
                    writeln!(
                        self.body,
                        "  call void @vr1_gc_root(i64 %root{i}, i64 %p{i})"
                    )
                    .unwrap();
                }
            }
            if i < f.arity {
                writeln!(self.body, "  store {ty} %p{i}, ptr %s{i}").unwrap();
            }
        }
        self.body.push_str("  br label %bb0\n");
        for (i, block) in f.blocks.iter().enumerate() {
            writeln!(self.body, "bb{i}:").unwrap();
            for inst in &block.instructions {
                let dst = inst.destination.0;
                let value = self.operation(f, inst);
                let ty = llvm(f.locals[dst].ty);
                if f.locals[dst].ty == Type::Gc {
                    writeln!(
                        self.body,
                        "  call void @vr1_gc_root(i64 %root{dst}, i64 {value})"
                    )
                    .unwrap();
                }
                writeln!(self.body, "  store {ty} {value}, ptr %s{dst}").unwrap();
            }
            match block.end {
                Terminator::Jump(dest) => writeln!(self.body, "  br label %bb{}", dest.0).unwrap(),
                Terminator::Branch { condition, yes, no } => {
                    let cond = self.load(f, condition);
                    writeln!(
                        self.body,
                        "  br i1 {cond}, label %bb{}, label %bb{}",
                        yes.0, no.0
                    )
                    .unwrap();
                }
                Terminator::Return(slot) => {
                    if f.asynchronous {
                        self.body.push_str("  call void @vr1_async_leave()\n");
                    }
                    if text_scope {
                        self.body.push_str("  call void @vr1_text_leave()\n");
                    }
                    let value = slot.map_or_else(|| "0".into(), |s| self.load(f, s));
                    if managed {
                        self.body.push_str("  call void @vr1_gc_leave(i64 %base)\n");
                    }
                    writeln!(self.body, "  ret {ret} {value}").unwrap();
                }
            }
        }
        self.body.push_str("}\n");
    }
}
