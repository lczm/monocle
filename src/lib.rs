mod analysis;
mod ast_codegen;
mod codegen;
mod errors;
pub mod ir;
mod lexer;
pub mod lower;
mod parser;

pub use ast_codegen::ast_codegen;
pub use codegen::codegen;
pub use errors::{AnalysisError, AppError, CodegenError, LexError, ParseError};
pub use lexer::{Token, TokenKind};
pub use parser::{BinaryOp, Block, Expr, Function, Identifier, Program, Statement, Type, UnaryOp};

pub fn lex(source: &str) -> Result<Vec<Token>, AppError> {
    lexer::lex(source).map_err(|e| AppError::from(Box::new(e)))
}

pub fn parse(tokens: Vec<Token>, source: &str) -> Result<Program, AppError> {
    parser::Parser::new(tokens, source)
        .parse_program()
        .map_err(|e| AppError::from(Box::new(e)))
}

#[allow(clippy::result_large_err)]
pub fn analyze(program: &Program, source: &str) -> Result<(), AnalysisError> {
    analysis::analyze(program, source)
}
