use crate::{
    Program, Type,
    ir::{Function, FunctionBuilder, Instruction, IrError, Module, Operand, Terminator},
    parser,
};

pub fn lower(program: &Program) -> Result<Module, IrError> {
    let mut functions = Vec::new();
    for function in &program.functions {
        functions.push(lower_function(function)?);
    }
    Ok(Module { functions })
}

// todo : fill in with more types as they come
fn lower_type(_ty: Type) -> Type {
    Type::Long
}

fn lower_function(function: &parser::Function) -> Result<Function, IrError> {
    let param_types: Vec<Type> = function
        .params
        .iter()
        .map(|(ty, _)| lower_type(*ty))
        .collect();

    let mut builder = FunctionBuilder::new(
        &function.name.name,
        &param_types,
        lower_type(function.return_type),
    );

    let params = builder.params().to_vec();
    // for each (type, param) and (identifier)
    for (&(ty, param_value), (_, identifier)) in params.iter().zip(&function.params) {
        // set name for readability
        builder.set_name(param_value, &identifier.name);
        let slot = builder.temp(ty);
        builder.push(Instruction::Alloca { dst: slot, ty });
        builder.push(Instruction::Store {
            addr: Operand::Value(slot),
            value: Operand::Value(param_value),
            ty,
        });
    }

    // make every function end in a terminator
    let ty = Type::Long;
    let zero = builder.temp(ty);
    builder.push(Instruction::Const {
        dst: zero,
        value: 0,
        ty,
    });
    builder.set_term(Terminator::Return(Some(Operand::Value(zero))));

    builder.finish()
}
