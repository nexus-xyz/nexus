//! `nexus-desktop-gpui resources`: the report on the command line.
//!
//! - no flags: one sample now, over one second;
//! - `--watch[=SECONDS]`: a new sample every few seconds (5 by default) until Ctrl+C;
//! - `--log [--since=MINUTES]`: the app's resource log, as stalls, peaks and worst moments;
//! - `--json`: the same data as JSON (a snapshot, or the log's lines), for scripts and agents;
//! - `--pid=PID`: the app's pid, when the report should not look for it.

use std::path::Path;
use std::time::Duration;

use crate::recorder;
use crate::report;
use crate::sampler::Sampler;

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub watch: Option<u64>,
    pub log: bool,
    pub since_minutes: Option<u64>,
    pub json: bool,
    pub pid: Option<u32>,
}

pub const USAGE: &str =
    "usage: nexus-desktop-gpui resources [--watch[=SECONDS]] [--log [--since=MINUTES]] [--json] [--pid=PID]";

pub fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    for arg in args {
        let number = |value: &str| value.parse::<u64>().map_err(|_| format!("not a number: {arg}"));
        match arg.as_str() {
            "--watch" => options.watch = Some(5),
            "--log" => options.log = true,
            "--json" => options.json = true,
            "-h" | "--help" => return Err(USAGE.into()),
            _ => {
                if let Some(value) = arg.strip_prefix("--watch=") {
                    options.watch = Some(number(value)?.max(1));
                } else if let Some(value) = arg.strip_prefix("--since=") {
                    options.since_minutes = Some(number(value)?);
                } else if let Some(value) = arg.strip_prefix("--pid=") {
                    options.pid = Some(number(value)? as u32);
                } else {
                    return Err(format!("unknown argument {arg}\n{USAGE}"));
                }
            }
        }
    }
    Ok(options)
}

/// Runs the report. `log_dir` is the app's data folder, where its recorder writes; `time` formats a Unix time in
/// milliseconds for people. Returns the exit code.
pub fn run(args: &[String], log_dir: Option<&Path>, time: &dyn Fn(u64) -> String) -> i32 {
    let options = match parse(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    if options.log {
        return show_log(&options, log_dir, time);
    }
    let mut sampler = Sampler::new(options.pid);
    if let Err(error) = sampler.sample() {
        eprintln!("nexus-desktop-gpui resources: {error}");
        return 1;
    }
    let mut wait = Duration::from_secs(1);
    loop {
        std::thread::sleep(wait);
        let snapshot = match sampler.sample() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                eprintln!("nexus-desktop-gpui resources: {error}");
                return 1;
            }
        };
        if options.json {
            match serde_json::to_string(&snapshot) {
                Ok(line) => println!("{line}"),
                Err(error) => eprintln!("nexus-desktop-gpui resources: {error}"),
            }
        } else {
            if options.watch.is_some() {
                // Clear the terminal and go home, as `watch` does.
                print!("\x1b[2J\x1b[H");
            }
            println!("{}  ·  {}", time(snapshot.t), report::snapshot(&snapshot));
        }
        let Some(seconds) = options.watch else {
            return 0;
        };
        wait = Duration::from_secs(seconds);
    }
}

fn show_log(options: &Options, log_dir: Option<&Path>, time: &dyn Fn(u64) -> String) -> i32 {
    let Some(dir) = log_dir else {
        eprintln!("nexus-desktop-gpui resources: this build has no data folder for the resource log");
        return 1;
    };
    let mut snapshots = recorder::read(dir);
    if let (Some(minutes), Some(last)) = (options.since_minutes, snapshots.last().map(|snapshot| snapshot.t)) {
        let from = last.saturating_sub(minutes * 60_000);
        snapshots.retain(|snapshot| snapshot.t >= from);
    }
    if options.json {
        for snapshot in &snapshots {
            if let Ok(line) = serde_json::to_string(snapshot) {
                println!("{line}");
            }
        }
    } else {
        println!("Log: {}", dir.join(recorder::LOG).display());
        print!("{}", report::log(&snapshots, time));
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &[&str]) -> Vec<String> {
        text.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn flags_parse() {
        assert_eq!(parse(&args(&[])), Ok(Options::default()));
        let options = parse(&args(&["--watch=2", "--json", "--pid=42"])).expect("options");
        assert_eq!((options.watch, options.json, options.pid), (Some(2), true, Some(42)));
        let options = parse(&args(&["--log", "--since=30"])).expect("options");
        assert_eq!((options.log, options.since_minutes), (true, Some(30)));
        assert_eq!(parse(&args(&["--watch"])).map(|options| options.watch), Ok(Some(5)));
    }

    #[test]
    fn unknown_flags_and_bad_numbers_fail_with_the_usage() {
        assert!(parse(&args(&["--nope"])).is_err_and(|message| message.contains("usage")));
        assert!(parse(&args(&["--watch=soon"])).is_err());
    }
}
