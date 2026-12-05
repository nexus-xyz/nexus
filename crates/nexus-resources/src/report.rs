//! Text for people: a snapshot as a table, and a log as its stalls, peaks and worst moments.

use std::fmt::Write as _;

use crate::model::{Category, GroupUsage, Role, Snapshot};
use crate::recorder::INTERVAL;

const CATEGORIES: [Category; 4] = [Category::Nexus, Category::Harness, Category::Tools, Category::Other];

fn gib(mb: u32) -> String {
    if mb >= 1024 {
        format!("{:.1} GiB", mb as f32 / 1024.0)
    } else {
        format!("{mb} MiB")
    }
}

fn row(out: &mut String, label: &str, group: &GroupUsage) {
    let _ = writeln!(
        out,
        "{label:<16}{:>6}{:>8.1}{:>10}{:>11.1}{:>12.1}{:>10.0}{:>4}",
        group.procs,
        group.cpu,
        gib(group.rss_mb),
        group.read_mb_s,
        group.write_mb_s,
        group.majflt_s,
        group.blocked
    );
}

fn system_lines(out: &mut String, snapshot: &Snapshot) {
    let system = &snapshot.system;
    let _ = writeln!(
        out,
        "System: {} CPUs {:.0}% busy, load {:.1} · memory {} of {} used · swap {} of {} · dirty {}, writeback {}",
        system.cpus,
        system.cpu_busy,
        system.load1,
        gib(system.mem_total_mb.saturating_sub(system.mem_available_mb)),
        gib(system.mem_total_mb),
        gib(system.swap_used_mb),
        gib(system.swap_total_mb),
        gib(system.dirty_mb),
        gib(system.writeback_mb),
    );
    if let Some(psi) = &system.psi {
        let _ = writeln!(
            out,
            "Stalls (share of the last 10 s): cpu {:.0}% · memory {:.0}% some, {:.0}% full · disk {:.0}% some, {:.0}% full",
            psi.cpu_some, psi.mem_some, psi.mem_full, psi.io_some, psi.io_full
        );
    }
}

/// A snapshot: the system, each category and its roles, each session and the biggest processes.
pub fn snapshot(snapshot: &Snapshot) -> String {
    let mut out = String::new();
    system_lines(&mut out, snapshot);
    if snapshot.app_pid.is_none() {
        out.push_str("Nexus Desktop is not running: its share shows as Other.\n");
    }
    let _ = writeln!(
        out,
        "\n{:<16}{:>6}{:>8}{:>10}{:>11}{:>12}{:>10}{:>4}",
        "WHO", "PROCS", "CPU%", "MEMORY", "READ MB/s", "WRITE MB/s", "FAULTS/s", "D"
    );
    for category in CATEGORIES {
        row(&mut out, category.label(), &snapshot.category_total(category));
        if category == Category::Other {
            continue;
        }
        let mut roles: Vec<Role> = snapshot
            .groups
            .iter()
            .filter(|group| group.role.category() == category)
            .map(|group| group.role)
            .collect();
        roles.sort();
        roles.dedup();
        for role in roles {
            let total = snapshot.total(role, |group| group.role == role);
            row(&mut out, &format!("  {}", role.label()), &total);
        }
    }
    sessions(&mut out, snapshot);
    out.push_str("\nBiggest processes:\n");
    for process in &snapshot.top {
        let _ = writeln!(
            out,
            "  {:>8}  {:<10} {:>8.1}%  {:>9}  {}{}",
            process.pid,
            process.role.label(),
            process.cpu,
            gib(process.rss_mb),
            process.name,
            process
                .session
                .as_deref()
                .map(|session| format!("  [{session}]"))
                .unwrap_or_default()
        );
    }
    out.push_str("\nMemory is resident memory: pages shared between processes count once per process.\n");
    out
}

fn sessions(out: &mut String, snapshot: &Snapshot) {
    let mut ids: Vec<&str> = snapshot
        .groups
        .iter()
        .filter_map(|group| group.session.as_deref())
        .collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "\n{:<18}{:<10}{:>9}{:>10}{:>9}{:>10}  WORKS IN",
        "SESSION", "AGENT", "HARN CPU", "HARN MEM", "TOOL CPU", "TOOL MEM"
    );
    for id in ids {
        let of = |category: Category| {
            snapshot
                .groups
                .iter()
                .filter(|group| group.session.as_deref() == Some(id) && group.role.category() == category)
                .fold((0.0_f32, 0_u32), |(cpu, mb), group| {
                    (cpu + group.cpu, mb + group.rss_mb)
                })
        };
        let (harness_cpu, harness_mb) = of(Category::Harness);
        let (tools_cpu, tools_mb) = of(Category::Tools);
        let info = snapshot.sessions.iter().find(|info| info.id == id);
        let _ = writeln!(
            out,
            "{id:<18}{:<10}{harness_cpu:>9.1}{:>10}{tools_cpu:>9.1}{:>10}  {}",
            // Work left running by a session whose harness has ended.
            info.map(|info| info.agent.as_str()).unwrap_or("(ended)"),
            gib(harness_mb),
            gib(tools_mb),
            info.and_then(|info| info.cwd.as_deref()).unwrap_or("")
        );
    }
}

/// A gap this much longer than the recorder's interval means the computer (or the app) stalled.
const STALL_FACTOR: u64 = 3;

/// The worst of a moment: how much memory and disk stalled, plus how late the sample came.
fn severity(snapshot: &Snapshot) -> f32 {
    let psi = snapshot.system.psi.clone().unwrap_or_default();
    let late = snapshot.interval_ms.saturating_sub(INTERVAL.as_millis() as u64) as f32 / 1000.0;
    psi.mem_full * 2.0 + psi.mem_some + psi.io_full * 2.0 + psi.io_some + late * 10.0
}

fn moment(out: &mut String, snapshot: &Snapshot, time: &dyn Fn(u64) -> String) {
    let _ = writeln!(
        out,
        "\n{} (sample {} s after the one before)",
        time(snapshot.t),
        snapshot.interval_ms / 1000
    );
    system_lines(out, snapshot);
    for category in CATEGORIES {
        let total = snapshot.category_total(category);
        let _ = writeln!(
            out,
            "  {:<8} cpu {:>6.1}%  memory {:>9}  write {:>6.1} MB/s  faults {:>6.0}/s  in D {}",
            category.label(),
            total.cpu,
            gib(total.rss_mb),
            total.write_mb_s,
            total.majflt_s,
            total.blocked
        );
    }
    if let Some(process) = snapshot.top.first() {
        let _ = writeln!(
            out,
            "  biggest: {} ({}) {}",
            process.name,
            process.role.label(),
            gib(process.rss_mb)
        );
    }
}

/// A log: its span, the stalls, each category's peak and the worst moments with what each category used then.
pub fn log(snapshots: &[Snapshot], time: &dyn Fn(u64) -> String) -> String {
    let mut out = String::new();
    let (Some(first), Some(last)) = (snapshots.first(), snapshots.last()) else {
        return "The resource log is empty. The app writes it every 5 s while it runs on Linux.\n".into();
    };
    let _ = writeln!(
        out,
        "{} samples from {} to {}.",
        snapshots.len(),
        time(first.t),
        time(last.t)
    );

    let limit = INTERVAL.as_millis() as u64 * STALL_FACTOR;
    let stalls: Vec<&Snapshot> = snapshots
        .iter()
        .filter(|snapshot| snapshot.interval_ms > limit)
        .collect();
    if stalls.is_empty() {
        out.push_str("No stalls: every sample came on time.\n");
    } else {
        let _ = writeln!(out, "\nStalls: {} samples came late.", stalls.len());
        for snapshot in stalls.iter().take(10) {
            let _ = writeln!(
                out,
                "  {}: {} s late",
                time(snapshot.t),
                (snapshot.interval_ms - INTERVAL.as_millis() as u64) / 1000
            );
        }
    }

    out.push_str("\nPeaks:\n");
    for category in CATEGORIES {
        let peak_memory = snapshots
            .iter()
            .max_by_key(|snapshot| snapshot.category_total(category).rss_mb);
        let peak_cpu = snapshots.iter().max_by(|a, b| {
            a.category_total(category)
                .cpu
                .total_cmp(&b.category_total(category).cpu)
        });
        if let (Some(memory), Some(cpu)) = (peak_memory, peak_cpu) {
            let _ = writeln!(
                out,
                "  {:<8} memory {:>9} at {}   cpu {:>6.1}% at {}",
                category.label(),
                gib(memory.category_total(category).rss_mb),
                time(memory.t),
                cpu.category_total(category).cpu,
                time(cpu.t)
            );
        }
    }
    if let Some(low) = snapshots.iter().min_by_key(|snapshot| snapshot.system.mem_available_mb) {
        let _ = writeln!(
            out,
            "  Least memory free: {} at {}, swap used {}",
            gib(low.system.mem_available_mb),
            time(low.t),
            gib(low.system.swap_used_mb)
        );
    }

    let mut worst: Vec<&Snapshot> = snapshots.iter().filter(|snapshot| severity(snapshot) > 0.0).collect();
    worst.sort_by(|a, b| severity(b).total_cmp(&severity(a)));
    worst.truncate(3);
    if !worst.is_empty() {
        out.push_str("\nWorst moments:");
        for snapshot in worst {
            moment(&mut out, snapshot, time);
        }
    }
    out
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
