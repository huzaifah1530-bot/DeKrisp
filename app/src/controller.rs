//! Background thread that owns the engine. The window sends it the desired state; it sends the
//! engine only the requests needed to get there, and publishes devices, status and mic level.
//!
//! States, as the engine sees them:
//! - Disconnected: mic test loop-back on with no processing and output volume 0. Nothing audible
//!   reaches the output, but the engine still reports the raw mic level for the visualiser.
//! - Connected: loop-back on with the chosen profile's processing and output volume 100, so the
//!   processed mic plays into the chosen output (normally the virtual cable).

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

use crate::{
    BUILD_ID, Engine, EngineConfig, LaunchError, Processing, Value, as_str, get, install, map,
    settings::{DeviceRef, Settings},
    text,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Starting(String),
    Running,
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct Shared {
    pub phase: Option<Phase>,
    pub inputs: Vec<DeviceRef>,
    pub outputs: Vec<DeviceRef>,
    /// The device the processed mic is written to (our driver or VB-Cable), if one is installed.
    pub virtual_mic: Option<DeviceRef>,
    /// e.g. "phoenix-2.0.101989"
    pub engine_source: String,
    /// Build id the engine accepted (so the window can save it).
    pub build_id: Option<String>,
    /// Set if the engine said Krisp can't run.
    pub krisp_problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Desired {
    pub settings: Settings,
    pub connected: bool,
}

enum Cmd {
    Apply(Desired),
    Restart,
    Quit,
}

pub struct Controller {
    tx: Sender<Cmd>,
    pub shared: Arc<Mutex<Shared>>,
    /// Latest mic level in dB (f32 bits). -100 is silence.
    pub level: Arc<AtomicU32>,
}

impl Controller {
    /// `wake` is called whenever something the window shows has changed.
    pub fn spawn(initial: Desired, wake: impl Fn() + Send + 'static) -> Controller {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared { phase: Some(Phase::Starting("Starting".into())), ..Default::default() }));
        let level = Arc::new(AtomicU32::new((-100.0f32).to_bits()));
        let (s2, l2) = (shared.clone(), level.clone());
        thread::Builder::new()
            .name("dekrisp-engine-control".into())
            .spawn(move || Worker { rx, shared: s2, level: l2, wake: Box::new(wake), desired: initial }.run())
            .expect("cannot start the engine thread");
        Controller { tx, shared, level }
    }

    pub fn apply(&self, d: Desired) {
        let _ = self.tx.send(Cmd::Apply(d));
    }

    pub fn restart(&self) {
        let _ = self.tx.send(Cmd::Restart);
    }

    pub fn quit(&self) {
        let _ = self.tx.send(Cmd::Quit);
    }

    pub fn level_db(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn snapshot(&self) -> Shared {
        self.shared.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// What we last told the engine, so we only send changes.
#[derive(Default, PartialEq)]
struct Applied {
    input: Option<String>,
    output: Option<String>,
    input_volume: Option<f32>,
    output_volume: Option<f32>,
    bypass: Option<bool>,
    processing: Option<Processing>,
}

struct Worker {
    rx: Receiver<Cmd>,
    shared: Arc<Mutex<Shared>>,
    level: Arc<AtomicU32>,
    wake: Box<dyn Fn() + Send>,
    desired: Desired,
}

enum Stop {
    Quit,
    Restart,
    Failed(String),
}

impl Worker {
    fn set(&self, f: impl FnOnce(&mut Shared)) {
        if let Ok(mut s) = self.shared.lock() {
            f(&mut s);
        }
        (self.wake)();
    }

    fn run(mut self) {
        loop {
            self.set(|s| s.phase = Some(Phase::Starting("Starting the audio engine".into())));
            let stop = match self.start() {
                Ok(engine) => self.serve(engine),
                Err(e) => Stop::Failed(e),
            };
            self.level.store((-100.0f32).to_bits(), Ordering::Relaxed);
            match stop {
                Stop::Quit => return,
                Stop::Restart => continue,
                Stop::Failed(e) => {
                    self.set(|s| s.phase = Some(Phase::Failed(e)));
                    // Wait for the user to press Retry (settings changes are kept meanwhile).
                    loop {
                        match self.rx.recv() {
                            Ok(Cmd::Apply(d)) => self.desired = d,
                            Ok(Cmd::Restart) => break,
                            Ok(Cmd::Quit) | Err(_) => return,
                        }
                    }
                }
            }
        }
    }

    fn start(&mut self) -> Result<Engine, String> {
        self.set(|s| s.phase = Some(Phase::Starting("Preparing the audio engine".into())));
        let files = install::prepare_engine()?;
        let source = files.source.clone();
        self.set(|s| s.engine_source = source);
        let mut cfg = EngineConfig {
            engine_dir: files.dir,
            exe_name: install::ENGINE_EXE.into(),
            data_dir: install::app_dir().join("data"),
            build_id: self.desired.settings.build_id.clone().unwrap_or_else(|| BUILD_ID.to_string()),
        };
        self.set(|s| s.phase = Some(Phase::Starting("Starting the audio engine".into())));
        let engine = match Engine::launch(&cfg) {
            Ok(e) => e,
            Err(LaunchError::WrongBuild(b)) => {
                // A newer or older Phoenix: the helper told us its build, so say that instead.
                cfg.build_id = b;
                Engine::launch(&cfg).map_err(|e| e.to_string())?
            }
            Err(e) => return Err(e.to_string()),
        };
        let b = cfg.build_id.clone();
        self.set(|s| s.build_id = Some(b));
        Ok(engine)
    }

    fn serve(&mut self, engine: Engine) -> Stop {
        let _ = engine.set_log_filter("warn,krisp=info");
        let _ = engine.request("set_devices_changed", Some(map([("enabled", Value::Bool(true))])));
        let _ = engine.request("set_device_lists_wanted", Some(map([("wanted", Value::Bool(true))])));
        let _ = engine.request("set_input_detected_sink", Some(map([("enabled", Value::Bool(true))])));
        self.set(|s| s.phase = Some(Phase::Running));

        let mut applied = Applied::default();
        let mut have_devices = false;
        loop {
            // Commands from the window.
            loop {
                match self.rx.try_recv() {
                    Ok(Cmd::Apply(d)) => self.desired = d,
                    Ok(Cmd::Restart) => return Stop::Restart,
                    Ok(Cmd::Quit) => return Stop::Quit,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return Stop::Quit,
                }
            }
            if have_devices {
                if let Err(e) = self.sync(&engine, &mut applied) {
                    return Stop::Failed(e);
                }
            }
            // Events from the engine.
            match engine.events.recv_timeout(Duration::from_millis(25)) {
                Ok(v) => {
                    if let Some(stop) = self.on_event(&v, &mut have_devices) {
                        return stop;
                    }
                    // Drain whatever else is queued without waiting.
                    while let Ok(v) = engine.events.try_recv() {
                        if let Some(stop) = self.on_event(&v, &mut have_devices) {
                            return stop;
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Stop::Failed("the audio engine stopped".into()),
            }
        }
    }

    fn on_event(&mut self, v: &Value, have_devices: &mut bool) -> Option<Stop> {
        match get(v, "op").and_then(as_str).unwrap_or("") {
            "closed" => {
                let why = get(v, "args").and_then(as_str).unwrap_or("").to_string();
                return Some(Stop::Failed(format!("the audio engine stopped ({why})")));
            }
            "engine_failed" => return Some(Stop::Failed(format!("the audio engine failed: {}", short(v)))),
            "krisp_unavailable" => {
                let msg = short(v);
                self.set(|s| s.krisp_problem = Some(msg));
            }
            "response" => {
                if let Some(r) = get(v, "args").and_then(|a| get(a, "response")) {
                    if get(r, "op").and_then(as_str) == Some("voice_level") {
                        if let Some(Value::Float(db)) = get(r, "args").and_then(|a| get(a, "db")) {
                            self.level.store((*db as f32).to_bits(), Ordering::Relaxed);
                        }
                        return None;
                    }
                }
            }
            _ => {}
        }
        if let Some(d) = find_devices(v) {
            let inputs = device_list(d, "audio_input");
            let outputs = device_list(d, "audio_output");
            if !inputs.is_empty() || !outputs.is_empty() {
                *have_devices = true;
                self.set(|s| {
                    s.virtual_mic = virtual_mic_output(&outputs);
                    s.inputs = inputs;
                    s.outputs = outputs;
                });
            }
        }
        None
    }

    /// Send the engine whatever differs between `applied` and the desired state.
    fn sync(&self, engine: &Engine, applied: &mut Applied) -> Result<(), String> {
        let (inputs, outputs) = {
            let s = self.shared.lock().map_err(|_| "state lock poisoned".to_string())?;
            (s.inputs.clone(), s.outputs.clone())
        };
        let st = &self.desired.settings;
        let input = resolve(&inputs, st.input.as_ref()).or_else(|| inputs.first().cloned());
        let chosen_output = resolve(&outputs, st.output.as_ref()).or_else(|| virtual_mic_output(&outputs));
        let connected = self.desired.connected && chosen_output.is_some();
        // Raw passthrough while disconnected is only allowed into a virtual device, never real speakers or headphones.
        let passthrough = st.passthrough_when_disconnected && chosen_output.as_ref().is_some_and(|d| is_virtual_output(&d.name));
        // Disconnected still needs some output for the loop-back that feeds the level meter; it plays at volume 0
        // unless raw passthrough into a virtual device is on.
        let output = chosen_output.or_else(|| outputs.first().cloned());
        let (Some(input), Some(output)) = (input, output) else { return Ok(()) };

        let req = |op: &str, args: Value| engine.request(op, Some(args)).map(|_| ());
        if applied.input.as_deref() != Some(&input.id) {
            req("set_input_device", map([("id", text(&input.id))]))?;
            applied.input = Some(input.id.clone());
        }
        if applied.output.as_deref() != Some(&output.id) {
            req("set_output_device", map([("id", text(&output.id))]))?;
            applied.output = Some(output.id.clone());
        }
        if applied.input_volume != Some(st.input_volume) {
            req("set_input_volume", map([("volume", Value::Float(st.input_volume as f64))]))?;
            applied.input_volume = Some(st.input_volume);
        }
        if applied.bypass != Some(st.bypass_system_processing) {
            req("set_bypass_system_processing", map([("bypass", Value::Bool(st.bypass_system_processing))]))?;
            applied.bypass = Some(st.bypass_system_processing);
        }
        let out_vol = if connected || passthrough { 100.0 } else { 0.0 };
        if applied.output_volume != Some(out_vol) {
            req("set_output_volume", map([("volume", Value::Float(out_vol as f64))]))?;
            applied.output_volume = Some(out_vol);
        }
        let processing = if connected { st.processing() } else { Processing::STUDIO };
        if applied.processing != Some(processing) {
            // Same order Discord uses: stop the loop-back, set processing, start it again.
            let monitor = |loopback: bool| map([("enabled", Value::Bool(true)), ("loopback", Value::Bool(loopback))]);
            if applied.processing.is_some() {
                req("set_voice_monitor", monitor(false))?;
            }
            req("set_voice_monitor_processing", processing.to_value())?;
            req("set_voice_monitor", monitor(true))?;
            applied.processing = Some(processing);
        }
        Ok(())
    }
}

fn short(v: &Value) -> String {
    format!("{:?}", get(v, "args").unwrap_or(v)).chars().take(200).collect()
}

/// Match a saved device by id first, then by name (ids can change when a device is replugged).
fn resolve(list: &[DeviceRef], want: Option<&DeviceRef>) -> Option<DeviceRef> {
    let want = want?;
    list.iter().find(|d| d.id == want.id).or_else(|| list.iter().find(|d| d.name == want.name)).cloned()
}

/// True for virtual audio devices (cables, mixers), where sending a raw mic is harmless.
pub fn is_virtual_output(name: &str) -> bool {
    let n = name.to_lowercase();
    ["cable", "virtual", "voicemeeter", "vaio", "dekrisp"].iter().any(|k| n.contains(k))
}

/// The default playback device for the processed mic when the user has not chosen one: apps then see its
/// recording side as a microphone. Our own driver ("DeKrisp ...") would win if it ever exists; otherwise VB-Cable
/// ("CABLE Input"). Never real speakers.
pub fn virtual_mic_output(list: &[DeviceRef]) -> Option<DeviceRef> {
    list.iter()
        .find(|d| d.name.starts_with("DeKrisp"))
        .or_else(|| list.iter().find(|d| d.name.starts_with("CABLE Input")))
        .cloned()
}

fn device_list(v: &Value, key: &str) -> Vec<DeviceRef> {
    let Some(Value::Array(items)) = get(v, key) else { return vec![] };
    items
        .iter()
        .filter_map(|it| match it {
            Value::Array(p) if p.len() >= 2 => Some(DeviceRef { id: as_str(&p[0])?.to_string(), name: as_str(&p[1])?.to_string() }),
            _ => None,
        })
        .collect()
}

fn find_devices(v: &Value) -> Option<&Value> {
    match v {
        Value::Map(items) => {
            if get(v, "audio_input").is_some() && get(v, "audio_output").is_some() {
                return Some(v);
            }
            items.iter().find_map(|(_, x)| find_devices(x))
        }
        Value::Array(a) => a.iter().find_map(find_devices),
        _ => None,
    }
}
