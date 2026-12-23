//! Shells with no process, for the core protocol's scenarios (feature `core-test-support`): a test says what they
//! print and when they end, and they print back what is typed.

use std::sync::{Arc, Weak};

use portable_pty::{ChildKiller, native_pty_system};

use super::pty::{Parts, Pty, Start, size};
use super::{Limits, OpenArgs, Shells};
use crate::Result;
use crate::process::Shell;

struct Echo(Weak<Pty>);

impl std::io::Write for Echo {
    fn write(&mut self, keys: &[u8]) -> std::io::Result<usize> {
        if let Some(pty) = self.0.upgrade() {
            print(&pty, keys);
        }
        Ok(keys.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
struct NoProcess;

impl ChildKiller for NoProcess {
    fn kill(&mut self) -> std::io::Result<()> {
        Ok(())
    }

    fn clone_killer(&self) -> Box<dyn ChildKiller + Send + Sync> {
        Box::new(NoProcess)
    }
}

fn print(pty: &Pty, bytes: &[u8]) {
    pty.state().output.push(bytes);
    pty.changed.send_modify(|n| *n += 1);
}

fn start(start: Start<'_>) -> Result<Arc<Pty>> {
    let pair = native_pty_system()
        .openpty(size(start.cols, start.rows))
        .map_err(|error| error.to_string())?;
    Ok(Arc::new_cyclic(|pty| {
        let parts = Parts {
            master: pair.master,
            writer: Box::new(Echo(pty.clone())),
            killer: Box::new(NoProcess),
            pid: None,
        };
        Pty::new(parts, &start)
    }))
}

impl Shells {
    pub fn played(limits: Limits) -> Shells {
        Shells {
            start,
            ..Shells::new(Shell::sh(), Arc::new(String::new), limits)
        }
    }

    /// Shell `id` of `session`, which printed `output` so far.
    pub fn play(&self, session: &str, id: &str, output: &str) {
        let args = OpenArgs {
            thread_id: Some(session.to_owned()),
            cols: 80,
            rows: 24,
            ..OpenArgs::default()
        };
        let (made, pty) = self.opened(std::env::temp_dir(), &args).expect("a shell");
        print(&pty, output.as_bytes());
        let mut open = self.open.lock().expect("the shells");
        open.remove(&made);
        open.insert(id.to_owned(), pty);
    }

    pub fn has(&self, id: &str) -> bool {
        self.get(id).is_ok()
    }

    pub fn prints(&self, id: &str, bytes: &[u8]) {
        print(&self.get(id).expect("a shell"), bytes);
    }

    pub fn exits(&self, id: &str, code: u32) {
        let pty = self.get(id).expect("a shell");
        {
            let mut state = pty.state();
            state.exited = true;
            state.ended_at = Some(crate::now_ms());
            state.exit_code = Some(code);
        }
        pty.changed.send_modify(|n| *n += 1);
    }
}
