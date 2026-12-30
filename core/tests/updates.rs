//! Updates, from a stand-in for GitHub, and with the real install.sh on Linux.
use serde_json::{Value, json};
use serenity_core::api::{App, Setup, Source, Store};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const OLD: &str = "the old one";
const PACKAGE: &str = if cfg!(windows) { "serenity-rust-windows.tar.gz" } else { "serenity-rust.tar.gz" };

struct GitHub {
    url: String,
    releases: Arc<Mutex<Value>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl GitHub {
    fn start(package: Vec<u8>) -> Self {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let (releases, asked) = (Arc::new(Mutex::new(json!([]))), Arc::new(Mutex::new(Vec::new())));
        let (list, seen) = (releases.clone(), asked.clone());
        std::thread::spawn(move || {
            for mut stream in server.incoming().flatten() {
                let lines: Vec<String> = BufReader::new(&stream).lines().map_while(|line| line.ok().filter(|line| !line.is_empty())).collect();
                let path = lines[0].split(' ').nth(1).unwrap().to_string();
                let (status, extra, body) = match path.as_str() {
                    "/repo/releases?per_page=30" => ("200 OK", "", list.lock().unwrap().to_string().into_bytes()),
                    // GitHub sends downloads to another address.
                    "/download" => ("302 Found", "Location: /file\r\n", Vec::new()),
                    "/file" => ("200 OK", "", package.clone()),
                    _ => ("404 Not Found", "", Vec::new()),
                };
                seen.lock().unwrap().push(path);
                let _ = write!(stream, "HTTP/1.1 {status}\r\nConnection: close\r\n{extra}Content-Length: {}\r\n\r\n", body.len()).and_then(|()| stream.write_all(&body));
            }
        });
        Self { url, releases, asked }
    }

    fn release(&self, version: &str, package: &[u8]) {
        let digest: String = Sha256::digest(package).iter().map(|byte| format!("{byte:02x}")).collect();
        let asset = json!({ "name": PACKAGE, "browser_download_url": format!("{}/download", self.url), "digest": format!("sha256:{digest}") });
        self.releases.lock().unwrap().as_array_mut().unwrap().push(json!({ "tag_name": format!("v{version}"), "draft": false, "prerelease": true, "assets": [asset] }));
    }

    fn downloads(&self) -> usize {
        self.asked.lock().unwrap().iter().filter(|path| *path == "/file").count()
    }
}

/// A small program where the app would be, which only says this. Without anything to say, it doesn't run.
#[cfg(unix)]
fn program(path: &Path, says: Option<&str>) {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, says.map_or("#!/bin/sh\nexit 127\n".into(), |says| format!("#!/bin/sh\necho {says}\n"))).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
/// On Windows it has to be a real one. With "stay", it stays open like the app does.
#[cfg(windows)]
fn program(path: &Path, says: Option<&str>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let source = path.with_extension("rs");
    let act = says.map_or("std::process::exit(127)".into(), |says| format!("println!({says:?})"));
    fs::write(&source, format!(r#"fn main() {{ {act}; if std::env::args().nth(1).as_deref() == Some("stay") {{ std::thread::sleep(std::time::Duration::from_secs(60)) }} }}"#)).unwrap();
    assert!(Command::new("rustc").arg("-o").arg(path).arg(&source).status().unwrap().success());
    fs::remove_file(source).unwrap();
    let _ = fs::remove_file(path.with_extension("pdb"));
}

fn says(program: &Path) -> String {
    String::from_utf8(Command::new(program).output().unwrap().stdout).unwrap().trim().into()
}

struct Pc {
    home: PathBuf,
}

impl Pc {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let home = std::env::temp_dir().join(format!("serenity-updates-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        // A folder that's really a link would look like another copy. On Windows this gives a kind of path that programs don't get.
        let pc = Self { home: if cfg!(windows) { home } else { home.canonicalize().unwrap() } };
        program(&pc.installed(), Some(OLD));
        if cfg!(windows) {
            fs::write(pc.versions().join("unins000.exe"), "from the installer").unwrap();
        }
        pc
    }

    /// The copy that's open.
    fn installed(&self) -> PathBuf {
        if cfg!(windows) { self.version("1.0.0") } else { self.home.join(".local/bin/serenity-rust") }
    }
    /// On Windows, every version has a folder in this one.
    fn versions(&self) -> PathBuf {
        self.home.join("Programs").join("serenity-rust")
    }
    fn version(&self, version: &str) -> PathBuf {
        self.versions().join(version).join("serenity-rust.exe")
    }
    /// What opens the next time.
    fn newest(&self, version: &str) -> PathBuf {
        if cfg!(windows) { self.version(version) } else { self.installed() }
    }

    /// Packed the way the workflow does it, with a small program where the app would be.
    fn package(&self, says: Option<&str>) -> Vec<u8> {
        let (packing, file) = (self.home.join("packing"), self.home.join("package.tar.gz"));
        let folder = packing.join("serenity-rust");
        let tar = if cfg!(windows) {
            program(&folder.join("serenity-rust.exe"), says);
            fs::create_dir_all(folder.join("looks")).unwrap();
            fs::write(folder.join("looks").join("button.txt"), "round").unwrap();
            Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join("tar.exe")
        } else {
            let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
            program(&folder.join("bin/serenity"), says);
            fs::create_dir_all(folder.join("app/assets")).unwrap();
            for name in ["install.sh", "app/assets/icon.png"] {
                fs::copy(repo.join(name), folder.join(name)).unwrap();
            }
            "tar".into()
        };
        assert!(Command::new(tar).arg("-czf").arg(&file).arg("-C").arg(&packing).arg("serenity-rust").status().unwrap().success());
        fs::read(file).unwrap()
    }

    fn open(&self, server: &GitHub, program: PathBuf) -> Arc<App> {
        let source = Source { repo: format!("{}/repo", server.url), program, home: self.home.clone(), listed: None };
        App::open(Setup { data: self.home.join("data"), cache: self.home.join("cache"), mpv_options: vec![], mpv_log: None, store: Store::Missing, report_every: Duration::from_secs(1), media_keys: false, updates: Some(source) }, Arc::new(|_, _| {}))
    }

    /// Automatic updates are on unless someone turns them off.
    fn by_hand(&self) {
        fs::create_dir_all(self.home.join("data")).unwrap();
        fs::write(self.home.join("data/settings.json"), r#"{ "settings": { "updates": false } }"#).unwrap();
    }
}

fn until(app: &App, state: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let status = app.call("updates", &json!({})).unwrap();
        if status["state"] == state {
            return status;
        }
        assert!(Instant::now() < deadline, "never {state}: {status}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn installs_the_newest_version_by_itself() {
    let pc = Pc::new();
    let new = "Serenity 99.0.0-alpha.10";
    let package = pc.package(Some(new));
    let server = GitHub::start(package.clone());
    server.release("99.0.0-alpha.9", &package);
    server.release("99.0.0-alpha.10", &package);
    server.release("2.0.0-alpha.1", &package);
    // Version 1 has no such file, and a draft isn't out yet.
    let mut others = server.releases.lock().unwrap();
    others.as_array_mut().unwrap().push(json!({ "tag_name": "v100.0.0", "draft": false, "assets": [{ "name": "latest.yml" }] }));
    let mut draft = others[1].clone();
    (draft["tag_name"], draft["draft"]) = (json!("v101.0.0"), json!(true));
    others.as_array_mut().unwrap().push(draft);
    drop(others);

    let app = pc.open(&server, pc.installed());
    assert_eq!(until(&app, "installed")["version"], "99.0.0-alpha.10");
    assert_eq!(says(&pc.newest("99.0.0-alpha.10")), new);
    if cfg!(windows) {
        // Next to the one that's open, which is left alone.
        assert_eq!(says(&pc.installed()), OLD);
        assert_eq!(fs::read_to_string(pc.version("99.0.0-alpha.10").with_file_name("looks").join("button.txt")).unwrap(), "round");
    } else {
        assert!(pc.home.join(".local/share/applications/serenity-rust.desktop").exists());
    }
    assert!(!pc.home.join("cache/update").exists(), "it left the download behind");
    // Nothing more to do until it restarts.
    app.call("check-updates", &json!({ "install": true })).unwrap();
    assert_eq!((until(&app, "installed")["version"].clone(), server.downloads()), (json!("99.0.0-alpha.10"), 1));
    assert_eq!(app.opens_next(), None);
    app.call("restart", &json!({})).unwrap();
    // On Windows that's the launcher, which picks the newest.
    assert_eq!(app.opens_next(), Some(if cfg!(windows) { pc.versions().join("serenity-rust.exe") } else { pc.installed() }));
}

#[test]
#[cfg(windows)]
fn takes_away_older_versions_unless_they_are_open() {
    let pc = Pc::new();
    let server = GitHub::start(Vec::new());
    for version in ["1.1.0", "1.2.0", "3.0.0"] {
        program(&pc.version(version), Some(version));
        fs::write(pc.version(version).with_file_name("button.txt"), "round").unwrap();
    }
    fs::create_dir(pc.versions().join("old-0.9.0")).unwrap();
    let mut open = Command::new(pc.version("1.1.0")).arg("stay").spawn().unwrap();
    let left = || ["old-0.9.0", "old-1.0.0", "old-1.1.0", "1.0.0", "1.1.0", "1.2.0", "3.0.0", "unins000.exe"].into_iter().filter(|name| pc.versions().join(name).exists()).collect::<Vec<_>>();
    until(&pc.open(&server, pc.version("1.2.0")), "current");
    assert_eq!(left(), ["1.1.0", "1.2.0", "3.0.0", "unins000.exe"]);
    assert!(pc.version("1.1.0").with_file_name("button.txt").exists(), "it took a part of one that's open");
    open.kill().unwrap();
    open.wait().unwrap();
    until(&pc.open(&server, pc.version("1.2.0")), "current");
    assert_eq!(left(), ["1.2.0", "3.0.0", "unins000.exe"]);
}

/// Such as when there's something in the way that can't be moved.
#[test]
#[cfg(windows)]
fn a_version_that_cannot_be_added_changes_nothing() {
    let pc = Pc::new();
    let package = pc.package(Some("Serenity 99.0.0"));
    let server = GitHub::start(package.clone());
    server.release("99.0.0", &package);
    fs::write(pc.versions().join("99.0.0"), "in the way").unwrap();
    use std::os::windows::fs::OpenOptionsExt;
    let _busy = fs::File::options().read(true).share_mode(0).open(pc.versions().join("99.0.0")).unwrap();
    let app = pc.open(&server, pc.installed());
    assert!(until(&app, "failed")["problem"].as_str().unwrap().contains("couldn’t be installed"));
    assert_eq!(says(&pc.installed()), OLD);
}

#[test]
fn only_says_so_when_updates_are_by_hand() {
    let pc = Pc::new();
    pc.by_hand();
    let package = pc.package(Some("Serenity 99.0.0"));
    let server = GitHub::start(package.clone());
    server.release("99.0.0", &package);
    let app = pc.open(&server, pc.installed());
    assert_eq!(until(&app, "available")["version"], "99.0.0");
    assert_eq!((says(&pc.installed()).as_str(), server.downloads()), (OLD, 0));
    app.call("check-updates", &json!({ "install": true })).unwrap();
    until(&app, "installed");
    assert_eq!(says(&pc.newest("99.0.0")), "Serenity 99.0.0");
}

#[test]
fn a_bad_download_or_one_that_does_not_run_changes_nothing() {
    for (script, damaged, problem) in [(Some("Serenity 99.0.0"), true, "damaged"), (None, false, "doesn’t run"), (Some("Serenity 98.0.0"), false, "doesn’t run")] {
        let pc = Pc::new();
        let package = pc.package(script);
        let server = GitHub::start(package.clone());
        server.release("99.0.0", if damaged { b"something else" } else { &package });
        let app = pc.open(&server, pc.installed());
        let said = until(&app, "failed")["problem"].to_string();
        assert!(said.contains(problem), "{said}");
        assert_eq!(says(&pc.installed()), OLD);
        assert!(!pc.versions().join("99.0.0").exists());
    }
}

#[test]
#[cfg(target_os = "linux")]
fn an_install_that_fails_halfway_keeps_the_old_one() {
    let pc = Pc::new();
    let package = pc.package(Some("Serenity 99.0.0"));
    let server = GitHub::start(package.clone());
    server.release("99.0.0", &package);
    // A folder where the menu entry goes, so that can't be written.
    fs::create_dir_all(pc.home.join(".local/share/applications/serenity-rust.desktop")).unwrap();
    let app = pc.open(&server, pc.installed());
    assert!(until(&app, "failed")["problem"].as_str().unwrap().contains("couldn’t be installed"));
    assert_eq!(says(&pc.installed()), OLD);
}

#[test]
fn leaves_other_copies_alone() {
    let pc = Pc::new();
    let server = GitHub::start(Vec::new());
    let own = pc.home.join("target").join("release").join("serenity.exe");
    program(&own, Some(OLD));
    let app = pc.open(&server, own.clone());
    app.call("check-updates", &json!({ "install": true })).unwrap();
    assert_eq!(app.call("updates", &json!({})).unwrap()["supported"], false);
    app.call("restart", &json!({})).unwrap();
    assert_eq!(app.opens_next(), None);
    assert!(server.asked.lock().unwrap().is_empty());
}

#[test]
fn says_when_it_is_the_newest_or_github_is_away() {
    let pc = Pc::new();
    let server = GitHub::start(Vec::new());
    server.release(env!("CARGO_PKG_VERSION"), b"");
    let app = pc.open(&server, pc.installed());
    until(&app, "current");
    *server.releases.lock().unwrap() = json!({ "message": "too many requests" });
    app.call("check-updates", &json!({})).unwrap();
    assert!(until(&app, "failed")["problem"].as_str().unwrap().starts_with("Couldn’t check"));
}
