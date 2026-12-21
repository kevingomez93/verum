use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::lex;
use verum_mir::{BinaryOp, BlockId, Operation, Program, Slot, Terminator, Type, Value, lower};
use verum_parser::parse;
use verum_types::check;

fn graph(source: &str) -> Program {
    let file = SourceFile::new(FileId(7), source);
    let parsed = parse(&file, &lex(&file));
    lower(&check(&parsed).unwrap())
}

#[test]
fn dumps_are_deterministic_after_frontend_data_is_dropped() {
    for (source, expected) in [
        (
            include_str!("../../../examples/hello_world/main.vrm"),
            include_str!("snapshots/hello.mir"),
        ),
        (
            include_str!("../../../examples/fibonacci/main.vrm"),
            include_str!("snapshots/fibonacci.mir"),
        ),
    ] {
        assert_eq!(graph(source).to_string(), expected);
        assert_eq!(graph(source).to_string(), expected);
    }
}

#[test]
fn parameters_and_shadowed_bindings_have_distinct_typed_slots() {
    let source = "fn f(x:i16,y:i16)->i16 { { let x=x+y; println(x); } return x; }";
    let program = graph(source);
    let f = &program.functions()[0];
    assert_eq!(f.arity, 2);
    assert_eq!(f.result, Type::I16);
    let mut ids = std::collections::BTreeSet::new();
    for local in &f.locals[..3] {
        assert_eq!(local.ty, Type::I16);
        assert!(ids.insert(local.binding.unwrap()));
    }
    let b = &f.blocks[0];
    let add = &b.instructions[0];
    assert!(matches!(
        add.operation,
        Operation::Binary(BinaryOp::Add, Slot(0), Slot(1))
    ));
    assert_eq!(add.span.file(), FileId(7));
    assert_eq!(&source[add.span.range()], "+");
    assert_eq!(b.end, Terminator::Return(Some(Slot(0))));
}

#[test]
fn grouped_signed_minimum_never_materializes_out_of_range() {
    let program = graph("fn min()->i8 { return -((0x8_0)); }");
    let block = &program.functions()[0].blocks[0];
    assert_eq!(block.instructions.len(), 1);
    assert!(matches!(
        block.instructions[0].operation,
        Operation::Constant(Value::Int(-128))
    ));
}

#[test]
fn loop_and_short_circuit_edges_are_explicit_and_reachable() {
    let program = graph("fn f(a:bool,b:bool) { while a && (b || !a) { println(b); } }");
    let f = &program.functions()[0];
    let mut seen = vec![false; f.blocks.len()];
    let mut pending = vec![BlockId(0)];
    let mut branches = 0;
    let mut back_edge = false;
    while let Some(BlockId(i)) = pending.pop() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let block = &f.blocks[i];
        for inst in &block.instructions {
            assert!(!matches!(
                inst.operation,
                Operation::Binary(BinaryOp::And | BinaryOp::Or, _, _)
            ));
        }
        match block.end {
            Terminator::Branch { condition, yes, no } => {
                assert_eq!(f.locals[condition.0].ty, Type::Bool);
                branches += 1;
                pending.extend([yes, no]);
            }
            Terminator::Jump(target) => {
                back_edge |= target == BlockId(1) && i > 1;
                pending.push(target);
            }
            Terminator::Return(slot) => assert!(slot.is_none()),
        }
    }
    assert!(seen.into_iter().all(|b| b));
    assert!(back_edge);
    assert_eq!(branches, 3);
}

#[test]
fn literal_control_flow_does_not_fabricate_non_unit_fallthrough() {
    let program =
        graph("fn f()->i32{while false {} if (true) {return 3;}} fn g()->bool{while (true) {}}");
    let f = &program.functions()[0];
    assert_eq!(f.blocks.len(), 1);
    assert!(matches!(f.blocks[0].end, Terminator::Return(Some(_))));
    let g = &program.functions()[1];
    assert_eq!(g.blocks[1].end, Terminator::Jump(BlockId(1)));
}
