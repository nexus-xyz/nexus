//! What a cloud machine's delete does before it deletes ([`super::Cloud::delete`]): the check for commits that are on
//! no remote. The check never wakes the machine. A machine that does not run now, or does not answer in time, is not
//! checked: the person confirms instead, so a machine that cannot be reached can always be deleted.

use std::time::Duration;

use nexus_desktop_core::settings::CloudState;

/// How long the check may take on a running machine before the person is asked instead.
pub(super) const CHECK_WAIT: Duration = Duration::from_secs(20);

/// How a delete went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deleted {
    /// The machine is deleted.
    Gone,
    /// Nothing was deleted: these worktrees hold commits that are on no remote.
    Unpushed(Vec<String>),
    /// Nothing was deleted: the machine could not be checked. A forced delete goes through.
    Unchecked(Unchecked),
}

/// Why a machine was not checked for commits on no remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unchecked {
    /// It does not run now (asleep, stopped or not connected), and a delete does not wake it.
    NotRunning,
    /// It runs, but the check failed or took longer than [`CHECK_WAIT`].
    NoAnswer,
}

/// What a delete does first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CheckBy {
    /// Delete at once: forced, or the machine never ran, so it holds no work.
    Skip,
    /// Ask the running machine.
    Ask,
    /// Ask the person: the machine does not run.
    Confirm,
}

/// What a delete of a machine in `state` does first, when it is `forced` and its relay is `reached` now.
pub(super) fn check_by(state: CloudState, forced: bool, reached: bool) -> CheckBy {
    let never_ran = matches!(
        state,
        CloudState::Gone | CloudState::Failed | CloudState::Queued | CloudState::Creating
    );
    match (forced || never_ran, reached) {
        (true, _) => CheckBy::Skip,
        (false, true) => CheckBy::Ask,
        (false, false) => CheckBy::Confirm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_that_does_not_run_is_never_woken_to_be_checked() {
        assert_eq!(check_by(CloudState::Sleeping, false, false), CheckBy::Confirm);
        assert_eq!(check_by(CloudState::Ready, false, false), CheckBy::Confirm);
    }

    #[test]
    fn a_running_machine_is_checked() {
        assert_eq!(check_by(CloudState::Ready, false, true), CheckBy::Ask);
    }

    #[test]
    fn a_forced_delete_or_a_machine_that_never_ran_skips_the_check() {
        assert_eq!(check_by(CloudState::Sleeping, true, false), CheckBy::Skip);
        assert_eq!(check_by(CloudState::Queued, false, false), CheckBy::Skip);
    }
}
