mod files;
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

fn cli() -> Command {
    let file = Arg::new("FILE")
        .required(true)
        .value_parser(value_parser!(PathBuf));
    let release = Arg::new("release")
        .long("release")
        .action(ArgAction::SetTrue)
        .help("Optimize native code with LLVM O2 (default is O0)");
    Command::new("verum")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Verum — a proof-oriented programming language")
        .after_help("Prove it. Compile it. Run it.")
        .arg_required_else_help(true)
        .disable_help_subcommand(true)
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
                .arg(file.clone().required(false).default_value("main.vrm"))
                .arg(release.clone())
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
                .arg(file)
                .arg(
                    Arg::new("max-steps")
                        .long("max-steps")
                        .value_name("N")
                        .value_parser(value_parser!(u64).range(1..))
                        .help("Stop after N MIR instructions and terminators"),
                ),
        )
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
                .join(path.file_stem().unwrap())
        });
    if output.exists() && output.canonicalize()? == path.canonicalize()? {
        return Err(io::Error::other("output would replace the input source"));
    }
    verum_codegen::build(mir, profile, &output)?;
    writeln!(out, "Built {}", output.display())
}

fn run(command: &str, args: &ArgMatches) -> io::Result<ExitCode> {
    let path = args
        .get_one::<PathBuf>("FILE")
        .expect("file required or defaulted by Clap");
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
        "ast" | "check" | "mir" | "run" | "build" | "emit-llvm" => {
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
            if command == "check" {
                writeln!(stdout, "Checked {}", path.display())?;
            } else {
                let mir = verum_mir::lower(&typed);
                match command {
                    "mir" => write!(stdout, "{mir}")?,
                    "run" => {
                        let limit = args.get_one::<u64>("max-steps").copied();
                        // Line buffering preserves completed prints across traps.
                        if let Err(error) = verum_interpreter::run(&mir, stdout.get_mut(), limit) {
                            return diagnostics(&[error], "runtime");
                        }
                    }
                    _ => native(command, args, path, &mir, &mut stdout)?,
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
