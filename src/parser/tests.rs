use super::*;
use crate::lexer::lex;

// a function body wrapper for tests that exercise statements/expressions
fn wrap(body: &str) -> String {
    format!(
        "int main() {{
    {body}
}}"
    )
}

fn parse(source: &str) -> Result<Vec<Expr>, ParseError> {
    // expression tests pass function-body snippets, so wrap them
    let statements = parse_stmts(&wrap(source))?;

    // the expression tests below only deal with expressions, so unwrap
    // each statement and collect the expression it carries
    let mut expressions = Vec::new();
    for statement in statements {
        match statement {
            Statement::Expr(expr) => expressions.push(expr),
            stmt => panic!("expected an expression statement, got {stmt:?}"),
        }
    }

    Ok(expressions)
}

fn parse_stmts(source: &str) -> Result<Vec<Statement>, ParseError> {
    parse_program(source).map(|program| {
        program
            .functions
            .into_iter()
            .next()
            .expect("parser always emits one function")
            .body
    })
}

fn parse_program(source: &str) -> Result<Program, ParseError> {
    let tokens = lex(source).unwrap();
    Parser::new(tokens, source).parse_program()
}

fn binary(op: BinaryOp, lhs: Expr, rhs: Expr) -> Expr {
    Expr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    }
}

fn unary(op: UnaryOp, operand: Expr) -> Expr {
    Expr::Unary {
        op,
        operand: Box::new(operand),
    }
}

// mocking the span since it doesn't really matter here
fn identifier(name: &str) -> Identifier {
    Identifier {
        name: name.to_string(),
        span: (0..0).into(),
    }
}

fn var(name: &str) -> Expr {
    Expr::Variable(identifier(name))
}

fn for_loop(
    init: Option<Statement>,
    condition: Option<Expr>,
    update: Option<Expr>,
    body: Statement,
) -> Statement {
    Statement::For {
        init: init.map(Box::new),
        condition,
        update,
        body: Box::new(body),
    }
}

fn assert_ident(identifier: &Identifier, name: &str, span: std::ops::Range<usize>) {
    assert_eq!(identifier.name, name);
    assert_eq!(identifier.span, span.into());
}

#[test]
fn parse_simple_and_nested_expressions() {
    use Expr::Integer as int;

    for (source, expected) in [
        ("1 + 2;", binary(BinaryOp::Add, int(1), int(2))),
        (
            "(1 + (2 + 3));",
            binary(BinaryOp::Add, int(1), binary(BinaryOp::Add, int(2), int(3))),
        ),
    ] {
        assert_eq!(parse(source).unwrap(), vec![expected]);
    }
}

#[test]
fn parse_precedence_and_left_associativity() {
    use BinaryOp::*;
    use Expr::Integer as int;

    for (source, expected) in [
        (
            "1 + 2 * 3;",
            binary(Add, int(1), binary(Multiply, int(2), int(3))),
        ),
        (
            "(1 + 2) * 3;",
            binary(Multiply, binary(Add, int(1), int(2)), int(3)),
        ),
        (
            "8-3-1;",
            binary(Subtract, binary(Subtract, int(8), int(3)), int(1)),
        ),
        (
            "24 / 4 % 2 * 3;",
            binary(
                Multiply,
                binary(Modulo, binary(Divide, int(24), int(4)), int(2)),
                int(3),
            ),
        ),
    ] {
        assert_eq!(parse(source).unwrap(), vec![expected], "{source}");
    }
}

#[test]
fn parse_logical_and_or_precedence() {
    // the && operator has higher precedence than ||
    use BinaryOp::*;
    use Expr::Integer as int;

    for (source, expected) in [
        // || is loosest, then &&, then the comparison operators
        (
            "1 < 2 && 3 < 4;",
            binary(
                And,
                binary(Less, int(1), int(2)),
                binary(Less, int(3), int(4)),
            ),
        ),
        (
            "1 || 2 && 3;",
            binary(Or, int(1), binary(And, int(2), int(3))),
        ),
        // both are left associative
        (
            "0 || 0 || 2;",
            binary(Or, binary(Or, int(0), int(0)), int(2)),
        ),
        (
            "1 && 2 && 3;",
            binary(And, binary(And, int(1), int(2)), int(3)),
        ),
    ] {
        assert_eq!(parse(source).unwrap(), vec![expected], "{source}");
    }
}

#[test]
fn parse_bitwise_and_shift_precedence() {
    use BinaryOp::*;
    use Expr::Integer as int;

    for (source, expected) in [
        (
            "1 + 2 << 3;",
            binary(ShiftLeft, binary(Add, int(1), int(2)), int(3)),
        ),
        (
            "1 << 2 + 3;",
            binary(ShiftLeft, int(1), binary(Add, int(2), int(3))),
        ),
        (
            "1 == 2 & 3;",
            binary(BitAnd, binary(Equal, int(1), int(2)), int(3)),
        ),
        (
            "1 | 2 ^ 3 & 4;",
            binary(
                BitOr,
                int(1),
                binary(BitXor, int(2), binary(BitAnd, int(3), int(4))),
            ),
        ),
        (
            "1 < 2 && 3 & 4;",
            binary(
                And,
                binary(Less, int(1), int(2)),
                binary(BitAnd, int(3), int(4)),
            ),
        ),
        (
            "1 >> 2 >> 3;",
            binary(ShiftRight, binary(ShiftRight, int(1), int(2)), int(3)),
        ),
    ] {
        assert_eq!(parse(source).unwrap(), vec![expected], "{source}");
    }
}

#[test]
fn parse_unary_signs() {
    use Expr::Integer as int;
    use UnaryOp::*;

    for (source, expected) in [
        ("+3;", unary(Plus, int(3))),
        ("-3;", unary(Minus, int(3))),
        ("!0;", unary(Not, int(0))),
        ("~5;", unary(BitNot, int(5))),
        // unary ops stack right to left
        ("!!3;", unary(Not, unary(Not, int(3)))),
        ("!~3;", unary(Not, unary(BitNot, int(3)))),
        ("-+3;", unary(Minus, unary(Plus, int(3)))),
        // unary binds tighter than binary
        ("!1 + 2;", binary(BinaryOp::Add, unary(Not, int(1)), int(2))),
        (
            "~1 * 2;",
            binary(BinaryOp::Multiply, unary(BitNot, int(1)), int(2)),
        ),
        (
            "-(1 + 2) * +3;",
            binary(
                BinaryOp::Multiply,
                unary(Minus, binary(BinaryOp::Add, int(1), int(2))),
                unary(Plus, int(3)),
            ),
        ),
        // unary applies to a parenthesized operand
        (
            "!(1 + 2);",
            unary(Not, binary(BinaryOp::Add, int(1), int(2))),
        ),
    ] {
        assert_eq!(parse(source).unwrap(), vec![expected], "{source}");
    }
}

#[test]
fn parse_pointer_expressions() {
    use Expr::Integer as int;

    for (source, expected) in [
        ("&x;", Expr::AddressOf(Box::new(var("x")))),
        ("*p;", Expr::Deref(Box::new(var("p")))),
        (
            "**pp;",
            Expr::Deref(Box::new(Expr::Deref(Box::new(var("pp"))))),
        ),
        (
            "&*p;",
            Expr::AddressOf(Box::new(Expr::Deref(Box::new(var("p"))))),
        ),
        (
            "*&x;",
            Expr::Deref(Box::new(Expr::AddressOf(Box::new(var("x"))))),
        ),
        // unary binds tighter than binary
        (
            "*p + 1;",
            binary(BinaryOp::Add, Expr::Deref(Box::new(var("p"))), int(1)),
        ),
        (
            "*p * q;",
            binary(
                BinaryOp::Multiply,
                Expr::Deref(Box::new(var("p"))),
                var("q"),
            ),
        ),
        (
            "x * *p;",
            binary(
                BinaryOp::Multiply,
                var("x"),
                Expr::Deref(Box::new(var("p"))),
            ),
        ),
        // multiplicative * and & even though using star / deref
        ("p * q;", binary(BinaryOp::Multiply, var("p"), var("q"))),
        ("a & b;", binary(BinaryOp::BitAnd, var("a"), var("b"))),
        // unary operand can sit on the right of a comparison
        (
            "&x == p;",
            binary(
                BinaryOp::Equal,
                Expr::AddressOf(Box::new(var("x"))),
                var("p"),
            ),
        ),
    ] {
        assert_eq!(parse(source).unwrap(), vec![expected], "{source}");
    }
}

#[test]
fn wrapper_groups_statements_into_a_function() {
    // an empty body has no statements
    assert_eq!(parse_stmts("int main() {}").unwrap(), vec![]);
    assert_eq!(
        parse_stmts("int main() { (1 + (2 + 3)); 4 * 5; }").unwrap(),
        vec![
            Statement::Expr(binary(
                BinaryOp::Add,
                Expr::Integer(1),
                binary(BinaryOp::Add, Expr::Integer(2), Expr::Integer(3)),
            )),
            Statement::Expr(binary(
                BinaryOp::Multiply,
                Expr::Integer(4),
                Expr::Integer(5),
            )),
        ]
    );
    // the expression helper wraps bare snippets for us
    assert_eq!(parse("42;").unwrap(), vec![Expr::Integer(42)]);
}

#[test]
fn function_name_is_parsed_with_its_span() {
    // any identifier names the function; it is no longer a keyword
    let program = parse_program("int f() { return 1; }").unwrap();
    let [function] = program.functions.as_slice() else {
        panic!("expected one function");
    };
    assert_ident(&function.name, "f", 4..5);
    assert_eq!(function.body, vec![Statement::Return(Expr::Integer(1))]);

    let program = parse_program("int main() {}").unwrap();
    assert_ident(&program.functions[0].name, "main", 4..8);
}

#[test]
fn parse_multiple_functions() {
    let program = parse_program("int f() { return 1; } int g() { return 2; }").unwrap();
    assert_eq!(program.functions.len(), 2);
    assert_ident(&program.functions[0].name, "f", 4..5);
    assert_ident(&program.functions[1].name, "g", 26..27);
    assert_eq!(
        program.functions[1].body,
        vec![Statement::Return(Expr::Integer(2))]
    );
}

#[test]
fn parse_return_statements() {
    let source = "
int main() {
    return 42;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![Statement::Return(Expr::Integer(42))]
    );
    assert_eq!(
        parse_stmts(&wrap("return 1 + 2 * 3;")).unwrap(),
        vec![Statement::Return(binary(
            BinaryOp::Add,
            Expr::Integer(1),
            binary(BinaryOp::Multiply, Expr::Integer(2), Expr::Integer(3)),
        ))]
    );
    let source = "
int main() {
    1;
    return 2;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            Statement::Expr(Expr::Integer(1)),
            Statement::Return(Expr::Integer(2))
        ]
    );
}

#[test]
fn parse_declarations() {
    let source = "
int main() {
    int x;
}";
    let expected = vec![Statement::Decl(Type::Int, identifier("x"))];
    assert_eq!(parse_stmts(source).unwrap(), expected);

    let source = "
int main() {
    int x;
    int y;
}";
    let expected = vec![
        Statement::Decl(Type::Int, identifier("x")),
        Statement::Decl(Type::Int, identifier("y")),
    ];
    assert_eq!(parse_stmts(source).unwrap(), expected);

    // declarations coexist with expression and return statements
    let source = "
int main() {
    int x;
    1;
    return 2;
}";
    let expected = vec![
        Statement::Decl(Type::Int, identifier("x")),
        Statement::Expr(Expr::Integer(1)),
        Statement::Return(Expr::Integer(2)),
    ];
    assert_eq!(parse_stmts(source).unwrap(), expected);
}

#[test]
fn parse_declarations_with_initializers() {
    let source = "
int main() {
    int x = 1 + 2 * 3;
}";
    let expected = vec![Statement::DeclAssignment(
        Type::Int,
        identifier("x"),
        binary(
            BinaryOp::Add,
            Expr::Integer(1),
            binary(BinaryOp::Multiply, Expr::Integer(2), Expr::Integer(3)),
        ),
    )];
    assert_eq!(parse_stmts(source).unwrap(), expected);
}

#[test]
fn parse_assignments_and_variable_reads() {
    // the rhs of an assignment is a full expression
    let source = "
int main() {
    int x;
    x = 1 + 2 * 3;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            Statement::Decl(Type::Int, identifier("x")),
            Statement::Expr(Expr::Assign(
                Box::new(var("x")),
                Box::new(binary(
                    BinaryOp::Add,
                    Expr::Integer(1),
                    binary(BinaryOp::Multiply, Expr::Integer(2), Expr::Integer(3)),
                ))
            )),
        ]
    );

    // variables are ordinary expressions, e.g. in return and binary exprs
    let source = "
int main() {
    int x;
    x = 5;
    return x + 1;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            Statement::Decl(Type::Int, identifier("x")),
            Statement::Expr(Expr::Assign(Box::new(var("x")), Box::new(Expr::Integer(5)))),
            Statement::Return(binary(
                BinaryOp::Add,
                Expr::Variable(identifier("x")),
                Expr::Integer(1),
            )),
        ]
    );

    // a bare identifier is a discarded variable read
    let source = "
int main() {
    x;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![Statement::Expr(Expr::Variable(identifier("x")))]
    );
}

#[test]
fn identifiers_preserve_their_source_span() {
    let source = "
int main() {
    int x;
    x = 5;
    return x + 1;
}";
    let statements = parse_stmts(source).unwrap();
    match statements.as_slice() {
        [
            Statement::Decl(_, x),
            Statement::Expr(Expr::Assign(lhs, _)),
            Statement::Return(Expr::Binary { lhs: ret_lhs, .. }),
        ] => {
            assert_ident(x, "x", 22..23);
            match lhs.as_ref() {
                Expr::Variable(y) => assert_ident(y, "x", 29..30),
                other => panic!("expected a variable assignment, got {other:?}"),
            }
            match ret_lhs.as_ref() {
                Expr::Variable(z) => assert_ident(z, "x", 47..48),
                other => panic!("expected a variable read, got {other:?}"),
            }
        }
        other => panic!("unexpected statements: {other:?}"),
    }
}

#[test]
fn reject_malformed_input_with_expected_token_and_span() {
    for (source, expected, span) in [
        (
            "int main() { 1 + ) 2 }",
            "an integer, identifier or '('",
            17..18,
        ),
        ("int main() { (1 + 2; }", "')'", 19..20),
        ("int main() { ) }", "an integer, identifier or '('", 13..14),
        // statements now own their terminator, so a missing ';' is reported
        // where the next token starts instead of as trailing garbage
        ("int main() { 1 2 }", "';'", 15..16),
        ("int main() { 1) }", "';'", 14..15),
        ("int main() { 1++2 }", "';'", 14..16),
        ("int main() { 1--2 }", "';'", 14..16),
        // a program must start with a type
        ("intmain() {}", "a type", 0..7),
        ("int () {}", "a function name", 4..5),
        ("int main(1) {}", "a type", 9..10),
        ("int main() { 1 }", "';'", 15..16),
        ("int main() {} 1", "a type", 14..15),
        ("int main() { int; }", "an identifier after a type", 16..17),
        (
            "int main() { int 5; }",
            "an identifier after a type",
            17..18,
        ),
    ] {
        let error = parse_stmts(source).unwrap_err();
        assert!(
            matches!(
                error,
                ParseError::UnexpectedToken {
                    span: actual_span,
                    expected: actual_expected,
                    ..
                } if actual_span == span.into() && actual_expected == expected
            ),
            "{source}"
        );
    }
}

#[test]
fn report_missing_input_at_eof() {
    for (source, expected) in [
        ("", "a type"),
        ("int main() { 1 +", "an integer, identifier or '('"),
        ("int main() { (1 + 2", "')'"),
        ("int main() {", "a statement or '}'"),
        ("int main() { 1;", "a statement or '}'"),
    ] {
        let error = parse_stmts(source).unwrap_err();
        assert!(
            matches!(
                error,
                ParseError::UnexpectedEOF {
                    span,
                    expected: actual_expected,
                    ..
                } if span.offset() == source.len()
                    && span.is_empty()
                    && actual_expected == expected
            ),
            "{source}"
        );
    }
}

#[test]
fn parse_i64_max_literal_and_limits_style_min() {
    // the i64::MIN -9223372036854775808 is represented as
    // -9223372036854775807 - 1 in limits.h
    assert_eq!(
        parse("9223372036854775807;").unwrap(),
        vec![Expr::Integer(i64::MAX)]
    );
    assert_eq!(
        parse("-9223372036854775807 - 1;").unwrap(),
        vec![binary(
            BinaryOp::Subtract,
            Expr::Unary {
                op: UnaryOp::Minus,
                operand: Box::new(Expr::Integer(i64::MAX)),
            },
            Expr::Integer(1),
        )]
    );
}

#[test]
fn reject_integer_literals_outside_i64_range() {
    // spans are absolute in the wrapped source, where the body starts at 17
    for (body, span, value) in [
        ("9223372036854775808", 17..36, 9223372036854775808_i128),
        ("-9223372036854775808", 18..37, 9223372036854775808_i128),
        ("-9223372036854775809", 18..37, 9223372036854775809_i128),
        ("1 - 9223372036854775808", 21..40, 9223372036854775808_i128),
    ] {
        let error = parse_stmts(&wrap(body)).unwrap_err();
        assert!(
            matches!(
                error,
                ParseError::IntegerOverflow {
                    span: actual_span,
                    value: actual_value,
                    ..
                } if actual_span == span.into() && actual_value == value
            ),
            "{body}"
        );
    }
}

#[test]
fn parse_supplied_tokens() {
    let source = wrap("1 + 2;");
    let mut tokens = lex(&source).unwrap();
    tokens[7].kind = TokenKind::Integer(3);

    assert_eq!(
        Parser::new(tokens, &source)
            .parse_program()
            .unwrap()
            .functions
            .into_iter()
            .next()
            .unwrap()
            .body,
        vec![Statement::Expr(binary(
            BinaryOp::Add,
            Expr::Integer(1),
            Expr::Integer(3),
        ))]
    );
}

#[test]
fn parse_if_else_statements() {
    let source = "
int main() {
    if (1) x = 2;
    if (x) y = 1; else y = 2;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            Statement::If {
                condition: Expr::Integer(1),
                then: Box::new(Statement::Expr(Expr::Assign(
                    Box::new(var("x")),
                    Box::new(Expr::Integer(2))
                ))),
                else_stmt: None,
            },
            Statement::If {
                condition: Expr::Variable(identifier("x")),
                then: Box::new(Statement::Expr(Expr::Assign(
                    Box::new(var("y")),
                    Box::new(Expr::Integer(1))
                ))),
                else_stmt: Some(Box::new(Statement::Expr(Expr::Assign(
                    Box::new(var("y")),
                    Box::new(Expr::Integer(2))
                )))),
            },
        ]
    );
}

#[test]
fn parse_while_loops() {
    let source = "
int main() {
    while (z) x = 1;
    while (y) { z = 2; }
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            Statement::While {
                condition: Expr::Variable(identifier("z")),
                body: Box::new(Statement::Expr(Expr::Assign(
                    Box::new(var("x")),
                    Box::new(Expr::Integer(1))
                ))),
            },
            Statement::While {
                condition: Expr::Variable(identifier("y")),
                body: Box::new(Statement::Block(Block {
                    statements: vec![Statement::Expr(Expr::Assign(
                        Box::new(var("z")),
                        Box::new(Expr::Integer(2)),
                    ))],
                })),
            },
        ]
    );
}

#[test]
fn parse_for_loops() {
    let source = "
int main() {
    for (int i = 0; i < 3; i + 1) {
        x = i;
    }

    for (int i = 0; i < 3; i + 1) x = i;

    for (;;) x = 1;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            for_loop(
                Some(Statement::DeclAssignment(
                    Type::Int,
                    identifier("i"),
                    Expr::Integer(0)
                )),
                Some(binary(
                    BinaryOp::Less,
                    Expr::Variable(identifier("i")),
                    Expr::Integer(3),
                )),
                Some(binary(
                    BinaryOp::Add,
                    Expr::Variable(identifier("i")),
                    Expr::Integer(1),
                )),
                Statement::Block(Block {
                    statements: vec![Statement::Expr(Expr::Assign(
                        Box::new(var("x")),
                        Box::new(Expr::Variable(identifier("i")),)
                    ))],
                })
            ),
            for_loop(
                Some(Statement::DeclAssignment(
                    Type::Int,
                    identifier("i"),
                    Expr::Integer(0)
                )),
                Some(binary(
                    BinaryOp::Less,
                    Expr::Variable(identifier("i")),
                    Expr::Integer(3),
                )),
                Some(binary(
                    BinaryOp::Add,
                    Expr::Variable(identifier("i")),
                    Expr::Integer(1),
                )),
                Statement::Expr(Expr::Assign(
                    Box::new(var("x")),
                    Box::new(Expr::Variable(identifier("i")))
                )),
            ),
            for_loop(
                None,
                None,
                None,
                Statement::Expr(Expr::Assign(Box::new(var("x")), Box::new(Expr::Integer(1)))),
            ),
        ]
    );
}

#[test]
fn parse_for_loops_with_omitted_header_parts() {
    // each of init/condition/update may be omitted
    let source = "
int main() {
    for (; z;) x = 1;

    for (i = 0;;) x = i;

    for (i = 0; i < 3;) x = i;

    for (i = 0; i < 3;) { x = i; }
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            for_loop(
                None,
                Some(Expr::Variable(identifier("z"))),
                None,
                Statement::Expr(Expr::Assign(Box::new(var("x")), Box::new(Expr::Integer(1)))),
            ),
            for_loop(
                Some(Statement::Expr(Expr::Assign(
                    Box::new(var("i")),
                    Box::new(Expr::Integer(0))
                ))),
                None,
                None,
                Statement::Expr(Expr::Assign(
                    Box::new(var("x")),
                    Box::new(Expr::Variable(identifier("i")))
                )),
            ),
            for_loop(
                Some(Statement::Expr(Expr::Assign(
                    Box::new(var("i")),
                    Box::new(Expr::Integer(0))
                ))),
                Some(binary(
                    BinaryOp::Less,
                    Expr::Variable(identifier("i")),
                    Expr::Integer(3),
                )),
                None,
                Statement::Expr(Expr::Assign(
                    Box::new(var("x")),
                    Box::new(Expr::Variable(identifier("i")))
                )),
            ),
            for_loop(
                Some(Statement::Expr(Expr::Assign(
                    Box::new(var("i")),
                    Box::new(Expr::Integer(0))
                ))),
                Some(binary(
                    BinaryOp::Less,
                    Expr::Variable(identifier("i")),
                    Expr::Integer(3),
                )),
                None,
                Statement::Block(Block {
                    statements: vec![Statement::Expr(Expr::Assign(
                        Box::new(var("x")),
                        Box::new(Expr::Variable(identifier("i")),)
                    ))],
                }),
            ),
        ]
    );
}

#[test]
fn parse_assignment_expression_is_right_associative() {
    // `a = b = 3` assigns 3 to b, then the result (3) to a, like C
    let source = "
int main() {
    a = b = 3;

    (a = 3);
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            Statement::Expr(Expr::Assign(
                Box::new(var("a")),
                Box::new(Expr::Assign(Box::new(var("b")), Box::new(Expr::Integer(3))),)
            )),
            Statement::Expr(Expr::Assign(Box::new(var("a")), Box::new(Expr::Integer(3)))),
        ]
    );
}

#[test]
fn parse_update_can_be_an_assignment_expression() {
    // `i = i + 1` as the update, like C
    let source = "
int main() {
    for (int i = 0; i < 3; i = i + 1) x = i;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![for_loop(
            Some(Statement::DeclAssignment(
                Type::Int,
                identifier("i"),
                Expr::Integer(0)
            )),
            Some(binary(
                BinaryOp::Less,
                Expr::Variable(identifier("i")),
                Expr::Integer(3),
            )),
            Some(Expr::Assign(
                Box::new(var("i")),
                Box::new(binary(
                    BinaryOp::Add,
                    Expr::Variable(identifier("i")),
                    Expr::Integer(1),
                )),
            )),
            Statement::Expr(Expr::Assign(
                Box::new(var("x")),
                Box::new(Expr::Variable(identifier("i")))
            )),
        )]
    );
}

#[test]
fn parse_assignment_to_a_non_identifier_is_rejected() {
    let source = "
int main() {
    1 = 2;
}";
    assert!(parse_stmts(source).is_err());
}

#[test]
fn else_binds_to_the_nearest_unmatched_if() {
    let source = "
int main() {
    if (a)
    if (b) x = 1; else x = 2;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![Statement::If {
            condition: Expr::Variable(identifier("a")),
            then: Box::new(Statement::If {
                condition: Expr::Variable(identifier("b")),
                then: Box::new(Statement::Expr(Expr::Assign(
                    Box::new(var("x")),
                    Box::new(Expr::Integer(1))
                ))),
                else_stmt: Some(Box::new(Statement::Expr(Expr::Assign(
                    Box::new(var("x")),
                    Box::new(Expr::Integer(2))
                )))),
            }),
            else_stmt: None,
        }]
    );
}

#[test]
fn if_condition_must_be_parenthesized() {
    let source = "int main() { if x) y = 1; }";
    let error = parse_stmts(source).unwrap_err();
    assert!(
        matches!(
            &error,
            ParseError::UnexpectedToken {
                span,
                expected,
                ..
            } if span.offset() == 16 && span.len() == 1 && expected == "'('"
        ),
        "{error:?}"
    );
}

#[test]
fn if_body_may_not_be_empty() {
    let source = "int main() { if (x) }";
    let error = parse_stmts(source).unwrap_err();
    assert!(
        matches!(
            &error,
            ParseError::UnexpectedToken {
                span,
                expected,
                ..
            } if span.offset() == 20 && span.len() == 1
                && expected == "an integer, identifier or '('"
        ),
        "{error:?}"
    );
}

#[test]
fn parse_block_statements() {
    let source = "
int main() {
    {
        int x;
        x = 1;
    }
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![Statement::Block(Block {
            statements: vec![
                Statement::Decl(Type::Int, identifier("x")),
                Statement::Expr(Expr::Assign(Box::new(var("x")), Box::new(Expr::Integer(1)))),
            ],
        })]
    );
}

#[test]
fn parse_break_and_continue() {
    let source = "
int main() {
    while (1) {
        break;
        continue;
    }
    for (;;) break;
}";
    assert_eq!(
        parse_stmts(source).unwrap(),
        vec![
            Statement::While {
                condition: Expr::Integer(1),
                body: Box::new(Statement::Block(Block {
                    statements: vec![Statement::Break, Statement::Continue],
                })),
            },
            for_loop(None, None, None, Statement::Break),
        ]
    );
}

#[test]
fn parse_empty_call() {
    let source = "
int three() {
    return 3;
}
int main() {
    three();
}";
    let program = parse_program(source).unwrap();
    assert_eq!(
        program.functions,
        vec![
            Function {
                name: identifier("three"),
                return_type: Type::Int,
                params: Vec::new(),
                body: vec![Statement::Return(Expr::Integer(3))]
            },
            Function {
                name: identifier("main"),
                return_type: Type::Int,
                params: Vec::new(),
                body: vec![Statement::Expr(Expr::Call(identifier("three"), Vec::new()))]
            }
        ]
    );
}

#[test]
fn parse_function_parameters() {
    let source = "
int add(int a, int b) {
    return a + b;
}";
    let program = parse_program(source).unwrap();
    assert_eq!(
        program.functions,
        vec![Function {
            name: identifier("add"),
            return_type: Type::Int,
            params: vec![(Type::Int, identifier("a")), (Type::Int, identifier("b"))],
            body: vec![Statement::Return(Expr::Binary {
                op: BinaryOp::Add,
                lhs: Box::new(Expr::Variable(identifier("a"))),
                rhs: Box::new(Expr::Variable(identifier("b"))),
            })]
        }]
    );
}

#[test]
fn parse_long_declarations_and_parameters() {
    let source = "
long add(long a) {
    long x = a;
    return x;
}";
    let program = parse_program(source).unwrap();
    assert_eq!(
        program.functions,
        vec![Function {
            name: identifier("add"),
            return_type: Type::Long,
            params: vec![(Type::Long, identifier("a"))],
            body: vec![
                Statement::DeclAssignment(
                    Type::Long,
                    identifier("x"),
                    Expr::Variable(identifier("a")),
                ),
                Statement::Return(Expr::Variable(identifier("x"))),
            ],
        }]
    );
}

#[test]
fn parse_call_with_arguments() {
    let source = "
int main() {
    return add(1, 2 + 3);
}";
    let program = parse_program(source).unwrap();
    assert_eq!(
        program.functions,
        vec![Function {
            name: identifier("main"),
            return_type: Type::Int,
            params: Vec::new(),
            body: vec![Statement::Return(Expr::Call(
                identifier("add"),
                vec![
                    Expr::Integer(1),
                    Expr::Binary {
                        op: BinaryOp::Add,
                        lhs: Box::new(Expr::Integer(2)),
                        rhs: Box::new(Expr::Integer(3)),
                    },
                ],
            ))]
        }]
    );
}

#[test]
fn parse_all_type_keywords() {
    let source = "
int main() {
    char c;
    int i;
    long l;
}";
    let expected = vec![
        Statement::Decl(Type::Char, identifier("c")),
        Statement::Decl(Type::Int, identifier("i")),
        Statement::Decl(Type::Long, identifier("l")),
    ];
    assert_eq!(parse_stmts(source).unwrap(), expected);
}

fn ptr(ty: Type) -> Type {
    Type::Ptr(Box::new(ty))
}

#[test]
fn parse_pointer_declarations() {
    let source = "
int main() {
    int *p;
    int* q;
    int * r;
    int **pp;
    long *lp;
    char *cp;
}";
    let expected = vec![
        Statement::Decl(ptr(Type::Int), identifier("p")),
        Statement::Decl(ptr(Type::Int), identifier("q")),
        Statement::Decl(ptr(Type::Int), identifier("r")),
        Statement::Decl(ptr(ptr(Type::Int)), identifier("pp")),
        Statement::Decl(ptr(Type::Long), identifier("lp")),
        Statement::Decl(ptr(Type::Char), identifier("cp")),
    ];
    assert_eq!(parse_stmts(source).unwrap(), expected);
}

#[test]
fn parse_pointer_declaration_with_initializer() {
    let source = "
int main() {
    int *p = q;
}";
    let expected = vec![Statement::DeclAssignment(
        ptr(Type::Int),
        identifier("p"),
        Expr::Variable(identifier("q")),
    )];
    assert_eq!(parse_stmts(source).unwrap(), expected);
}

#[test]
fn parse_pointer_parameters_and_return_type() {
    let source = "
int* id(int *p, long **q) {
    return p;
}";
    let program = parse_program(source).unwrap();
    assert_eq!(
        program.functions,
        vec![Function {
            name: identifier("id"),
            return_type: ptr(Type::Int),
            params: vec![
                (ptr(Type::Int), identifier("p")),
                (ptr(ptr(Type::Long)), identifier("q")),
            ],
            body: vec![Statement::Return(Expr::Variable(identifier("p")))],
        }]
    );
}

fn assign(lhs: Expr, rhs: Expr) -> Expr {
    Expr::Assign(Box::new(lhs), Box::new(rhs))
}

#[test]
fn parse_deref_assignments() {
    use Expr::Integer as int;

    for (source, expected) in [
        (
            "*p = 1;",
            assign(Expr::Deref(Box::new(var("p"))), int(1)),
        ),
        (
            "**pp = 3;",
            assign(
                Expr::Deref(Box::new(Expr::Deref(Box::new(var("pp"))))),
                int(3),
            ),
        ),
        // assignment is right associative through the deref lhs
        (
            "*p = *q = 0;",
            assign(
                Expr::Deref(Box::new(var("p"))),
                assign(Expr::Deref(Box::new(var("q"))), int(0)),
            ),
        ),
        (
            "int main() { int *p; *p = 1; }",
            assign(Expr::Deref(Box::new(var("p"))), int(1)),
        ),
    ] {
        if source.contains("int main") {
            let program = parse_program(source).unwrap();
            assert_eq!(
                program.functions[0].body,
                vec![
                    Statement::Decl(ptr(Type::Int), identifier("p")),
                    Statement::Expr(expected),
                ],
                "{source}"
            );
        } else {
            assert_eq!(parse(source).unwrap(), vec![expected], "{source}");
        }
    }
}

#[test]
fn parse_assignment_to_non_lvalue_is_rejected() {
    for source in ["&x = 1;", "*p + 1 = 2;", "p() = 1;"] {
        assert!(parse(source).is_err(), "{source}");
    }
}
