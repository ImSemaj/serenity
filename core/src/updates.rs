//! Finds new versions on GitHub and puts them in place. The one that's open keeps running until it's closed.
//! On Windows every version has a folder of its own, named after it, and the launcher next to them opens the newest.
use crate::http::Http;
use crate::lock;
use crate::types::{Friendly, Result};
use semver::Version;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, TryLockError};
use std::time::Duration;

const PACKAGE: &str = if cfg!(windows) { "serenity-rust-windows.tar.gz" } else { "serenity-rust.tar.gz" };

/// The program inside a package. On Windows, the launcher has the same name.
const PROGRAM: &str = if cfg!(windows) { "serenity-rust.exe" } else { "bin/serenity" };

/// Where versions come from, and which copy to replace.
pub struct Source {
    /// The repo on GitHub's API.
    pub repo: String,
    /// The program that's running.
    pub program: PathBuf,
    pub home: PathBuf,
    /// The key in the registry where Windows lists what's installed.
    pub listed: Option<&'static str>,
}

impl Source {
    /// On Windows, the folder that has a folder for every version, and the launcher.
    fn versions(&self) -> Option<&Path> {
        self.program.parent()?.parent()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    Idle,
    Checking,
    Current,
    Available(Version),
    Installing(Version),
    /// Open after a restart.
    Installed(Version),
    Failed(String),
}

struct Release {
    version: Version,
    address: String,
    sha256: String,
}

pub struct Updates {
    source: Option<Source>,
    folder: PathBuf,
    http: Http,
    state: Mutex<State>,
    working: Mutex<()>,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Updates {
    /// Only the copy that install.sh or the installer made can be replaced. Not one that's being worked on, or one from a package.
    pub fn new(source: Option<Source>, folder: PathBuf, http: Http, changed: Box<dyn Fn() + Send + Sync>) -> Self {
        let source = source.filter(|source| {
            // The installer for Windows leaves its own uninstaller there.
            if cfg!(windows) { source.versions().is_some_and(|folder| folder.join("unins000.exe").exists()) } else { source.home.join(".local/bin/serenity-rust").canonicalize().is_ok_and(|installed| installed == source.program) }
        });
        Self { source, folder, http, state: Mutex::new(State::Idle), working: Mutex::new(()), changed }
    }

    pub fn supported(&self) -> bool {
        self.source.is_some()
    }

    /// The program to open after a restart, once a new version is in place.
    pub fn program(&self) -> Option<PathBuf> {
        let source = self.source.as_ref()?;
        if cfg!(windows) { Some(source.versions()?.join(PROGRAM)) } else { Some(source.program.clone()) }
    }

    pub fn status(&self) -> Value {
        let (state, version, problem) = match &*lock(&self.state) {
            State::Idle => ("idle", None, None),
            State::Checking => ("checking", None, None),
            State::Current => ("current", None, None),
            State::Available(version) => ("available", Some(version.to_string()), None),
            State::Installing(version) => ("installing", Some(version.to_string()), None),
            State::Installed(version) => ("installed", Some(version.to_string()), None),
            State::Failed(problem) => ("failed", None, Some(problem.clone())),
        };
        json!({ "supported": self.supported(), "state": state, "version": version, "problem": problem })
    }

    fn set(&self, state: State) {
        *lock(&self.state) = state;
        (self.changed)();
    }

    /// Looks for a newer version, and installs it if `install` says so. How it went is in the status.
    pub fn check(&self, install: bool) {
        let Some(source) = &self.source else { return };
        // Someone may press the button while it's already looking.
        let _one = match self.working.try_lock() {
            Err(TryLockError::WouldBlock) => return,
            Err(TryLockError::Poisoned(turn)) => turn.into_inner(),
            Ok(turn) => turn,
        };
        let before = lock(&self.state).clone();
        if cfg!(windows) && before == State::Idle {
            forget_older(source);
        }
        // One that's waiting for a restart counts as the version that's here.
        let here = match &before {
            State::Installed(version) => version.clone(),
            _ => Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo checks this"),
        };
        if !matches!(before, State::Installed(_)) {
            self.set(State::Checking);
        }
        let outcome = self.newest(source, &here).and_then(|newest| match newest.filter(|release| release.version > here) {
            None => Ok(if matches!(before, State::Installed(_)) { before.clone() } else { State::Current }),
            Some(release) if !install => Ok(State::Available(release.version)),
            Some(release) => {
                self.set(State::Installing(release.version.clone()));
                self.install(source, &release).map(|()| State::Installed(release.version))
            }
        });
        let _ = std::fs::remove_dir_all(&self.folder);
        self.set(match outcome {
            Ok(state) => state,
            // What's already in place still opens after a restart.
            Err(_) if matches!(before, State::Installed(_)) => before,
            Err(error) => State::Failed(error.message),
        });
    }

    fn newest(&self, source: &Source, here: &Version) -> Result<Option<Release>> {
        let problem = || Friendly::new("Couldn’t check for updates. Serenity will try again later.");
        let answer = self.http.public(&format!("{}/releases?per_page=30", source.repo), Duration::from_secs(20)).map_err(|_| problem())?;
        let releases: Vec<Value> = serde_json::from_slice(&answer).map_err(|_| problem())?;
        Ok(releases
            .iter()
            .filter(|release| release["draft"] != true)
            .filter_map(|release| {
                let version = Version::parse(release["tag_name"].as_str()?.strip_prefix('v')?).ok()?;
                if !meant_for(here, &version, release["prerelease"] == true) {
                    return None;
                }
                // Version 1 is in the same list, without this file.
                let package = release["assets"].as_array()?.iter().find(|asset| asset["name"] == PACKAGE)?;
                let text = |name: &str| package[name].as_str().map(String::from);
                Some(Release { version, address: text("browser_download_url")?, sha256: text("digest")?.strip_prefix("sha256:")?.into() })
            })
            .max_by(|a, b| a.version.cmp(&b.version)))
    }

    fn install(&self, source: &Source, release: &Release) -> Result<()> {
        let version = &release.version;
        let failed = |_| Friendly::new(format!("Version {version} couldn’t be installed. Check that this PC has free space, then try again."));
        let package = self.http.public(&release.address, Duration::from_secs(600)).map_err(|_| Friendly::new(format!("Version {version} couldn’t be downloaded. Serenity will try again later.")))?;
        if Sha256::digest(&package).iter().map(|byte| format!("{byte:02x}")).collect::<String>() != release.sha256 {
            return Err(Friendly::new(format!("Version {version} was damaged on the way here, so it wasn’t installed.")));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
        std::fs::create_dir_all(&self.folder).map_err(failed)?;
        let file = self.folder.join(PACKAGE);
        std::fs::write(&file, package).map_err(failed)?;
        let done = |command: &mut Command| quiet(command).output().is_ok_and(|output| output.status.success());
        // Not whichever tar comes first on Windows, because others don't understand its paths.
        let tar = std::env::var_os("SystemRoot").filter(|_| cfg!(windows)).map_or_else(|| "tar".into(), |system| Path::new(&system).join("System32").join("tar.exe"));
        if !done(Command::new(tar).arg("-xzf").arg(&file).arg("-C").arg(&self.folder)) {
            return Err(failed(io::ErrorKind::Other.into()));
        }
        // It may need something newer than this PC has, and then it wouldn't open.
        let unpacked = self.folder.join("serenity-rust");
        let program = unpacked.join(PROGRAM);
        let runs = quiet(Command::new(program).arg("--version")).output().is_ok_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == format!("Serenity {version}"));
        if !runs {
            return Err(Friendly::new(format!("Version {version} doesn’t run on this PC yet, so it wasn’t installed. Update your system, then try again.")));
        }
        if cfg!(windows) {
            let place = source.versions().unwrap_or(&source.home).join(version.to_string());
            add(&unpacked, &place).map_err(failed)?;
            if let Some(key) = source.listed {
                done(Command::new("reg").args(["add", key, "/v", "DisplayVersion", "/d", &version.to_string(), "/f"]));
            }
            return Ok(());
        }
        if !done(Command::new(unpacked.join("install.sh")).env("HOME", &source.home)) {
            return Err(failed(io::ErrorKind::Other.into()));
        }
        Ok(())
    }
}

/// Only someone who already has a pre-release gets the next one.
fn meant_for(here: &Version, version: &Version, prerelease: bool) -> bool {
    !here.pre.is_empty() || (version.pre.is_empty() && !prerelease)
}

/// Adds a version next to the others. It's either there completely or not at all, whatever happens to the PC.
fn add(unpacked: &Path, place: &Path) -> io::Result<()> {
    if place.is_dir() {
        return Ok(());
    }
    // Everything in it is really on disk before it counts.
    save(unpacked)?;
    // Virus scanners look at new files, and hold on to them for a moment.
    for _ in 0..20 {
        if std::fs::rename(unpacked, place).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::rename(unpacked, place)
}

fn save(folder: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() { save(&path)? } else { std::fs::File::options().write(true).open(path)?.sync_all()? }
    }
    Ok(())
}

/// Takes away versions from before this one. All of one that's still open stays until the next time.
fn forget_older(source: &Source) {
    let version = |path: &Path| Version::parse(path.file_name()?.to_str()?).ok();
    let (Some(folder), Some(this)) = (source.versions(), source.program.parent().and_then(version)) else { return };
    for other in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (name, path) = (other.file_name().to_string_lossy().into_owned(), other.path());
        let aside = folder.join(format!("old-{name}"));
        // Nobody can write to a program that's open.
        let open = std::fs::File::options().write(true).open(path.join(PROGRAM)).is_err_and(|error| error.kind() != io::ErrorKind::NotFound);
        if version(&path).is_some_and(|other| other < this) && !open && std::fs::rename(&path, &aside).is_ok() {
            let _ = std::fs::remove_dir_all(aside);
        } else if name.starts_with("old-") {
            let _ = std::fs::remove_dir_all(path); // From a time when this was interrupted.
        }
    }
}

/// Without this, Windows shows an empty black window for as long as the command runs.
fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000); // CREATE_NO_WINDOW
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_version_never_gets_a_pre_release() {
        let meant = |here: &str, version: &str, prerelease| meant_for(&Version::parse(here).unwrap(), &Version::parse(version).unwrap(), prerelease);
        assert!(meant("2.0.0-alpha.7", "2.0.0-alpha.8", true));
        assert!(meant("2.0.0-alpha.7", "2.0.0", false));
        assert!(meant("2.0.0", "2.0.1", false));
        assert!(!meant("2.0.0", "2.1.0-alpha.1", true));
        // Either sign is enough.
        assert!(!meant("2.0.0", "2.1.0-alpha.1", false));
        assert!(!meant("2.0.0", "2.1.0", true));
    }
}
