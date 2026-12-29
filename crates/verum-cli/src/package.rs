//! Explicit local packages. Never run build scripts or fetch a registry.
use clap::{Arg, ArgMatches, Command};
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command as Process, ExitCode},
};

const MANIFEST: &str = "Verum.toml";
const LOCK: &str = "Verum.lock";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    package: Package,
    #[serde(default)]
    dependencies: BTreeMap<String, Dependency>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    name: String,
    version: String,
    edition: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Dependency {
    path: String,
    version: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Workspace {
    workspace: Members,
}
#[derive(Deserialize)]
struct Members {
    members: Vec<PathBuf>,
}

pub fn entry() -> &'static str {
    if Path::new(MANIFEST).is_file()
        && !Path::new("main.vrm").exists()
        && Path::new("lib.vrm").is_file()
    {
        "lib.vrm"
    } else {
        "main.vrm"
    }
}

pub fn is_library(path: &Path) -> bool {
    Path::new(MANIFEST).is_file() && path == Path::new("lib.vrm")
}

pub fn commands(cli: Command) -> Command {
    cli.subcommand(
        Command::new("new")
            .about("Create a local package")
            .arg(Arg::new("path").required(true)),
    )
    .subcommand(Command::new("init").about("Initialize this directory"))
    .subcommand(
        Command::new("add")
            .about("Add a local library directory")
            .arg(Arg::new("path").required(true))
            .arg(Arg::new("require").long("require")),
    )
    .subcommand(
        Command::new("remove")
            .about("Remove a dependency")
            .arg(Arg::new("name").required(true)),
    )
    .subcommand(Command::new("update").about("Refresh local dependency locks"))
    .subcommand(Command::new("test").about("Run tests/*.vrm as programs"))
}
fn err(reason: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("E0601: {reason}"))
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn write(path: &Path, data: &str) -> io::Result<()> {
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = file
        .write_all(data.as_bytes())
        .and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn manifest(dir: &Path) -> io::Result<Manifest> {
    let m: Manifest = toml::from_str(&fs::read_to_string(dir.join(MANIFEST))?).map_err(err)?;
    Version::parse(&m.package.version).map_err(err)?;
    if m.package.edition != "2026" || !valid(&m.package.name) {
        return Err(err("expected a package name and edition 2026"));
    }
    Ok(m)
}
fn valid(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}
fn init(dir: &Path) -> io::Result<()> {
    let path = dir.canonicalize()?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| valid(s))
        .ok_or_else(|| err("invalid directory name"))?;
    let mut f = fs::File::create_new(dir.join(MANIFEST))?;
    writeln!(
        f,
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[dependencies]"
    )?;
    if !dir.join("main.vrm").try_exists()? && !dir.join("lib.vrm").try_exists()? {
        fs::File::create_new(dir.join("main.vrm"))?
            .write_all(b"fn main() { println(\"Hello, Verum!\"); }\n")?;
    }
    Ok(())
}
#[derive(Default)]
pub struct Graph {
    pub modules: BTreeMap<String, PathBuf>,
    records: BTreeMap<String, (String, String, String)>,
    active: BTreeSet<PathBuf>,
}
impl Graph {
    fn visit(&mut self, root: &Path, m: &Manifest) -> io::Result<()> {
        let dir = root.canonicalize()?;
        if self.active.len() >= 64 || !self.active.insert(dir.clone()) {
            return Err(err("cycle or excessive dependency depth"));
        }
        for (name, dep) in &m.dependencies {
            let path = dir.join(&dep.path).canonicalize()?;
            let child = manifest(&path)?;
            let version = &child.package.version;
            if child.package.name.replace('-', "_") != *name
                || !VersionReq::parse(&dep.version)
                    .map_err(err)?
                    .matches(&Version::parse(version).map_err(err)?)
            {
                return Err(err(format!(
                    "{name} {version} does not satisfy the dependency declaration"
                )));
            }
            if self.active.contains(&path) {
                return Err(err("dependency cycle"));
            }
            let lib = path.join("lib.vrm");
            if let Some(previous) = self.modules.get(name) {
                if previous != &lib {
                    return Err(err("conflicting dependency locations"));
                }
                continue;
            }
            self.records.insert(
                name.clone(),
                (
                    version.clone(),
                    hash(&fs::read(path.join(MANIFEST))?),
                    hash(&fs::read(&lib)?),
                ),
            );
            self.modules.insert(name.clone(), lib);
            self.visit(&path, &child)?;
        }
        self.active.remove(&dir);
        Ok(())
    }
    fn resolve(m: &Manifest) -> io::Result<(Self, String)> {
        Self::resolve_at(Path::new("."), m)
    }
    fn resolve_at(root: &Path, m: &Manifest) -> io::Result<(Self, String)> {
        let mut g = Self::default();
        g.visit(root, m)?;
        let lock = serde_json::to_string_pretty(&(1, &m.dependencies, &g.records))? + "\n";
        Ok((g, lock))
    }
    /// Resolve an editor snapshot without creating or updating a lockfile.
    pub fn for_editor(dir: &Path) -> io::Result<Self> {
        if !dir.join(MANIFEST).is_file() {
            return Ok(Self::default());
        }
        let m = manifest(dir)?;
        let (mut graph, lock) = Self::resolve_at(dir, &m)?;
        match fs::read_to_string(dir.join(LOCK)) {
            Ok(old) if old != lock => {
                return Err(err("stale Verum.lock, review changes and run verum update"));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let library = dir.canonicalize()?.join("lib.vrm");
        if library.is_file() {
            graph
                .modules
                .insert(m.package.name.replace('-', "_"), library);
        }
        Ok(graph)
    }
    pub fn load() -> io::Result<Self> {
        if !Path::new(MANIFEST).exists() {
            return Ok(Self::default());
        }
        let m = manifest(Path::new("."))?;
        let (mut g, lock) = Self::resolve(&m)?;
        match fs::read_to_string(LOCK) {
            Ok(old) if old != lock => {
                return Err(err("stale Verum.lock, review changes and run verum update"));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => write(Path::new(LOCK), &lock)?,
            Err(e) => return Err(e),
            _ => {}
        }
        let library = Path::new(".").canonicalize()?.join("lib.vrm");
        if library.is_file() {
            let name = m.package.name.replace('-', "_");
            if g.modules.insert(name.clone(), library).is_some() {
                return Err(err(format!(
                    "package module '{name}' conflicts with a dependency"
                )));
            }
        }
        Ok(g)
    }
}
fn child(dir: &Path, args: &[&str]) -> io::Result<()> {
    if !Process::new(env::current_exe()?)
        .current_dir(dir)
        .args(args)
        .status()?
        .success()
    {
        return Err(err(format!("failed in {}", dir.display())));
    }
    Ok(())
}
pub fn dispatch(command: &str, args: &ArgMatches) -> io::Result<Option<ExitCode>> {
    let here = Path::new(".");
    let value = |key: &str| args.get_one::<String>(key).unwrap().as_str();
    if command == "new" {
        let path = Path::new(value("path"));
        fs::create_dir(path)?;
        init(path)?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    if command == "init" {
        init(here)?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    if !matches!(command, "add" | "remove" | "update" | "test" | "build") {
        return Ok(None);
    }
    if command == "build" && !Path::new(MANIFEST).exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(MANIFEST)?;
    if let Ok(w) = toml::from_str::<Workspace>(&text) {
        if !matches!(command, "test" | "build" | "update") || w.workspace.members.is_empty() {
            return Err(err("select a package directory"));
        }
        let mut options = vec![command];
        if command == "build" {
            if args.get_one::<PathBuf>("output").is_some()
                || args.get_flag("proof")
                || args.value_source("FILE") == Some(clap::parser::ValueSource::CommandLine)
            {
                return Err(err("select one member for file, output or proof options"));
            }
            if args.get_flag("release") {
                options.push("--release")
            }
            options.extend(["--mode", value("mode")]);
        }
        for path in w.workspace.members {
            manifest(&path)?;
            child(&path, &options)?;
        }
        return Ok(Some(ExitCode::SUCCESS));
    }
    if command == "build" {
        return Ok(None);
    }
    if command == "test" {
        Graph::load()?;
        if !Path::new("tests").try_exists()? {
            println!("No tests in {}", here.display());
            return Ok(Some(ExitCode::SUCCESS));
        }
        let mut tests = fs::read_dir("tests")?
            .map(|e| e.map(|x| x.path()))
            .collect::<io::Result<Vec<_>>>()?;
        tests.retain(|p| p.extension().is_some_and(|x| x == "vrm"));
        tests.sort();
        if tests.is_empty() {
            println!("No tests in {}", here.display());
        }
        for path in tests {
            child(
                here,
                &["run", path.to_str().ok_or_else(|| err("non-UTF8 path"))?],
            )?;
        }
        return Ok(Some(ExitCode::SUCCESS));
    }
    let mut m = manifest(here)?;
    if command == "add" {
        let path = value("path");
        let p = manifest(Path::new(path))?.package;
        let name = p.name.replace('-', "_");
        if m.dependencies.contains_key(&name) {
            return Err(err("already a dependency"));
        }
        let version = args
            .get_one::<String>("require")
            .cloned()
            .unwrap_or_else(|| format!("^{}", p.version));
        m.dependencies.insert(
            name,
            Dependency {
                path: path.into(),
                version,
            },
        );
    } else if command == "remove"
        && m.dependencies
            .remove(&value("name").replace('-', "_"))
            .is_none()
    {
        return Err(err("unknown dependency"));
    }
    let (_, lock) = Graph::resolve(&m)?;
    if command != "update" {
        write(
            Path::new(MANIFEST),
            &toml::to_string_pretty(&m).map_err(err)?,
        )?
    }
    write(Path::new(LOCK), &lock)?;
    Ok(Some(ExitCode::SUCCESS))
}

fn executable(meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        true
    }
}

// The cache is local to a trusted package. Never reuse another output path.
pub fn build(
    mir: &verum_mir::Program,
    profile: verum_codegen::Profile,
    output: &Path,
    library: bool,
) -> io::Result<bool> {
    let object = if library {
        verum_codegen::emit_library(mir, profile)?
    } else {
        verum_codegen::emit(mir, profile, verum_codegen::Emit::Object)?
    };
    let linker = Process::new("cc").arg("--version").output()?;
    if !linker.status.success() {
        return Err(err("cannot identify the system linker"));
    }
    let key = format!(
        "{}-{}-{}",
        hash(&fs::read(env::current_exe()?)?),
        hash(&linker.stdout),
        hash(&object)
    );
    let record = output.with_extension("verum-cache");
    let stamp =
        |path: &Path| -> io::Result<String> { Ok(format!("{key} {}", hash(&fs::read(path)?))) };
    if let Ok(meta) = fs::symlink_metadata(output)
        && meta.is_file()
        && (library || executable(&meta))
        && fs::read_to_string(&record).ok() == Some(stamp(output)?)
    {
        return Ok(true);
    }
    if library {
        if output.extension().is_none_or(|ext| ext != "o") {
            return Err(err("library output must have the .o extension"));
        }
        if output.try_exists()? && !record.is_file() {
            return Err(err(
                "refusing to replace an existing library object without a cache record",
            ));
        }
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let tmp = output.with_extension(format!("tmp-{}", std::process::id()));
        let mut file = fs::File::create_new(&tmp)?;
        let result = file
            .write_all(&object)
            .and_then(|_| fs::rename(&tmp, output));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result?;
    } else {
        verum_codegen::link_object(&object, output)?;
    }
    write(&record, &stamp(output)?)?;
    Ok(false)
}
