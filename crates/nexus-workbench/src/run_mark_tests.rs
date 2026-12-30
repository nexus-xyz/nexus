use super::*;

#[test]
fn a_mark_names_this_instance_and_differs_for_each_run() {
    let (one, two) = (RunMark::new(), RunMark::new());
    assert_ne!(one, two);
    assert!(one.as_str().starts_with(&format!("{}.", instance())));
    assert_eq!(one.to_string(), one.as_str());
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let pid = std::process::id();
        assert_eq!(owner(one.as_str()).map(|(owner, _)| owner), Some(pid));
        assert!(
            !owner_ended(one.as_str()),
            "this process's own runs are taken for ended"
        );
    }
}

#[test]
fn reads_a_marks_owner_and_never_guesses_one() {
    assert_eq!(owner("i42-98765.abc"), Some((42, 98765)));
    assert_eq!(owner("u42-deadbeef.abc"), None);
    assert_eq!(owner("i42-98765"), None);
    assert_eq!(owner("i42.abc"), None);
    assert_eq!(owner("ix-1.abc"), None);
    assert_eq!(owner(""), None);
    assert!(!owner_ended("u42-deadbeef.abc"));
    assert!(!owner_ended("junk"));
}

/// A Nexus in a container: its agents are in sight here, their owner's pid is not, and it runs.
#[cfg(target_os = "linux")]
#[test]
fn a_mark_from_another_pid_namespace_is_never_taken_for_ended() {
    let here = nexus_process_tree::pid_namespace().expect("a pid namespace");
    // No process has this pid here.
    let gone = u32::MAX;
    assert!(owner_ended(&format!("i{gone}-1-{here}.abc")));
    assert!(!owner_ended(&format!("i{gone}-1-{}.abc", here + 1)));
    assert!(instance().ends_with(&format!("-{here}")));
}

/// Starts `script` in a session of its own, with `mark` as its run's mark.
#[cfg(target_os = "linux")]
fn marked(mark: &str, script: &str) -> std::process::Child {
    let mut command = crate::process::command("setsid");
    command.args(["sh", "-c", script]).env(RUN_VAR, mark);
    command.spawn().unwrap_or_else(|e| panic!("setsid: {e}"))
}

/// Waits up to 2 s for `child` to end.
#[cfg(target_os = "linux")]
fn reaped(child: &mut std::process::Child) -> bool {
    (0..100).any(|_| {
        let done = matches!(child.try_wait(), Ok(Some(_)));
        if !done {
            std::thread::sleep(Duration::from_millis(20));
        }
        done
    })
}

/// A process that left its parent's group and session still ends by its mark: one that ignores SIGTERM after the
/// grace, another at the SIGTERM. A process with another run's mark stays.
#[cfg(target_os = "linux")]
#[test]
fn ends_marked_processes_in_any_group_and_spares_other_runs() {
    let (mine, other) = (RunMark::new(), RunMark::new());
    let mut stubborn = marked(mine.as_str(), "trap '' TERM; sleep 30");
    let mut polite = marked(mine.as_str(), "exec sleep 30");
    let mut spared = marked(other.as_str(), "exec sleep 30");
    // Each child has read its environment once its shell runs.
    std::thread::sleep(Duration::from_millis(200));
    let found = end_marked(RUN_VAR, mine.as_str(), Some(Duration::from_millis(300)));
    let (stubborn_ended, polite_ended) = (reaped(&mut stubborn), reaped(&mut polite));
    let spared_runs = matches!(spared.try_wait(), Ok(None));
    let _ = spared.kill();
    let _ = spared.wait();
    assert!(found >= 2, "found {found}");
    assert!(stubborn_ended, "a process that ignores SIGTERM outlived the grace");
    assert!(polite_ended);
    assert!(spared_runs, "another run's process was ended");
}

/// A marked process that starts another when it is told to end: the new one was not there at the first look.
#[cfg(target_os = "linux")]
#[test]
fn ends_a_process_that_starts_after_the_first_look() {
    let mine = RunMark::new();
    let mut child = crate::process::command("sh")
        .args([
            "-c",
            "trap 'sleep 30 >&- & echo $!; exit' TERM; echo ready; while :; do sleep 0.02; done",
        ])
        .env(RUN_VAR, mine.as_str())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("sh: {e}"));
    let out = child.stdout.take().expect("its output");
    let mut lines = std::io::BufRead::lines(std::io::BufReader::new(out)).map(|line| line.expect("a line"));
    assert_eq!(lines.next().as_deref(), Some("ready"));
    end_marked(RUN_VAR, mine.as_str(), Some(LEFTOVER_GRACE));
    let late: u32 = lines.next().expect("the late process").parse().expect("its pid");
    let _ = child.wait();
    let left = nexus_process_tree::has_env(late, RUN_VAR, mine.as_str());
    if left {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(late as i32),
            nix::sys::signal::Signal::SIGKILL,
        );
    }
    assert!(!left, "a process that started after the first look still runs");
}

/// A process that no signal ends, or that always starts another, does not hold the sweep for good.
#[cfg(unix)]
#[test]
fn the_sweep_ends_when_a_process_never_does() {
    for grace in [None, Some(Duration::from_millis(100))] {
        let (done, ends) = std::sync::mpsc::channel();
        std::thread::spawn(move || done.send(sweep(|| vec![7], |_| true, |_, _| {}, grace)));
        let ended = ends.recv_timeout(Duration::from_secs(30));
        assert_eq!(
            ended.expect("the sweep ends"),
            1,
            "one process, however often it was found"
        );
    }
}

/// The launch sweep: a run whose owner ended is ended. A run of another owner that still runs (a release build beside
/// this dev build), this process's own run, and a mark whose owner cannot be read all stay.
#[cfg(target_os = "linux")]
#[test]
fn the_launch_sweep_ends_runs_of_an_ended_owner_only() {
    let start_time =
        |pid: u32| nexus_process_tree::start_time(pid).unwrap_or_else(|| panic!("no start time for {pid}"));
    // An owner that ended: a process that ran, and was killed.
    let mut ended_owner = crate::process::command("sleep")
        .arg("30")
        .spawn()
        .unwrap_or_else(|e| panic!("{e}"));
    // This test's runs only: other tests' fixtures stay out of its sweep.
    let run = uuid::Uuid::new_v4().simple().to_string();
    let dead = format!("i{}-{}.{run}", ended_owner.id(), start_time(ended_owner.id()));
    let _ = ended_owner.kill();
    let _ = ended_owner.wait();
    // Another instance that still runs.
    let mut other_owner = crate::process::command("sleep")
        .arg("30")
        .spawn()
        .unwrap_or_else(|e| panic!("{e}"));
    let other = format!("i{}-{}.{run}", other_owner.id(), start_time(other_owner.id()));

    let mut orphan = marked(&dead, "exec sleep 30");
    let mut of_other = marked(&other, "exec sleep 30");
    let mut of_mine = marked(&format!("{}.{run}", instance()), "exec sleep 30");
    let mut unreadable = marked(&format!("u1-feedface.{run}"), "exec sleep 30");
    std::thread::sleep(Duration::from_millis(200));
    // A host's launch sweep in another test may end the orphan first, so the count is not checked.
    end_orphaned_runs_of(Duration::from_millis(500), |mark| mark.ends_with(&run));

    let orphan_ended = reaped(&mut orphan);
    let still = |child: &mut std::process::Child| matches!(child.try_wait(), Ok(None));
    let (other_runs, mine_runs, unreadable_runs) = (still(&mut of_other), still(&mut of_mine), still(&mut unreadable));
    for child in [&mut of_other, &mut of_mine, &mut unreadable, &mut other_owner] {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(orphan_ended, "a run of an ended owner still runs");
    assert!(other_runs, "a run of another owner that still runs was ended");
    assert!(mine_runs, "this process's own run was ended");
    assert!(unreadable_runs, "a run whose owner cannot be read was ended");
}
