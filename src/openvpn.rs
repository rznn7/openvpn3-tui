use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq)]
pub enum SessionState {
    Connected,
    Paused,
    Connecting,
    Reconnecting,
    WebAuthRequired,
    Disconnecting,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub path: String,
    pub config_name: String,
    pub device: String,
    pub status: String,
    pub state: SessionState,
    pub owner: String,
    pub created: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub name: String,
    pub path: String,
    pub persistent: bool,
    pub owner: String,
}

fn run_cmd(args: &[&str]) -> Result<String, String> {
    let output = Command::new("openvpn3")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Failed to run openvpn3: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        Err(stderr.trim().to_owned())
    }
}


fn parse_session_state(status: &str) -> SessionState {
    let s = status.to_lowercase();
    if s.contains("web") && s.contains("auth") {
        SessionState::WebAuthRequired
    } else if s.contains("reconnect") {
        SessionState::Reconnecting
    } else if s.contains("connected") {
        SessionState::Connected
    } else if s.contains("paused") {
        SessionState::Paused
    } else if s.contains("connecting") {
        SessionState::Connecting
    } else if s.contains("disconnect") {
        SessionState::Disconnecting
    } else {
        SessionState::Unknown
    }
}

/// Split a line into segments at runs of ≥3 spaces, so that lines like
/// "  Owner: gjestin                    Device: tun0" yield two segments.
fn line_segments(line: &str) -> Vec<&str> {
    let line = line.trim_start();
    let mut segments = Vec::new();
    let mut seg_start = 0;
    let mut space_run_start = 0;
    let mut spaces = 0usize;
    for (i, b) in line.bytes().enumerate() {
        if b == b' ' {
            if spaces == 0 {
                space_run_start = i;
            }
            spaces += 1;
        } else {
            if spaces >= 3 {
                let seg = line[seg_start..space_run_start].trim();
                if !seg.is_empty() {
                    segments.push(seg);
                }
                seg_start = i;
            }
            spaces = 0;
        }
    }
    let last = line[seg_start..].trim();
    if !last.is_empty() {
        segments.push(last);
    }
    segments
}

/// Parse a sessions-list block into (lowercase-key, value) pairs.
/// Handles multiple `Key: Value` pairs on the same line (separated by ≥3 spaces).
fn parse_kv_block(block: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in block.lines() {
        for segment in line_segments(line) {
            if let Some((k, v)) = segment.split_once(':') {
                let key = k.trim().to_lowercase();
                let value = v.trim().to_owned();
                if !key.is_empty() {
                    pairs.push((key, value));
                }
            }
        }
    }
    pairs
}

pub fn list_sessions() -> Result<Vec<Session>, String> {
    let output = run_cmd(&["sessions-list"])?;
    if output.contains("No sessions available") || output.trim().is_empty() {
        return Ok(vec![]);
    }
    let mut sessions = Vec::new();
    for block in output.split("\n\n") {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        let pairs = parse_kv_block(block);
        if pairs.is_empty() {
            continue;
        }
        let get = |key: &str| -> String {
            pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        let status = {
            // "Status" key; value may have trailing info after " - "
            pairs
                .iter()
                .find(|(k, _)| k == "status")
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        let state = parse_session_state(&status);
        let device = pairs
            .iter()
            .find(|(k, _)| k == "device/iface" || k == "device" || k == "interface")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let config_name = pairs
            .iter()
            .find(|(k, _)| k == "config" || k == "config name")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        sessions.push(Session {
            path: get("path"),
            config_name,
            device,
            status,
            state,
            owner: get("owner"),
            created: get("created"),
        });
    }
    Ok(sessions)
}

pub fn list_configs() -> Result<Vec<Config>, String> {
    let output = run_cmd(&["configs-list"])?;
    if output.contains("No configurations") || output.trim().is_empty() {
        return Ok(vec![]);
    }

    // Output is a fixed-width table:
    //   Configuration Name                   Last used
    //   ---...---
    //   ---...---
    // Find the column where "Last used" starts to know where names end.
    let name_end = output
        .lines()
        .find(|l| l.contains("Configuration Name"))
        .and_then(|h| h.find("Last used"))
        .unwrap_or(58);

    let mut configs = Vec::new();
    for line in output.lines() {
        if line.trim().is_empty()
            || line.trim_start().starts_with('-')
            || line.contains("Configuration Name")
        {
            continue;
        }
        let name = if line.len() > name_end {
            line[..name_end].trim().to_owned()
        } else {
            line.trim().to_owned()
        };
        if name.is_empty() {
            continue;
        }
        configs.push(Config {
            name,
            path: String::new(),
            persistent: false,
            owner: String::new(),
        });
    }
    Ok(configs)
}

pub fn start_session(name: &str) -> Result<(), String> {
    Command::new("openvpn3")
        .args(["session-start", "--config", name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to run openvpn3: {e}"))?;
    Ok(())
}

pub fn disconnect(path: &str) -> Result<String, String> {
    run_cmd(&["session-manage", "--path", path, "--disconnect"])
}

pub fn pause(path: &str) -> Result<String, String> {
    run_cmd(&["session-manage", "--path", path, "--pause"])
}

pub fn resume(path: &str) -> Result<String, String> {
    run_cmd(&["session-manage", "--path", path, "--resume"])
}

pub fn restart(path: &str) -> Result<String, String> {
    run_cmd(&["session-manage", "--path", path, "--restart"])
}

pub fn session_stats(path: &str) -> Result<String, String> {
    run_cmd(&["session-stats", "--path", path])
}
