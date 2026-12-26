//! What a stand-in reads from its input, line by line, and when.
//!
//! - `FAKE_READ_GATE`: a line with the word `gated` is read, and so is all that comes after it, once this file is there.
//! - `FAKE_READ_LOG`: each line is added to this file as it is read.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::Value;

/// The lines of the input, read on a thread of their own.
pub fn lines() -> mpsc::Receiver<Value> {
    let path = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (gate, log) = (path("FAKE_READ_GATE"), path("FAKE_READ_LOG"));
    let (tx, rx) = mpsc::channel::<Value>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Some(gate) = gate.as_ref().filter(|_| line.contains("gated")) {
                while !gate.exists() {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            if let Some(log) = &log {
                let file = std::fs::OpenOptions::new().create(true).append(true).open(log);
                let _ = file.and_then(|mut file| writeln!(file, "{line}"));
            }
            if let Ok(value) = serde_json::from_str::<Value>(&line)
                && tx.send(value).is_err()
            {
                break;
            }
        }
    });
    rx
}
