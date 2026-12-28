//! Finds new versions on GitHub and puts them in place. The one that's open keeps running until it's closed.
use crate::http::Http;
use crate::lock;
use crate::types::{Friendly, Result};
use semver::Version;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, TryLockError};
use std::time::Duration;

const PACKAGE: &str = "serenity-rust.tar.gz";

/// Where versions come from, and which copy to replace.
pub struct Source {
    /// The repo on GitHub's API.
    pub repo: String,
    /// The program that's running.
    pub program: PathBuf,
    pub home: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    Idle,
    Checking,
    Current,
    Available(Version),
    Installing(Version),
    /// In place, and open after a restart.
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
    /// Only the copy that install.sh made can be replaced. Not one that's being worked on, or one from a package.
    pub fn new(source: Option<Source>, folder: PathBuf, http: Http, changed: Box<dyn Fn() + Send + Sync>) -> Self {
        let source = source.filter(|source| cfg!(target_os = "linux") && source.home.join(".local/bin/serenity-rust").canonicalize().is_ok_and(|installed| installed == source.program));
        Self { source, folder, http, state: Mutex::new(State::Idle), working: Mutex::new(()), changed }
    }

    pub fn supported(&self) -> bool {
        self.source.is_some()
    }

    /// The program to open after a restart, once a new version is in place.
    pub fn program(&self) -> Option<&Path> {
        self.source.as_ref().map(|source| source.program.as_path())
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
        // One that's waiting for a restart counts as the version that's here.
        let here = match &before {
            State::Installed(version) => version.clone(),
            _ => Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo checks this"),
        };
        if !matches!(before, State::Installed(_)) {
            self.set(State::Checking);
        }
        let outcome = self.newest(source).and_then(|newest| match newest.filter(|release| release.version > here) {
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

    fn newest(&self, source: &Source) -> Result<Option<Release>> {
        let problem = || Friendly::new("Couldn’t check for updates. Serenity will try again later.");
        let answer = self.http.public(&format!("{}/releases?per_page=30", source.repo), Duration::from_secs(20)).map_err(|_| problem())?;
        let releases: Vec<Value> = serde_json::from_slice(&answer).map_err(|_| problem())?;
        Ok(releases
            .iter()
            .filter(|release| release["draft"] != true)
            .filter_map(|release| {
                let version = Version::parse(release["tag_name"].as_str()?.strip_prefix('v')?).ok()?;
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
        let done = |command: &mut Command| command.output().is_ok_and(|output| output.status.success());
        if !done(Command::new("tar").arg("-xzf").arg(&file).arg("-C").arg(&self.folder)) {
            return Err(failed(std::io::ErrorKind::Other.into()));
        }
        // It may need something newer than this PC has, and then it wouldn't open.
        let unpacked = self.folder.join("serenity-rust");
        let runs = Command::new(unpacked.join("bin/serenity")).arg("--version").output().is_ok_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == format!("Serenity {version}"));
        if !runs {
            return Err(Friendly::new(format!("Version {version} doesn’t run on this PC yet, so it wasn’t installed. Update your system, then try again.")));
        }
        if !done(Command::new(unpacked.join("install.sh")).env("HOME", &source.home)) {
            return Err(failed(std::io::ErrorKind::Other.into()));
        }
        Ok(())
    }
}
