//! Command-line test driver for the engine host (first milestone, before any UI).
//!
//! dekrisp --list
//! dekrisp --input "TONOR" --output "CABLE Input" --mode krisp --seconds 30

use std::{env, path::PathBuf, time::Duration};

use dekrisp::{Engine, EngineConfig, Processing, Value, as_str, get, map, text};

fn arg(name: &str) -> Option<String> {
    let a: Vec<String> = env::args().collect();
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1).cloned())
}

fn device_list(v: &Value, key: &str) -> Vec<(String, String)> {
    let Some(Value::Array(items)) = get(v, key) else { return vec![] };
    items
        .iter()
        .filter_map(|it| match it {
            Value::Array(p) if p.len() >= 2 => Some((as_str(&p[0])?.to_string(), as_str(&p[1])?.to_string())),
            _ => None,
        })
        .collect()
}

/// Find the first value anywhere inside `v` that is a map containing both audio lists.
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

fn main() {
    if let Some(p) = arg("--check-sig") {
        println!("{p}: {:?}", dekrisp::install::check_discord_signature(std::path::Path::new(&p)));
        return;
    }
    let cfg = EngineConfig {
        engine_dir: PathBuf::from(env::var("DEKRISP_ENGINE_DIR").unwrap_or_else(|_| r"c:\DeKrisp\research\engine".into())),
        exe_name: env::var("DEKRISP_ENGINE_EXE").unwrap_or_else(|_| "dekrisp-engine.exe".into()),
        data_dir: PathBuf::from(r"c:\DeKrisp\research\host-data"),
        build_id: env::var("DEKRISP_BUILD_ID").unwrap_or_else(|_| dekrisp::BUILD_ID.into()),
    };
    println!("starting engine...");
    let engine = match Engine::launch(&cfg) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("FAILED to start: {e}");
            std::process::exit(1);
        }
    };
    println!("engine started and handshake complete");
    let _ = engine.set_log_filter("warn,libdiscord=info,media_engine=info,krisp=info,discord_media_core=info");

    let _ = engine.request("set_devices_changed", Some(map([("enabled", Value::Bool(true))])));
    let _ = engine.request("set_device_lists_wanted", Some(map([("wanted", Value::Bool(true))])));
    let devices = engine
        .wait_for(|v| find_devices(v).is_some(), Duration::from_secs(10))
        .ok()
        .and_then(|v| find_devices(&v).cloned());
    let Some(devices) = devices else {
        eprintln!("no device list received");
        std::process::exit(2);
    };
    let inputs = device_list(&devices, "audio_input");
    let outputs = device_list(&devices, "audio_output");

    if env::args().any(|a| a == "--list") {
        println!("\nINPUTS");
        inputs.iter().for_each(|(id, n)| println!("  {n}   {id}"));
        println!("\nOUTPUTS");
        outputs.iter().for_each(|(id, n)| println!("  {n}   {id}"));
        return;
    }

    let pick = |list: &[(String, String)], needle: &str| list.iter().find(|(_, n)| n.contains(needle)).cloned();
    let want_in = arg("--input").unwrap_or_else(|| "TONOR".into());
    let want_out = arg("--output").unwrap_or_else(|| "CABLE Input".into());
    let (Some(inp), Some(out)) = (pick(&inputs, &want_in), pick(&outputs, &want_out)) else {
        eprintln!("device not found (input '{want_in}', output '{want_out}'); run with --list");
        std::process::exit(3);
    };
    println!("input : {}", inp.1);
    println!("output: {}", out.1);

    let mode = arg("--mode").unwrap_or_else(|| "krisp".into());
    let processing = match mode.as_str() {
        "krisp" => Processing::KRISP,
        "standard" => Processing::STANDARD,
        "none" => Processing::NONE,
        "studio" => Processing::STUDIO,
        other => {
            eprintln!("unknown mode '{other}' (krisp, standard, none, studio)");
            std::process::exit(4);
        }
    };
    println!("mode  : {mode} {processing:?}");

    let _ = engine.request("set_input_volume", Some(map([("volume", Value::Float(100.0))])));
    let outvol: f64 = arg("--out-volume").and_then(|v| v.parse().ok()).unwrap_or(100.0);
    let _ = engine.request("set_output_volume", Some(map([("volume", Value::Float(outvol))])));
    let _ = engine.request("set_input_device", Some(map([("id", text(&inp.0))])));
    let _ = engine.request("set_output_device", Some(map([("id", text(&out.0))])));
    let _ = engine.request("set_input_detected_sink", Some(map([("enabled", Value::Bool(true))])));
    let _ = engine.request("set_voice_monitor", Some(map([("enabled", Value::Bool(true)), ("loopback", Value::Bool(false))])));
    let _ = engine.request("set_voice_monitor_processing", Some(processing.to_value()));
    let loopback = !env::args().any(|a| a == "--no-loopback");
    let _ = engine.request("set_voice_monitor", Some(map([("enabled", Value::Bool(true)), ("loopback", Value::Bool(loopback))])));
    println!("loopback={loopback}");
    println!("loop-back running. Speak into the mic; it should come out of the output device.");

    let seconds: u64 = arg("--seconds").and_then(|s| s.parse().ok()).unwrap_or(20);
    let end = std::time::Instant::now() + Duration::from_secs(seconds);
    let mut last_print = std::time::Instant::now() - Duration::from_secs(5);
    let mut peak = -100.0f64;
    while std::time::Instant::now() < end {
        match engine.events.recv_timeout(Duration::from_millis(200)) {
            Ok(v) => {
                let op = get(&v, "op").and_then(as_str).unwrap_or("");
                if op == "logs" {
                    if let Some(Value::Map(_)) = get(&v, "args") {
                        if let Some(Value::Array(lines)) = get(get(&v, "args").unwrap(), "lines") {
                            for l in lines {
                                if let Some(m) = get(l, "message").and_then(as_str) {
                                    let lm = m.to_lowercase(); if lm.contains("krisp") && !lm.contains("krisp controls") || lm.contains("capture chain") || lm.contains("monitor") || lm.contains("error") || lm.contains("warn") {
                                        println!("  engine: {}", m.chars().take(240).collect::<String>());
                                    }
                                }
                            }
                        }
                    }
                } else if op == "response" {
                    if let Some(r) = get(&v, "args").and_then(|a| get(a, "response")) {
                        if get(r, "op").and_then(as_str) == Some("voice_level") {
                            if let Some(Value::Float(db)) = get(r, "args").and_then(|a| get(a, "db")) {
                                if *db > peak {
                                    peak = *db;
                                }
                            }
                            if last_print.elapsed() >= Duration::from_secs(2) {
                                println!("  mic level peak last 2s: {peak:.1} dB");
                                peak = -100.0;
                                last_print = std::time::Instant::now();
                            }
                        }
                    }
                } else if op == "closed" {
                    println!("engine closed the connection");
                    break;
                }
            }
            Err(_) => {}
        }
    }
    let _ = engine.request("set_voice_monitor", Some(map([("enabled", Value::Bool(false)), ("loopback", Value::Bool(false))])));
    println!("done");
}
