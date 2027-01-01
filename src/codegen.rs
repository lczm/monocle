use crate::{
    Type,
    errors::CodegenError,
    ir::{Function, Instruction, Module, Operand, Terminator, ValueId},
};

// every ValueId gets an 8-byte frame slot
const SLOT_SIZE: i32 = 8;

// take from emitted ir
pub fn codegen(module: &Module) -> Result<String, CodegenError> {
    let mut assembly = String::new();
    emit_line(&mut assembly, ".text");
    for function in &module.functions {
        emit_function(function, &mut assembly)?;
    }
    Ok(assembly)
}

fn emit_line(assembly: &mut String, line: &str) {
    assembly.push('\t');
    assembly.push_str(line);
    assembly.push('\n');
}

fn emit_label(assembly: &mut String, label: &str) {
    assembly.push_str(label);
    assembly.push_str(":\n");
}

fn emit_function_header(assembly: &mut String, name: &str) {
    emit_line(assembly, &format!(".globl {name}"));
    emit_label(assembly, name);
}

fn emit_frame_pointer(assembly: &mut String) {
    emit_line(assembly, "mv s0, sp");
}

// RV64 needs to be 16-bytes aligned at all times
fn round_up_to_16(bytes: i32) -> i32 {
    (bytes + 15) / 16 * 16
}

// reserving a stack moves it down, releasing it moves it up
fn reserve_stack(assembly: &mut String, bytes: i32) {
    emit_line(assembly, &format!("addi sp, sp, -{bytes}"));
}

fn release_stack(assembly: &mut String, bytes: i32) {
    emit_line(assembly, &format!("addi sp, sp, {bytes}"));
}

fn slot_offset(value: ValueId) -> i32 {
    value.0 as i32 * SLOT_SIZE
}

fn frame_size(function: &Function) -> i32 {
    // ir has already calculated all the required slots
    round_up_to_16(function.values.len() as i32 * SLOT_SIZE) + 16
}

fn load_suffix(ty: &Type) -> &'static str {
    match ty {
        Type::Char => "lbu",
        Type::Int => "lw",
        Type::Long => "ld",
        // pointers are always 8 bytes
        Type::Ptr(_) => "ld",
    }
}

fn store_suffix(ty: &Type) -> &'static str {
    match ty {
        Type::Char => "sb",
        Type::Int => "sw",
        Type::Long => "sd",
        Type::Ptr(_) => "sd",
    }
}

fn load_operand(operand: &Operand, function: &Function, assembly: &mut String, register: &str) {
    // reads the content of the slot
    match operand {
        Operand::Value(value) => {
            // read with the value's own width
            let ty = &function.values[value.0 as usize].ty;
            emit_line(
                assembly,
                &format!(
                    "{} {register}, {}(s0)",
                    load_suffix(ty),
                    slot_offset(*value)
                ),
            );
        }
        Operand::Int(value) => {
            emit_line(assembly, &format!("li {register}, {value}"));
        }
    }
}

fn load_address(operand: &Operand, assembly: &mut String, register: &str) {
    match operand {
        // only arithmetic on s0, gets to some destination and nothing is read
        Operand::Value(value) => {
            emit_line(
                assembly,
                &format!("addi {register}, s0, {}", slot_offset(*value)),
            );
        }
        Operand::Int(value) => {
            emit_line(assembly, &format!("li {register}, {value}"));
        }
    }
}

fn emit_function(function: &Function, assembly: &mut String) -> Result<(), CodegenError> {
    let total_size = frame_size(function);

    emit_function_header(assembly, &function.name);

    reserve_stack(assembly, total_size);
    // store return address and frame pointer into the stack
    emit_line(assembly, &format!("sd ra, {}(sp)", total_size - 8));
    emit_line(assembly, &format!("sd s0, {}(sp)", total_size - 16));
    // update sp to s0
    emit_frame_pointer(assembly);

    // for each of the params, if this is called, then
    // all the arguments have already been evaluated on the a0-a7 since there are
    // only up to 8 now
    assert!(
        function.params.len() <= 8,
        "only up to 8 parameters for now"
    );
    // take each of them and store them onto the stack, space is already given from total_size
    for (i, &(_, param)) in function.params.iter().enumerate() {
        emit_line(assembly, &format!("sd a{i}, {}(s0)", slot_offset(param)));
    }

    for (index, block) in function.blocks.iter().enumerate() {
        // each block gets their own label
        emit_label(assembly, &format!(".L{}_bb{index}", function.name));
        for instruction in &block.instructions {
            emit_instruction(instruction, function, assembly);
        }
        // each block must have a terminator
        let terminator = block
            .terminator
            .as_ref()
            .expect("internal compiler error: unterminated block");
        emit_terminator(terminator, function, assembly);
    }

    // emit label for the end of the function
    emit_label(assembly, &format!(".L{}_end", function.name));
    // restores the ra and s0 that we stored at the start
    emit_line(assembly, &format!("ld s0, {}(sp)", total_size - 16));
    emit_line(assembly, &format!("ld ra, {}(sp)", total_size - 8));
    // undo the reserved space
    release_stack(assembly, total_size);

    // return to the return address that is just restored
    emit_line(assembly, "ret");

    // line break per function for my own sanity
    assembly.push('\n');
    Ok(())
}

fn emit_instruction(instruction: &Instruction, function: &Function, assembly: &mut String) {
    match instruction {
        Instruction::Const { dst, value, .. } => {
            // store the literal value to a scratch register then move it to the result slot
            emit_line(assembly, &format!("li t0, {value}"));
            emit_line(assembly, &format!("sd t0, {}(s0)", slot_offset(*dst)));
        }
        Instruction::Alloca { .. } => {
            // every value has a slot so this does nothing
        }
        Instruction::Binary {
            dst,
            op,
            lhs,
            rhs,
            ty: _ty,
        } => {
            // move lhs and rhs into temps
            load_operand(lhs, function, assembly, "t0");
            load_operand(rhs, function, assembly, "t1");
            match op {
                crate::BinaryOp::Add => {
                    emit_line(assembly, "add t0, t0, t1");
                }
                crate::BinaryOp::Subtract => {
                    emit_line(assembly, "sub t0, t0, t1");
                }
                crate::BinaryOp::Multiply => {
                    emit_line(assembly, "mul t0, t0, t1");
                }
                crate::BinaryOp::Divide => {
                    emit_line(assembly, "div t0, t0, t1");
                }
                crate::BinaryOp::Modulo => {
                    emit_line(assembly, "rem t0, t0, t1");
                }
                // lhs == rhs is !(lhs ^ rhs) which is !(t0 ^ t1)
                crate::BinaryOp::Equal => {
                    emit_line(assembly, "xor t0, t0, t1");
                    emit_line(assembly, "seqz t0, t0");
                }
                // lhs != rhs is (lhs ^ rhs) which is (t0 ^ t1)
                crate::BinaryOp::NotEqual => {
                    emit_line(assembly, "xor t0, t0, t1");
                    emit_line(assembly, "snez t0, t0");
                }
                crate::BinaryOp::Less => {
                    // lhs(t0) < rhs(t1)
                    emit_line(assembly, "slt t0, t0, t1");
                }
                crate::BinaryOp::LessEqual => {
                    // lhs(t0) <= rhs(t1) =
                    // !(lhs(t0) > rhs(t1)) =
                    // !(rhs(t1) < lhs(t0))
                    emit_line(assembly, "slt t0, t1, t0");
                    emit_line(assembly, "xori t0, t0, 1");
                }
                crate::BinaryOp::Greater => {
                    // lhs (t0) > rhs(t1) which is just rhs(t1) < lhs(t0)
                    emit_line(assembly, "slt t0, t1, t0");
                }
                crate::BinaryOp::GreaterEqual => {
                    // lhs (t0) >= rhs(t1) =
                    // !(lhs(t0) < rhs(t1))
                    emit_line(assembly, "slt t0, t0, t1");
                    emit_line(assembly, "xori t0, t0, 1");
                }
                crate::BinaryOp::BitAnd => {
                    emit_line(assembly, "and t0, t0, t1");
                }
                crate::BinaryOp::BitOr => {
                    emit_line(assembly, "or t0, t0, t1");
                }
                crate::BinaryOp::BitXor => {
                    emit_line(assembly, "xor t0, t0, t1");
                }
                crate::BinaryOp::ShiftLeft => {
                    emit_line(assembly, "sll t0, t0, t1");
                }
                crate::BinaryOp::ShiftRight => {
                    emit_line(assembly, "sra t0, t0, t1");
                }
                // these should be removed during lowering
                crate::BinaryOp::And | crate::BinaryOp::Or => {
                    unreachable!()
                }
            }
            emit_line(assembly, &format!("sd t0, {}(s0)", slot_offset(*dst)));
        }
        Instruction::Store {
            addr,
            value,
            ty: _ty,
        } => {
            // this puts the address to be stored into t0
            load_address(addr, assembly, "t0");
            load_operand(value, function, assembly, "t1");
            emit_line(assembly, "sd t1, 0(t0)");
        }
        Instruction::Load { dst, addr, ty } => {
            // read from addr and put it into dst
            load_address(addr, assembly, "t0");
            // put the value from the addr into t0
            emit_line(assembly, &format!("{} t0, 0(t0)", load_suffix(ty)));
            emit_line(assembly, &format!("sd t0, {}(s0)", slot_offset(*dst)));
        }
        Instruction::Unary {
            dst,
            op,
            src,
            ty: _ty,
        } => {
            load_operand(src, function, assembly, "t0");
            match op {
                // plus does nothing, +x is x
                crate::UnaryOp::Plus => {}
                crate::UnaryOp::Minus => {
                    emit_line(assembly, "neg t0, t0");
                }
                crate::UnaryOp::Not => {
                    emit_line(assembly, "seqz t0, t0");
                }
                crate::UnaryOp::BitNot => {
                    emit_line(assembly, "not t0, t0");
                }
            }
            emit_line(assembly, &format!("sd t0, {}(s0)", slot_offset(*dst)));
        }
        Instruction::Copy { dst, src, ty: _ty } => {
            load_operand(src, function, assembly, "t0");
            emit_line(assembly, &format!("sd t0, {}(s0)", slot_offset(*dst)));
        }
        Instruction::Call {
            dst,
            callee,
            args,
            return_ty: _ty,
        } => {
            for (i, arg) in args.iter().enumerate() {
                load_operand(arg, function, assembly, &format!("a{i}"));
            }

            emit_line(assembly, &format!("call {callee}"));

            // if the call produces a result
            if let Some(dst) = dst {
                emit_line(assembly, &format!("sd a0, {}(s0)", slot_offset(*dst)));
            }
        }
        // &x
        Instruction::SlotAddr { slot, dst } => {
            // load the address of slot into t0
            load_address(&Operand::Value(*slot), assembly, "t0");
            // destination of &x must be the address of x
            emit_line(assembly, &format!("sd t0, {}(s0)", slot_offset(*dst)));
        }
        // load a *ptr
        Instruction::LoadDeref { dst, addr, ty } => {
            // addr (the pointer) stores what it is pointing to, go to where it is pointing to and put into t0
            load_operand(addr, function, assembly, "t0");
            // load the value from the address into the same register
            emit_line(assembly, &format!("{} t0, 0(t0)", load_suffix(ty)));
            // store from t0 into dst
            emit_line(assembly, &format!("sd t0, {}(s0)", slot_offset(*dst)));
        }
        // *ptr = value
        Instruction::StoreDeref { addr, value, ty } => {
            // load the value into t0 first
            load_operand(value, function, assembly, "t0");
            // load destination of *ptr into addr (like in load deref)
            load_operand(addr, function, assembly, "t1");
            // store (width dependent on type) t1 = t0
            emit_line(assembly, &format!("{} t0, 0(t1)", store_suffix(ty)));
        }
    }
}

fn emit_terminator(terminator: &Terminator, function: &Function, assembly: &mut String) {
    match terminator {
        Terminator::Return(Some(operand)) => {
            load_operand(operand, function, assembly, "a0");
            emit_line(assembly, &format!("j .L{}_end", function.name));
        }
        Terminator::Return(None) => {
            emit_line(assembly, &format!("j .L{}_end", function.name));
        }
        Terminator::Jump(block_id) => {
            emit_line(assembly, &format!("j .L{}_bb{}", function.name, block_id.0));
        }
        Terminator::CondBr {
            cond,
            then_block,
            else_block,
        } => {
            // load the cond to t0
            load_operand(cond, function, assembly, "t0");
            // branch to else if cond == 0
            emit_line(
                assembly,
                &format!("beqz t0, .L{}_bb{}", function.name, else_block.0),
            );
            // otherwise fall through to then
            emit_line(
                assembly,
                &format!("j .L{}_bb{}", function.name, then_block.0),
            );
        }
    }
}

#[cfg(test)]
mod tests;
