use std::{iter::Peekable, vec::IntoIter};

use miette::{NamedSource, SourceSpan};

use crate::{
    errors::ParseError,
    lexer::{Token, TokenKind},
};

#[derive(Debug)]
pub struct Identifier {
    pub name: String,
    pub span: SourceSpan,
}

// span is provenance (for error reporting), not identity: two identifiers
// are equal if their names are, so tests can compare ASTs without
// hardcoding byte offsets.
impl PartialEq for Identifier {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

#[derive(Debug, PartialEq)]
pub enum Expr {
    Integer(i64),
    Variable(Identifier),
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    AddressOf(Box<Expr>),
    Deref(Box<Expr>),
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    // "lvalue = expr", an assignment is an expression like in C, so it can
    // appear anywhere an expression can, e.g. a for-loop update
    // a box because *y = 10 is valid, and *y is an expr
    Assign(Box<Expr>, Box<Expr>),
    Call(Identifier, Vec<Expr>),
}

#[derive(Debug, PartialEq)]
pub enum Statement {
    Expr(Expr),
    Return(Expr),
    // todo: this will be changed to parsing some type in the future
    // declarations, but hardcoded to int for now
    Decl(Type, Identifier),
    // "int x = expr;"
    DeclAssignment(Type, Identifier, Expr),
    // "if (expr) stmt" or "if (expr) stmt else stmt"
    If {
        condition: Expr,
        then: Box<Statement>,
        else_stmt: Option<Box<Statement>>,
    },
    // "while (expr) stmt"
    While {
        condition: Expr,
        body: Box<Statement>,
    },
    // "for (stmt; expr; expr) stmt"
    For {
        init: Option<Box<Statement>>,
        condition: Option<Expr>,
        update: Option<Expr>,
        body: Box<Statement>,
    },
    // "break;" and "continue;"
    Break,
    Continue,
    // "{ ... }"
    Block(Block),
}

// a "{ ... }" block of statements
#[derive(Debug, PartialEq)]
pub struct Block {
    pub statements: Vec<Statement>,
}

#[derive(Debug, PartialEq)]
pub struct Program {
    pub functions: Vec<Function>,
}

#[derive(Debug, PartialEq)]
pub struct Function {
    pub name: Identifier,
    pub body: Vec<Statement>,
    pub params: Vec<(Type, Identifier)>,
    pub return_type: Type,
}

// add the rest of the types as they come
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Type {
    Char,
    Int,
    Long,
    Ptr(Box<Type>),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum UnaryOp {
    Plus,
    Minus,
    Not,
    BitNot,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
}

impl Type {
    pub fn size(&self) -> usize {
        match self {
            Type::Char => 1,
            Type::Int => 4,
            Type::Long => 8,
            Type::Ptr(_) => 8,
        }
    }

    pub fn pointee(&self) -> Option<&Type> {
        match self {
            Type::Ptr(inner) => Some(inner),
            _ => None,
        }
    }
}

pub(crate) struct Parser<'a> {
    iter: Peekable<IntoIter<Token>>,
    src: &'a str,
}

// the lower the function in the call tree, the higher precedence it has
// for example : additive = multiplicative (("+" | "-") multiplicative)*
// just says that multiplicative has a higher precedence
impl<'a> Parser<'a> {
    pub(crate) fn new(tokens: Vec<Token>, source: &'a str) -> Self {
        Self {
            iter: tokens.into_iter().peekable(),
            src: source,
        }
    }

    pub(crate) fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut functions = Vec::new();
        // todo: add name check for collision in the future
        while self.peek().is_some() {
            functions.push(self.parse_function()?);
        }

        // an empty translation unit has no entry point
        if functions.is_empty() {
            return Err(self.expected_error("a type"));
        }

        Ok(Program { functions })
    }

    fn parse_function(&mut self) -> Result<Function, ParseError> {
        let mut statements = Vec::new();

        let return_type = self.parse_type()?;
        let name = match self.peek() {
            Some(TokenKind::Identifier(name)) => {
                let span = self.iter.peek().unwrap().span;
                self.iter.next();
                Identifier { name, span }
            }
            _ => return Err(self.expected_error("a function name")),
        };
        self.expect(TokenKind::LParen, "'('")?;

        // parse identifiers for function parameters
        let mut parameters = Vec::new();
        // if there are parameters to parse, otherwise just consume it
        if self.peek() != Some(TokenKind::RParen) {
            loop {
                // todo : update this for when we have proper types
                let param_type = self.parse_type()?;
                let parameter = match self.peek() {
                    Some(TokenKind::Identifier(name)) => {
                        let span = self.iter.peek().unwrap().span;
                        self.iter.next();
                        Identifier { name, span }
                    }
                    _ => return Err(self.expected_error("a parameter identifier")),
                };
                parameters.push((param_type, parameter));

                // there is more parameters, consume comma and restart
                if self.peek() == Some(TokenKind::Comma) {
                    self.iter.next();
                } else {
                    break;
                }
            }
        }
        self.expect(TokenKind::RParen, "')'")?;
        self.expect(TokenKind::LBrace, "'{'")?;

        while self.peek() != Some(TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(self.expected_error("a statement or '}'"));
            }
            statements.push(self.parse_stmt()?);
        }
        self.expect(TokenKind::RBrace, "'}'")?;

        Ok(Function {
            name,
            body: statements,
            params: parameters,
            return_type,
        })
    }

    // stmts are
    //     | "x = expr;" | "int x = expr;" | "int x;" | "return expr;" | "expr;"
    //     | "if (expr) stmt" or "if (expr) stmt else stmt"
    //     | "while (expr) stmt" | "for (stmt?; expr?; expr?) stmt"
    //     | "break;" | "continue;"
    //     | "{ ... }"
    fn parse_stmt(&mut self) -> Result<Statement, ParseError> {
        if self.peek() == Some(TokenKind::If) {
            self.iter.next();
            // condition
            self.expect(TokenKind::LParen, "'('")?;
            let condition = self.parse_expr()?;
            self.expect(TokenKind::RParen, "')'")?;

            // then, if there is a brace then this would be a block statement
            // but for now this would just be a single statement
            let then = Box::new(self.parse_stmt()?);

            // else is optional
            let else_stmt = if self.peek() == Some(TokenKind::Else) {
                self.iter.next();
                Some(Box::new(self.parse_stmt()?))
            } else {
                None
            };
            return Ok(Statement::If {
                condition,
                then,
                else_stmt,
            });
        }

        // while loops: "while (expr) stmt"
        if self.peek() == Some(TokenKind::While) {
            self.iter.next();
            self.expect(TokenKind::LParen, "'('")?;
            let condition = self.parse_expr()?;
            self.expect(TokenKind::RParen, "')'")?;
            let body = Box::new(self.parse_stmt()?);
            return Ok(Statement::While { condition, body });
        }

        // for loops
        if self.peek() == Some(TokenKind::For) {
            self.iter.next();
            self.expect(TokenKind::LParen, "'('")?;

            // init is a statement, but it can also just be empty
            let init = if self.peek() == Some(TokenKind::Semicolon) {
                self.iter.next();
                None
            } else {
                Some(Box::new(self.parse_stmt()?))
            };

            // condition is an expression but can also be empty
            let condition = if self.peek() == Some(TokenKind::Semicolon) {
                None
            } else {
                Some(self.parse_expr()?)
            };
            self.expect(TokenKind::Semicolon, "';'")?;

            // update is an expression but can also be empty
            let update = if self.peek() == Some(TokenKind::RParen) {
                None
            } else {
                Some(self.parse_expr()?)
            };
            self.expect(TokenKind::RParen, "')'")?;

            let body = Box::new(self.parse_stmt()?);
            return Ok(Statement::For {
                init,
                condition,
                update,
                body,
            });
        }

        // "break;" and "continue;", legality is checked by analysis
        if self.peek() == Some(TokenKind::Break) {
            self.iter.next();
            self.expect(TokenKind::Semicolon, "';'")?;
            return Ok(Statement::Break);
        }
        if self.peek() == Some(TokenKind::Continue) {
            self.iter.next();
            self.expect(TokenKind::Semicolon, "';'")?;
            return Ok(Statement::Continue);
        }

        // return expressions
        if self.peek() == Some(TokenKind::Return) {
            self.iter.next();
            let expr = self.parse_expr()?;
            self.expect(TokenKind::Semicolon, "';'")?;
            return Ok(Statement::Return(expr));
        }

        // declarations like "int x;" and "int x = expr;"
        if self
            .peek()
            .is_some_and(|kind| type_for_token(&kind).is_some())
        {
            let ty = self.parse_type()?;
            if let Some(TokenKind::Identifier(name)) = self.peek() {
                let span = self.iter.peek().unwrap().span;
                self.iter.next();
                let ident = Identifier { name, span };
                if self.peek() == Some(TokenKind::Equal) {
                    self.iter.next();
                    let value = self.parse_expr()?;
                    self.expect(TokenKind::Semicolon, "';'")?;
                    return Ok(Statement::DeclAssignment(ty, ident, value));
                }
                self.expect(TokenKind::Semicolon, "';'")?;
                return Ok(Statement::Decl(ty, ident));
            }
            return Err(self.expected_error("an identifier after a type"));
        }

        if self.peek() == Some(TokenKind::LBrace) {
            self.iter.next();
            let mut statements = Vec::new();
            while self.peek() != Some(TokenKind::RBrace) {
                if self.peek().is_none() {
                    return Err(self.expected_error("a statement or '}'"));
                }
                statements.push(self.parse_stmt()?);
            }
            // consume the right brace
            self.iter.next();
            return Ok(Statement::Block(Block { statements }));
        }

        let expr = self.parse_expr()?;

        // statements should consume their own ;
        self.expect(TokenKind::Semicolon, "';'")?;
        Ok(Statement::Expr(expr))
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_assignment()
    }

    // assignment = logical_or | lvalue "=" assignment
    fn parse_assignment(&mut self) -> Result<Expr, ParseError> {
        let lhs = self.parse_logical_or()?;
        if self.peek() == Some(TokenKind::Equal) {
            self.iter.next();
            let rhs = self.parse_assignment()?;
            if is_lvalue(&lhs) {
                return Ok(Expr::Assign(Box::new(lhs), Box::new(rhs)));
            }
            return Err(self.expected_error("a valid lvalue expression on the left of '='"));
        }
        Ok(lhs)
    }

    // logical_or = logical_and (("||") logical_and)*
    fn parse_logical_or(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_logical_and()?;
        while let Some(TokenKind::OrOr) = self.peek() {
            self.iter.next();
            let rhs = self.parse_logical_and()?;
            lhs = Expr::Binary {
                op: BinaryOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // logical_and = bitwise_or (("&&") bitwise_or)*
    fn parse_logical_and(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_bitwise_or()?;
        while let Some(TokenKind::AndAnd) = self.peek() {
            self.iter.next();
            let rhs = self.parse_bitwise_or()?;
            lhs = Expr::Binary {
                op: BinaryOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // bitwise_or = bitwise_xor (("|") bitwise_xor)*
    fn parse_bitwise_or(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_bitwise_xor()?;
        while let Some(TokenKind::Pipe) = self.peek() {
            self.iter.next();
            let rhs = self.parse_bitwise_xor()?;
            lhs = Expr::Binary {
                op: BinaryOp::BitOr,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // bitwise_xor = bitwise_and (("^") bitwise_and)*
    fn parse_bitwise_xor(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_bitwise_and()?;
        while let Some(TokenKind::Caret) = self.peek() {
            self.iter.next();
            let rhs = self.parse_bitwise_and()?;
            lhs = Expr::Binary {
                op: BinaryOp::BitXor,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // bitwise_and = equality (("&") equality)*
    fn parse_bitwise_and(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_equality()?;
        while let Some(TokenKind::Ampersand) = self.peek() {
            self.iter.next();
            let rhs = self.parse_equality()?;
            lhs = Expr::Binary {
                op: BinaryOp::BitAnd,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // equality = relational (("==" | "!=") relational)*
    fn parse_equality(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_relational()?;
        loop {
            let op = match self.peek() {
                Some(TokenKind::EqualEqual) => BinaryOp::Equal,
                Some(TokenKind::BangEqual) => BinaryOp::NotEqual,
                _ => break,
            };
            self.iter.next();
            let rhs = self.parse_relational()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // relational = shift (("<" | "<=" | ">" | ">=") shift)*
    fn parse_relational(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_shift()?;
        loop {
            let op = match self.peek() {
                Some(TokenKind::Less) => BinaryOp::Less,
                Some(TokenKind::LessEqual) => BinaryOp::LessEqual,
                Some(TokenKind::Greater) => BinaryOp::Greater,
                Some(TokenKind::GreaterEqual) => BinaryOp::GreaterEqual,
                _ => break,
            };
            self.iter.next();
            let rhs = self.parse_shift()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // shift = additive (("<<" | ">>") additive)*
    fn parse_shift(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_additive()?;
        loop {
            let op = match self.peek() {
                Some(TokenKind::LessLess) => BinaryOp::ShiftLeft,
                Some(TokenKind::GreaterGreater) => BinaryOp::ShiftRight,
                _ => break,
            };
            self.iter.next();
            let rhs = self.parse_additive()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // additive = multiplicative (("+" | "-") multiplicative)*
    fn parse_additive(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_multiplicative()?;
        loop {
            let op = match self.peek() {
                Some(TokenKind::Plus) => BinaryOp::Add,
                Some(TokenKind::Minus) => BinaryOp::Subtract,
                _ => break,
            };
            self.iter.next();
            let rhs = self.parse_multiplicative()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // multiplicative = unary (("*" | "/" | "%") unary)*
    fn parse_multiplicative(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(TokenKind::Star) => BinaryOp::Multiply,
                Some(TokenKind::Slash) => BinaryOp::Divide,
                Some(TokenKind::Percent) => BinaryOp::Modulo,
                _ => break,
            };
            self.iter.next();
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    // unary = ("+" | "-" | "!" | "~") unary | ("&" | "*") unary | primary
    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if let Some(token_kind) = self.peek() {
            match token_kind {
                TokenKind::Ampersand => {
                    self.iter.next();
                    return Ok(Expr::AddressOf(Box::new(self.parse_unary()?)));
                }
                TokenKind::Star => {
                    self.iter.next();
                    return Ok(Expr::Deref(Box::new(self.parse_unary()?)));
                }
                _ => {}
            }
        }

        let op = match self.peek() {
            Some(TokenKind::Plus) => UnaryOp::Plus,
            Some(TokenKind::Minus) => UnaryOp::Minus,
            Some(TokenKind::Bang) => UnaryOp::Not,
            Some(TokenKind::Tilde) => UnaryOp::BitNot,
            _ => return self.parse_primary(),
        };
        self.iter.next();
        Ok(Expr::Unary {
            op,
            operand: Box::new(self.parse_unary()?),
        })
    }

    // primary = integer | identifier | "(" expression ")"
    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match self.peek() {
            Some(TokenKind::Integer(value)) => {
                let span = self.iter.peek().unwrap().span;
                self.iter.next();
                match i64::try_from(value) {
                    Ok(value) => Ok(Expr::Integer(value)),
                    Err(_) => Err(ParseError::IntegerOverflow {
                        src: NamedSource::new("input", self.src.to_string()),
                        span,
                        value,
                    }),
                }
            }
            Some(TokenKind::Identifier(name)) => {
                let span = self.iter.peek().unwrap().span;
                self.iter.next();
                // identifier() or identifier
                match self.peek() {
                    Some(TokenKind::LParen) => {
                        self.iter.next();
                        let mut args = Vec::new();
                        if self.peek() != Some(TokenKind::RParen) {
                            loop {
                                args.push(self.parse_expr()?);
                                if self.peek() == Some(TokenKind::Comma) {
                                    self.iter.next();
                                } else {
                                    break;
                                }
                            }
                        }
                        self.expect(TokenKind::RParen, "')'")?;
                        Ok(Expr::Call(Identifier { name, span }, args))
                    }
                    // not a call
                    _ => Ok(Expr::Variable(Identifier { name, span })),
                }
            }
            Some(TokenKind::LParen) => {
                self.iter.next();
                let expression = self.parse_expr()?;
                self.expect(TokenKind::RParen, "')'")?;
                Ok(expression)
            }
            _ => Err(self.expected_error("an integer, identifier or '('")),
        }
    }

    fn parse_type(&mut self) -> Result<Type, ParseError> {
        let mut ty = if let Some(ty) = self.peek().and_then(|kind| type_for_token(&kind)) {
            self.iter.next();
            ty
        } else {
            return Err(self.expected_error("a type"));
        };

        // handle pointer cases, like int **, can have multiple pointers
        while self.peek() == Some(TokenKind::Star) {
            self.iter.next();
            ty = Type::Ptr(Box::new(ty));
        }
        Ok(ty)
    }

    fn peek(&mut self) -> Option<TokenKind> {
        self.iter.peek().map(|token| token.kind.clone())
    }

    fn expect(&mut self, token: TokenKind, expected: &str) -> Result<(), ParseError> {
        if self.peek() == Some(token) {
            self.iter.next();
            Ok(())
        } else {
            Err(self.expected_error(expected))
        }
    }

    fn expected_error(&mut self, expected: &str) -> ParseError {
        let src = NamedSource::new("input", self.src.to_string());
        let expected = expected.to_string();
        match self.iter.peek() {
            Some(token) => ParseError::UnexpectedToken {
                src,
                span: token.span,
                expected,
            },
            None => ParseError::UnexpectedEOF {
                src,
                // A zero-width label marks EOF, including empty input.
                span: (self.src.len(), 0).into(),
                expected,
            },
        }
    }
}

fn type_for_token(kind: &TokenKind) -> Option<Type> {
    match kind {
        TokenKind::Char => Some(Type::Char),
        TokenKind::Int => Some(Type::Int),
        TokenKind::Long => Some(Type::Long),
        _ => None,
    }
}

// (lvalue) locator values
// designates object in memory
// variables / deref
// todo : array element a[i] (*a + i)
// todo : struct members like a.x or a->x
// maybe some others im missing
fn is_lvalue(expr: &Expr) -> bool {
    matches!(expr, Expr::Variable(_) | Expr::Deref(_))
}

#[cfg(test)]
mod tests;
