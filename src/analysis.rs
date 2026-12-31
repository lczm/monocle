#![allow(clippy::result_large_err)]

use std::collections::{HashMap, HashSet};

use miette::NamedSource;

use crate::{
    Program,
    errors::AnalysisError,
    parser::{Block, Expr, Identifier, Statement},
};

// name resolution check over AST
pub(crate) fn analyze(program: &Program, source: &str) -> Result<(), AnalysisError> {
    // function name to arity
    let mut functions: HashMap<&str, usize> = HashMap::new();
    for function in &program.functions {
        if functions
            .insert(function.name.name.as_str(), function.params.len())
            .is_some()
        {
            return Err(AnalysisError::DuplicateFunction {
                src: NamedSource::new("input", source.to_string()),
                span: function.name.span,
                name: function.name.name.clone(),
            });
        }
        // temporary for now
        if function.params.len() > 8 {
            return Err(AnalysisError::TooManyParams {
                src: NamedSource::new("input", source.to_string()),
                span: function.name.span,
                name: function.name.name.clone(),
                count: function.params.len(),
            });
        }
    }

    for function in &program.functions {
        // each function gets their own scope
        let mut scopes: Vec<HashSet<String>> = vec![HashSet::new()];

        for param in &function.params {
            declare(&param.1, &mut scopes, source)?;
        }

        // pass scope stack through
        // statements can push and pop scopes along the way like blocks
        // the last scope is the current scope
        for statement in &function.body {
            check_stmt(statement, &mut scopes, &functions, source, 0)?
        }
    }

    Ok(())
}

// the scope stack owns its names, so the walk holds no borrow from the AST
fn check_stmt(
    statement: &Statement,
    scopes: &mut Vec<HashSet<String>>,
    functions: &HashMap<&str, usize>,
    source: &str,
    loop_depth: usize,
) -> Result<(), AnalysisError> {
    match statement {
        Statement::Expr(expr) | Statement::Return(expr) => {
            check_expr(expr, scopes, functions, source)
        }
        Statement::Decl(_ty, identifier) => declare(identifier, scopes, source),
        Statement::DeclAssignment(_ty, identifier, value) => {
            // declare then check the expression that is initialized
            declare(identifier, scopes, source)?;
            check_expr(value, scopes, functions, source)
        }
        Statement::If {
            condition,
            then,
            else_stmt,
        } => {
            check_expr(condition, scopes, functions, source)?;
            check_stmt(then, scopes, functions, source, loop_depth)?;
            // only if there is an else statement then check
            if let Some(else_stmt) = else_stmt {
                check_stmt(else_stmt, scopes, functions, source, loop_depth)?;
            }
            Ok(())
        }
        Statement::While { condition, body } => {
            check_expr(condition, scopes, functions, source)?;
            check_stmt(body, scopes, functions, source, loop_depth + 1)
        }
        Statement::For {
            init,
            condition,
            update,
            body,
        } => {
            // push a new scope in so the initializers in the for loop is within a new scope
            // of their own
            scopes.push(HashSet::new());
            if let Some(init) = init {
                check_stmt(init, scopes, functions, source, loop_depth)?;
            }
            if let Some(condition) = condition {
                check_expr(condition, scopes, functions, source)?;
            }
            if let Some(update) = update {
                check_expr(update, scopes, functions, source)?;
            }
            check_stmt(body, scopes, functions, source, loop_depth + 1)?;
            scopes.pop();
            Ok(())
        }
        // only a loop can jump; a block does not reset the depth
        Statement::Break | Statement::Continue => {
            if loop_depth == 0 {
                let keyword = if matches!(statement, Statement::Break) {
                    "break"
                } else {
                    "continue"
                };
                return Err(AnalysisError::LoopControlOutsideLoop { keyword });
            }
            Ok(())
        }
        Statement::Block(Block { statements }) => {
            // a block is a new scope: its names must disappear when it ends
            scopes.push(HashSet::new());
            // the pop must run even when a statement inside fails
            for statement in statements {
                check_stmt(statement, scopes, functions, source, loop_depth)?;
            }
            scopes.pop();
            Ok(())
        }
    }
}

// an identifier being used must be declared in some scope
// we check the scope inside out
fn check_identifier(
    identifier: &Identifier,
    scopes: &[HashSet<String>],
    source: &str,
) -> Result<(), AnalysisError> {
    for scope in scopes.iter().rev() {
        if scope.contains(identifier.name.as_str()) {
            return Ok(());
        }
    }
    Err(AnalysisError::UndefinedVariable {
        src: NamedSource::new("input", source.to_string()),
        span: identifier.span,
        name: identifier.name.clone(),
    })
}

fn check_expr(
    expr: &Expr,
    scopes: &[HashSet<String>],
    functions: &HashMap<&str, usize>,
    source: &str,
) -> Result<(), AnalysisError> {
    match expr {
        Expr::Unary { op: _, operand } => check_expr(operand, scopes, functions, source),
        Expr::Binary { op: _, lhs, rhs } => {
            check_expr(lhs, scopes, functions, source)?;
            check_expr(rhs, scopes, functions, source)
        }
        Expr::Variable(ident) => check_identifier(ident, scopes, source),
        Expr::Integer(_) => Ok(()),
        Expr::Assign(lhs, value) => {
            // same check as the statement form: writing needs the name declared
            check_expr(lhs, scopes, functions, source)?;
            check_expr(value, scopes, functions, source)
        }
        Expr::Call(callee, arguments) => {
            let Some(&function_arity) = functions.get(callee.name.as_str()) else {
                return Err(AnalysisError::UndefinedFunction {
                    src: NamedSource::new("input", source.to_string()),
                    span: callee.span,
                    name: callee.name.clone(),
                });
            };
            if function_arity != arguments.len() {
                return Err(AnalysisError::ArityMismatch {
                    src: NamedSource::new("input", source.to_string()),
                    span: callee.span,
                    name: callee.name.clone(),
                    expected: function_arity,
                    actual: arguments.len(),
                });
            }

            arguments
                .iter()
                .try_for_each(|argument| check_expr(argument, scopes, functions, source))
        }
        Expr::AddressOf(expr) => check_expr(expr, scopes, functions, source),
        Expr::Deref(expr) => check_expr(expr, scopes, functions, source),
    }
}

// possible optimization is to borrow the names &'a str instead of cloning each
fn declare(
    identifier: &Identifier,
    scopes: &mut [HashSet<String>],
    source: &str,
) -> Result<(), AnalysisError> {
    // only happens if we pop the global scope which never happens
    let innermost = scopes
        .last_mut()
        .expect("popped global scope, should never happen");
    if !innermost.insert(identifier.name.clone()) {
        return Err(AnalysisError::DuplicateDeclaration {
            src: NamedSource::new("input", source.to_string()),
            span: identifier.span,
            name: identifier.name.clone(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
