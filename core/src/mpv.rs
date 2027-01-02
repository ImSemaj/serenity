//! mpv, inside this process. It draws into Serenity's own window.
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;

#[repr(C)]
pub struct Handle {
    _private: [u8; 0],
}
#[repr(C)]
struct RawEvent {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}
#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}
#[repr(C)]
struct RawLog {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
    number: c_int,
}
#[repr(C)]
struct RawEnd {
    reason: c_int,
    error: c_int,
    entry: i64,
}

unsafe extern "C" {
    fn mpv_create() -> *mut Handle;
    fn mpv_initialize(ctx: *mut Handle) -> c_int;
    fn mpv_terminate_destroy(ctx: *mut Handle);
    fn mpv_set_option_string(ctx: *mut Handle, name: *const c_char, value: *const c_char) -> c_int;
    fn mpv_set_property_string(ctx: *mut Handle, name: *const c_char, value: *const c_char) -> c_int;
    fn mpv_get_property_string(ctx: *mut Handle, name: *const c_char) -> *mut c_char;
    fn mpv_command(ctx: *mut Handle, args: *const *const c_char) -> c_int;
    fn mpv_observe_property(ctx: *mut Handle, userdata: u64, name: *const c_char, format: c_int) -> c_int;
    fn mpv_wait_event(ctx: *mut Handle, timeout: f64) -> *mut RawEvent;
    fn mpv_request_log_messages(ctx: *mut Handle, level: *const c_char) -> c_int;
    fn mpv_wakeup(ctx: *mut Handle);
    fn mpv_error_string(error: c_int) -> *const c_char;
    fn mpv_free(data: *mut c_void);
}

/// mpv's number for a warning. More serious ones are lower.
const WARNING: c_int = 30;
const FLAG: c_int = 3;
const DOUBLE: c_int = 5;
const STRING: c_int = 1;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    StartFile { entry: i64 },
    FileLoaded,
    EndFile { entry: i64, reason: End, error: Option<String> },
    /// Something mpv said, and which part of it. `serious` is a warning or an error.
    Log { part: String, text: String, serious: bool },
    /// Playing again, after a seek or at the start.
    Restarted,
    Number(&'static str, Option<f64>),
    Flag(&'static str, bool),
    Text(&'static str, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Eof,
    Error,
    Other,
}

const NUMBERS: [&str; 3] = ["time-pos", "duration", "demuxer-cache-time"];
const FLAGS: [&str; 2] = ["pause", "paused-for-cache"];
const TEXTS: [&str; 2] = ["aid", "sid"];

pub struct Mpv {
    ctx: *mut Handle,
}
// libmpv's client API can be used from any thread.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

fn outcome(code: c_int) -> Result<(), String> {
    if code >= 0 { Ok(()) } else { Err(unsafe { CStr::from_ptr(mpv_error_string(code)) }.to_string_lossy().into_owned()) }
}

impl Mpv {
    /// `chatty` hears everything mpv says instead of only warnings. `extra` comes after everything else, for tests.
    pub fn new(use_config: bool, chatty: bool, extra: &[(&str, &str)]) -> Result<Self, String> {
        let ctx = unsafe { mpv_create() };
        if ctx.is_null() {
            return Err("mpv couldn’t start".into());
        }
        let mpv = Self { ctx };
        let config = if use_config { "yes" } else { "no" };
        for (name, value) in [
            ("config", config),
            // Scripts expect mpv's own window and controls, which aren't here.
            ("load-scripts", "no"),
            ("ytdl", "no"),
            ("idle", "yes"),
            ("hwdec", "auto-safe"),
            ("audio-client-name", "Serenity"),
        ] {
            let _ = outcome(unsafe { mpv_set_option_string(ctx, c(name).as_ptr(), c(value).as_ptr()) });
        }
        outcome(unsafe { mpv_initialize(ctx) })?;
        // Set after mpv.conf has been read, because these would open a second window or compete with Jellyfin.
        // mpv repeats every setting in its own log, including the sign-in, so it never writes one itself.
        for (name, value) in [("log-file", ""), ("terminal", "no"), ("vo", "libmpv"), ("force-window", "no"), ("keep-open", "no"), ("osc", "no"), ("osd-level", "0"), ("resume-playback", "no"), ("save-position-on-quit", "no"), ("fullscreen", "no")].iter().chain(extra) {
            let _ = mpv.set(name, value);
        }
        for (list, format) in [(&NUMBERS[..], DOUBLE), (&FLAGS[..], FLAG), (&TEXTS[..], STRING)] {
            for name in list {
                outcome(unsafe { mpv_observe_property(ctx, 0, c(name).as_ptr(), format) })?;
            }
        }
        outcome(unsafe { mpv_request_log_messages(ctx, c(if chatty { "v" } else { "warn" }).as_ptr()) })?;
        Ok(mpv)
    }

    /// For the part that draws, which is in C++ next to Qt.
    pub fn handle(&self) -> *mut Handle {
        self.ctx
    }

    pub fn set(&self, name: &str, value: &str) -> Result<(), String> {
        outcome(unsafe { mpv_set_property_string(self.ctx, c(name).as_ptr(), c(value).as_ptr()) })
    }

    pub fn get(&self, name: &str) -> Option<String> {
        let text = unsafe { mpv_get_property_string(self.ctx, c(name).as_ptr()) };
        if text.is_null() {
            return None;
        }
        let value = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
        unsafe { mpv_free(text.cast()) };
        Some(value)
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.get(name)?.parse().ok()
    }

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let args: Vec<CString> = args.iter().map(|arg| c(arg)).collect();
        let mut list: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
        list.push(ptr::null());
        outcome(unsafe { mpv_command(self.ctx, list.as_ptr()) })
    }

    pub fn wake(&self) {
        unsafe { mpv_wakeup(self.ctx) }
    }

    /// Waits for the next event worth knowing about. None when it was only woken up.
    pub fn next_event(&self, seconds: f64) -> Option<Event> {
        let event = unsafe { &*mpv_wait_event(self.ctx, seconds) };
        match event.id {
            2 => {
                let log = unsafe { &*event.data.cast::<RawLog>() };
                let text = |text: *const c_char| unsafe { CStr::from_ptr(text) }.to_string_lossy().trim().to_string();
                Some(Event::Log { part: text(log.prefix), text: text(log.text), serious: log.number <= WARNING })
            }
            6 => Some(Event::StartFile { entry: unsafe { *event.data.cast::<i64>() } }),
            7 => {
                let end = unsafe { &*event.data.cast::<RawEnd>() };
                let error = outcome(end.error).err();
                Some(Event::EndFile { entry: end.entry, error, reason: match end.reason { 0 => End::Eof, 4 => End::Error, _ => End::Other } })
            }
            8 => Some(Event::FileLoaded),
            21 => Some(Event::Restarted),
            22 => {
                let property = unsafe { &*event.data.cast::<RawProperty>() };
                let name = unsafe { CStr::from_ptr(property.name) }.to_str().ok()?;
                if let Some(name) = NUMBERS.iter().find(|each| **each == name) {
                    return Some(Event::Number(name, (property.format == DOUBLE).then(|| unsafe { *property.data.cast::<f64>() })));
                }
                if let Some(name) = FLAGS.iter().find(|each| **each == name) {
                    return Some(Event::Flag(name, property.format == FLAG && unsafe { *property.data.cast::<c_int>() } != 0));
                }
                let name = TEXTS.iter().find(|each| **each == name)?;
                let text = if property.format == STRING { unsafe { CStr::from_ptr(*property.data.cast::<*const c_char>()) }.to_string_lossy().into_owned() } else { String::new() };
                Some(Event::Text(name, text))
            }
            _ => None,
        }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe { mpv_terminate_destroy(self.ctx) }
    }
}
