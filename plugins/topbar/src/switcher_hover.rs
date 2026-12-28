//! topbar: when the pointer may take the Alt+Tab selection.
//!
//! Entering a card selects it immediately. A keyboard step suppresses hover on the card
//! currently under the pointer until the pointer leaves it; a card that was already under a
//! still pointer when the grid opened was never entered, so nudging the mouse there does not
//! pick it (#2322).

use super::*;

/// What a mouse move means for the pointer pick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Move {
    /// Same card (or gap) as before: selection stays as it is.
    Same,
    /// Entered a card: select it immediately.
    Pick(usize),
    /// Left a card for a gap.
    Cleared,
}

/// The pointer's path through the grid. `seen` is the card it was last on (also the card
/// that sat under it when the grid was laid out, or when the keyboard stepped).
#[derive(Default)]
pub(super) struct AltHover {
    seen: Option<usize>,
}

impl AltHover {
    /// The grid was laid out again at this pointer card. That card has not been entered:
    /// the pointer has to leave it and enter a card before hover can pick anything.
    pub(super) fn reset(&mut self, under: Option<usize>) {
        self.seen = under;
    }

    pub(super) fn moved(&mut self, hit: Option<usize>) -> Move {
        if hit == self.seen {
            return Move::Same;
        }
        self.seen = hit;
        match hit {
            Some(k) => Move::Pick(k),
            None => Move::Cleared,
        }
    }

    /// The keyboard moved the selection: staying on the same card must not pick it again.
    /// Only leaving the card and entering one can pick anew.
    pub(super) fn cancel(&mut self) {}

    /// The pointer left the grid window.
    pub(super) fn left(&mut self) {
        self.seen = None;
    }
}

thread_local! {
    static ALT_HOVER: RefCell<AltHover> = RefCell::new(AltHover::default());
}

/// Called when the grid is laid out: `under` is the card at the pointer (if any).
pub(super) fn reset(under: Option<usize>) {
    ALT_HOVER.with_borrow_mut(|h| h.reset(under));
}

/// A WM_MOUSEMOVE hit. With hover picking on, entering a new card selects it immediately.
pub(super) unsafe fn moved(sw: HWND, hit: Option<usize>, enabled: bool) {
    let ev = ALT_HOVER.with_borrow_mut(|h| h.moved(hit));
    if let Move::Pick(k) = ev && enabled {
        let old = SW.with_borrow_mut(|(_, i)| std::mem::replace(i, k));
        if old != k {
            invalidate_sw_cards(sw, &[Some(old), Some(k)]);
        }
    }
}

/// A keyboard step on an open switcher: keep the card under the pointer suppressed until left.
pub(super) fn cancel() {
    ALT_HOVER.with_borrow_mut(|h| h.cancel());
}

/// WM_MOUSELEAVE: the pointer is no longer on any card.
pub(super) fn left() {
    ALT_HOVER.with_borrow_mut(|h| h.left());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_already_under_the_pointer_is_not_picked_by_moving_inside_it() {
        let mut h = AltHover::default();
        h.reset(Some(0));
        assert_eq!(h.moved(Some(0)), Move::Same);
        assert_eq!(h.moved(None), Move::Cleared);
        assert_eq!(h.moved(Some(0)), Move::Pick(0));
    }

    #[test]
    fn entering_a_card_picks_it_immediately() {
        let mut h = AltHover::default();
        h.reset(None);
        assert_eq!(h.moved(Some(1)), Move::Pick(1));
        assert_eq!(h.moved(Some(1)), Move::Same);
    }

    #[test]
    fn moving_to_another_card_picks_it_immediately() {
        let mut h = AltHover::default();
        h.reset(None);
        assert_eq!(h.moved(Some(1)), Move::Pick(1));
        assert_eq!(h.moved(Some(2)), Move::Pick(2));
    }

    #[test]
    fn a_gap_clears_and_reentry_picks_immediately() {
        let mut h = AltHover::default();
        h.reset(None);
        assert_eq!(h.moved(Some(1)), Move::Pick(1));
        assert_eq!(h.moved(None), Move::Cleared);
        assert_eq!(h.moved(None), Move::Same);
        assert_eq!(h.moved(Some(1)), Move::Pick(1));
    }

    #[test]
    fn a_keyboard_step_keeps_the_same_card_suppressed_until_left() {
        let mut h = AltHover::default();
        h.reset(None);
        assert_eq!(h.moved(Some(1)), Move::Pick(1));
        h.cancel();
        assert_eq!(h.moved(Some(1)), Move::Same);
        assert_eq!(h.moved(Some(2)), Move::Pick(2));
    }

    #[test]
    fn leaving_the_grid_forgets_the_card_so_reentry_picks_again() {
        let mut h = AltHover::default();
        h.reset(Some(0));
        h.left();
        assert_eq!(h.moved(Some(0)), Move::Pick(0));
    }
}
