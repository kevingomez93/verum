use std::process::{Command, Output};

fn verum(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_verum"))
        .args(args)
        .output()
        .expect("run the compiled verum binary")
}

#[test]
fn version_matches_package_metadata() {
    for flag in ["--version", "-V"] {
        let output = verum(&[flag]);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        assert_eq!(
            output.stdout,
            concat!("verum ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
    }
}

#[test]
fn help_describes_available_options() {
    for flag in ["--help", "-h"] {
        let output = verum(&[flag]);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("Usage: verum"));
        assert!(help.contains("-h, --help"));
        assert!(help.contains("-V, --version"));
        assert!(help.contains("tokens"));
        assert!(help.contains("ast"));
        assert!(help.contains("check"));
        assert!(help.contains("verify"));
        assert!(help.contains("emit-smt"));
        assert!(help.contains("mir"));
        assert!(help.contains("run"));
        assert!(help.contains("build"));
        assert!(help.contains("emit-llvm"));
    }
}

#[test]
fn missing_arguments_show_help_on_stderr() {
    let output = verum(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, verum(&["--help"]).stdout);
}

#[test]
fn unsupported_inputs_fail_without_reporting_success() {
    for arg in ["verify-proof", "main.vrm", "--unknown", "--version=1"] {
        let output = verum(&[arg]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains("error:"));
    }
}

#[test]
fn hello_world_token_dump_matches_source_bytes() {
    let output = verum(&["tokens", "../../examples/hello_world/main.vrm"]);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        r#"0..2  Fn
3..7  Identifier  "main"
7..8  LeftParen
8..9  RightParen
10..11  LeftBrace
16..23  Identifier  "println"
23..24  LeftParen
24..39  String("Hello, Verum!")
39..40  RightParen
40..41  Semicolon
42..43  RightBrace
44..44  Eof
"#
    );
}

#[test]
fn lexical_failures_are_ordered_and_do_not_print_partial_streams() {
    let output = verum(&["tokens", "../verum-lexer/tests/fixtures/invalid.vrm"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    let mut rest = stderr.as_str();
    for fragment in [
        "E0004",
        "invalid.vrm:2:13",
        "let π = 1e+;",
        "as in 1e+3",
        "E0003",
        "invalid string escape",
        "invalid.vrm:3:17",
        "E0001",
        "invalid.vrm:4:5",
        "E0005",
        "invalid.vrm:5:5",
        "close each /* with */",
    ] {
        rest = rest
            .split_once(fragment)
            .unwrap_or_else(|| panic!("missing {fragment:?} in {stderr}"))
            .1;
    }
}

#[test]
fn tokens_help_and_usage_errors() {
    let output = verum(&["tokens", "--help"]);
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("verum tokens <FILE>")
    );
    for args in [&["tokens"][..], &["tokens", "one.vrm", "two.vrm"]] {
        let output = verum(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}

fn tokens_with_bytes(bytes: &[u8]) -> Output {
    use std::{fs, io::Write, path::Path};

    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "verum-{}-{}.vrm",
        std::process::id(),
        bytes.len()
    ));
    let mut file = fs::File::create_new(&path).unwrap();
    file.write_all(bytes).unwrap();
    drop(file);
    let output = verum(&["tokens", path.to_str().unwrap()]);
    fs::remove_file(path).unwrap();
    output
}

#[test]
fn unreadable_or_non_utf8_files_fail_without_panicking() {
    for output in [
        verum(&["tokens", "missing-file.vrm"]),
        tokens_with_bytes(b"fn \xff"),
    ] {
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let message = String::from_utf8(output.stderr).unwrap();
        assert!(
            message.contains("cannot read")
                && message.contains(".vrm")
                && message.contains("UTF-8")
        );
        assert!(!message.contains("panicked"));
    }
}

#[test]
fn repeated_errors_are_limited_on_the_terminal() {
    let output = tokens_with_bytes(&[b'@'; 25]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8(output.stderr).unwrap();
    assert_eq!(message.matches("E0001").count(), 20);
    assert!(message.contains("5 more lexical errors omitted"));
}

#[test]
fn ast_hello_world_matches_the_library_snapshot() {
    let output = verum(&["ast", "../../examples/hello_world/main.vrm"]);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_eq!(
        output.stdout,
        include_bytes!("../../verum-parser/tests/snapshots/hello.ast")
    );
}

#[test]
fn ast_reports_syntax_errors_in_order_and_withholds_the_recovered_tree() {
    let output = verum(&["ast", "../verum-parser/tests/fixtures/invalid.vrm"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8(output.stderr).unwrap();
    let mut rest = message.as_str();
    for marker in [
        "E0103",
        "invalid.vrm:2:13",
        "E0102",
        "invalid.vrm:3:12",
        "invalid.vrm:4:15",
        "invalid.vrm:5:13",
        "insert ';' here",
        "invalid.vrm:9:13",
    ] {
        rest = rest
            .split_once(marker)
            .unwrap_or_else(|| panic!("missing {marker} in {message}"))
            .1;
    }
}

#[test]
fn ast_propagates_lexical_errors_without_syntax_noise() {
    let input = "../verum-lexer/tests/fixtures/invalid.vrm";
    let output = verum(&["ast", input]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, verum(&["tokens", input]).stderr);
}

#[test]
fn ast_help_usage_and_io_failures() {
    let help = verum(&["ast", "--help"]);
    assert!(help.status.success());
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("verum ast <FILE>")
    );
    assert_eq!(verum(&["ast"]).status.code(), Some(2));
    let missing = verum(&["ast", "not-present.vrm"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    assert!(
        String::from_utf8(missing.stderr)
            .unwrap()
            .contains("cannot read")
    );
}

#[test]
fn check_accepts_examples_and_the_compile_pass_fixture() {
    for path in [
        "../../examples/hello_world/main.vrm",
        "../../examples/fibonacci/main.vrm",
        "../../tests/compile_pass/flow.vrm",
    ] {
        let output = verum(&["check", path]);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("Checked {path}\n")
        );
    }
}

#[test]
fn check_rejects_compile_fail_fixtures_at_the_expected_locations() {
    for (name, markers) in [
        ("names", &["E0202", "names.vrm:3:13", "E0203", "E0200"][..]),
        (
            "types",
            &[
                "expected u8, found i32",
                "types.vrm:7:13",
                "accepts(π)",
                "expected bool, found String",
                "types.vrm:9:11",
            ],
        ),
        (
            "flow",
            &[
                "E0221",
                "flow.vrm:6:12",
                "E0220",
                "flow.vrm:11:5",
                "let mut",
            ],
        ),
        (
            "arithmetic",
            &[
                "E0231",
                "arithmetic.vrm:2:25",
                "E0232",
                "arithmetic.vrm:4:18",
                "E0231",
                "arithmetic.vrm:5:46",
            ],
        ),
    ] {
        let output = verum(&["check", &format!("../../tests/compile_fail/{name}.vrm")]);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let message = String::from_utf8(output.stderr).unwrap();
        let mut rest = message.as_str();
        for marker in markers {
            rest = rest
                .split_once(marker)
                .unwrap_or_else(|| panic!("missing {marker} in {message}"))
                .1;
        }
    }
}

#[test]
fn check_stops_at_lexical_and_syntax_errors() {
    for input in [
        "../verum-lexer/tests/fixtures/invalid.vrm",
        "../verum-parser/tests/fixtures/invalid.vrm",
    ] {
        let output = verum(&["check", input]);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert_eq!(output.stderr, verum(&["ast", input]).stderr);
    }
}

#[test]
fn check_help_usage_and_io_failures() {
    let help = verum(&["check", "--help"]);
    assert!(help.status.success());
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("verum check [OPTIONS] <FILE>")
    );
    assert_eq!(verum(&["check"]).status.code(), Some(2));
    let missing = verum(&["check", "missing.vrm"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    assert!(
        String::from_utf8(missing.stderr)
            .unwrap()
            .contains("cannot read")
    );
}

#[test]
fn mir_prints_typed_blocks_without_running_the_program() {
    let out = verum(&["mir", "../../examples/fibonacci/main.vrm"]);
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert_eq!(
        out.stdout,
        include_bytes!("../../verum-mir/tests/snapshots/fibonacci.mir")
    );
    let library = "../verum-lexer/tests/fixtures/mixed.vrm";
    assert!(verum(&["mir", library]).status.success());
    let err = verum(&["run", library]);
    assert_eq!(err.status.code(), Some(1));
    assert!(err.stdout.is_empty());
    assert!(String::from_utf8(err.stderr).unwrap().contains("E0300"));
}

#[test]
fn run_prints_only_program_output() {
    for (input, expected) in [
        ("../../examples/hello_world/main.vrm", "Hello, Verum!\n"),
        ("../../examples/fibonacci/main.vrm", "55\n"),
        (
            "../../examples/loops/main.vrm",
            "1 1 odd\n2 3 odd\n3 6 even\n4 10 even\n5 15 odd\n",
        ),
        ("../../tests/compile_pass/flow.vrm", "2\n1\n0\n"),
        (
            "../verum-parser/tests/fixtures/control.vrm",
            "skip\n 1\nskip\n 5\nskip\n 7\nskip\n 9\nskip\n 11\nskip\n 13\n41\n",
        ),
    ] {
        let out = verum(&["run", "--max-steps", "10000", input]);
        assert!(out.status.success(), "{input}: {out:?}");
        assert!(out.stderr.is_empty());
        assert_eq!(out.stdout, expected.as_bytes(), "{input}");
    }
}

#[test]
fn runtime_traps_follow_successful_static_checks_and_preserve_output() {
    for (name, code, prior) in [
        ("overflow", "E0301", ""),
        ("divide_by_zero", "E0302", "4\n"),
    ] {
        let path = format!("../../tests/runtime/{name}.vrm");
        assert!(verum(&["check", &path]).status.success());
        let out = verum(&["run", &path]);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(out.stdout, prior.as_bytes());
        let message = String::from_utf8(out.stderr).unwrap();
        assert!(message.contains(code));
        assert!(message.contains(&format!("{name}.vrm:2:14")));
    }
}

#[test]
fn mir_and_run_require_clean_frontend_results() {
    for path in [
        "../verum-lexer/tests/fixtures/invalid.vrm",
        "../verum-parser/tests/fixtures/invalid.vrm",
        "../../tests/compile_fail/names.vrm",
        "../../tests/compile_fail/types.vrm",
        "../../tests/compile_fail/flow.vrm",
        "../../tests/compile_fail/arithmetic.vrm",
    ] {
        let expected = verum(&["check", path]);
        for command in ["mir", "run"] {
            let out = verum(&[command, path]);
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            assert_eq!(out.stderr, expected.stderr);
        }
    }
}

#[test]
fn execution_commands_reject_invalid_usage_and_report_exhaustion() {
    let path = "../../examples/fibonacci/main.vrm";
    for command in ["mir", "run"] {
        assert!(verum(&[command, "--help"]).status.success());
        assert_eq!(verum(&[command]).status.code(), Some(2));
        assert_eq!(verum(&[command, "missing.vrm"]).status.code(), Some(1));
    }
    assert_eq!(
        verum(&["mir", "--max-steps", "1", path]).status.code(),
        Some(2)
    );
    for bad in ["0", "-1", "1.0", "18446744073709551616"] {
        assert_eq!(
            verum(&["run", "--max-steps", bad, path]).status.code(),
            Some(2)
        );
    }
    let out = verum(&["run", path, "--max-steps", "1"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().contains("E0304"));
}
