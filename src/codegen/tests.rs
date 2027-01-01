use super::*;
use crate::Type;
use crate::ir::FunctionBuilder;

fn asm_lines(asm: &str) -> Vec<&str> {
    asm.lines().map(str::trim).collect()
}

fn assert_asm(asm: &str, expected: &[&str]) {
    let lines = asm_lines(asm);
    let mut start = 0;
    for expected_line in expected {
        let found = lines[start..]
            .iter()
            .position(|line| line == expected_line)
            .unwrap_or_else(|| {
                panic!(
                    "expected line `{expected_line}` in order; got:\n{}",
                    lines.join("\n")
                )
            });
        start += found + 1;
    }
}

fn build_asm(params: &[Type], build: impl FnOnce(&mut FunctionBuilder)) -> String {
    let mut builder = FunctionBuilder::new("f", params, Type::Long);
    build(&mut builder);
    if !builder.is_terminated() {
        builder.set_term(Terminator::Return(None));
    }
    codegen(&Module {
        functions: vec![builder.finish().unwrap()],
    })
    .unwrap()
}

fn function_with_values(value_count: usize) -> Function {
    let mut builder = FunctionBuilder::new("f", &[], Type::Long);
    for _ in 0..value_count {
        builder.temp(Type::Long);
    }
    builder.set_term(Terminator::Return(None));
    builder.finish().unwrap()
}

#[test]
fn terminators_emit_expected_branches() {
    let jump = build_asm(&[], |b| {
        let target = b.new_block("target");
        b.set_term(Terminator::Jump(target));
        b.switch_to(target);
    });
    assert_asm(&jump, &["j .Lf_bb1"]);

    let cond = build_asm(&[], |b| {
        let cond = b.temp(Type::Long);
        let then_block = b.new_block("then");
        let else_block = b.new_block("else");
        b.set_term(Terminator::CondBr {
            cond: Operand::Value(cond),
            then_block,
            else_block,
        });
        b.switch_to(then_block);
        b.set_term(Terminator::Return(None));
        b.switch_to(else_block);
        b.set_term(Terminator::Return(None));
    });
    assert_asm(&cond, &["ld t0, 0(s0)", "beqz t0, .Lf_bb2", "j .Lf_bb1"]);

    let ret = build_asm(&[], |b| {
        let value = b.temp(Type::Long);
        b.set_term(Terminator::Return(Some(Operand::Value(value))));
    });
    assert_asm(&ret, &["ld a0, 0(s0)", "j .Lf_end"]);

    let ret_none = build_asm(&[], |_| {});
    assert_asm(&ret_none, &["j .Lf_end"]);
    assert!(!asm_lines(&ret_none).contains(&"ld a0, 0(s0)"));
}

#[test]
fn call_emits_abi_args_and_stores_the_result() {
    let with_dst = build_asm(&[], |b| {
        let result = b.temp(Type::Long);
        let arg = b.temp(Type::Long);
        b.push(Instruction::Call {
            dst: Some(result),
            callee: "foo".to_string(),
            args: vec![Operand::Value(arg), Operand::Int(42)],
            return_ty: Type::Long,
        });
        b.set_term(Terminator::Return(Some(Operand::Value(result))));
    });
    assert_asm(
        &with_dst,
        &["ld a0, 8(s0)", "li a1, 42", "call foo", "sd a0, 0(s0)"],
    );

    let no_dst = build_asm(&[], |b| {
        b.push(Instruction::Call {
            dst: None,
            callee: "bar".to_string(),
            args: vec![],
            return_ty: Type::Long,
        });
    });
    assert_asm(&no_dst, &["call bar"]);
    assert!(
        !asm_lines(&no_dst)
            .iter()
            .any(|line| line.starts_with("sd a0"))
    );
}

#[test]
fn frame_layout_reserves_aligned_space_and_saves_ra_s0() {
    let two = function_with_values(2);
    assert_eq!(frame_size(&two), 32);

    // 24 bytes of slots rounds up to 32, then 16 for ra/s0
    let three = function_with_values(3);
    assert_eq!(frame_size(&three), 48);

    let asm = codegen(&Module {
        functions: vec![two],
    })
    .unwrap();
    assert_asm(
        &asm,
        &[
            "addi sp, sp, -32",
            "sd ra, 24(sp)",
            "sd s0, 16(sp)",
            "mv s0, sp",
        ],
    );
    assert_asm(
        &asm,
        &["ld s0, 16(sp)", "ld ra, 24(sp)", "addi sp, sp, 32", "ret"],
    );
}

#[test]
fn params_are_spilled_and_load_store_use_s0_addresses() {
    let asm = build_asm(&[Type::Long, Type::Long], |b| {
        let loaded = b.temp(Type::Long);
        let slot = b.temp(Type::Long);
        b.push(Instruction::Load {
            dst: loaded,
            addr: Operand::Value(slot),
            ty: Type::Long,
        });
        b.push(Instruction::Store {
            addr: Operand::Value(slot),
            value: Operand::Value(loaded),
            ty: Type::Long,
        });
    });
    assert_asm(&asm, &["sd a0, 0(s0)", "sd a1, 8(s0)"]);
    assert_asm(&asm, &["addi t0, s0, 24", "ld t0, 0(t0)", "sd t0, 16(s0)"]);
    assert_asm(&asm, &["addi t0, s0, 24", "ld t1, 16(s0)", "sd t1, 0(t0)"]);
}

#[test]
fn loads_use_the_values_type_width() {
    let asm = build_asm(&[Type::Char, Type::Int], |b| {
        let char_slot = b.temp(Type::Char);
        let int_slot = b.temp(Type::Int);
        let char_loaded = b.temp(Type::Char);
        let int_loaded = b.temp(Type::Int);
        let sum = b.temp(Type::Int);
        b.push(Instruction::Load {
            dst: char_loaded,
            addr: Operand::Value(char_slot),
            ty: Type::Char,
        });
        b.push(Instruction::Load {
            dst: int_loaded,
            addr: Operand::Value(int_slot),
            ty: Type::Int,
        });
        // operands read back their own width
        b.push(Instruction::Binary {
            dst: sum,
            op: crate::BinaryOp::Add,
            lhs: Operand::Value(char_loaded),
            rhs: Operand::Value(int_loaded),
            ty: Type::Int,
        });
        b.set_term(Terminator::Return(Some(Operand::Value(sum))));
    });
    assert_asm(&asm, &["addi t0, s0, 16", "lbu t0, 0(t0)", "sd t0, 32(s0)"]);
    assert_asm(&asm, &["addi t0, s0, 24", "lw t0, 0(t0)", "sd t0, 40(s0)"]);
    assert_asm(
        &asm,
        &[
            "lbu t0, 32(s0)",
            "lw t1, 40(s0)",
            "add t0, t0, t1",
            "sd t0, 48(s0)",
            "lw a0, 48(s0)",
        ],
    );
}

#[test]
fn slot_addr_computes_local_address_without_reading_memory() {
    let asm = build_asm(&[], |b| {
        let x = b.temp(Type::Int);
        let ptr = b.temp(Type::Ptr(Box::new(Type::Int)));
        b.push(Instruction::SlotAddr { slot: x, dst: ptr });
    });
    assert_asm(&asm, &["addi t0, s0, 0", "sd t0, 8(s0)"]);
}

#[test]
fn load_deref_reads_pointer_with_ld_then_pointee_with_its_width() {
    let asm = build_asm(&[], |b| {
        let ptr = b.temp(Type::Ptr(Box::new(Type::Int)));
        let int_dst = b.temp(Type::Int);
        let char_ptr = b.temp(Type::Ptr(Box::new(Type::Char)));
        let char_dst = b.temp(Type::Char);
        let long_dst = b.temp(Type::Long);
        b.push(Instruction::LoadDeref {
            dst: int_dst,
            addr: Operand::Value(ptr),
            ty: Type::Int,
        });
        b.push(Instruction::LoadDeref {
            dst: char_dst,
            addr: Operand::Value(char_ptr),
            ty: Type::Char,
        });
        b.push(Instruction::LoadDeref {
            dst: long_dst,
            addr: Operand::Value(ptr),
            ty: Type::Long,
        });
    });
    assert_asm(&asm, &["ld t0, 0(s0)", "lw t0, 0(t0)", "sd t0, 8(s0)"]);
    assert_asm(&asm, &["ld t0, 16(s0)", "lbu t0, 0(t0)", "sd t0, 24(s0)"]);
    assert_asm(&asm, &["ld t0, 0(s0)", "ld t0, 0(t0)", "sd t0, 32(s0)"]);
}

#[test]
fn store_deref_stores_the_pointee_width_at_the_address() {
    let asm = build_asm(&[], |b| {
        let ptr = b.temp(Type::Ptr(Box::new(Type::Int)));
        let value = b.temp(Type::Int);
        b.push(Instruction::StoreDeref {
            addr: Operand::Value(ptr),
            value: Operand::Value(value),
            ty: Type::Int,
        });
    });
    assert_asm(&asm, &["lw t0, 8(s0)", "ld t1, 0(s0)", "sw t0, 0(t1)"]);

    let char_store = build_asm(&[], |b| {
        let ptr = b.temp(Type::Ptr(Box::new(Type::Char)));
        b.push(Instruction::StoreDeref {
            addr: Operand::Value(ptr),
            value: Operand::Int(7),
            ty: Type::Char,
        });
    });
    assert_asm(&char_store, &["li t0, 7", "ld t1, 0(s0)", "sb t0, 0(t1)"]);

    let ptr_store = build_asm(&[], |b| {
        let pp = b.temp(Type::Ptr(Box::new(Type::Ptr(Box::new(Type::Int)))));
        let p = b.temp(Type::Ptr(Box::new(Type::Int)));
        b.push(Instruction::StoreDeref {
            addr: Operand::Value(pp),
            value: Operand::Value(p),
            ty: Type::Ptr(Box::new(Type::Int)),
        });
    });
    assert_asm(
        &ptr_store,
        &["ld t0, 8(s0)", "ld t1, 0(s0)", "sd t0, 0(t1)"],
    );
}
