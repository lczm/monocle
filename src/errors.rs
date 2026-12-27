use miette::{Diagnostic, NamedSource, SourceSpan};
use thiserror::Error;

#[derive(Error, Debug, Diagnostic)]
pub enum AppError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Lexer(#[from] Box<LexError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    Parser(#[from] Box<ParseError>),
}

#[derive(Error, Debug, Diagnostic)]
#[error("Invalid token or out-of-range integer")]
#[diagnostic(
    code(monocle::lex_error),
    help(
        "Use decimal integers in the i64 range, arithmetic operators, parentheses, or the int main() wrapper"
    )
)]
pub struct LexError {
    #[source_code]
    pub src: NamedSource<String>,

    #[label("Cannot lex this token")]
    pub bad_token_span: SourceSpan,
}

impl LexError {
    pub(crate) fn new(source: &str, span: std::ops::Range<usize>) -> Self {
        Self {
            src: NamedSource::new("input", source.to_string()),
            bad_token_span: span.into(),
        }
    }
}

#[derive(Error, Debug, Diagnostic, PartialEq)]
pub enum AnalysisError {
    #[error("undefined variable `{name}`")]
    #[diagnostic(
        code(monocle::undefined_variable),
        help("Declare the variable before using it")
    )]
    UndefinedVariable {
        #[source_code]
        src: NamedSource<String>,
        #[label("This variable has not been declared")]
        span: SourceSpan,
        name: String,
    },

    #[error("undefined function `{name}`")]
    #[diagnostic(
        code(monocle::undefined_function),
        help("Declare the function before using it")
    )]
    UndefinedFunction {
        #[source_code]
        src: NamedSource<String>,
        #[label("This function has not been declared")]
        span: SourceSpan,
        name: String,
    },

    #[error("duplicate declaration of `{name}`")]
    #[diagnostic(
        code(monocle::duplicate_declaration),
        help("Declare each variable only once per scope")
    )]
    DuplicateDeclaration {
        #[source_code]
        src: NamedSource<String>,
        #[label("Already declared here")]
        span: SourceSpan,
        name: String,
    },

    #[error("duplicate definition of function `{name}`")]
    #[diagnostic(
        code(monocle::duplicate_function),
        help("Each function may only be defined once")
    )]
    DuplicateFunction {
        #[source_code]
        src: NamedSource<String>,
        #[label("Function `{name}` is already defined")]
        span: SourceSpan,
        name: String,
    },

    #[error("function `{name}` expects {expected} arguments, got {actual}")]
    #[diagnostic(
        code(monocle::arity_mismatch),
        help("Pass the exact number of arguments the function expects")
    )]
    ArityMismatch {
        #[source_code]
        src: NamedSource<String>,
        #[label("Expected {expected} arguments, found {actual}")]
        span: SourceSpan,
        name: String,
        expected: usize,
        actual: usize,
    },

    #[error("function `{name}` has {count} parameters, but only 8 are supported")]
    #[diagnostic(
        code(monocle::too_many_params),
        help("Pass at most 8 parameters until stack arguments exist")
    )]
    TooManyParams {
        #[source_code]
        src: NamedSource<String>,
        #[label("This function has too many parameters")]
        span: SourceSpan,
        name: String,
        count: usize,
    },

    #[error("`{keyword}` used outside a loop")]
    #[diagnostic(
        code(monocle::loop_control_outside_loop),
        help("`break` and `continue` only make sense inside `while` or `for`")
    )]
    LoopControlOutsideLoop { keyword: &'static str },
}

// codegen's name lookup is a defensive backstop; the real, span-carrying
// check lives in the analysis pass (crate::analyze)
#[derive(Error, Debug, Diagnostic, PartialEq)]
#[error("undefined variable `{name}`")]
#[diagnostic(
    code(monocle::undefined_variable),
    help("Declare the variable before using it")
)]
pub struct CodegenError {
    pub name: String,
}

#[derive(Error, Debug, Diagnostic, PartialEq)]
pub enum ParseError {
    #[error("Unexpected token")]
    #[diagnostic(code(monocle::unexpected_token))]
    UnexpectedToken {
        #[source_code]
        src: NamedSource<String>,

        #[label("Expected {expected}")]
        span: SourceSpan,
        expected: String,
    },

    #[error("Unexpected end of file: expected {expected}")]
    #[diagnostic(code(monocle::unexpected_eof))]
    UnexpectedEOF {
        #[source_code]
        src: NamedSource<String>,

        #[label("Expected {expected}")]
        span: SourceSpan,
        expected: String,
    },

    #[error("Integer literal out of i64 range: {value}")]
    #[diagnostic(code(monocle::integer_overflow))]
    IntegerOverflow {
        #[source_code]
        src: NamedSource<String>,

        #[label("This literal doesn't fit in i64")]
        span: SourceSpan,
        value: i128,
    },
}
