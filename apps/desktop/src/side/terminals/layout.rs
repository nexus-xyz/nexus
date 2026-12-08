//! How many terminals a set holds and which way a split lays its shells. Plain rules, so they test without a window.

/// Terminals in one session's set: the Workbench's terminal limit. Past it New terminal is disabled; a command run in a
/// terminal of its own (Run on a code block, a setup fix) still opens, since the person asked for that one.
pub const MAX_TERMINALS: usize = 10;

/// What New terminal says while the set is full.
pub const FULL: &str = "At most 10 terminals per session. Close one to open another.";

/// Which way a terminal lays its shells. A split along the other axis turns all of them, since a terminal lays its
/// shells along one axis.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    /// Side by side, as columns.
    #[default]
    Side,
    /// Stacked, as rows.
    Stacked,
}

impl SplitAxis {
    /// The split button's name.
    pub fn label(self) -> &'static str {
        match self {
            SplitAxis::Side => "Split right",
            SplitAxis::Stacked => "Split down",
        }
    }

    /// The fewest cells a shell keeps beside a dragged divider: columns side by side, lines stacked.
    pub fn least_cells(self) -> f32 {
        match self {
            SplitAxis::Side => 20.,
            SplitAxis::Stacked => 4.,
        }
    }
}

/// Whether a set of `terminals` has room for another.
pub fn has_room(terminals: usize) -> bool {
    terminals < MAX_TERMINALS
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn a_set_holds_ten_terminals() {
        assert!(has_room(0));
        assert!(has_room(MAX_TERMINALS - 1));
        assert!(!has_room(MAX_TERMINALS));
        assert!(
            !has_room(MAX_TERMINALS + 1),
            "commands run past the cap keep New terminal off"
        );
        assert!(FULL.contains(&MAX_TERMINALS.to_string()));
    }

    #[test]
    fn a_shell_keeps_twenty_columns_or_four_lines() {
        assert_eq!(SplitAxis::default(), SplitAxis::Side);
        assert_eq!(SplitAxis::Side.least_cells(), 20.);
        assert_eq!(SplitAxis::Stacked.least_cells(), 4.);
    }
}
