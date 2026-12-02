use super::*;

fn analyze(source: &str) -> Result<(), AnalysisError> {
    let tokens = crate::lex(source).unwrap();
    let program = crate::parse(tokens, source).unwrap();
    let function = program
        .functions
        .into_iter()
        .next()
        .expect("parser always emits one function");
    super::analyze(&function.body, source)
}

#[test]
fn accepted_program_passes() {
    let source = "
int main() {
    int x;
    int y = 2;
    x = 1;
    return x + y;
}";
    assert_eq!(analyze(source), Ok(()));
}

#[test]
fn reading_an_undeclared_variable_is_flagged() {
    let source = "
int main() {
    int x;
    return x + z;
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 40 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn writing_to_an_undeclared_variable_is_flagged() {
    let source = "
int main() {
    int x;
    z = 5;
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 29 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_variable_in_an_initializer_is_flagged() {
    let source = "
int main() {
    int x = z;
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 26 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn duplicate_declaration_is_flagged() {
    let source = "
int main() {
    int x;
    int x;
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::DuplicateDeclaration { span, name, .. }
                if name == "x" && span.offset() == 33 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_variable_in_an_if_condition_is_flagged() {
    let source = "
int main() {
    if (z) x = 1;
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 22 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_variable_in_an_if_body_is_flagged() {
    let source = "
int main() {
    int x;
    if (x) z = 1; else x = 2;
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 36 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_variable_in_a_while_condition_is_flagged() {
    let source = "
int main() {
    while (z) x = 1;
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 25 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_variable_in_a_while_body_is_flagged() {
    let source = "
int main() {
    int x;
    while (x) z = 1;
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 39 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn if_bodies_can_use_declared_variables() {
    let source = "
int main() {
    int x;
    if (x) x = 1; else x = 2;
}";
    assert_eq!(analyze(source), Ok(()));
}

#[test]
fn for_loop_header_and_variables_are_checked() {
    let source = "
int main() {
    int x;
    for (int i = 0; i < 3; i + 1) {
        x = i;
    }
    for (;;) {
        x = 1;
    }
    return x;
}";
    assert_eq!(analyze(source), Ok(()));
}

#[test]
fn undeclared_variable_in_a_for_init_is_flagged() {
    let source = "
int main() {
    for (z = 0; i < 3; i + 1) {
        x = 1;
    }
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 23 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_variable_in_a_for_condition_is_flagged() {
    let source = "
int main() {
    int i;
    for (i = 0; z < 3; i + 1) {
        x = 1;
    }
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 41 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_variable_in_a_for_update_is_flagged() {
    let source = "
int main() {
    int i;
    for (i = 0; i < 3; z + 1) {
        x = 1;
    }
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 48 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_target_in_a_for_update_assignment_is_flagged() {
    let source = "
int main() {
    int i;
    for (i = 0; i < 3; z = i + 1) {
        x = 1;
    }
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 48 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn undeclared_variable_in_a_for_body_is_flagged() {
    let source = "
int main() {
    int i;
    for (i = 0; i < 3; i + 1) {
        z = 1;
    }
}";
    let error = analyze(source).unwrap_err();
    assert!(
        matches!(
            &error,
            AnalysisError::UndefinedVariable { span, name, .. }
                if name == "z" && span.offset() == 65 && span.len() == 1
        ),
        "{error:?}"
    );
}

#[test]
fn break_and_continue_inside_a_loop_are_allowed() {
    let source = "
int main() {
    while (1) {
        if (1) break;
        continue;
    }
    for (;;) {
        break;
    }
}";
    assert_eq!(analyze(source), Ok(()));
}

#[test]
fn break_outside_a_loop_is_flagged() {
    let source = "
int main() {
    break;
}";
    assert!(
        matches!(
            analyze(source).unwrap_err(),
            AnalysisError::LoopControlOutsideLoop { keyword: "break" }
        ),
        "expected a break-outside-loop error"
    );
}

#[test]
fn continue_outside_a_loop_is_flagged() {
    let source = "
int main() {
    { continue; }
}";
    assert!(
        matches!(
            analyze(source).unwrap_err(),
            AnalysisError::LoopControlOutsideLoop {
                keyword: "continue"
            }
        ),
        "expected a continue-outside-loop error"
    );
}
