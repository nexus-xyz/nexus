//! The PDF reader's history of jumps, as a browser's: following a link or going to a page remembers where the view was
//! (a `Spot`, so it holds at any zoom and layout), Back returns there and Forward makes the jump again. Scrolling,
//! zooming and turning pages are not jumps. A new jump after going back forgets the way forward.

use crate::pdf_layout::Spot;

/// Jumps kept: far more than anyone walks back through.
const KEPT: usize = 100;

#[derive(Debug, Default)]
pub struct History {
    back: Vec<Spot>,
    forward: Vec<Spot>,
    /// Whether the way back is offered ("Back to page N"): after a jump or Forward, until Back.
    offer: bool,
}

impl History {
    /// A jump away from `from`.
    pub fn jumped(&mut self, from: Spot) {
        if self.back.len() == KEPT {
            self.back.remove(0);
        }
        self.back.push(from);
        self.forward.clear();
        self.offer = true;
    }

    /// Back from `here`: where to go, if anywhere.
    pub fn back(&mut self, here: Spot) -> Option<Spot> {
        let to = self.back.pop()?;
        self.forward.push(here);
        self.offer = false;
        Some(to)
    }

    /// Forward from `here`: where to go, if anywhere.
    pub fn forward(&mut self, here: Spot) -> Option<Spot> {
        let to = self.forward.pop()?;
        self.back.push(here);
        self.offer = true;
        Some(to)
    }

    /// Where Back goes, while the way back is offered.
    pub fn offered(&self) -> Option<Spot> {
        self.back.last().copied().filter(|_| self.offer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(page: usize) -> Spot {
        Spot { page, down: 0.25 }
    }

    #[test]
    fn back_returns_to_where_the_jump_left_and_forward_makes_it_again() {
        let mut history = History::default();
        assert_eq!(history.back(at(1)), None, "nothing to go back to");
        assert_eq!(history.offered(), None);
        history.jumped(at(3));
        assert_eq!(history.offered(), Some(at(3)), "a jump offers the way back");
        assert_eq!(history.back(at(40)), Some(at(3)));
        assert_eq!(history.offered(), None, "going back hides the offer");
        assert_eq!(history.back(at(3)), None, "back at the origin");
        assert_eq!(history.forward(at(3)), Some(at(40)));
        assert_eq!(history.offered(), Some(at(3)), "forward offers the way back again");
        assert_eq!(history.forward(at(40)), None, "nothing further forward");
    }

    #[test]
    fn a_new_jump_after_going_back_forgets_the_way_forward() {
        let mut history = History::default();
        history.jumped(at(3));
        history.jumped(at(40));
        assert_eq!(history.back(at(90)), Some(at(40)));
        history.jumped(at(41));
        assert_eq!(history.forward(at(7)), None);
        assert_eq!(history.back(at(7)), Some(at(41)));
        assert_eq!(history.back(at(41)), Some(at(3)), "the older jump stays");
    }

    #[test]
    fn only_the_latest_jumps_are_kept() {
        let mut history = History::default();
        for page in 1..=KEPT + 5 {
            history.jumped(at(page));
        }
        let mut walked = 0;
        while history.back(at(0)).is_some() {
            walked += 1;
        }
        assert_eq!(walked, KEPT);
    }
}
