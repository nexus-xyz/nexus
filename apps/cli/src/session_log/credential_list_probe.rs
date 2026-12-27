//! Counts what Windows answers about one credential while other programs change theirs. Not for merge.
#![allow(unsafe_code, clippy::all, clippy::disallowed_methods)]

use std::ffi::c_void;
use std::sync::atomic::Ordering;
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

/// The names in the list.
fn names() -> Result<Vec<String>, i32> {
    let (mut count, mut out) = (0, std::ptr::null_mut());
    // SAFETY: Windows gives `count` pointers to credentials with names that end in a zero; freed here.
    unsafe {
        if CredEnumerateW(std::ptr::null(), 0, &mut count, &mut out) == 0 {
            return Err(code());
        }
        let names = std::slice::from_raw_parts(out, count as usize).iter().map(|entry| {
            let target = (**entry).target;
            let len = (0..).take_while(|&at| *target.add(at) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(target, len))
        });
        let names = names.collect();
        CredFree(out.cast());
        Ok(names)
    }
}

fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!("probe.{}.{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// One short program: saves entries, waits as long as a program works in between, lists, reads what it found, deletes
/// its first one and reads that again. The answer is what was unexpected.
fn program(entries: usize, wait: u64) -> String {
    let start = Instant::now();
    let mut notes = String::new();
    let mut note = |text: String| notes += &format!("[{entries}] {} ms: {text}\n", start.elapsed().as_millis());
    let own: Vec<_> = (0..entries).map(|_| unique()).collect();
    for name in &own {
        let before = read(name);
        if before != Err(1168) {
            note(format!("read before the write {before:?}"));
        }
        if let Err(code) = write(name) {
            note(format!("write failed with {code}"));
        }
        if let Err(code) = read(name) {
            note(format!("NOT READ after the write, {code}"));
        }
    }
    std::thread::sleep(Duration::from_millis(wait));
    let listed = names();
    let missing = |listed: &Result<Vec<String>, i32>| match listed {
        Ok(listed) => own.iter().filter(|name| !listed.contains(name)).count(),
        Err(_) => own.len(),
    };
    if missing(&listed) > 0 {
        let at_once: Vec<_> = own.iter().map(|name| read(name)).collect();
        let mut later = Vec::new();
        for wait in [0, 1, 5, 20, 100, 500] {
            std::thread::sleep(Duration::from_millis(wait));
            later.push(missing(&names()));
        }
        note(format!(
            "NOT LISTED {} of {entries} in {:?}, reads {at_once:?}, then missing after 0 1 5 20 100 500 ms {later:?}",
            missing(&listed),
            listed.as_ref().map(Vec::len),
        ));
    }
    for name in listed.iter().flatten() {
        if let (Err(code), true) = (read(name), own.contains(name)) {
            note(format!("LISTED BUT NOT READ, {code}, again {:?}", read(name)));
        }
    }
    if let Err(code) = delete(&own[0]) {
        note(format!("delete failed with {code}"));
    }
    if read(&own[0]).is_ok() {
        let mut later = Vec::new();
        for wait in [0, 5, 100, 500] {
            std::thread::sleep(Duration::from_millis(wait));
            later.push(read(&own[0]));
        }
        note(format!("THERE AFTER DELETE, then after 0 5 100 500 ms {later:?}"));
    }
    for name in &own[1..] {
        if let Err(code) = delete(name) {
            note(format!("last delete failed with {code}"));
        }
    }
    std::thread::sleep(Duration::from_millis(30));
    if own.iter().any(|name| read(name).is_ok()) {
        note("BACK 30 ms AFTER DELETE".into());
    }
    if start.elapsed() > Duration::from_millis(1000 + wait) {
        note("slow".into());
    }
    notes
}

#[test]
fn credential_list_probe() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return;
    }
    const ROLE: &str = "CREDENTIAL_LIST_PROBE_ROLE";
    const OUT: &str = "CREDENTIAL_LIST_PROBE_OUT";
    if let Ok(role) = std::env::var(ROLE) {
        let (entries, wait) = role.split_once(',').expect("role");
        let notes = program(entries.parse().expect("number"), wait.parse().expect("number"));
        if !notes.is_empty() {
            let out = std::path::PathBuf::from(std::env::var_os(OUT).expect("folder"));
            std::fs::write(out.join(std::process::id().to_string()), notes).expect("notes");
        }
        return;
    }
    let mut counts = String::new();
    for pairs in [1, 2] {
        let folder = std::env::temp_dir().join(unique());
        std::fs::create_dir(&folder).expect("folder");
        let (start, mut runs, mut stuck) = (Instant::now(), 0u64, 0);
        while start.elapsed() < Duration::from_secs(70) && stuck < 3 {
            let mut children: Vec<_> = (0..pairs * 2)
                .map(|number| {
                    // One entry or three, and a wait that differs by some milliseconds from run to run.
                    let role = format!("{},{}", [1, 3][number % 2], (runs * (7 + number as u64 * 4)) % 45);
                    std::process::Command::new(std::env::current_exe().expect("exe"))
                        .args(["--exact", "session_log::credential_list_probe::credential_list_probe"])
                        .env(ROLE, role)
                        .env(OUT, &folder)
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .expect("another process")
                })
                .collect();
            runs += 1;
            let from = Instant::now();
            while children.iter_mut().any(|child| matches!(child.try_wait(), Ok(None))) {
                if from.elapsed() > Duration::from_secs(10) {
                    stuck += 1;
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            for child in &mut children {
                let _ = child.kill();
            }
        }
        let notes: Vec<_> = std::fs::read_dir(&folder)
            .expect("folder")
            .map(|entry| std::fs::read_to_string(entry.expect("entry").path()).expect("notes"))
            .collect();
        let left = names().map(|names| names.iter().filter(|name| name.starts_with("probe.")).count());
        counts += &format!(
            "## {pairs} pairs, {runs} runs, {stuck} stuck, left at the end {left:?}, {} programs with notes\n{}",
            notes.len(),
            notes.iter().take(40).map(String::as_str).collect::<String>()
        );
    }
    panic!("the counts:\n{counts}");
}
