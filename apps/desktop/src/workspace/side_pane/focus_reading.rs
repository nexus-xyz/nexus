//! Focus reading (PDF reader): a PDF in the Workbench's Files alone under the window's title bar. It maximizes the
//! Workbench and hides the sidebar, the Workbench's tabs and the Files header; leaving puts back what it changed, as
//! it was. The sidebar's hiding is never saved: the next launch opens it as the person last left it.

/// What focus reading changes of the window's layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    pub(super) sidebar_open: bool,
    pub(super) maximized: bool,
}

/// Focus reading while it is on: the layout it found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FocusReading {
    before: Layout,
}

impl FocusReading {
    /// Take `layout` into focus reading: the sidebar shut and the Workbench maximized.
    pub(super) fn enter(layout: &mut Layout) -> FocusReading {
        let before = *layout;
        *layout = Layout {
            sidebar_open: false,
            maximized: true,
        };
        FocusReading { before }
    }

    /// Whether `layout` is still focus reading's: a sidebar shown or a Workbench put back ends it.
    pub(super) fn holds(layout: Layout) -> bool {
        !layout.sidebar_open && layout.maximized
    }

    /// Put back what focus reading changed of `layout`, where it is still as focus reading left it: a sidebar the
    /// person showed meanwhile stays shown, a Workbench they put back stays back.
    pub(super) fn leave(self, layout: &mut Layout) {
        if !layout.sidebar_open {
            layout.sidebar_open = self.before.sidebar_open;
        }
        if layout.maximized {
            layout.maximized = self.before.maximized;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FocusReading, Layout};
    use core::prelude::v1::test;

    #[test]
    fn focus_reading_puts_back_the_sidebar_and_the_workbench_as_it_found_them() {
        for sidebar_open in [true, false] {
            for maximized in [true, false] {
                let found = Layout {
                    sidebar_open,
                    maximized,
                };
                let mut layout = found;
                let focus = FocusReading::enter(&mut layout);
                assert!(!layout.sidebar_open && layout.maximized, "{found:?}");
                assert!(FocusReading::holds(layout));
                focus.leave(&mut layout);
                assert_eq!(layout, found);
            }
        }
    }

    #[test]
    fn what_the_person_changed_during_focus_reading_stays_as_they_left_it() {
        let found = Layout {
            sidebar_open: false,
            maximized: false,
        };
        let mut layout = found;
        let focus = FocusReading::enter(&mut layout);
        // ⌘B shows the sidebar: that ends focus reading, and the sidebar stays shown.
        layout.sidebar_open = true;
        assert!(!FocusReading::holds(layout));
        focus.leave(&mut layout);
        assert_eq!(
            layout,
            Layout {
                sidebar_open: true,
                maximized: false
            }
        );
        // From an open sidebar and a maximized Workbench, ⇧⌘↩ puts the Workbench back: it stays back, and the sidebar
        // returns.
        let mut layout = Layout {
            sidebar_open: true,
            maximized: true,
        };
        let focus = FocusReading::enter(&mut layout);
        layout.maximized = false;
        assert!(!FocusReading::holds(layout));
        focus.leave(&mut layout);
        assert_eq!(
            layout,
            Layout {
                sidebar_open: true,
                maximized: false
            }
        );
    }
}
