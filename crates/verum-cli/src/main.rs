mod certificate;
mod files;
mod format;
mod ide;
mod lsp;
mod package;
use std::{
    fs,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use verum_codegen::{Emit, Profile};
use verum_diagnostics::{Diagnostic, FileId, SourceFile, write_errors};
use verum_lexer::{TokenKind, lex};
use verum_parser::parse;
use verum_verify::{Solver, Z3};

fn cli() -> Command {
    let file = Arg::new("FILE")
        .required(true)
        .value_parser(value_parser!(PathBuf));
    let release = Arg::new("release")
        .long("release")
        .action(ArgAction::SetTrue)
        .help("Optimize native code with LLVM O2 (default is O0)");
    let mut cli = Command::new("verum")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Verum — a proof-oriented programming language")
        .after_help("Prove it. Compile it. Run it.")
        .arg_required_else_help(true)
        .disable_help_subcommand(true)
        .subcommand(Command::new("lsp").about("Serve the language server over stdio"))
        .subcommand(
            Command::new("fmt")
                .about("Format a Verum source file")
                .arg(file.clone())
                .arg(
                    Arg::new("check")
                        .long("check")
                        .action(ArgAction::SetTrue)
                        .help("Check formatting without modifying the file"),
                ),
        )
        .subcommand(
            Command::new("tokens")
                .about("Print tokens and UTF-8 byte ranges for a Verum source file")
                .arg(file.clone()),
        )
        .subcommand(
            Command::new("ast")
                .about("Parse a Verum source file and print its abstract syntax tree")
                .arg(file.clone()),
        )
        .subcommand(
            Command::new("verify-certificate")
                .about("Replay an i32 MIR certificate and compare a local rebuild")
                .arg(file.clone()),
        )
        .subcommand(
            Command::new("verify")
                .about("Prove contracts and machine safety with Z3")
                .arg(file.clone().required(false).default_value(package::entry())),
        )
        .subcommand(
            Command::new("emit-smt")
                .about("Export verification conditions as replayable SMT-LIB")
                .arg(file.clone()),
        )
        .subcommand(
            Command::new("check")
                .about("Check names, types, initialization and control flow in a Verum file")
                .arg(file.clone()),
        )
        .subcommand(
            Command::new("mir")
                .about("Print the typed control-flow graph of a checked Verum file")
                .arg(file.clone()),
        )
        .subcommand(
            Command::new("build")
                .about("Build a native executable for this host")
                .arg(file.clone().required(false).default_value(package::entry()))
                .arg(release.clone())
                .arg(
                    Arg::new("proof")
                        .long("proof")
                        .action(ArgAction::SetTrue)
                        .help("Write an experimental straight-line i32 MIR certificate"),
                )
                .arg(
                    Arg::new("output")
                        .long("output")
                        .short('o')
                        .value_name("PATH")
                        .value_parser(value_parser!(PathBuf))
                        .help("Write the executable here (default target/verum/<profile>/<stem>)"),
                ),
        )
        .subcommand(
            Command::new("emit-llvm")
                .about("Print verified LLVM IR for a Verum program")
                .arg(file.clone())
                .arg(release),
        )
        .subcommand(
            Command::new("run")
                .about("Execute a checked Verum file with the MIR interpreter")
                .arg(if Path::new("Verum.toml").is_file() {
                    file.required(false).default_value("main.vrm")
                } else {
                    file
                })
                .arg(
                    Arg::new("max-steps")
                        .long("max-steps")
                        .value_name("N")
                        .value_parser(value_parser!(u64).range(1..))
                        .help("Stop after N MIR instructions and terminators"),
                ),
        );
    for name in ["check", "verify", "mir", "build", "run", "emit-llvm"] {
        cli = cli.mut_subcommand(name, |cmd| {
            let cmd = cmd.arg(
                Arg::new("timeout-ms")
                    .long("timeout-ms")
                    .value_parser(value_parser!(u32).range(1..=600000))
                    .default_value("5000")
                    .help("Z3 time budget per obligation in milliseconds"),
            );
            if name == "verify" {
                cmd
            } else {
                cmd.arg(
                    Arg::new("mode")
                        .long("mode")
                        .value_parser(["standard", "verified", "strict"])
                        .default_value("standard")
                        .help("Verification policy (annotations always require proofs)"),
                )
            }
        });
    }
    package::commands(cli)
}

fn report(
    path: &Path,
    file: &SourceFile,
    errors: &[Diagnostic],
    stage: &str,
) -> io::Result<ExitCode> {
    const LIMIT: usize = 20;
    let mut stderr = io::stderr().lock();
    let count = errors.len().min(LIMIT);
    write_errors(&mut stderr, &path.to_string_lossy(), file, &errors[..count])?;
    if errors.len() > count {
        writeln!(
            stderr,
            "{} more {stage} errors omitted",
            errors.len() - count
        )?;
    }
    Ok(ExitCode::FAILURE)
}

fn native(
    command: &str,
    args: &ArgMatches,
    path: &Path,
    mir: &verum_mir::Program,
    text: &str,
    out: &mut impl Write,
) -> io::Result<()> {
    let (profile, dir) = if args.get_flag("release") {
        (Profile::Release, "release")
    } else {
        (Profile::Debug, "debug")
    };
    if command == "emit-llvm" {
        return out.write_all(&verum_codegen::emit(mir, profile, Emit::Llvm)?);
    }
    let output = args
        .get_one::<PathBuf>("output")
        .cloned()
        .unwrap_or_else(|| {
            Path::new("target/verum")
                .join(dir)
                .join(if package::is_library(path) {
                    "lib.o".into()
                } else {
                    path.file_stem().unwrap().to_os_string()
                })
        });
    if output.exists() && output.canonicalize()? == path.canonicalize()? {
        return Err(io::Error::other("output would replace the input source"));
    }
    if args.get_flag("proof") {
        certificate::build(mir, profile, &output, text)?;
    } else if package::is_library(path)
        || (args.get_one::<PathBuf>("output").is_none() && Path::new("Verum.toml").is_file())
    {
        if package::build(mir, profile, &output, package::is_library(path))? {
            return writeln!(out, "Cached {}", output.display());
        }
    } else {
        verum_codegen::build(mir, profile, &output)?;
    }
    writeln!(out, "Built {}", output.display())
}

fn run(command: &str, args: &ArgMatches) -> io::Result<ExitCode> {
    if command == "lsp" {
        lsp::serve()?;
        return Ok(ExitCode::SUCCESS);
    }
    if command == "fmt" {
        let path = args
            .get_one::<PathBuf>("FILE")
            .expect("file required by Clap");
        let source = fs::read_to_string(path)?;
        let Some(formatted) = format::format(&source) else {
            let file = SourceFile::new(FileId(0), source);
            let parsed = parse(&file, &lex(&file));
            if !parsed.errors.is_empty() {
                return report(path, &file, &parsed.errors, "syntax");
            }
            return Err(io::Error::other("formatting would change tokenization"));
        };
        if formatted != source {
            if args.get_flag("check") {
                eprintln!("{} needs formatting", path.display());
                return Ok(ExitCode::FAILURE);
            }
            fs::write(path, formatted)?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(exit) = package::dispatch(command, args)? {
        return Ok(exit);
    }
    let path = args
        .get_one::<PathBuf>("FILE")
        .expect("file required or defaulted by Clap");
    if command == "verify-certificate" {
        let count = certificate::verify(path)?;
        writeln!(
            io::stdout().lock(),
            "Checked {count} i32 MIR proof steps. Executable matches local rebuild."
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    let text = fs::read_to_string(path).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("cannot read {} as UTF-8: {e}", path.display()),
        )
    })?;
    let file = SourceFile::new(FileId(0), text);
    let result = lex(&file);
    if !result.errors.is_empty() {
        return report(path, &file, &result.errors, "lexical");
    }

    let mut stdout = BufWriter::new(io::stdout().lock());
    match command {
        "tokens" => {
            for token in result.tokens {
                write!(stdout, "{:?}  {:?}", token.span.range(), token.kind)?;
                if matches!(
                    token.kind,
                    TokenKind::Identifier | TokenKind::Integer | TokenKind::Float
                ) {
                    write!(stdout, "  {:?}", &file.text()[token.span.range()])?;
                }
                writeln!(stdout)?;
            }
        }
        "ast" | "check" | "verify" | "emit-smt" | "mir" | "run" | "build" | "emit-llvm" => {
            let mut parsed = parse(&file, &result);
            if !parsed.errors.is_empty() {
                return report(path, &file, &parsed.errors, "syntax");
            }
            if command == "ast" {
                write!(stdout, "{}", parsed.program)?;
                stdout.flush()?;
                return Ok(ExitCode::SUCCESS);
            }
            let modules = files::load(path, &mut parsed)?;
            let diagnostics = |errors: &[Diagnostic], stage: &str| -> io::Result<ExitCode> {
                if modules.is_empty() {
                    return report(path, &file, errors, stage);
                }
                let mut stream = io::stderr().lock();
                for group in
                    errors[..errors.len().min(20)].chunk_by(|a, b| a.span.file() == b.span.file())
                {
                    let id = group[0].span.file().0 as usize;
                    let (p, src) = if id == 0 {
                        (path, &file)
                    } else {
                        let (p, src) = &modules[id - 1];
                        (p, src)
                    };
                    write_errors(&mut stream, &p.to_string_lossy(), src, group)?;
                }
                if errors.len() > 20 {
                    writeln!(stream, "{} more {stage} errors omitted", errors.len() - 20)?;
                }
                Ok(ExitCode::FAILURE)
            };
            let typed = match verum_types::check(&parsed) {
                Ok(typed) => typed,
                Err(errors) => return diagnostics(&errors, "semantic"),
            };
            let required = matches!(command, "verify" | "emit-smt")
                || verum_verify::annotated(&typed)
                || args
                    .get_one::<String>("mode")
                    .is_some_and(|s| s != "standard");
            let checked = if required {
                let (mir, groups) = match verum_verify::generate(&typed) {
                    Ok(g) => g,
                    Err(e) => return diagnostics(&[e], "verification"),
                };
                if command == "emit-smt" {
                    for group in groups {
                        write!(stdout, "{}", group.smtlib())?;
                    }
                    stdout.flush()?;
                    return Ok(ExitCode::SUCCESS);
                }
                let solver = Z3 {
                    timeout_ms: *args.get_one::<u32>("timeout-ms").unwrap(),
                };
                let mut errors = vec![];
                let mut count = 0;
                for group in &groups {
                    for vc in &group.obligations {
                        count += 1;
                        if let Some(d) = solver.check(group, vc).diagnostic(vc.span, vc.kind) {
                            errors.push(d);
                        }
                    }
                }
                if !errors.is_empty() {
                    return diagnostics(&errors, "verification");
                }
                if command == "verify" {
                    if count == 0 {
                        writeln!(
                            stdout,
                            "Checked {} (no verification obligations)",
                            path.display()
                        )?;
                    } else {
                        let plural = if count == 1 { "" } else { "s" };
                        writeln!(
                            stdout,
                            "Verified {} ({count} obligation{plural} proven)",
                            path.display()
                        )?;
                    }
                    stdout.flush()?;
                    return Ok(ExitCode::SUCCESS);
                }
                Some(mir)
            } else {
                None
            };
            if command == "check" {
                writeln!(stdout, "Checked {}", path.display())?;
            } else {
                let mir = checked.unwrap_or_else(|| verum_mir::lower(&typed));
                match command {
                    "mir" => write!(stdout, "{mir}")?,
                    "run" => {
                        let limit = args.get_one::<u64>("max-steps").copied();
                        // Line buffering preserves completed prints across traps.
                        if let Err(error) = verum_interpreter::run(&mir, stdout.get_mut(), limit) {
                            return diagnostics(&[error], "runtime");
                        }
                    }
                    _ => native(command, args, path, &mir, file.text(), &mut stdout)?,
                }
            }
        }
        _ => unreachable!("Clap only accepts registered commands"),
    }
    stdout.flush()?;
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args = cli().get_matches();
    let Some((name, command)) = args.subcommand() else {
        return ExitCode::from(2);
    };
    run(name, command).unwrap_or_else(|error| {
        eprintln!("error: {error}");
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn command_definition_is_consistent() {
        super::cli().debug_assert();
    }
}
