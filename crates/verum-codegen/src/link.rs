//! Link in a private directory on the destination filesystem. Publish only
//! a complete executable, leaving a previous build intact on failure.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{self, Command},
};

static RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libverum_runtime.a"));

struct Scratch(PathBuf);

impl Scratch {
    fn create(parent: &Path) -> io::Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        for i in 0..1000 {
            let dir = parent.join(format!(".verum-{}-{i}", process::id()));
            match builder.create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("cannot reserve a private link directory"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn executable(object: &[u8], output: &Path) -> io::Result<()> {
    if output.file_name().is_none() || output.extension().is_some_and(|s| s == "vrm") {
        return Err(io::Error::other("expected an executable output path"));
    }
    match fs::symlink_metadata(output) {
        Ok(meta) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
                    return Err(io::Error::other(format!(
                        "refusing to replace {}",
                        output.display()
                    )));
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let dir = Scratch::create(&parent.canonicalize()?)?;
    let obj = dir.0.join("module.o");
    let archive = dir.0.join("runtime.a");
    let binary = dir.0.join("program");
    fs::write(&obj, object)?;
    fs::write(&archive, RUNTIME)?;
    let mut cc = Command::new("cc");
    cc.arg(obj).arg(archive);
    if cfg!(target_os = "macos") {
        cc.arg("-Wl,-dead_strip,-S");
    } else {
        cc.args([
            "-Wl,--gc-sections",
            "-ldl",
            "-lpthread",
            "-lm",
            "-lrt",
            "-lutil",
        ]);
    }
    let result = cc.arg("-o").arg(&binary).output().map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("cannot invoke system linker driver cc: {e}"),
        )
    })?;
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "link failed ({}): {}",
            result.status,
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    fs::rename(binary, output)
}

pub(super) fn reproduce(object: &[u8]) -> io::Result<Vec<u8>> {
    let dir = Scratch::create(&std::env::temp_dir())?;
    let output = dir.0.join("app");
    executable(object, &output)?;
    fs::read(output)
}
