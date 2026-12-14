//! These observers never swallow an input. They only invalidate our own
//! saved coordinates when a click or close/inventory command may change the
//! game UI. No event or coordinate is retained or sent elsewhere.
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering::Relaxed};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB},
        WindowsAndMessaging::*,
    },
};

#[derive(Default)]
struct Gate {
    game: AtomicIsize,
    generation: AtomicUsize,
}
impl Gate {
    fn begin(&self, game: isize) -> usize {
        let ticket = self.generation.fetch_add(1, Relaxed).wrapping_add(1);
        self.game.store(game, Relaxed);
        ticket
    }
    fn current(&self, game: isize, ticket: usize) -> bool {
        game != 0 && self.game.load(Relaxed) == game && self.generation.load(Relaxed) == ticket
    }
    fn dismiss(&self, game: isize) -> Option<usize> {
        if game == 0
            || self
                .game
                .compare_exchange(game, 0, Relaxed, Relaxed)
                .is_err()
        {
            return None;
        }
        Some(self.generation.load(Relaxed))
    }
    fn retire(&self, game: isize, ticket: usize) {
        if self.current(game, ticket) {
            let _ = self.dismiss(game);
        }
    }
}

// Runs on the GUI thread: low-level observers are called for this same thread
// by Windows, as are the queued result handlers. Workers don't mutate it.
static GATE: Gate = Gate {
    game: AtomicIsize::new(0),
    generation: AtomicUsize::new(0),
};

pub fn begin(game: HWND) -> usize {
    GATE.begin(game as isize)
}
pub fn current(game: HWND, ticket: usize) -> bool {
    GATE.current(game as isize, ticket)
}
pub fn dismiss(game: HWND) -> Option<usize> {
    GATE.dismiss(game as isize)
}
pub fn retire(game: HWND, ticket: usize) {
    GATE.retire(game as isize, ticket);
}

pub fn click(msg: u32) -> bool {
    matches!(
        msg,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
    )
}
pub fn key(vk: u16, flags: isize) -> bool {
    flags == 0 && (matches!(vk, VK_ESCAPE | VK_TAB | VK_RETURN | VK_SPACE) || vk == b'I' as u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_result_and_reprice_cannot_revive_a_closed_board() {
        let g = Gate::default();
        let a = g.begin(10);
        assert!(g.current(10, a));
        assert_eq!(g.dismiss(11), None);
        assert_eq!(g.dismiss(10), Some(a));
        assert!(!g.current(10, a));
        let b = g.begin(10);
        assert!(!g.current(10, a));
        g.retire(10, a);
        assert!(g.current(10, b));
        g.retire(10, b);
        assert!(!g.current(10, b));
    }

    #[test]
    fn observed_close_inputs_are_deliberate_and_no_movement_sample() {
        assert!(click(WM_LBUTTONDOWN));
        assert!(click(WM_RBUTTONDOWN));
        assert!(!click(WM_MOUSEMOVE));
        assert!(!click(WM_LBUTTONUP));
        assert!(key(VK_ESCAPE, 0));
        assert!(key(b'I' as u16, 0));
        assert!(!key(b'F' as u16, 1));
        assert!(!key(b'I' as u16, 2));
    }
}
