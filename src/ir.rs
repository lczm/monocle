use crate::{BinaryOp, Type, UnaryOp};

#[derive(Debug)]
pub struct Module {
    pub functions: Vec<Function>,
}

#[derive(Debug)]
pub struct Function {
    pub name: String,
    pub params: Vec<(Type, ValueId)>,
    pub return_type: Type,
    pub blocks: Vec<BasicBlock>,
    pub values: Vec<ValueInfo>,
}

#[derive(Debug)]
pub struct ValueInfo {
    pub ty: Type,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ValueId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);

#[derive(Debug)]
pub struct BasicBlock {
    pub name: String,
    pub instructions: Vec<Instruction>,
    pub terminator: Option<Terminator>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operand {
    Value(ValueId),
    Int(i64),
}

#[derive(Debug)]
pub enum Instruction {
    Alloca {
        dst: ValueId,
        ty: Type,
    },
    Load {
        dst: ValueId,
        addr: Operand,
        ty: Type,
    },
    Store {
        addr: Operand,
        value: Operand,
        ty: Type,
    },
    Unary {
        dst: ValueId,
        op: UnaryOp,
        src: Operand,
        ty: Type,
    },
    Binary {
        dst: ValueId,
        op: BinaryOp,
        lhs: Operand,
        rhs: Operand,
        ty: Type,
    },
    Call {
        dst: Option<ValueId>,
        callee: String,
        args: Vec<Operand>,
        return_ty: Type,
    },
    Copy {
        dst: ValueId,
        src: Operand,
        ty: Type,
    },
    Const {
        dst: ValueId,
        value: i64,
        ty: Type,
    },
    SlotAddr {
        slot: ValueId, // the local variable's storage cell to get the address for
        dst: ValueId,  // write the address into this cell
    },
    // loads the value at the address held in addr
    // to load *ptr
    LoadDeref {
        dst: ValueId,
        addr: Operand,
        ty: Type, // pointee type
    },
    // stores value at the address held in addr
    // to load *p = v
    StoreDeref {
        addr: Operand,
        value: Operand,
        ty: Type, // pointee type
    },
}

#[derive(Debug)]
pub enum Terminator {
    Jump(BlockId),
    CondBr {
        cond: Operand,
        then_block: BlockId,
        else_block: BlockId,
    },
    // optional for void returns
    Return(Option<Operand>),
}

// dev time errors, realistically code should never
// hit this path, only when lowering breaks
#[derive(Debug, PartialEq, Eq)]
pub enum IrError {
    UnterminatedBlock { block: u32 },
    UnknownBlock { from: u32, target: u32 },
    UnknownValue { value: u32 },
}

pub struct FunctionBuilder {
    name: String,
    params: Vec<(Type, ValueId)>,
    return_type: Type,
    blocks: Vec<BasicBlock>,
    values: Vec<ValueInfo>,
    current: BlockId,
}

impl FunctionBuilder {
    pub fn new(name: &str, param_types: &[Type], return_type: Type) -> Self {
        let mut values = Vec::new();
        let mut params = Vec::new();
        for ty in param_types {
            let id = ValueId(values.len() as u32);
            values.push(ValueInfo {
                ty: ty.clone(),
                name: None,
            });
            params.push((ty.clone(), id));
        }
        Self {
            name: name.to_string(),
            params,
            return_type,
            blocks: vec![BasicBlock {
                name: "bb0".to_string(),
                instructions: Vec::new(),
                terminator: None,
            }],
            values,
            current: BlockId(0),
        }
    }

    pub fn params(&self) -> &[(Type, ValueId)] {
        &self.params
    }

    pub fn temp(&mut self, ty: Type) -> ValueId {
        let id = ValueId(self.values.len() as u32);
        self.values.push(ValueInfo { ty, name: None });
        id
    }

    pub fn set_name(&mut self, id: ValueId, name: &str) {
        self.values[id.0 as usize].name = Some(name.to_string());
    }

    pub fn new_block(&mut self, name: &str) -> BlockId {
        let id = BlockId(self.blocks.len() as u32);
        self.blocks.push(BasicBlock {
            name: name.to_string(),
            instructions: Vec::new(),
            terminator: None,
        });
        id
    }

    pub fn switch_to(&mut self, block: BlockId) {
        assert!((block.0 as usize) < self.blocks.len(), "invalid block");
        self.current = block
    }

    pub fn push(&mut self, instruction: Instruction) {
        let block = &mut self.blocks[self.current.0 as usize];
        assert!(block.terminator.is_none(), "block already terminated");
        block.instructions.push(instruction)
    }

    pub fn set_term(&mut self, terminator: Terminator) {
        let block = &mut self.blocks[self.current.0 as usize];
        assert!(block.terminator.is_none(), "block already terminated");
        block.terminator = Some(terminator);
    }

    pub fn is_terminated(&self) -> bool {
        self.blocks[self.current.0 as usize].terminator.is_some()
    }

    pub fn finish(self) -> Result<Function, IrError> {
        // checks all the block is terminated and every referenced value/block id exists
        // then wraps it into a IR function
        let value_count = self.values.len() as u32;
        let block_count = self.blocks.len() as u32;

        for (index, block) in self.blocks.iter().enumerate() {
            let from = index as u32;

            for instruction in &block.instructions {
                match instruction {
                    Instruction::Alloca { dst, .. } => check_value(*dst, value_count)?,
                    Instruction::Load { dst, addr, .. } => {
                        check_value(*dst, value_count)?;
                        check_operand(*addr, value_count)?;
                    }
                    Instruction::Store { addr, value, .. } => {
                        check_operand(*addr, value_count)?;
                        check_operand(*value, value_count)?;
                    }
                    Instruction::Unary { dst, src, .. } => {
                        check_value(*dst, value_count)?;
                        check_operand(*src, value_count)?;
                    }
                    Instruction::Binary { dst, lhs, rhs, .. } => {
                        check_value(*dst, value_count)?;
                        check_operand(*lhs, value_count)?;
                        check_operand(*rhs, value_count)?;
                    }
                    Instruction::Call { dst, args, .. } => {
                        if let Some(dst) = dst {
                            check_value(*dst, value_count)?;
                        }
                        for arg in args {
                            check_operand(*arg, value_count)?;
                        }
                    }
                    Instruction::Copy { dst, src, .. } => {
                        check_value(*dst, value_count)?;
                        check_operand(*src, value_count)?;
                    }
                    Instruction::Const { dst, .. } => {
                        check_value(*dst, value_count)?;
                    }
                    Instruction::SlotAddr { slot, dst } => {
                        check_value(*slot, value_count)?;
                        check_value(*dst, value_count)?;
                    }
                    Instruction::LoadDeref { dst, addr, ty: _ty } => {
                        check_value(*dst, value_count)?;
                        check_operand(*addr, value_count)?;
                    }
                    Instruction::StoreDeref {
                        addr,
                        value,
                        ty: _ty,
                    } => {
                        check_operand(*addr, value_count)?;
                        check_operand(*value, value_count)?;
                    }
                }
            }

            // all blocks must have a terminator
            let Some(terminator) = &block.terminator else {
                return Err(IrError::UnterminatedBlock { block: from });
            };

            match terminator {
                Terminator::Jump(target) => {
                    check_block(from, *target, block_count)?;
                }
                Terminator::CondBr {
                    cond,
                    then_block,
                    else_block,
                } => {
                    check_operand(*cond, value_count)?;
                    check_block(from, *then_block, block_count)?;
                    check_block(from, *else_block, block_count)?;
                }
                Terminator::Return(Some(value)) => {
                    check_operand(*value, value_count)?;
                }
                Terminator::Return(None) => {}
            }
        }

        Ok(Function {
            name: self.name,
            params: self.params,
            return_type: self.return_type,
            blocks: self.blocks,
            values: self.values,
        })
    }
}

fn check_value(value: ValueId, value_count: u32) -> Result<(), IrError> {
    if value.0 >= value_count {
        return Err(IrError::UnknownValue { value: value.0 });
    }
    Ok(())
}

fn check_operand(operand: Operand, value_count: u32) -> Result<(), IrError> {
    match operand {
        Operand::Value(value) => check_value(value, value_count),
        Operand::Int(_) => Ok(()),
    }
}

fn check_block(from: u32, target: BlockId, block_count: u32) -> Result<(), IrError> {
    if target.0 >= block_count {
        return Err(IrError::UnknownBlock {
            from,
            target: target.0,
        });
    }
    Ok(())
}
