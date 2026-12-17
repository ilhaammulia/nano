//! Navigation stack: a Vec<View> where the last element is the current screen.
//! B pops one level, Guide clears to Home. Each screen remembers its own focus
//! position so returning to it puts focus back where it was.

use crate::ui::View;

/// A stack of views. `last()` is the screen currently on screen.
#[derive(Clone, Default, Debug)]
pub struct NavStack {
    stack: Vec<View>,
}

impl NavStack {
    /// Empty stack: nothing shown yet.
    pub fn new() -> Self {
        Self { stack: Vec::new() }
    }

    /// Push a new screen on top. Returns the previous top (if any) so callers
    /// can save per-screen state before leaving.
    pub fn push(&mut self, view: View) -> Option<View> {
        let prev = self.stack.last().cloned();
        self.stack.push(view);
        prev
    }

    /// Pop the top screen. Returns the view that was removed, or None if the
    /// stack is empty. Never pops the last view — callers should handle that
    /// by staying on Home instead.
    pub fn pop(&mut self) -> Option<View> {
        if self.stack.len() > 1 {
            self.stack.pop()
        } else {
            None
        }
    }

    /// Clear everything and go to Home.
    pub fn clear_to_home(&mut self) {
        self.stack.clear();
        self.stack.push(View::Home);
    }

    /// Replace the top screen with a new one (no history entry).
    pub fn replace_top(&mut self, view: View) {
        if let Some(top) = self.stack.last_mut() {
            *top = view;
        } else {
            self.stack.push(view);
        }
    }

    /// The currently visible screen.
    pub fn current(&self) -> Option<&View> {
        self.stack.last()
    }

    /// All views in the stack, bottom first.
    pub fn as_slice(&self) -> &[View] {
        &self.stack
    }

    /// Number of screens in the stack.
    pub fn len(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }
}

impl From<View> for NavStack {
    fn from(view: View) -> Self {
        Self {
            stack: vec![view],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_and_pop() {
        let mut nav = NavStack::from(View::Home);
        assert_eq!(nav.current(), Some(&View::Home));

        nav.push(View::Settings);
        assert_eq!(nav.current(), Some(&View::Settings));

        let popped = nav.pop();
        assert_eq!(popped, Some(View::Settings));
        assert_eq!(nav.current(), Some(&View::Home));
    }

    #[test]
    fn never_pops_last() {
        let mut nav = NavStack::from(View::Home);
        assert_eq!(nav.pop(), None);
        assert_eq!(nav.current(), Some(&View::Home));
    }

    #[test]
    fn clear_to_home() {
        let mut nav = NavStack::from(View::Home);
        nav.push(View::Settings);
        nav.push(View::Emulators);
        nav.clear_to_home();
        assert_eq!(nav.len(), 1);
        assert_eq!(nav.current(), Some(&View::Home));
    }

    #[test]
    fn replace_top() {
        let mut nav = NavStack::from(View::Home);
        nav.push(View::Settings);
        nav.replace_top(View::Emulators);
        assert_eq!(nav.current(), Some(&View::Emulators));
        assert_eq!(nav.len(), 2);
    }
}
