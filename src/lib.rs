mod analysis;
mod codegen;
mod errors;
mod lexer;
mod parser;

pub use codegen::codegen;
pub use errors::{AnalysisError, AppError, CodegenError, LexError, ParseError};
pub use lexer::{Token, TokenKind};
pub use parser::{BinaryOp, Block, Expr, Function, Identifier, Program, Statement, UnaryOp};

pub fn lex(source: &str) -> Result<Vec<Token>, AppError> {
    lexer::lex(source).map_err(|e| AppError::from(Box::new(e)))
}

pub fn parse(tokens: Vec<Token>, source: &str) -> Result<Program, AppError> {
    parser::Parser::new(tokens, source)
        .parse_program()
        .map_err(|e| AppError::from(Box::new(e)))
}

pub fn analyze(statements: &[Statement], source: &str) -> Result<(), AnalysisError> {
    analysis::analyze(statements, source)
}
