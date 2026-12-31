#![cfg_attr(windows, windows_subsystem = "windows")]
//! Starts everything, and passes messages between the screens and the core.

use serde_json::{Value, json};
use serenity_core::api::{App, Setup, Source, Store};
use serenity_core::files::{Claim, claim};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

unsafe extern "C" {
    fn ui_run(argc: c_int, argv: *const *const c_char, folder: *const c_char) -> c_int;
    fn ui_event(name: *const c_char, details: *const c_char);
    fn ui_reply(id: u64, answer: *const c_char);
}

/// From AppId in windows/installer.iss.
const LISTED: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6F0C3B52-6C0E-4D0B-9B57-2B1C6E3D9A41}_is1";

static APP: OnceLock<Arc<App>> = OnceLock::new();
static CLAIM: OnceLock<Claim> = OnceLock::new();
static LINES: OnceLock<[Sender<Job>; 2]> = OnceLock::new();
type Job = (String, Value, u64);

fn c(text: String) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// A folder of its own, so the Electron version's settings are never touched.
fn folder(variable: &str, usual: &str) -> PathBuf {
    std::env::var_os(variable).filter(|path| !path.is_empty()).map(PathBuf::from).unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(usual)).join("serenity-rust")
}

/// Where settings go, and then what can be thrown away. Windows keeps both kinds in one place.
fn folders() -> (PathBuf, PathBuf) {
    let together = |data: PathBuf| (data.clone(), data.join("cache"));
    match std::env::var_os("SERENITY_DATA") {
        Some(data) => together(data.into()),
        None if cfg!(windows) => together(folder("LOCALAPPDATA", "AppData/Local")),
        None => (folder("XDG_CONFIG_HOME", ".config"), folder("XDG_CACHE_HOME", ".cache")),
    }
}

fn answer((method, args, id): Job) {
    let Some(app) = APP.get() else { return };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.call(&method, &args)));
    let answer = match result {
        Ok(Ok(value)) => json!({ "ok": true, "value": value }),
        Ok(Err(error)) => json!({ "ok": false, "message": error.message, "code": error.code.map(|code| code.name()) }),
        Err(_) => json!({ "ok": false, "message": "Something went wrong. Try again." }),
    };
    unsafe { ui_reply(id, c(answer.to_string()).as_ptr()) }
}

/// # Safety
/// Both texts must be valid C strings.
#[unsafe(no_mangle)]
unsafe extern "C" fn core_call(method: *const c_char, args: *const c_char, id: u64) {
    let text = |text| unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
    let job = (text(method), serde_json::from_str(&text(args)).unwrap_or(Value::Null), id);
    // Some things have to happen in the order they were asked for. The rest shouldn't wait for each other.
    let line = match job.0.as_str() {
        "pause" | "hold" | "stop" | "seek" | "volume" | "skip" | "next" | "pick-track" => Some(0),
        "save-settings" | "save-window" | "change-shelf" | "forget-tracks" => Some(1),
        _ => None,
    };
    match line {
        Some(line) => {
            let lines = LINES.get_or_init(|| {
                [(); 2].map(|()| {
                    let (jobs, inbox) = channel();
                    std::thread::spawn(move || inbox.into_iter().for_each(answer));
                    jobs
                })
            });
            let _ = lines[line].send(job);
        }
        None => drop(std::thread::spawn(move || answer(job))),
    }
}

/// Whether this is the only copy that's open. Two would overwrite each other's settings and waiting updates.
#[unsafe(no_mangle)]
extern "C" fn core_claim() -> bool {
    CLAIM.get().is_some() || claim(&folders().0).is_some_and(|claim| CLAIM.set(claim).is_ok())
}

/// Everything behind the screens. Not before `core_claim`, because this reads what another copy could be saving.
#[unsafe(no_mangle)]
extern "C" fn core_open() {
    let (data, cache) = folders();
    let setup = Setup {
        mpv_log: std::env::var_os("SERENITY_MPV_LOG").map(|_| cache.join("mpv.log")),
        cache,
        data,
        mpv_options: std::env::var_os("SERENITY_NO_SOUND").map(|_| ("ao", "null")).into_iter().collect(),
        store: if std::env::var_os("SERENITY_NO_KEYRING").is_some() { Store::Missing } else { Store::System },
        report_every: Duration::from_secs(10),
        media_keys: true,
        // Asked now, because Linux gives another answer once an update has replaced the file.
        updates: std::env::current_exe().ok().zip(std::env::home_dir()).map(|(program, home)| Source { repo: "https://api.github.com/repos/ImSemaj/serenity".into(), program, home, listed: cfg!(windows).then_some(LISTED) }),
    };
    let _ = APP.set(App::open(setup, Arc::new(|name, details| unsafe { ui_event(c(name.into()).as_ptr(), c(details.to_string()).as_ptr()) })));
}

/// Starts mpv and gives its handle to the part that draws. Null when it can't start.
#[unsafe(no_mangle)]
extern "C" fn core_start_player() -> *mut c_void {
    let Some(app) = APP.get() else { return std::ptr::null_mut() };
    if let Err(problem) = app.start_player() {
        eprintln!("mpv: {problem}");
        return std::ptr::null_mut();
    }
    app.playback().map_or(std::ptr::null_mut(), |player| player.mpv.handle().cast())
}

#[unsafe(no_mangle)]
extern "C" fn core_surface_ready() {
    if let Some(player) = APP.get().and_then(|app| app.playback()) {
        player.surface_ready();
    }
}

/// # Safety
/// `name` must be a valid C string, and what comes back goes to `core_free`.
#[unsafe(no_mangle)]
unsafe extern "C" fn core_picture(name: *const c_char, width: u32, length: *mut usize) -> *mut u8 {
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
    match APP.get().and_then(|app| app.picture(&name, width)) {
        Some(bytes) => {
            let bytes = bytes.into_boxed_slice();
            unsafe { *length = bytes.len() };
            Box::into_raw(bytes).cast()
        }
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// Only for what `core_picture` gave.
#[unsafe(no_mangle)]
unsafe extern "C" fn core_free(data: *mut u8, length: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, length)) });
}

#[unsafe(no_mangle)]
extern "C" fn core_close() {
    if let Some(app) = APP.get() {
        app.close();
    }
}

fn main() {
    // An update checks this before it's put in place.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("Serenity {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // Pictures load on many threads, and by default each would hold on to memory it's done with.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        unsafe extern "C" {
            fn mallopt(parameter: c_int, value: c_int) -> c_int;
        }
        mallopt(-8, 2); // M_ARENA_MAX
    }
    let args: Vec<CString> = std::env::args().map(c).collect();
    let list: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
    let code = unsafe { ui_run(list.len() as c_int, list.as_ptr(), c(folders().0.to_string_lossy().into_owned()).as_ptr()) };
    if let Some(program) = APP.get().and_then(|app| app.opens_next()) {
        let mut command = std::process::Command::new(program);
        // Only comes back when it didn't work.
        #[cfg(unix)]
        let _ = std::os::unix::process::CommandExt::exec(&mut command);
        #[cfg(windows)]
        let _ = command.spawn();
    }
    // The core's threads don't need to be waited for: closing already saved everything.
    std::process::exit(code);
}
