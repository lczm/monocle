use std::collections::HashMap;

use crate::{
    BinaryOp, Expr, Program, Statement, Type, UnaryOp,
    ir::{
        BlockId, Function, FunctionBuilder, Instruction, IrError, Module, Operand, Terminator,
        ValueId,
    },
    parser,
};

pub fn lower(program: &Program) -> Result<Module, IrError> {
    let function_returns: HashMap<String, Type> = program
        .functions
        .iter()
        .map(|function| (function.name.name.clone(), function.return_type.clone()))
        .collect();

    let mut functions = Vec::new();
    for function in &program.functions {
        functions.push(lower_function(function, &function_returns)?);
    }
    Ok(Module { functions })
}

fn lower_function(
    function: &parser::Function,
    function_returns: &HashMap<String, Type>,
) -> Result<Function, IrError> {
    let param_types: Vec<Type> = function.params.iter().map(|(ty, _)| ty.clone()).collect();

    // lower the body of the function
    let mut lowerer = AstLowerer {
        builder: FunctionBuilder::new(
            &function.name.name,
            &param_types,
            function.return_type.clone(),
        ),
        scopes: vec![HashMap::new()],
        loops: vec![],
        function_returns: function_returns.clone(),
    };

    let params = lowerer.builder.params().to_vec();
    // for each (type, param) and (identifier)
    for ((ty, param_value), (_, identifier)) in params.iter().zip(&function.params) {
        // set name for readability
        lowerer.builder.set_name(*param_value, &identifier.name);
        let slot = lowerer.builder.temp(ty.clone());
        lowerer.builder.push(Instruction::Alloca {
            dst: slot,
            ty: ty.clone(),
        });
        lowerer.builder.push(Instruction::Store {
            addr: Operand::Value(slot),
            value: Operand::Value(*param_value),
            ty: ty.clone(),
        });
        // haven't lowered the body, there is guaranteed to be the initialized scope
        lowerer.scopes[0].insert(identifier.name.clone(), (slot, ty.clone()));
    }

    // lower the body of the function
    lowerer.lower_statements(&function.body)?;

    // if it does not include a return, we hardcode a return 0 for now
    if !lowerer.builder.is_terminated() {
        // make every function end in a terminator
        let ty = function.return_type.clone();
        let zero = lowerer.builder.temp(ty.clone());
        lowerer.builder.push(Instruction::Const {
            dst: zero,
            value: 0,
            ty,
        });
        lowerer
            .builder
            .set_term(Terminator::Return(Some(Operand::Value(zero))));
    }

    lowerer.builder.finish()
}

struct LoopTargets {
    break_to: BlockId,
    continue_to: BlockId,
}

struct AstLowerer {
    builder: FunctionBuilder,
    scopes: Vec<HashMap<String, (ValueId, Type)>>,
    loops: Vec<LoopTargets>,
    function_returns: HashMap<String, Type>,
}

impl AstLowerer {
    fn lower_statements(&mut self, statements: &[Statement]) -> Result<(), IrError> {
        for statement in statements {
            self.lower_statement(statement)?;
        }
        Ok(())
    }

    fn lower_statement(&mut self, statement: &Statement) -> Result<(), IrError> {
        if self.builder.is_terminated() {
            return Ok(());
        }

        match statement {
            Statement::Return(expr) => {
                let value = self.lower_expr(expr)?;
                self.builder.set_term(Terminator::Return(Some(value)));
                Ok(())
            }
            Statement::Expr(expr) => {
                self.lower_expr(expr)?;
                Ok(())
            }
            Statement::Block(block) => {
                self.scopes.push(HashMap::new());
                let result = self.lower_statements(&block.statements);
                self.scopes.pop();
                result
            }
            Statement::Decl(ty, identifier) => {
                let slot = self.builder.temp(ty.clone());
                self.builder.set_name(slot, &identifier.name);
                self.builder.push(Instruction::Alloca {
                    dst: slot,
                    ty: ty.clone(),
                });
                self.scopes
                    .last_mut()
                    .expect("scope stack is never empty")
                    .insert(identifier.name.clone(), (slot, ty.clone()));
                Ok(())
            }
            Statement::DeclAssignment(ty, identifier, expr) => {
                let slot = self.builder.temp(ty.clone());
                self.builder.set_name(slot, &identifier.name);
                self.builder.push(Instruction::Alloca {
                    dst: slot,
                    ty: ty.clone(),
                });
                self.scopes
                    .last_mut()
                    .expect("scope stack is never empty")
                    .insert(identifier.name.clone(), (slot, ty.clone()));
                let value = self.lower_expr(expr)?;
                self.builder.push(Instruction::Store {
                    addr: Operand::Value(slot),
                    value,
                    ty: ty.clone(),
                });
                Ok(())
            }
            Statement::If {
                condition,
                then,
                else_stmt,
            } => {
                let cond = self.lower_expr(condition)?;
                let then_block = self.builder.new_block("if_then");
                let else_block = self.builder.new_block("if_else");
                let end_block = self.builder.new_block("if_end");

                // set the terminator for the entire block itself
                self.builder.set_term(Terminator::CondBr {
                    cond,
                    then_block,
                    else_block,
                });

                // switch to the then block and set terminator to jump to if_end
                self.builder.switch_to(then_block);
                self.lower_statement(then)?;
                if !self.builder.is_terminated() {
                    self.builder.set_term(Terminator::Jump(end_block));
                }

                // switch to the else block and set terminator to jump to if_end
                self.builder.switch_to(else_block);
                if let Some(else_stmt) = else_stmt {
                    self.lower_statement(else_stmt)?;
                }
                if !self.builder.is_terminated() {
                    self.builder.set_term(Terminator::Jump(end_block));
                }

                self.builder.switch_to(end_block);
                Ok(())
            }
            Statement::While { condition, body } => {
                let cond_block = self.builder.new_block("while_cond");
                let body_block = self.builder.new_block("while_body");
                let end_block = self.builder.new_block("while_end");

                // at the start of the while condition, jump to the condition block
                self.builder.set_term(Terminator::Jump(cond_block));

                // lower it and set terminator to either go to the body or end if condition is falsey
                self.builder.switch_to(cond_block);
                let cond = self.lower_expr(condition)?;
                self.builder.set_term(Terminator::CondBr {
                    cond,
                    then_block: body_block,
                    else_block: end_block,
                });

                // body block
                self.builder.switch_to(body_block);
                // break in loop -> go to end
                // continue in loop -> go to startk
                self.loops.push(LoopTargets {
                    break_to: end_block,
                    continue_to: cond_block,
                });
                self.lower_statement(body)?;
                self.loops.pop();
                if !self.builder.is_terminated() {
                    self.builder.set_term(Terminator::Jump(cond_block));
                }

                self.builder.switch_to(end_block);
                Ok(())
            }
            Statement::For {
                init,
                condition,
                update,
                body,
            } => {
                self.scopes.push(HashMap::new());

                // init runs only once
                if let Some(init) = init {
                    self.lower_statement(init)?;
                }

                let cond_block = self.builder.new_block("for_cond");
                let body_block = self.builder.new_block("for_body");
                let update_block = self.builder.new_block("for_update");
                let end_block = self.builder.new_block("for_end");

                self.builder.set_term(Terminator::Jump(cond_block));
                self.builder.switch_to(cond_block);
                // if condition exists, then create condition block, otherwise jump to body
                if let Some(condition) = condition {
                    let cond = self.lower_expr(condition)?;
                    self.builder.set_term(Terminator::CondBr {
                        cond,
                        then_block: body_block,
                        else_block: end_block,
                    });
                } else {
                    self.builder.set_term(Terminator::Jump(body_block));
                }

                self.builder.switch_to(body_block);
                self.loops.push(LoopTargets {
                    break_to: end_block,
                    continue_to: update_block,
                });
                self.lower_statement(body)?;
                self.loops.pop();
                // if no returns in the middle of block, then run the update init
                // like the typical i++
                if !self.builder.is_terminated() {
                    self.builder.set_term(Terminator::Jump(update_block));
                }

                self.builder.switch_to(update_block);
                if let Some(update) = update {
                    self.lower_expr(update)?;
                }
                // jump back to condition, if its false, then the condition block will jump to end
                self.builder.set_term(Terminator::Jump(cond_block));

                self.builder.switch_to(end_block);

                self.scopes.pop();
                Ok(())
            }
            Statement::Break => {
                let break_target = self
                    .loops
                    .last()
                    .expect("break outside loop passed analysis")
                    .break_to;
                self.builder.set_term(Terminator::Jump(break_target));
                Ok(())
            }
            Statement::Continue => {
                let continue_target = self
                    .loops
                    .last()
                    .expect("continue outside loop passed analysis")
                    .continue_to;
                self.builder.set_term(Terminator::Jump(continue_target));
                Ok(())
            }
        }
    }

    fn lower_expr(&mut self, expr: &Expr) -> Result<Operand, IrError> {
        match expr {
            Expr::Integer(value) => {
                let ty = self.expr_type(expr);
                let dst = self.builder.temp(ty.clone());
                self.builder.push(Instruction::Const {
                    dst,
                    value: *value,
                    ty,
                });
                Ok(Operand::Value(dst))
            }
            Expr::Variable(identifier) => {
                let (slot, ty) = self.lookup(&identifier.name);
                let dst = self.builder.temp(ty.clone());
                self.builder.push(Instruction::Load {
                    dst,
                    addr: Operand::Value(slot),
                    ty,
                });
                Ok(Operand::Value(dst))
            }
            Expr::Binary { op, lhs, rhs } => {
                if matches!(op, parser::BinaryOp::And | parser::BinaryOp::Or) {
                    return self.lower_short_circuit(*op, lhs, rhs);
                }

                let lhs = self.lower_expr(lhs)?;
                let rhs = self.lower_expr(rhs)?;
                let ty = self.expr_type(expr);
                let dst = self.builder.temp(ty.clone());
                self.builder.push(Instruction::Binary {
                    dst,
                    op: *op,
                    lhs,
                    rhs,
                    ty,
                });
                Ok(Operand::Value(dst))
            }
            Expr::Unary { op, operand } => {
                let ty = self.expr_type(expr);
                let rhs = self.lower_expr(operand)?;
                let dst = self.builder.temp(ty.clone());
                self.builder.push(Instruction::Unary {
                    dst,
                    op: *op,
                    src: rhs,
                    ty,
                });
                Ok(Operand::Value(dst))
            }
            Expr::Assign(lhs, rhs) => {
                match lhs.as_ref() {
                    Expr::Variable(identifier) => {
                        let rhs = self.lower_expr(rhs)?;
                        let (slot, ty) = self.lookup(&identifier.name);
                        self.builder.push(Instruction::Store {
                            addr: Operand::Value(slot),
                            value: rhs,
                            ty: ty.clone(),
                        });
                        // the value of an assignment expr is the stored value
                        // but converted to the lhs type (ty) via identifier lookup
                        let dst = self.builder.temp(ty.clone());
                        self.builder.push(Instruction::Load {
                            dst,
                            addr: Operand::Value(slot),
                            ty,
                        });
                        Ok(Operand::Value(dst))
                    }
                    // *ptr = value
                    // assignment always returns the assigned value
                    Expr::Deref(ptr) => {
                        let ty = self.expr_type(lhs);
                        let lhs = self.lower_expr(ptr)?;
                        let rhs = self.lower_expr(rhs)?;
                        self.builder.push(Instruction::StoreDeref {
                            addr: lhs,
                            value: rhs,
                            ty: ty.clone(),
                        });
                        // same as variable, need to convert into the lhs type
                        let dst = self.builder.temp(ty.clone());
                        self.builder
                            .push(Instruction::LoadDeref { dst, addr: lhs, ty });
                        Ok(Operand::Value(dst))
                    }
                    _ => unreachable!(),
                }
            }
            Expr::Call(callee, args) => {
                let mut lowered_args = Vec::new();
                for arg in args {
                    lowered_args.push(self.lower_expr(arg)?);
                }

                // use the return type of the function as what the call will return
                let ty = self.expr_type(expr);
                let dst = self.builder.temp(ty.clone());
                self.builder.push(Instruction::Call {
                    dst: Some(dst),
                    callee: callee.name.clone(),
                    args: lowered_args,
                    return_ty: ty,
                });
                Ok(Operand::Value(dst))
            }
            // &x, x is either a variable or
            // &*ptr = ptr, so some pointer
            Expr::AddressOf(operand) => match operand.as_ref() {
                Expr::Variable(identifier) => {
                    // the identifier must exist
                    let (slot, ty) = self.lookup(&identifier.name);
                    // type here is a ptr to the identifier's type, not the idnetifier type itself
                    let dst = self.builder.temp(Type::Ptr(Box::new(ty)));
                    // store where the slot is held onto dst
                    self.builder.push(Instruction::SlotAddr { slot, dst });
                    Ok(Operand::Value(dst))
                }
                Expr::Deref(inner) => self.lower_expr(inner),
                // todo : analysis should reject these
                _ => todo!("only variables and deref exprs can be addressed"),
            },
            // (*ptr)
            Expr::Deref(operand) => {
                // get the address and type of what is being derefed
                let addr = self.lower_expr(operand)?;
                let ty = self.expr_type(expr);
                let dst = self.builder.temp(ty.clone());
                // put the address and the destination the output will go when derefed
                self.builder.push(Instruction::LoadDeref { dst, addr, ty });
                Ok(Operand::Value(dst))
            }
        }
    }

    fn lower_short_circuit(
        &mut self,
        op: parser::BinaryOp,
        lhs: &Expr,
        rhs: &Expr,
    ) -> Result<Operand, IrError> {
        let ty = Type::Int;
        let result = self.builder.temp(ty.clone());

        // lower lhs first
        let lhs_value = self.lower_expr(lhs)?;

        let rhs_block = self.builder.new_block("logic_rhs");
        // short block is to skip rhs when we can to shortcircuit
        let short_block = self.builder.new_block("logic_short");
        let done_block = self.builder.new_block("logic_done");

        // need rhs when lhs is true for &&
        // need rhs when lhs is false for ||
        let is_and = matches!(op, BinaryOp::And); // &&
        let (then_block, else_block) = if is_and {
            (rhs_block, short_block)
        } else {
            // ||
            (short_block, rhs_block)
        };
        let short_const = if is_and { 0 } else { 1 };
        self.builder.set_term(Terminator::CondBr {
            cond: lhs_value,
            then_block,
            else_block,
        });

        // result for the short block is either 0(&&) or 1(||)
        // 0 (&&) because if && jumps to short it means lhs is false
        // 1 (||) because if || jumps to short it means lhs is true
        self.builder.switch_to(short_block);
        let short_value = self.builder.temp(ty.clone());
        self.builder.push(Instruction::Const {
            dst: short_value,
            value: short_const,
            ty: ty.clone(),
        });
        self.builder.push(Instruction::Copy {
            dst: result,
            src: Operand::Value(short_value),
            ty: ty.clone(),
        });
        self.builder.set_term(Terminator::Jump(done_block));

        // in the case that we cannot short circuit, we have to evaluate rhs
        self.builder.switch_to(rhs_block);
        // rhs need to evaluate to 0 or 1
        // any nonzero needs to be normalized to 1 via (!(!x))
        let rhs_value = self.lower_expr(rhs)?;

        let once = self.builder.temp(ty.clone());
        self.builder.push(Instruction::Unary {
            dst: once,
            op: UnaryOp::Not,
            src: rhs_value,
            ty: ty.clone(),
        });
        let twice = self.builder.temp(ty.clone());
        self.builder.push(Instruction::Unary {
            dst: twice,
            op: UnaryOp::Not,
            src: Operand::Value(once),
            ty: ty.clone(),
        });

        // then copy the value out into the result
        self.builder.push(Instruction::Copy {
            dst: result,
            src: Operand::Value(twice),
            ty,
        });
        self.builder.set_term(Terminator::Jump(done_block));

        self.builder.switch_to(done_block);
        Ok(Operand::Value(result))
    }

    fn lookup(&self, name: &str) -> (ValueId, Type) {
        // look from inner to outer, for each scope try to get the first name
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .expect("undefined variable passed analysis")
    }

    fn expr_type(&self, expr: &Expr) -> Type {
        match expr {
            // if the literal doesn't fit in an integer, then put it into long
            // e.g. `4294967295 > 0` is true in C: the literal is long, so it's
            // read with ld, but if its typed int then it would be read with lw
            Expr::Integer(value) => {
                if *value > i32::MAX as i64 {
                    Type::Long
                } else {
                    Type::Int
                }
            }
            Expr::Variable(identifier) => self.lookup(&identifier.name).1,
            Expr::Assign(lhs, _) => self.expr_type(lhs),
            Expr::Call(identifier, _) => self.function_returns[&identifier.name].clone(),
            Expr::Unary { op, operand } => match op {
                // not (!) always returns an int, (0 or 1), more like a boolean realistically
                UnaryOp::Not => Type::Int,
                // anything else (-, +, ~) will just keep the original operand's type
                _ => match self.expr_type(operand) {
                    Type::Char => Type::Int,
                    ty => ty,
                },
            },
            Expr::Binary { op, lhs, rhs } => match op {
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::And
                | BinaryOp::Or => Type::Int,
                BinaryOp::ShiftLeft | BinaryOp::ShiftRight => match self.expr_type(lhs) {
                    Type::Long => Type::Long,
                    Type::Char | Type::Int => Type::Int,
                    Type::Ptr(_) => todo!(),
                },
                _ => {
                    // promotion of types, eg. int + long = long
                    let lhs = self.expr_type(lhs);
                    let rhs = self.expr_type(rhs);
                    if lhs == Type::Long || rhs == Type::Long {
                        Type::Long
                    } else {
                        Type::Int
                    }
                }
            },
            Expr::AddressOf(expr) => Type::Ptr(Box::new(self.expr_type(expr))),
            Expr::Deref(expr) => match self.expr_type(expr) {
                // you can only dereference a pointe    r
                // e.g. *ptr, if it isn't a ptr, then this is an error
                // deref to unbox the type
                // (that should probably be caught on analysis)
                Type::Ptr(inner) => *inner,
                _ => unreachable!("deref of non-pointer passed analysis"),
            },
        }
    }
}

#[cfg(test)]
mod tests;
