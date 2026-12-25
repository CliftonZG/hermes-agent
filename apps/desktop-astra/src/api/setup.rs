//! First-run setup of the Hermes backend, so nobody opens a terminal to use the app.
//!
//! The app needs a `hermes` executable. When none is installed, it builds one from the checkout it
//! was compiled in: `uv sync --extra web --frozen` creates `<repo>/.venv` from the lockfile, and uv
//! downloads the Python it needs. If `uv` itself is missing, the app downloads the official
//! release archive for this machine into `<hermes home>/desktop/bin`. Every step reports a line
//! of progress for the setup screen.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The checkout this app was built from (`apps/desktop-astra/../..`).
#[must_use]
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// `HERMES_HOME`, else `~/.hermes`.
#[must_use]
pub fn hermes_home() -> PathBuf {
    std::env::var_os("HERMES_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".hermes")))
        .unwrap_or_else(|| PathBuf::from(".hermes"))
}

fn executable(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|dir| executable(dir.join(name)))
}

/// An installed `hermes`: `HERMES_BIN`, a venv in this checkout, `PATH`, then `~/.local/bin`.
#[must_use]
pub fn installed_hermes() -> Option<PathBuf> {
    if let Some(bin) = std::env::var_os("HERMES_BIN") {
        return Some(bin.into());
    }
    let repo = repo_root();
    [".venv/bin/hermes", "venv/bin/hermes"]
        .iter()
        .find_map(|p| executable(repo.join(p)))
        .or_else(|| on_path("hermes"))
        .or_else(|| home().and_then(|h| executable(h.join(".local/bin/hermes"))))
}

/// The uv release archive for this machine, as named on GitHub.
fn uv_target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        _ => None,
    }
}

fn find_uv() -> Option<PathBuf> {
    if std::env::var_os("HERMES_SETUP_DOWNLOAD_UV").is_some() {
        return None;
    }
    on_path("uv")
        .or_else(|| home().and_then(|h| executable(h.join(".local/bin/uv"))))
        .or_else(|| home().and_then(|h| executable(h.join(".cargo/bin/uv"))))
        .or_else(|| executable(PathBuf::from("/opt/homebrew/bin/uv")))
        .or_else(|| executable(PathBuf::from("/usr/local/bin/uv")))
        .or_else(|| executable(hermes_home().join("desktop/bin/uv")))
}

/// Runs `command`, forwarding each output line to `progress`; the last lines explain a failure.
fn run(mut command: Command, what: &str, progress: &dyn Fn(String)) -> Result<(), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start {what}: {e}"))?;
    // uv writes progress to stderr; read both without blocking either.
    let stdout = child.stdout.take();
    let forward = stdout.map(|out| {
        std::thread::spawn(move || {
            BufReader::new(out)
                .lines()
                .map_while(Result::ok)
                .collect::<Vec<_>>()
        })
    });
    let mut tail: Vec<String> = Vec::new();
    if let Some(err) = child.stderr.take() {
        for line in BufReader::new(err).lines().map_while(Result::ok) {
            let line = line.trim().to_owned();
            if line.is_empty() {
                continue;
            }
            progress(line.clone());
            tail.push(line);
            if tail.len() > 4 {
                tail.remove(0);
            }
        }
    }
    if let Some(handle) = forward {
        tail.extend(handle.join().unwrap_or_default().into_iter().rev().take(2));
    }
    let status = child
        .wait()
        .map_err(|e| format!("{what} did not finish: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed: {}", tail.join(" · ")))
    }
}

fn download_uv(progress: &dyn Fn(String)) -> Result<PathBuf, String> {
    let target = uv_target().ok_or("this platform has no uv release to download")?;
    let dir = hermes_home().join("desktop/bin");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let archive = dir.join(format!("uv-{target}.tar.gz"));
    let url =
        format!("https://github.com/astral-sh/uv/releases/latest/download/uv-{target}.tar.gz");
    progress(format!("Downloading uv for {target}"));
    let mut curl = Command::new("curl");
    curl.args([
        "--fail",
        "--location",
        "--silent",
        "--show-error",
        "--output",
    ])
    .arg(&archive)
    .arg(&url);
    run(curl, "the uv download", progress)?;
    let mut tar = Command::new("tar");
    tar.arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&dir)
        .arg("--strip-components=1");
    run(tar, "unpacking uv", progress)?;
    let _ = std::fs::remove_file(&archive);
    executable(dir.join("uv")).ok_or_else(|| "the uv archive did not contain uv".to_owned())
}

/// Builds `<repo>/.venv` with Hermes in it and returns its `hermes`.
fn install_from_checkout(repo: &Path, progress: &dyn Fn(String)) -> Result<PathBuf, String> {
    let uv = match find_uv() {
        Some(uv) => uv,
        None => download_uv(progress)?,
    };
    progress("Installing Hermes and the Python it needs (first launch only)".into());
    let mut sync = Command::new(&uv);
    sync.current_dir(repo)
        .args(["sync", "--extra", "web", "--frozen", "--python", "3.14"]);
    run(sync, "installing Hermes", progress)?;
    executable(repo.join(".venv/bin/hermes"))
        .ok_or_else(|| "the install finished without a hermes executable".to_owned())
}

/// An installed `hermes`, installing one first if there is none.
pub fn ensure_hermes(progress: &dyn Fn(String)) -> Result<PathBuf, String> {
    if let Some(bin) = installed_hermes() {
        return Ok(bin);
    }
    let repo = repo_root();
    if !repo.join("pyproject.toml").is_file() {
        return Err(format!(
            "Hermes is not installed and {} is not a Hermes checkout to install it from.",
            repo.display()
        ));
    }
    install_from_checkout(&repo, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checkout_is_the_repository_root() {
        assert!(repo_root().join("pyproject.toml").is_file());
    }

    #[test]
    fn every_supported_desktop_has_a_uv_archive() {
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            assert!(uv_target().is_some());
        }
    }

    #[test]
    fn a_failed_step_explains_itself() {
        let mut command = Command::new("sh");
        command.args(["-c", "echo first >&2; echo 'no space left' >&2; exit 3"]);
        let lines = std::cell::RefCell::new(Vec::new());
        let err = run(command, "the step", &|l| lines.borrow_mut().push(l)).unwrap_err();
        assert!(err.contains("no space left"), "{err}");
        assert_eq!(lines.borrow().len(), 2);
    }

    /// First launch for real: downloads uv (with `HERMES_SETUP_DOWNLOAD_UV=1`) and builds
    /// `<repo>/.venv`. Needs network; removes nothing.
    #[test]
    #[ignore = "installs Hermes into the checkout"]
    fn first_launch_installs_hermes_from_the_checkout() {
        std::env::remove_var("HERMES_BIN");
        let lines = std::cell::RefCell::new(Vec::new());
        let bin = ensure_hermes(&|l| {
            println!("setup: {l}");
            lines.borrow_mut().push(l);
        })
        .unwrap();
        let out = Command::new(&bin).arg("--version").output().unwrap();
        assert!(out.status.success());
        println!("{}", String::from_utf8_lossy(&out.stdout));
        assert!(!lines.borrow().is_empty());
    }
}
