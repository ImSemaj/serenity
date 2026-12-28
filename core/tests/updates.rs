//! Updates, from a stand-in for GitHub and with the real install.sh.
#![cfg(target_os = "linux")]
use serde_json::{Value, json};
use serenity_core::api::{App, Setup, Source, Store};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const OLD: &str = "#!/bin/sh\necho the old one\n";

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
        let asset = json!({ "name": "serenity-rust.tar.gz", "browser_download_url": format!("{}/download", self.url), "digest": format!("sha256:{digest}") });
        self.releases.lock().unwrap().as_array_mut().unwrap().push(json!({ "tag_name": format!("v{version}"), "draft": false, "prerelease": true, "assets": [asset] }));
    }

    fn downloads(&self) -> usize {
        self.asked.lock().unwrap().iter().filter(|path| *path == "/file").count()
    }
}

fn program(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Pc {
    home: PathBuf,
}

impl Pc {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let home = std::env::temp_dir().join(format!("serenity-updates-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&home);
        program(&home.join(".local/bin/serenity-rust"), OLD);
        Self { home: home.canonicalize().unwrap() }
    }

    fn installed(&self) -> PathBuf {
        self.home.join(".local/bin/serenity-rust")
    }

    /// Packed the way the workflow does it, with a small script where the app would be.
    fn package(&self, script: &str) -> Vec<u8> {
        let (repo, folder) = (Path::new(env!("CARGO_MANIFEST_DIR")).join(".."), self.home.join("packing/serenity-rust"));
        program(&folder.join("bin/serenity"), script);
        program(&folder.join("install.sh"), &fs::read_to_string(repo.join("install.sh")).unwrap());
        fs::create_dir_all(folder.join("app/assets")).unwrap();
        fs::copy(repo.join("app/assets/icon.png"), folder.join("app/assets/icon.png")).unwrap();
        let file = self.home.join("packing/package.tar.gz");
        assert!(Command::new("tar").arg("-czf").arg(&file).arg("-C").arg(self.home.join("packing")).arg("serenity-rust").status().unwrap().success());
        fs::read(file).unwrap()
    }

    fn open(&self, server: &GitHub, program: PathBuf) -> Arc<App> {
        let source = Source { repo: format!("{}/repo", server.url), program, home: self.home.clone() };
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
    let new = "#!/bin/sh\necho Serenity 99.0.0-alpha.10\n";
    let package = pc.package(new);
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
    assert_eq!(fs::read_to_string(pc.installed()).unwrap(), new);
    assert!(pc.home.join(".local/share/applications/serenity-rust.desktop").exists());
    assert!(!pc.home.join("cache/update").exists(), "it left the download behind");
    // Nothing more to do until it restarts.
    app.call("check-updates", &json!({ "install": true })).unwrap();
    assert_eq!((until(&app, "installed")["version"].clone(), server.downloads()), (json!("99.0.0-alpha.10"), 1));
    assert_eq!(app.opens_next(), None);
    app.call("restart", &json!({})).unwrap();
    assert_eq!(app.opens_next(), Some(&*pc.installed()));
}

#[test]
fn only_says_so_when_updates_are_by_hand() {
    let pc = Pc::new();
    pc.by_hand();
    let package = pc.package("#!/bin/sh\necho Serenity 99.0.0\n");
    let server = GitHub::start(package.clone());
    server.release("99.0.0", &package);
    let app = pc.open(&server, pc.installed());
    assert_eq!(until(&app, "available")["version"], "99.0.0");
    assert_eq!((fs::read_to_string(pc.installed()).unwrap().as_str(), server.downloads()), (OLD, 0));
    app.call("check-updates", &json!({ "install": true })).unwrap();
    until(&app, "installed");
    assert_ne!(fs::read_to_string(pc.installed()).unwrap(), OLD);
}

#[test]
fn a_bad_download_or_one_that_does_not_run_changes_nothing() {
    for (script, damaged, says) in [("#!/bin/sh\necho Serenity 99.0.0\n", true, "damaged"), ("#!/bin/sh\nexit 127\n", false, "doesn’t run"), ("#!/bin/sh\necho Serenity 98.0.0\n", false, "doesn’t run")] {
        let pc = Pc::new();
        let package = pc.package(script);
        let server = GitHub::start(package.clone());
        server.release("99.0.0", if damaged { b"something else" } else { &package });
        let problem = until(&pc.open(&server, pc.installed()), "failed")["problem"].to_string();
        assert!(problem.contains(says), "{problem}");
        assert_eq!(fs::read_to_string(pc.installed()).unwrap(), OLD);
    }
}

#[test]
fn an_install_that_fails_halfway_keeps_the_old_one() {
    let pc = Pc::new();
    let package = pc.package("#!/bin/sh\necho Serenity 99.0.0\n");
    let server = GitHub::start(package.clone());
    server.release("99.0.0", &package);
    // A folder where the menu entry goes, so that can't be written.
    fs::create_dir_all(pc.home.join(".local/share/applications/serenity-rust.desktop")).unwrap();
    let app = pc.open(&server, pc.installed());
    assert!(until(&app, "failed")["problem"].as_str().unwrap().contains("couldn’t be installed"));
    assert_eq!(fs::read_to_string(pc.installed()).unwrap(), OLD);
}

#[test]
fn leaves_other_copies_alone() {
    let pc = Pc::new();
    let server = GitHub::start(Vec::new());
    let own = pc.home.join("target/release/serenity");
    program(&own, OLD);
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
