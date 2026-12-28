//! Which item takes focus next in a widget with one tab stop (menu, tabs). Pure index arithmetic.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Next,
    Previous,
    First,
    Last,
}

impl Step {
    /// The movement a key requests in a vertical list.
    pub(crate) fn vertical(key: &str) -> Option<Self> {
        match key {
            "ArrowDown" => Some(Self::Next),
            "ArrowUp" => Some(Self::Previous),
            "Home" | "PageUp" => Some(Self::First),
            "End" | "PageDown" => Some(Self::Last),
            _ => None,
        }
    }

    /// The movement a key requests in a horizontal row. PageUp and PageDown keep scrolling.
    pub(crate) fn horizontal(key: &str) -> Option<Self> {
        match key {
            "ArrowRight" => Some(Self::Next),
            "ArrowLeft" => Some(Self::Previous),
            "Home" => Some(Self::First),
            "End" => Some(Self::Last),
            _ => None,
        }
    }

    /// The index to focus among `len` items, from the current one (none when focus is
    /// elsewhere). Next and Previous wrap around.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
    pub(crate) fn target(self, len: usize, current: Option<usize>) -> Option<usize> {
        let last = len.checked_sub(1)?;
        Some(match (self, current) {
            (Self::First, _) | (Self::Next, None) => 0,
            (Self::Last, _) | (Self::Previous, None) => last,
            (Self::Next, Some(at)) if at >= last => 0,
            (Self::Next, Some(at)) => at + 1,
            (Self::Previous, Some(0)) => last,
            (Self::Previous, Some(at)) => (at - 1).min(last),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_wraps_and_starts_from_the_requested_edge() {
        assert_eq!(Step::Next.target(3, None), Some(0));
        assert_eq!(Step::Previous.target(3, None), Some(2));
        assert_eq!(Step::Next.target(3, Some(2)), Some(0));
        assert_eq!(Step::Previous.target(3, Some(0)), Some(2));
        assert_eq!(Step::Next.target(3, Some(0)), Some(1));
        assert_eq!(Step::First.target(3, Some(1)), Some(0));
        assert_eq!(Step::Last.target(3, Some(1)), Some(2));
        assert_eq!(Step::Next.target(0, None), None);
    }

    #[test]
    fn each_axis_answers_only_its_own_keys() {
        assert_eq!(Step::vertical("ArrowDown"), Some(Step::Next));
        assert_eq!(Step::vertical("ArrowRight"), None);
        assert_eq!(Step::horizontal("ArrowLeft"), Some(Step::Previous));
        assert_eq!(Step::horizontal("PageDown"), None);
        for key in ["Enter", "Tab", "a"] {
            assert_eq!((Step::vertical(key), Step::horizontal(key)), (None, None));
        }
    }
}
