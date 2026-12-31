//! What the sessions say when their machine ran out of memory and the system ended a program (nexus-host
//! `memory_kills`). Without it an agent sees only a command that died, and runs the same again.

use crate::ThreadStatus::{Approval, Running, Starting};
use crate::{Workbench, nexus_note};

/// How many names one note has at most.
const NAMED: usize = 5;

/// What the agent and the person read. `programs` are the names that the system logged, and `ended` is how many programs
/// it ended: the log can miss some.
fn words(programs: &[String], ended: u64) -> String {
    let mut names: Vec<&str> = Vec::new();
    for name in programs {
        if !names.contains(&name.as_str()) && names.len() < NAMED {
            names.push(name);
        }
    }
    let names = names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let what = match (ended, names.is_empty()) {
        (0 | 1, true) => "a program".to_owned(),
        (0 | 1, false) => names,
        (ended, true) => format!("{ended} programs"),
        (ended, false) => format!("{ended} programs, such as {names}"),
    };
    format!(
        "This machine ran out of memory, and the system ended {what}. A command that failed just now may have failed for \
         this reason only. Run less at once, for example a build or a test with fewer parallel jobs."
    )
}

impl Workbench {
    /// Tells the machine's sessions that the system ended programs. An agent at work hears it in its turn. One that runs
    /// and does no turn starts none for it: its session shows it, and it hears it with its next message.
    pub fn tell_out_of_memory(&self, programs: &[String], ended: u64) {
        let text = words(programs, ended);
        let threads = self.threads().unwrap_or_else(|error| {
            eprintln!("nexus-workbench: no session hears that the machine ran out of memory: {error}");
            Vec::new()
        });
        for thread in threads.iter().filter(|thread| self.is_live(&thread.id)) {
            let works = matches!(thread.status, Starting | Running | Approval);
            // The note's own row shows it to the person.
            if works && self.steer_notice(&thread.id, &nexus_note::note(&text)).is_ok() {
                continue;
            }
            self.hold_notice(&thread.id, &text);
            if let Err(error) = self.append(&thread.id, crate::event::WbEvent::notice(text.clone())) {
                eprintln!("nexus-workbench: {}: {error}", thread.id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::words;

    fn said(programs: &[&str], ended: u64) -> String {
        let programs: Vec<String> = programs.iter().map(|name| (*name).to_owned()).collect();
        let text = words(&programs, ended);
        let rest = text.strip_prefix("This machine ran out of memory, and the system ended ");
        let rest = rest.unwrap_or_else(|| panic!("{text}"));
        rest.split_once(". ")
            .map(|(what, _)| what.to_owned())
            .unwrap_or_default()
    }

    #[test]
    fn it_names_what_the_system_ended() {
        assert_eq!(said(&["rustc"], 1), "`rustc`");
        assert_eq!(said(&[], 1), "a program");
        assert_eq!(said(&[], 3), "3 programs");
        assert_eq!(
            said(&["cc1plus", "cc1plus", "ld"], 3),
            "3 programs, such as `cc1plus`, `ld`"
        );
        let many = ["a", "b", "c", "d", "e", "f"];
        assert_eq!(said(&many, 6), "6 programs, such as `a`, `b`, `c`, `d`, `e`");
    }
}
