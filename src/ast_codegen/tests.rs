use super::*;

fn compile(source: &str) -> String {
    let tokens = crate::lex(source).unwrap();
    let program = crate::parse(tokens, source).unwrap();
    ast_codegen(program).unwrap()
}

// expression snippets are function bodies; wrap them
fn compile_body(body: &str) -> String {
    compile(&format!("int main() {{ {body} }}"))
}

fn program(statements: Vec<Statement>) -> crate::Program {
    crate::Program {
        functions: vec![crate::Function {
            name: crate::Identifier {
                name: "main".into(),
                span: (0..0).into(),
            },
            return_type: crate::Type::Int,
            params: Vec::new(),
            body: statements,
        }],
    }
}

fn asm_eq(actual: impl AsRef<str>, expected: impl AsRef<str>) {
    let expected = expected.as_ref();
    assert_eq!(
        actual.as_ref(),
        expected.strip_prefix('\n').unwrap_or(expected)
    );
}

#[test]
fn empty_program_returns_zero() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 0
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(ast_codegen(program(vec![])).unwrap(), expected);
}

#[test]
fn integer_literals_use_the_full_i64_range() {
    for value in [0, 42, -7, i64::MIN, i64::MAX] {
        let expected = format!(
            r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, {value}
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#
        );
        asm_eq(
            ast_codegen(program(vec![Statement::Expr(Expr::Integer(value))])).unwrap(),
            expected,
        );
    }
}

#[test]
fn unary_operators() {
    assert_eq!(compile_body("+42;"), compile_body("42;"));
    const OPERATOR_INSTRUCTIONS: &[(&str, &str)] = &[("-", "neg"), ("!", "seqz"), ("~", "not")];
    for (operator, instruction) in OPERATOR_INSTRUCTIONS {
        let expected = format!(
            r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 42
	{instruction} a0, a0
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#
        );
        asm_eq(compile_body(&format!("{operator}42;")), expected);
    }
}

#[test]
fn unary_operators_apply_to_compound_operands() {
    const OPERATOR_INSTRUCTIONS: &[(&str, &str)] = &[("-", "neg"), ("!", "seqz"), ("~", "not")];
    for (operator, instruction) in OPERATOR_INSTRUCTIONS {
        let expected = format!(
            r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 2
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	{instruction} a0, a0
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#
        );
        asm_eq(compile_body(&format!("{operator}(1 + 2);")), expected);
    }
}

#[test]
fn binary_operators_keep_left_and_right_operands_in_order() {
    for (operator, instruction) in [
        ("+", "add"),
        ("-", "sub"),
        ("*", "mul"),
        ("/", "div"),
        ("%", "rem"),
        ("&", "and"),
        ("|", "or"),
        ("^", "xor"),
        ("<<", "sll"),
        (">>", "sra"),
    ] {
        let expected = format!(
            r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 20
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 3
	ld t0, 0(sp)
	addi sp, sp, 16
	{instruction} a0, t0, a0
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#
        );
        assert_eq!(
            compile_body(&format!("20 {operator} 3;")),
            expected.strip_prefix('\n').unwrap_or(expected.as_str()),
            "{operator}"
        );
    }
}

#[test]
fn bitwise_operators_follow_precedence() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 2
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 3
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 4
	ld t0, 0(sp)
	addi sp, sp, 16
	and a0, t0, a0
	ld t0, 0(sp)
	addi sp, sp, 16
	xor a0, t0, a0
	ld t0, 0(sp)
	addi sp, sp, 16
	or a0, t0, a0
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile_body("1 | 2 ^ 3 & 4;"), expected);
}

#[test]
fn shifts_bind_looser_than_addition() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 2
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 3
	ld t0, 0(sp)
	addi sp, sp, 16
	sll a0, t0, a0
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile_body("1 + 2 << 3;"), expected);
}

#[test]
fn comparison_operators_emit_set_instructions() {
    for (operator, instructions) in [
        ("<", "slt a0, t0, a0"),
        (">", "slt a0, a0, t0"),
        ("<=", "slt a0, a0, t0\n\txori a0, a0, 1"),
        (">=", "slt a0, t0, a0\n\txori a0, a0, 1"),
        ("==", "xor a0, t0, a0\n\tseqz a0, a0"),
        ("!=", "xor a0, t0, a0\n\tsnez a0, a0"),
    ] {
        let expected = format!(
            r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 20
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 3
	ld t0, 0(sp)
	addi sp, sp, 16
	{instructions}
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#
        );
        assert_eq!(
            compile_body(&format!("20 {operator} 3;")),
            expected.strip_prefix('\n').unwrap_or(expected.as_str()),
            "{operator}"
        );
    }
}

#[test]
fn nested_expression_preserves_outer_left_operand() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 10
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 6
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 2
	ld t0, 0(sp)
	addi sp, sp, 16
	sub a0, t0, a0
	ld t0, 0(sp)
	addi sp, sp, 16
	sub a0, t0, a0
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile_body("10 - (6 - 2);"), expected);
}

#[test]
fn expressions_run_in_order_and_return_the_last_value() {
    let source = "
int main() {
    42;
    7;
}";

    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 42
	li a0, 7
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn return_jumps_to_the_end_ignoring_other_statements() {
    let source = "
int main() {
    return 42;
    7;
}";

    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 42
	j .Lmain_end
	li a0, 7
.Lmain_end:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn function_name_drives_symbol_and_return_label() {
    let expected = r#"
	.text
	.globl f
f:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	j .Lf_end
.Lf_end:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile("int f() { return 1; }"), expected);
}

#[test]
fn emits_every_function_in_the_program() {
    let expected = r#"
	.text
	.globl f
f:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	j .Lf_end
.Lf_end:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 2
	j .Lmain_end
.Lmain_end:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(
        compile("int f() { return 1; } int main() { return 2; }"),
        expected,
    );
}

#[test]
fn local_labels_stay_unique_across_functions() {
    let asm = compile("int f() { if (1) return 1; } int g() { if (1) return 2; }");
    assert!(asm.contains(".Lend0:"));
    assert!(asm.contains(".Lend1:"));
}

#[test]
fn return_after_other_statements_returns_the_computed_value() {
    let source = "
int main() {
    7;
    return 2 * 3;
}";

    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 7
	li a0, 2
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 3
	ld t0, 0(sp)
	addi sp, sp, 16
	mul a0, t0, a0
	j .Lmain_end
.Lmain_end:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn logical_and_emits_short_circuit_jump() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	beqz a0, .Lfalse0
	li a0, 2
	snez a0, a0
	j .Ldone0
.Lfalse0:
	li a0, 0
.Ldone0:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile_body("1 && 2;"), expected);
}

#[test]
fn logical_or_emits_short_circuit_jump() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	bnez a0, .Ltrue0
	li a0, 0
	snez a0, a0
	j .Ldone0
.Ltrue0:
	li a0, 1
.Ldone0:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile_body("1 || 0;"), expected);
}

#[test]
fn short_circuit_places_the_branch_before_the_rhs() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 0
	beqz a0, .Lfalse0
	li a0, 1
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 2
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	snez a0, a0
	j .Ldone0
.Lfalse0:
	li a0, 0
.Ldone0:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile_body("0 && (1 + 2);"), expected);
}

#[test]
fn chained_logical_operators_number_their_labels() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	beqz a0, .Lfalse0
	li a0, 0
	snez a0, a0
	j .Ldone0
.Lfalse0:
	li a0, 0
.Ldone0:
	bnez a0, .Ltrue1
	li a0, 1
	snez a0, a0
	j .Ldone1
.Ltrue1:
	li a0, 1
.Ldone1:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile_body("1 && 0 || 1;"), expected);
}

#[test]
fn declarations_allocate_a_frame() {
    let source = "
int main() {
    int x;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn long_uses_the_same_code_as_int() {
    asm_eq(
        compile_body("long x = 1; return x;"),
        compile_body("int x = 1; return x;"),
    );
    asm_eq(
        compile("long f(long a) { return a; }"),
        compile("int f(int a) { return a; }"),
    );
}

#[test]
fn parameters_and_locals_get_distinct_slots() {
    let asm = compile("int f(int a) { int b = a; return b; }");
    assert!(asm.contains("sd a0, 0(s0)"));
    assert!(asm.contains("sd a0, 8(s0)"));
    assert!(asm.contains("ld a0, 8(s0)"));
}

#[test]
fn frame_size_rounds_up_to_16() {
    // two 8-byte slots fit in 16 bytes
    let source = "
int main() {
    int x;
    int y;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);

    // three 8-byte slots are 24 bytes, which rounds up to 32 (a 16-multiple)
    let source = "
int main() {
    int x;
    int y;
    int z;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -48
	sd ra, 40(sp)
	sd s0, 32(sp)
	mv s0, sp
	ld s0, 32(sp)
	ld ra, 40(sp)
	addi sp, sp, 48
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn declarations_inside_blocks_get_slots() {
    // decls are found by walking into blocks, and they resolve in their
    // own slot
    let source = "
int main() {
    { int x = 2 + 3; return x; }
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 2
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 3
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	sd a0, 0(s0)
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn declarations_inside_while_bodies_get_slots() {
    let source = "
int main() {
    while (0) { int y = 1; }
    return 0;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
.Lcond0:
	li a0, 0
	beqz a0, .Lend0
	li a0, 1
	sd a0, 0(s0)
	j .Lcond0
.Lend0:
	li a0, 0
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn declarations_inside_if_branches_get_slots() {
    let source = "
int main() {
    if (0) { int a = 1; } else { int b = 2; }
    return 0;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 0
	beqz a0, .Lelse0
	li a0, 1
	sd a0, 0(s0)
	j .Lend0
.Lelse0:
	li a0, 2
	sd a0, 8(s0)
.Lend0:
	li a0, 0
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn declarations_inside_for_bodies_get_slots() {
    let source = "
int main() {
    for (int i = 0; i < 1; i = i + 1) { int y = 2; }
    return 0;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 0
	sd a0, 0(s0)
.Lcond0:
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 1
	ld t0, 0(sp)
	addi sp, sp, 16
	slt a0, t0, a0
	beqz a0, .Lend0
	li a0, 2
	sd a0, 8(s0)
.Lstep0:
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 1
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	sd a0, 0(s0)
	j .Lcond0
.Lend0:
	li a0, 0
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn shadows_resolve_to_the_innermost_live_scope() {
    // after the block ends, its x is gone: return reads the outer x's slot
    let source = "
int main() {
    int x = 1;
    {
		int x = 2;
	}
    return x;
}";
    // -16 because 8 for the outer x, and inner x 8
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 1
	sd a0, 0(s0)
	li a0, 2
	sd a0, 8(s0)
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);

    let source = "
int main() {
    int x = 1;
    {
		int x = 2;
		return x;
	}
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 1
	sd a0, 0(s0)
	li a0, 2
	sd a0, 8(s0)
	ld a0, 8(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);

    // sibling blocks, should return the later x
    let source = "
int main() {
    {
		int x = 1;
	}
    {
		int x = 2;
		return x;
	}
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 1
	sd a0, 0(s0)
	li a0, 2
	sd a0, 8(s0)
	ld a0, 8(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn declarations_coexist_with_statements_and_return() {
    let source = "
int main() {
    int x;
    1;
    return 2;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 1
	li a0, 2
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn assignment_stores_into_the_variable_slot() {
    let source = "
int main() {
    int x;
    x = 2 + 3;
    return x;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 2
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 3
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	sd a0, 0(s0)
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn declaration_with_initializer_stores_into_the_variable_slot() {
    let source = "
int main() {
    int x = 2 + 3;
    return x;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 2
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 3
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	sd a0, 0(s0)
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn declaration_with_initializer_emits_the_same_code_as_separate_assignment() {
    // "int x = e;" should behave exactly like "int x; x = e;"
    let with_initializer = "
int main() {
    int x = 2 + 3;
    return x;
}";
    let separate_assignment = "
int main() {
    int x;
    x = 2 + 3;
    return x;
}";
    assert_eq!(compile(with_initializer), compile(separate_assignment));
}

#[test]
fn multiple_variables_get_distinct_slots() {
    let source = "
int main() {
    int x;
    int y;
    x = 1;
    y = 2;
    return x + y;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 1
	sd a0, 0(s0)
	li a0, 2
	sd a0, 8(s0)
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	ld a0, 8(s0)
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn reading_or_writing_an_undeclared_variable_is_an_error() {
    // same error for both reading and writing
    let expected_error = crate::errors::CodegenError {
        name: "z".to_string(),
    };

    // reading `z` inside an expression
    let source = "
int main() {
    int x;
    int y;
    x = 1;
    y = 2;
    return x + z;
}";
    let tokens = crate::lex(source).unwrap();
    let program = crate::parse(tokens, source).unwrap();
    assert_eq!(ast_codegen(program).unwrap_err(), expected_error);

    // writing to `z` with an assignment
    let source = "
int main() {
    int x;
    int y;
    x = 1;
    y = 2;
    z = 2;
}";
    let tokens = crate::lex(source).unwrap();
    let program = crate::parse(tokens, source).unwrap();
    assert_eq!(ast_codegen(program).unwrap_err(), expected_error);
}

#[test]
fn if_else_takes_the_taken_branch() {
    let source = "
int main() {
    int x;
    if (0)
		x = 40;
	else
		x = 2;
    return x;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 0
	beqz a0, .Lelse0
	li a0, 40
	sd a0, 0(s0)
	j .Lend0
.Lelse0:
	li a0, 2
	sd a0, 0(s0)
.Lend0:
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn if_without_else_skips_the_body_to_the_end() {
    let source = "
int main() {
    int x = 1;
    if (x == 0) x = 2;
    return x;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 1
	sd a0, 0(s0)
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 0
	ld t0, 0(sp)
	addi sp, sp, 16
	xor a0, t0, a0
	seqz a0, a0
	beqz a0, .Lend0
	li a0, 2
	sd a0, 0(s0)
.Lend0:
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn returning_inside_an_if_skips_the_rest_of_the_function() {
    let source = "
int main() {
    if (1) return 40;
    return 0;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 1
	beqz a0, .Lend0
	li a0, 40
	j .Lmain_end
.Lend0:
	li a0, 0
	j .Lmain_end
.Lmain_end:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn while_loop_checks_the_condition_each_iteration() {
    let source = "
int main() {
    int x = 0;
    while (x < 4) x = x + 1;
    return x;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 0
	sd a0, 0(s0)
.Lcond0:
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 4
	ld t0, 0(sp)
	addi sp, sp, 16
	slt a0, t0, a0
	beqz a0, .Lend0
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 1
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	sd a0, 0(s0)
	j .Lcond0
.Lend0:
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn for_loop_emits_init_once_update_per_iteration() {
    let source = "
int main() {
    int sum = 0;
    for (int i = 0; i < 4; i + 1) {
		sum = sum + i;
	}
    return sum;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 0
	sd a0, 0(s0)
	li a0, 0
	sd a0, 8(s0)
.Lcond0:
	ld a0, 8(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 4
	ld t0, 0(sp)
	addi sp, sp, 16
	slt a0, t0, a0
	beqz a0, .Lend0
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	ld a0, 8(s0)
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	sd a0, 0(s0)
.Lstep0:
	ld a0, 8(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 1
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	j .Lcond0
.Lend0:
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn for_loop_update_can_be_an_assignment_expression() {
    let source = "
int main() {
    int x = 0;
    for (int i = 0; i < 10; i = i + 1) {
        x = x + i;
    }
    return x;
}";
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	li a0, 0
	sd a0, 0(s0)
	li a0, 0
	sd a0, 8(s0)
.Lcond0:
	ld a0, 8(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 10
	ld t0, 0(sp)
	addi sp, sp, 16
	slt a0, t0, a0
	beqz a0, .Lend0
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	ld a0, 8(s0)
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	sd a0, 0(s0)
.Lstep0:
	ld a0, 8(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 1
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	sd a0, 8(s0)
	j .Lcond0
.Lend0:
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn while_break_and_continue_jump_to_the_loop_labels() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
.Lcond0:
	li a0, 1
	beqz a0, .Lend0
	j .Lend0
	j .Lcond0
	j .Lcond0
.Lend0:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(
        compile(
            "
int main() {
    while (1) { break; continue; }
}",
        ),
        expected,
    );
}

#[test]
fn for_continue_jumps_to_the_update_step() {
    let expected = r#"
	.text
	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
.Lcond0:
	j .Lstep0
.Lstep0:
	j .Lcond0
.Lend0:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(
        compile(
            "
int main() {
    for (;;) { continue; }
}",
        ),
        expected,
    );
}

#[test]
fn zero_arg_function_call() {
    let source = "
int three() { return 3; }

int main() {
    int x = three();
    return x;
}";
    let expected = r#"
	.text
	.globl three
three:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 3
	j .Lthree_end
.Lthree_end:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

	.globl main
main:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	call three
	sd a0, 0(s0)
	ld a0, 0(s0)
	j .Lmain_end
.Lmain_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

"#;
    asm_eq(compile(source), expected);
}

#[test]
fn multi_arg_function_call() {
    let source = "
int add(int a, int b) {
    return a + b;
}

int main() {
    return add(10, 20);
}";
    let expected = r#"
	.text
	.globl add
add:
	addi sp, sp, -32
	sd ra, 24(sp)
	sd s0, 16(sp)
	mv s0, sp
	sd a0, 0(s0)
	sd a1, 8(s0)
	ld a0, 0(s0)
	addi sp, sp, -16
	sd a0, 0(sp)
	ld a0, 8(s0)
	ld t0, 0(sp)
	addi sp, sp, 16
	add a0, t0, a0
	j .Ladd_end
.Ladd_end:
	ld s0, 16(sp)
	ld ra, 24(sp)
	addi sp, sp, 32
	ret

	.globl main
main:
	addi sp, sp, -16
	sd ra, 8(sp)
	sd s0, 0(sp)
	mv s0, sp
	li a0, 10
	addi sp, sp, -16
	sd a0, 0(sp)
	li a0, 20
	addi sp, sp, -16
	sd a0, 0(sp)
	ld a1, 0(sp)
	addi sp, sp, 16
	ld a0, 0(sp)
	addi sp, sp, 16
	call add
	j .Lmain_end
.Lmain_end:
	ld s0, 0(sp)
	ld ra, 8(sp)
	addi sp, sp, 16
	ret

"#;
    asm_eq(compile(source), expected);
}
