//! DeKrisp engine host: runs Discord's signed media helper (renamed) and talks to it over named pipes.
//!
//! Wire format (recorded from Phoenix, see LOG.md): every message is 4 zero bytes followed by CBOR.
//! The helper connects as a client to `<base>-cmd` (we write) and `<base>-evt` (we read).

use std::{
    ffi::OsStr,
    fs,
    mem::{size_of_val, zeroed},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::null,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

pub use ciborium::Value;
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{IO::*, JobObjects::*, Pipes::*, Threading::*},
};

fn dbg(msg: &str) {
    if std::env::var_os("DEKRISP_DEBUG").is_some() {
        eprintln!("[host] {msg}");
    }
}

pub type Result<T> = std::result::Result<T, String>;

pub mod autostart;
pub mod controller;
pub mod install;
pub mod settings;

/// Why `Engine::launch` failed.
#[derive(Debug)]
pub enum LaunchError {
    /// The helper refused our hello because its build differs; retry with this build id.
    WrongBuild(String),
    Other(String),
}

impl From<String> for LaunchError {
    fn from(s: String) -> Self {
        LaunchError::Other(s)
    }
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LaunchError::WrongBuild(b) => write!(f, "engine is build {b}"),
            LaunchError::Other(s) => f.write_str(s),
        }
    }
}

// ---------------------------------------------------------------- pipes

struct Pipe(HANDLE);
unsafe impl Send for Pipe {}
unsafe impl Sync for Pipe {}
impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create_server(name: &str) -> Result<Pipe> {
    let w = wide(name);
    let h = unsafe {
        CreateNamedPipeW(
            w.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            1 << 20,
            1 << 20,
            0,
            null(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        Err(format!("cannot create pipe {name}: os error {}", unsafe { GetLastError() }))
    } else {
        Ok(Pipe(h))
    }
}

fn accept(p: &Pipe, timeout_ms: u32) -> Result<()> {
    let ev = unsafe { CreateEventW(null(), 1, 0, null()) };
    let mut ov: OVERLAPPED = unsafe { zeroed() };
    ov.hEvent = ev;
    let ok = unsafe { ConnectNamedPipe(p.0, &mut ov) };
    let mut res = Ok(());
    if ok == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_IO_PENDING {
            if unsafe { WaitForSingleObject(ev, timeout_ms) } != WAIT_OBJECT_0 {
                unsafe { CancelIoEx(p.0, &ov) };
                res = Err("the engine did not connect in time".to_string());
            }
        } else if err != ERROR_PIPE_CONNECTED {
            res = Err(format!("accept failed: os error {err}"));
        }
    }
    unsafe { CloseHandle(ev) };
    res
}

fn read_msg(p: &Pipe) -> std::result::Result<Vec<u8>, u32> {
    let mut out = Vec::new();
    let mut buf = vec![0u8; 65536];
    let ev = unsafe { CreateEventW(null(), 1, 0, null()) };
    let result = loop {
        let mut ov: OVERLAPPED = unsafe { zeroed() };
        ov.hEvent = ev;
        unsafe { ResetEvent(ev) };
        let mut n: u32 = 0;
        let ok = unsafe { ReadFile(p.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n, &mut ov) };
        let mut err = 0;
        if ok == 0 {
            err = unsafe { GetLastError() };
            if err == ERROR_IO_PENDING {
                let ok2 = unsafe { GetOverlappedResult(p.0, &ov, &mut n, 1) };
                err = if ok2 != 0 { 0 } else { unsafe { GetLastError() } };
            }
        }
        out.extend_from_slice(&buf[..n as usize]);
        match err {
            0 => break Ok(()),
            ERROR_MORE_DATA => continue,
            e => break Err(e),
        }
    };
    unsafe { CloseHandle(ev) };
    result.map(|_| out)
}

fn write_msg(p: &Pipe, data: &[u8]) -> Result<()> {
    let ev = unsafe { CreateEventW(null(), 1, 0, null()) };
    let mut ov: OVERLAPPED = unsafe { zeroed() };
    ov.hEvent = ev;
    let mut n: u32 = 0;
    let ok = unsafe { WriteFile(p.0, data.as_ptr().cast(), data.len() as u32, &mut n, &mut ov) };
    let mut err = 0;
    if ok == 0 {
        err = unsafe { GetLastError() };
        if err == ERROR_IO_PENDING {
            let ok2 = unsafe { GetOverlappedResult(p.0, &ov, &mut n, 1) };
            err = if ok2 != 0 { 0 } else { unsafe { GetLastError() } };
        }
    }
    unsafe { CloseHandle(ev) };
    if err != 0 {
        Err(format!("pipe write failed: os error {err}"))
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------- CBOR helpers

pub fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

/// Build a CBOR map from (key, value) pairs.
pub fn map<const N: usize>(items: [(&str, Value); N]) -> Value {
    Value::Map(items.into_iter().map(|(k, v)| (text(k), v)).collect())
}

fn encode(v: &Value) -> Result<Vec<u8>> {
    let mut out = vec![0u8; 4];
    ciborium::into_writer(v, &mut out).map_err(|e| format!("cbor encode: {e}"))?;
    Ok(out)
}

fn decode(b: &[u8]) -> Result<Value> {
    if b.len() < 4 {
        return Err("short message".into());
    }
    ciborium::from_reader(&b[4..]).map_err(|e| format!("cbor decode: {e}"))
}

/// Look up a text key in a CBOR map.
pub fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Map(items) => items.iter().find(|(k, _)| matches!(k, Value::Text(t) if t == key)).map(|(_, v)| v),
        _ => None,
    }
}

pub fn as_str(v: &Value) -> Option<&str> {
    if let Value::Text(t) = v { Some(t) } else { None }
}

// ---------------------------------------------------------------- the engine

pub struct EngineConfig {
    /// Folder containing the helper exe, discord_media_core.dll and the .kef models.
    pub engine_dir: PathBuf,
    /// Name of the helper exe inside `engine_dir` (a renamed copy of discord_media.exe).
    pub exe_name: String,
    /// Our own data and log folder.
    pub data_dir: PathBuf,
    /// Build id to send in `hello`. The helper refuses any other build and tells us its own.
    pub build_id: String,
}

pub struct Engine {
    child: Child,
    _job: HANDLE,
    cmd: Arc<Pipe>,
    _video: Vec<Pipe>,
    next_id: AtomicU64,
    pub events: Receiver<Value>,
}

unsafe impl Send for Engine {}

impl Engine {
    /// Start the helper, wait for it to connect and complete the hello/ready handshake and `start`.
    pub fn launch(cfg: &EngineConfig) -> std::result::Result<Engine, LaunchError> {
        fs::create_dir_all(cfg.data_dir.join("logs")).map_err(|e| e.to_string())?;
        fs::create_dir_all(cfg.data_dir.join("roaming")).map_err(|e| e.to_string())?;
        let base = format!(r"\\.\pipe\dekrisp-{}-{}", std::process::id(), std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) & 0xffff_ffff);
        let cmd = Arc::new(create_server(&format!("{base}-cmd"))?);
        let evt = Arc::new(create_server(&format!("{base}-evt"))?);
        let vbase = base.replace("dekrisp-", "dekrisp-video-");
        let vcmd = create_server(&format!("{vbase}-cmd"))?;
        let vevt = create_server(&format!("{vbase}-evt"))?;

        let exe = cfg.engine_dir.join(&cfg.exe_name);
        let mut c = Command::new(&exe);
        c.arg("--pipe").arg(&base).arg("--video-pipe").arg(&vbase)
            .arg("--log-dir").arg(cfg.data_dir.join("logs"))
            .arg("--log-filter").arg("warn,libdiscord=info,media_engine=info,krisp=info,discord_media_core=info")
            .arg("--log-json")
            .env("LIBDISCORD_DATA_DIR", &cfg.data_dir)
            .env("LIBDISCORD_ROAMING_DIR", cfg.data_dir.join("roaming"))
            .current_dir(&cfg.engine_dir)
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .stdin(Stdio::null())
            .stdout(Stdio::from(fs::File::create(cfg.data_dir.join("logs").join("engine-stdout.log")).map_err(|e| e.to_string())?))
            .stderr(Stdio::from(fs::File::create(cfg.data_dir.join("logs").join("engine-stderr.log")).map_err(|e| e.to_string())?));
        let child = c.spawn().map_err(|e| format!("cannot start {}: {e}", exe.display()))?;

        // Tie the helper's life to ours.
        let job = unsafe {
            let job = CreateJobObjectW(null(), null());
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&info as *const _) as *const _, size_of_val(&info) as u32);
            AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
            job
        };

        dbg("helper spawned; waiting for pipes");
        accept(&cmd, 15_000)?;
        dbg("cmd connected");
        accept(&evt, 15_000)?;
        accept(&vcmd, 15_000)?;
        accept(&vevt, 15_000)?;
        dbg("all four pipes connected");

        let (tx, rx) = mpsc::channel();
        let evt2 = evt.clone();
        thread::spawn(move || {
            let _keep = evt2.clone();
            let mut why = String::from("ended");
            loop {
                let b = match read_msg(&evt2) {
                    Ok(b) => b,
                    Err(e) => {
                        why = format!("read error {e}");
                        break;
                    }
                };
                match decode(&b) {
                    Ok(v) => {
                        if tx.send(v).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(map([("op", text("decode_error")), ("args", text(&e))]));
                    }
                }
            }
            let _ = tx.send(map([("op", text("closed")), ("args", text(&why))]));
        });

        let engine = Engine { child, _job: job, cmd, _video: vec![vcmd, vevt], next_id: AtomicU64::new(1), events: rx };

        // hello -> ready
        dbg("sending hello");
        engine.send(&map([
            ("op", text("hello")),
            ("args", map([
                ("magic", text("discord_media/oop-media")),
                ("epoch", Value::Integer(1.into())),
                ("build_id", text(&cfg.build_id)),
                ("capabilities", Value::Array(
                    ["media_process.ready", "media_process.refused", "media_process.engine_failed", "media_process.response",
                     "media_process.error", "media_process.unsupported", "media_process.callback_released", "media_process.ask",
                     "media_process.state_changed", "media_process.logs", "media_process.krisp_unavailable",
                     "media_process.openh264", "question.game_hook_policy", "question.gpu_class_raise", "question.ndi_spawn_check"]
                        .iter().map(|s| text(s)).collect())),
            ])),
        ]))?;
        dbg("hello sent; sending start without waiting (the helper answers ready only after start)");
        let dd = cfg.data_dir.to_string_lossy().to_string();
        let ld = cfg.data_dir.join("logs").to_string_lossy().to_string();
        engine.send(&map([
            ("op", text("start")),
            ("args", map([
                ("options", map([
                    ("fake_audio", Value::Bool(false)), ("fake_video", Value::Bool(false)),
                    ("log_dir", text(&ld)), ("data_dir", text(&dd)),
                    ("fake_audio_file", Value::Null), ("fake_video_file", Value::Null), ("fake_device_script", Value::Null),
                    ("media_dump_dir", Value::Null), ("media_dump_max_seconds", Value::Null), ("media_dump_audio_only", Value::Bool(false)),
                    ("encoded_dump_dir", Value::Null), ("fake_screen", Value::Bool(false)), ("fake_screen_source", Value::Null),
                    ("hook_dir", Value::Null), ("krisp_model_dir", Value::Null), ("krisp_sdk_lib", Value::Null),
                    ("test_krisp_cpu_overuse_threshold_us", Value::Null), ("video_deny_codecs", Value::Null),
                    ("video_deny_encoders", Value::Null), ("clips_stats_file", Value::Null), ("clips_log_dir", text(&ld)),
                    ("encoder_options", Value::Null), ("probe_options", Value::Null), ("encoder_session", Value::Null),
                    ("av_sync_rate_skew_correction", Value::Bool(false)), ("audio_subsystem", text("Experimental")),
                    ("bypass_system_processing", Value::Bool(true)), ("log_level", Value::Integer(2.into())),
                ])),
                ("setup", map([("openh264", Value::Null), ("cache_dir", text(&dd))])),
                ("log_filter", text("warn,libdiscord=info,media_engine=info,krisp=info,discord_media_core=info")),
                ("log", map([("dir", text(&ld)), ("json", Value::Bool(true)), ("launch", Value::Integer(1.into()))])),
                ("account", Value::Null),
                ("stats_clock_ms", Value::Integer(0.into())),
                ("crash_reporter", Value::Null),
                ("app_pid", Value::Integer(std::process::id().into())),
            ])),
        ]))?;
        dbg("start sent; waiting for ready");
        let mut engine = engine;
        let ready = match engine.wait_for(|v| matches!(get(v, "op").and_then(as_str), Some("ready" | "refused" | "engine_failed")), Duration::from_secs(15)) {
            Ok(v) => v,
            Err(e) => {
                let st = engine.child.try_wait();
                dbg(&format!("no ready; helper status: {st:?}"));
                return Err(e.into());
            }
        };
        if get(&ready, "op").and_then(as_str) != Some("ready") {
            // e.g. "the app is epoch 1 of build X, this is epoch 1 of build Y"
            let reason = get(&ready, "args").and_then(|a| get(a, "reason")).and_then(as_str).unwrap_or("");
            if let Some(i) = reason.find("this is epoch") {
                if let Some(b) = reason[i..].split("of build ").nth(1) {
                    let b: String = b.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                    if b.len() >= 7 && b != cfg.build_id {
                        return Err(LaunchError::WrongBuild(b));
                    }
                }
            }
            return Err(LaunchError::Other(format!("the engine refused to start: {reason}")));
        }

        dbg("ready received");
        Ok(engine)
    }

    pub fn send(&self, v: &Value) -> Result<()> {
        write_msg(&self.cmd, &encode(v)?)
    }

    /// Send `{op:"request", args:{id, request:{op, args}}}`. Returns the request id.
    pub fn request(&self, op: &str, args: Option<Value>) -> Result<u64> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let mut req = vec![(text("op"), text(op))];
        if let Some(a) = args {
            req.push((text("args"), a));
        }
        self.send(&map([
            ("op", text("request")),
            ("args", map([("id", Value::Integer(id.into())), ("request", Value::Map(req))])),
        ]))?;
        Ok(id)
    }

    /// Block until an event matching `f` arrives (others are dropped).
    pub fn wait_for(&self, f: impl Fn(&Value) -> bool, timeout: Duration) -> Result<Value> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match self.events.recv_timeout(left) {
                Ok(v) if f(&v) => return Ok(v),
                Ok(v) => {
                    if std::env::var_os("DEKRISP_DEBUG").is_some() {
                        eprintln!("[event] {}", format!("{v:?}").chars().take(300).collect::<String>());
                    }
                    continue;
                }
                Err(_) => return Err("timed out waiting for the engine".into()),
            }
        }
    }

    /// Change which engine log lines are forwarded to us (e.g. "warn,media_engine=info").
    pub fn set_log_filter(&self, filter: &str) -> Result<()> {
        self.send(&map([("op", text("log_filter")), ("args", text(filter))]))
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The build id Phoenix 2.0.101989 sends. The helper checks it against its own build.
pub const BUILD_ID: &str = "c0d81041bf775f11344619a0a49b349730ca8673";

// ---------------------------------------------------------------- noise suppression profiles

/// Flags for `set_voice_monitor_processing`, as recorded from Discord's own settings page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Processing {
    pub echo_cancellation: bool,
    pub noise_suppression: bool,
    pub noise_cancellation: bool,
    pub automatic_gain_control: bool,
}

impl Processing {
    pub const STUDIO: Self = Self { echo_cancellation: false, noise_suppression: false, noise_cancellation: false, automatic_gain_control: false };
    /// Voice Isolation, and Custom with Noise Suppression = Krisp.
    pub const KRISP: Self = Self { echo_cancellation: true, noise_suppression: false, noise_cancellation: true, automatic_gain_control: true };
    pub const STANDARD: Self = Self { echo_cancellation: true, noise_suppression: true, noise_cancellation: false, automatic_gain_control: true };
    pub const NONE: Self = Self { echo_cancellation: true, noise_suppression: false, noise_cancellation: false, automatic_gain_control: true };

    pub fn to_value(self) -> Value {
        map([("processing", map([
            ("echo_cancellation", Value::Bool(self.echo_cancellation)),
            ("noise_suppression", Value::Bool(self.noise_suppression)),
            ("noise_cancellation", Value::Bool(self.noise_cancellation)),
            ("automatic_gain_control", Value::Bool(self.automatic_gain_control)),
        ]))])
    }
}

/// Convenience used by the CLI: path of a file relative to the engine folder.
pub fn exists(dir: &Path, name: impl AsRef<OsStr>) -> bool {
    dir.join(name.as_ref()).exists()
}
