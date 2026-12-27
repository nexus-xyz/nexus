//! Counts what Windows answers about one credential while other programs change theirs. Not for merge.
#![allow(unsafe_code, clippy::all, clippy::disallowed_methods)]

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[repr(C)]
struct Credential {
    flags: u32,
    kind: u32,
    target: *mut u16,
    comment: *mut u16,
    written: [u32; 2],
    size: u32,
    blob: *mut u8,
    persist: u32,
    attributes: u32,
    attribute: *mut c_void,
    alias: *mut u16,
    user: *mut u16,
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn CredWriteW(credential: *const Credential, flags: u32) -> i32;
    fn CredReadW(target: *const u16, kind: u32, flags: u32, out: *mut *mut Credential) -> i32;
    fn CredDeleteW(target: *const u16, kind: u32, flags: u32) -> i32;
    fn CredEnumerateW(filter: *const u16, flags: u32, count: *mut u32, out: *mut *mut *mut Credential) -> i32;
    fn CredFree(buffer: *const c_void);
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn code() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(-1)
}

fn write(name: &str) -> Result<(), i32> {
    let (mut target, mut user, mut empty, mut blob) = (wide(name), wide("probe"), wide(""), *b"plain!");
    let credential = Credential {
        flags: 0,
        kind: 1,
        target: target.as_mut_ptr(),
        comment: empty.as_mut_ptr(),
        written: [0; 2],
        size: blob.len() as u32,
        blob: blob.as_mut_ptr(),
        persist: 3,
        attributes: 0,
        attribute: std::ptr::null_mut(),
        alias: empty.as_mut_ptr(),
        user: user.as_mut_ptr(),
    };
    // SAFETY: every pointer is to a buffer that lives until the call returns.
    if unsafe { CredWriteW(&credential, 0) } == 0 {
        Err(code())
    } else {
        Ok(())
    }
}

fn read(name: &str) -> Result<(), i32> {
    let (target, mut out) = (wide(name), std::ptr::null_mut());
    // SAFETY: `out` receives a buffer that is freed here.
    unsafe {
        if CredReadW(target.as_ptr(), 1, 0, &mut out) == 0 {
            return Err(code());
        }
        CredFree(out.cast());
    }
    Ok(())
}

fn delete(name: &str) -> Result<(), i32> {
    let target = wide(name);
    // SAFETY: the name lives until the call returns.
    if unsafe { CredDeleteW(target.as_ptr(), 1, 0) } == 0 {
        Err(code())
    } else {
        Ok(())
    }
}

/// How many entries the list has, and whether `name` is one of them.
fn list(name: &str) -> Result<(u32, bool), i32> {
    let (mut count, mut out) = (0, std::ptr::null_mut());
    // SAFETY: Windows gives `count` pointers to credentials with names that end in a zero; freed here.
    unsafe {
        if CredEnumerateW(std::ptr::null(), 0, &mut count, &mut out) == 0 {
            return Err(code());
        }
        let found = std::slice::from_raw_parts(out, count as usize).iter().any(|entry| {
            let target = (**entry).target;
            let len = (0..).take_while(|&at| *target.add(at) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(target, len)) == name
        });
        CredFree(out.cast());
        Ok((count, found))
    }
}

fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!("probe.{}.{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

fn others(stop: impl Fn() -> bool, lists: bool) {
    while !stop() {
        let names = [unique(), unique(), unique()];
        for name in &names {
            let _ = write(name);
        }
        if lists {
            let _ = list("none");
        }
        for name in &names {
            let _ = delete(name);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[derive(Default, Debug)]
struct Counts {
    rounds: u32,
    write_failed: std::collections::BTreeMap<i32, u32>,
    list_failed: std::collections::BTreeMap<i32, u32>,
    not_in_list: u32,
    in_second_list: u32,
    fewest: Option<u32>,
    most: Option<u32>,
    read_failed: std::collections::BTreeMap<i32, u32>,
    delete_failed: std::collections::BTreeMap<i32, u32>,
    there_after_delete: u32,
    listed_after_delete: u32,
}

fn measure(time: Duration) -> Counts {
    let (mut counts, start) = (Counts::default(), Instant::now());
    while start.elapsed() < time {
        counts.rounds += 1;
        let name = unique();
        now("write");
        if let Err(code) = write(&name) {
            *counts.write_failed.entry(code).or_default() += 1;
            continue;
        }
        now("list");
        match list(&name) {
            Err(code) => *counts.list_failed.entry(code).or_default() += 1,
            Ok((count, found)) => {
                counts.fewest = Some(counts.fewest.map_or(count, |old| old.min(count)));
                counts.most = Some(counts.most.map_or(count, |old| old.max(count)));
                if !found {
                    counts.not_in_list += 1;
                    counts.in_second_list += matches!(list(&name), Ok((_, true))) as u32;
                }
            }
        }
        now("read");
        if let Err(code) = read(&name) {
            *counts.read_failed.entry(code).or_default() += 1;
        }
        now("delete");
        if let Err(code) = delete(&name) {
            *counts.delete_failed.entry(code).or_default() += 1;
        }
        now("read after delete");
        counts.there_after_delete += read(&name).is_ok() as u32;
        now("list after delete");
        counts.listed_after_delete += matches!(list(&name), Ok((_, true))) as u32;
        let _ = delete(&name);
    }
    counts
}

/// Runs `work` and gives up on a call that never answers.
fn within(limit: Duration, work: impl FnOnce() -> Counts + Send + 'static) -> String {
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || answer.send(work()));
    match answered.recv_timeout(limit) {
        Ok(counts) => format!("{counts:?}"),
        Err(_) => format!("no answer; the last call was {:?}", LAST.lock().expect("lock")),
    }
}

static LAST: std::sync::Mutex<&str> = std::sync::Mutex::new("none");

fn now(call: &'static str) {
    *LAST.lock().expect("lock") = call;
}

#[test]
fn credential_list_probe() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return;
    }
    let (time, limit) = (Duration::from_secs(8), Duration::from_secs(16));
    const ROLE: &str = "CREDENTIAL_LIST_PROBE_UNTIL";
    if let Some(file) = std::env::var_os(ROLE) {
        let start = Instant::now();
        others(
            || !std::path::Path::new(&file).exists() || start.elapsed() > Duration::from_secs(20),
            true,
        );
        return;
    }
    let mut report = format!("alone: {}\n", within(limit, move || measure(time)));
    for number in [1, 2] {
        let file = std::env::temp_dir().join(unique());
        std::fs::write(&file, "").expect("file");
        let mut children: Vec<_> = (0..number)
            .map(|_| {
                std::process::Command::new(std::env::current_exe().expect("exe"))
                    .args(["--exact", "session_log::credential_list_probe::credential_list_probe"])
                    .env(ROLE, &file)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .expect("another process")
            })
            .collect();
        report += &format!("{number} processes: {}\n", within(limit, move || measure(time)));
        std::fs::remove_file(&file).expect("stop");
        std::thread::sleep(Duration::from_secs(1));
        for child in &mut children {
            report += &format!("  the other one: {:?}\n", child.try_wait());
            let _ = child.kill();
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let other = stop.clone();
    std::thread::spawn(move || others(|| other.load(Ordering::Relaxed), true));
    report += &format!("1 thread: {}\n", within(limit, move || measure(time)));
    stop.store(true, Ordering::Relaxed);
    panic!("the counts:\n{report}");
}
