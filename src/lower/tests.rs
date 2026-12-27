use crate::ir::{BlockId, Function, Instruction, Module, Operand, Terminator};

fn compile(src: &str) -> Module {
    let tokens = crate::lex(src).unwrap();
    let program = crate::parse(tokens, src).unwrap();
    crate::analyze(&program, src).unwrap();
    super::lower(&program).unwrap()
}

fn lower_source(src: &str) -> Function {
    compile(src).functions.remove(0)
}

fn terminator(function: &Function, block: usize) -> &Terminator {
    function.blocks[block]
        .terminator
        .as_ref()
        .expect("block must be terminated")
}

fn jump_target(terminator: &Terminator) -> BlockId {
    match terminator {
        Terminator::Jump(target) => *target,
        other => panic!("expected Jump, got {other:?}"),
    }
}

#[test]
fn if_else_wires_then_else_and_merge() {
    let f = lower_source("int main() { int x = 0; if (x) { x = 1; } else { x = 2; } return x; }");
    assert_eq!(f.blocks.len(), 4);
    match terminator(&f, 0) {
        Terminator::CondBr {
            then_block,
            else_block,
            ..
        } => {
            assert_eq!(*then_block, BlockId(1));
            assert_eq!(*else_block, BlockId(2));
        }
        other => panic!("expected CondBr, got {other:?}"),
    }
    assert_eq!(jump_target(terminator(&f, 1)), BlockId(3));
    assert_eq!(jump_target(terminator(&f, 2)), BlockId(3));
    assert!(matches!(terminator(&f, 3), Terminator::Return(Some(_))));
}

#[test]
fn return_in_then_branch_is_not_followed_by_a_merge_jump() {
    let f = lower_source("int main() { int x = 0; if (x) return 1; return x; }");
    assert_eq!(f.blocks.len(), 4);
    assert!(matches!(terminator(&f, 1), Terminator::Return(Some(_))));
    assert_eq!(jump_target(terminator(&f, 2)), BlockId(3));
}

#[test]
fn while_break_jumps_to_end_and_continue_jumps_to_cond() {
    let with_break = lower_source(
        "int main() { int x = 0; while (x < 10) { if (x == 1) break; x = x + 1; } return x; }",
    );
    // bb0, while_cond=1, while_body=2, while_end=3, if_then=4, if_else=5, if_end=6
    match terminator(&with_break, 1) {
        Terminator::CondBr {
            then_block,
            else_block,
            ..
        } => {
            assert_eq!(*then_block, BlockId(2));
            assert_eq!(*else_block, BlockId(3));
        }
        other => panic!("expected CondBr, got {other:?}"),
    }
    assert_eq!(jump_target(terminator(&with_break, 4)), BlockId(3));

    let with_continue = lower_source(
        "int main() { int x = 0; while (x < 10) { if (x == 1) continue; x = x + 1; } return x; }",
    );
    assert_eq!(jump_target(terminator(&with_continue, 4)), BlockId(1));
}

#[test]
fn for_continue_jumps_to_the_update_block() {
    let f = lower_source(
        "int main() { int s = 0; for (int i = 0; i < 10; i = i + 1) { if (i == 3) continue; s = s + i; } return s; }",
    );
    // bb0, for_cond=1, for_body=2, for_update=3, for_end=4, if_then=5, if_else=6, if_end=7
    assert_eq!(jump_target(terminator(&f, 5)), BlockId(3));
    assert!(matches!(terminator(&f, 1), Terminator::CondBr { .. }));
    assert_eq!(jump_target(terminator(&f, 3)), BlockId(1));
}

#[test]
fn for_without_condition_always_enters_the_body() {
    let f = lower_source(
        "int main() { int x = 0; for (;;) { x = x + 1; if (x > 5) break; } return x; }",
    );
    // bb0, for_cond=1, for_body=2, for_update=3, for_end=4, if_then=5, if_else=6, if_end=7
    assert_eq!(jump_target(terminator(&f, 1)), BlockId(2));
    assert_eq!(jump_target(terminator(&f, 3)), BlockId(1));
    assert_eq!(jump_target(terminator(&f, 5)), BlockId(4));
}

#[test]
fn logical_and_lowers_to_short_circuit_blocks() {
    let f = lower_source("int main() { int x = 1; return x && 5; }");
    // bb0, logic_rhs=1, logic_short=2, logic_done=3
    assert_eq!(f.blocks.len(), 4);
    match terminator(&f, 0) {
        Terminator::CondBr {
            then_block,
            else_block,
            ..
        } => {
            assert_eq!(*then_block, BlockId(1));
            assert_eq!(*else_block, BlockId(2));
        }
        other => panic!("expected CondBr, got {other:?}"),
    }

    // short arm stores 0 and copies it into the shared result
    let short = &f.blocks[2];
    assert!(matches!(
        &short.instructions[0],
        Instruction::Const { value: 0, .. }
    ));
    let result = match short.instructions.last().unwrap() {
        Instruction::Copy { dst, .. } => *dst,
        other => panic!("expected Copy, got {other:?}"),
    };
    assert_eq!(jump_target(terminator(&f, 2)), BlockId(3));

    // rhs arm normalizes with two Nots, the second reading the first's dst
    let rhs = &f.blocks[1];
    let mut nots = rhs.instructions.iter().filter_map(|inst| match inst {
        Instruction::Unary {
            dst,
            op: crate::UnaryOp::Not,
            src,
            ..
        } => Some((*dst, *src)),
        _ => None,
    });
    let (first_dst, _) = nots.next().expect("first Not");
    let (_, second_src) = nots.next().expect("second Not");
    assert_eq!(second_src, Operand::Value(first_dst));
    assert!(matches!(
        rhs.instructions.last(),
        Some(Instruction::Copy { dst, .. }) if *dst == result
    ));
    assert_eq!(jump_target(terminator(&f, 1)), BlockId(3));

    // merge block returns the result
    assert!(matches!(
        terminator(&f, 3),
        Terminator::Return(Some(Operand::Value(v))) if *v == result
    ));
}

#[test]
fn call_lowering_keeps_arg_order_and_returns_the_call_dst() {
    let module = compile(
        "int add(int a, int b) { return a + b; } int main() { int x = 1; return add(x, 7); }",
    );

    let add = &module.functions[0];
    assert!(matches!(
        &add.blocks[0].instructions[0],
        Instruction::Alloca { .. }
    ));
    match &add.blocks[0].instructions[1] {
        Instruction::Store { addr, value, .. } => {
            assert!(matches!(addr, Operand::Value(_)));
            assert!(matches!(value, Operand::Value(v) if v.0 == 0));
        }
        other => panic!("expected Store, got {other:?}"),
    }
    match &add.blocks[0].instructions[3] {
        Instruction::Store { value, .. } => {
            assert!(matches!(value, Operand::Value(v) if v.0 == 1));
        }
        other => panic!("expected Store, got {other:?}"),
    }

    let main = &module.functions[1];
    let (dst, callee, args) = main
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|inst| match inst {
            Instruction::Call {
                dst, callee, args, ..
            } => Some((dst, callee, args)),
            _ => None,
        })
        .expect("main must contain a Call");
    assert_eq!(callee, "add");
    assert_eq!(args.len(), 2);
    let dst = dst.expect("call expression must have a dst");

    // second argument comes from the literal 7
    let second_arg = match args[1] {
        Operand::Value(v) => v,
        other => panic!("expected Value, got {other:?}"),
    };
    assert!(
        main.blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .any(|inst| matches!(
                inst,
                Instruction::Const {
                    dst,
                    value: 7,
                    ..
                } if *dst == second_arg
            ))
    );

    // the returned operand is the call's dst
    assert!(matches!(
        terminator(main, 0),
        Terminator::Return(Some(Operand::Value(v))) if *v == dst
    ));
}
