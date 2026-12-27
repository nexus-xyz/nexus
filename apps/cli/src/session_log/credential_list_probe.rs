//! Counts what Windows answers about one credential while other programs change theirs. Not for merge.
#![allow(unsafe_code, clippy::all, clippy::disallowed_methods)]

use std::ffi::c_void;
use std::sync::Arc;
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

/// What went wrong, with the time since the start in milliseconds.
type Notes = Arc<std::sync::Mutex<Vec<String>>>;

/// Until `stop`: write an entry, list, read, delete, read, list. Each line of the answer is something unexpected.
fn rounds(stop: impl Fn() -> bool, pause: u64, notes: &Notes) {
    let start = Instant::now();
    let note = |text: String| {
        let mut notes = notes.lock().expect("lock");
        if notes.len() < 60 {
            notes.push(format!("{} ms: {text}", start.elapsed().as_millis()));
        }
    };
    let timed = |call: &str, name: &str, work: &dyn Fn() -> Result<(u32, bool), i32>| {
        let before = Instant::now();
        let answer = work();
        if before.elapsed() > Duration::from_millis(200) {
            note(format!(
                "{name}: {call} took {} ms, {answer:?}",
                before.elapsed().as_millis()
            ));
        }
        answer
    };
    let mut round = 0u64;
    while !stop() {
        round += 1;
        let name = unique();
        if let Err(code) = timed("write", &name, &|| write(&name).map(|()| (0, true))) {
            note(format!("{name}: write failed with {code}"));
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let listed = timed("list", &name, &|| list(&name));
        if !matches!(listed, Ok((_, true))) {
            let there = read(&name);
            let mut later = Vec::new();
            for wait in [0, 1, 5, 20, 100, 500] {
                std::thread::sleep(Duration::from_millis(wait));
                later.push(list(&name));
            }
            note(format!(
                "{name}: NOT LISTED {listed:?}, read {there:?}, lists after 0 1 5 20 100 500 ms {later:?}"
            ));
        }
        if let Err(code) = timed("read", &name, &|| read(&name).map(|()| (0, true))) {
            note(format!("{name}: NOT READ {code}, again {:?}", read(&name)));
        }
        if let Err(code) = timed("delete", &name, &|| delete(&name).map(|()| (0, true))) {
            note(format!("{name}: delete failed with {code}, again {:?}", delete(&name)));
        }
        if read(&name).is_ok() {
            std::thread::sleep(Duration::from_millis(100));
            note(format!("{name}: THERE AFTER DELETE, 100 ms later {:?}", read(&name)));
        }
        if matches!(list(&name), Ok((_, true))) {
            note(format!("{name}: LISTED AFTER DELETE"));
        }
        std::thread::sleep(Duration::from_millis(pause + round % 7));
    }
    note(format!("{round} rounds"));
}

fn report(notes: &Notes) -> String {
    let notes = notes.lock().expect("lock");
    let lines: Vec<_> = notes.iter().map(|line| format!("    {line}\n")).collect();
    lines.concat()
}

#[test]
fn credential_list_probe() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return;
    }
    const ROLE: &str = "CREDENTIAL_LIST_PROBE_UNTIL";
    const PAUSE: &str = "CREDENTIAL_LIST_PROBE_PAUSE";
    if let Some(file) = std::env::var_os(ROLE) {
        let pause = std::env::var(PAUSE).expect("pause").parse().expect("number");
        let (start, notes) = (Instant::now(), Notes::default());
        let ends = || !std::path::Path::new(&file).exists() || start.elapsed() > Duration::from_secs(20);
        rounds(ends, pause, &notes);
        let out = std::path::PathBuf::from(&file).with_extension(std::process::id().to_string());
        std::fs::write(out, report(&notes)).expect("notes");
        return;
    }
    let mut counts = String::new();
    for (others, pause) in [(0, 0), (1, 100), (1, 30), (1, 5), (2, 5)] {
        let folder = std::env::temp_dir().join(unique());
        std::fs::create_dir(&folder).expect("folder");
        let file = folder.join("run");
        std::fs::write(&file, "").expect("file");
        let children: Vec<_> = (0..others)
            .map(|_| {
                std::process::Command::new(std::env::current_exe().expect("exe"))
                    .args(["--exact", "session_log::credential_list_probe::credential_list_probe"])
                    .env(ROLE, &file)
                    .env(PAUSE, pause.to_string())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .expect("another process")
            })
            .collect();
        let (notes, start) = (Notes::default(), Instant::now());
        let (own, (done, ended)) = (notes.clone(), std::sync::mpsc::channel());
        std::thread::spawn(move || {
            rounds(|| start.elapsed() > Duration::from_secs(12), pause, &own);
            let _ = done.send(());
        });
        let answered = ended.recv_timeout(Duration::from_secs(18)).is_ok();
        std::fs::remove_file(&file).expect("stop");
        std::thread::sleep(Duration::from_secs(2));
        counts += &format!(
            "## {others} others, pause {pause}, ended {answered}\n{}",
            report(&notes)
        );
        for mut child in children {
            let _ = child.kill();
            let text = std::fs::read_to_string(file.with_extension(child.id().to_string()));
            counts += &format!("  other:\n{}\n", text.unwrap_or_else(|_| "    no answer".into()));
        }
        if !answered {
            break;
        }
    }
    panic!("the counts:\n{counts}");
}
