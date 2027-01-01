use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

const CC: &str = "riscv64-linux-gnu-gcc";
const QEMU: &str = "qemu-riscv64";

macro_rules! example_test {
    ($name:ident, $file:literal, $expected:expr) => {
        #[test]
        fn $name() {
            check_example($file, $expected);
        }
    };
}

example_test!(ackermann, "ackermann.c", 61);
example_test!(bitwise, "bitwise.c", 11);
example_test!(break_continue, "break_continue.c", 16);
example_test!(fibonacci, "fibonacci.c", 55);
example_test!(for_loop, "for.c", 45);
example_test!(gcd, "gcd.c", 21);
example_test!(if_else, "if_else.c", 40);
example_test!(if_else_with_blocks, "if_else_with_blocks.c", 20);
example_test!(long, "long.c", 42);
example_test!(int_to_long, "int_to_long.c", 1);
example_test!(long_to_int, "long_to_int.c", 1);
example_test!(many_functions, "many_functions.c", 12);
example_test!(shift_type, "shift_type.c", 1);
example_test!(short_circuit, "short_circuit.c", 4);
example_test!(types, "types.c", 8);
example_test!(while_loop, "while.c", 3);
example_test!(char_promotion, "char_promotion.c", 11);
example_test!(for_scope, "for_scope.c", 5);
example_test!(pointer, "pointer.c", 10);
example_test!(pointer_write, "pointer_write.c", 10);
example_test!(pointer_double, "pointer_double.c", 3);

fn check_example(file: &str, expected: i32) {
    assert!(
        tool_exists(CC) && tool_exists(QEMU),
        "skipping {file}: {CC} / {QEMU} not found on PATH"
    );

    let start = Instant::now();
    match compile_and_run(file) {
        Ok((code, asm_path)) => {
            println!(
                "{file}: exit {code}, expected {expected} ({:.2?})",
                start.elapsed()
            );
            let asm = fs::read_to_string(&asm_path).unwrap_or_default();
            assert_eq!(
                code,
                expected,
                "{file}: wrong exit code\n--- asm ({}) ---\n{asm}",
                asm_path.display()
            );
        }
        Err(msg) => panic!("{file}: {msg} ({:.2?})", start.elapsed()),
    }
}

fn tool_exists(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn compile_and_run(file: &str) -> Result<(i32, PathBuf), String> {
    let source_path = Path::new("examples").join(file);
    let source = fs::read_to_string(&source_path)
        .map_err(|e| format!("read {}: {e}", source_path.display()))?;

    let tokens = monocle::lex(&source).map_err(|e| format!("lex: {e}"))?;
    let program = monocle::parse(tokens, &source).map_err(|e| format!("parse: {e}"))?;
    monocle::analyze(&program, &source).map_err(|e| format!("analyze: {e}"))?;
    let module = monocle::lower::lower(&program).map_err(|e| format!("lower: {e:?}"))?;
    let assembly = monocle::codegen(&module).map_err(|e| format!("codegen: {e}"))?;

    let stem = file.trim_end_matches(".c");
    let asm_path = std::env::temp_dir().join(format!("monocle-{}-{stem}.s", std::process::id()));
    let bin_path = std::env::temp_dir().join(format!("monocle-{}-{stem}", std::process::id()));
    fs::write(&asm_path, &assembly).map_err(|e| format!("write {}: {e}", asm_path.display()))?;

    let link = Command::new(CC)
        .arg("-static")
        .arg(&asm_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .map_err(|e| format!("run {CC}: {e}"))?;
    if !link.status.success() {
        return Err(format!(
            "link failed:\n{}",
            String::from_utf8_lossy(&link.stderr)
        ));
    }

    let status = Command::new(QEMU)
        .arg(&bin_path)
        .stdout(Stdio::null())
        .status()
        .map_err(|e| format!("run {QEMU}: {e}"))?;

    let code = status
        .code()
        .ok_or_else(|| "qemu terminated by signal".to_string())?;
    Ok((code, asm_path))
}
