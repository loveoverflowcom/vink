//! Which item takes focus next in a widget with one tab stop (menu, tabs). Pure index arithmetic.

use unicode_normalization::UnicodeNormalization;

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

/// The item a typed letter asks for: the next label that starts with it, going around. Tone
/// marks, case and the bar of “đ” make no difference. `None` for a key that is not one letter.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) fn by_letter(
    labels: impl Iterator<Item = String>,
    key: &str,
    current: Option<usize>,
) -> Option<usize> {
    let mut typed = key.chars();
    let (Some(letter), None) = (typed.next().filter(|c| c.is_alphanumeric()), typed.next()) else {
        return None;
    };
    let letter = plain(letter);
    let hits: Vec<usize> = labels
        .enumerate()
        .filter(|(_, label)| label.trim_start().chars().next().map(plain) == Some(letter))
        .map(|(at, _)| at)
        .collect();
    hits.iter()
        .copied()
        .find(|at| current.is_none_or(|current| *at > current))
        .or_else(|| hits.first().copied())
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
fn plain(letter: char) -> char {
    match UnicodeNormalization::nfd(std::iter::once(letter)).next() {
        Some('đ' | 'Đ') => 'd',
        Some(base) => base.to_lowercase().next().unwrap_or(base),
        None => letter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_goes_around_the_labels_that_start_with_it() {
        let to = |key: &str, current| {
            let labels = ["Mọi hành động", "Duyệt", "Ẩn", "Đổi chế độ", "Dừng"];
            by_letter(labels.into_iter().map(str::to_owned), key, current)
        };
        assert_eq!(to("d", None), Some(1));
        assert_eq!(to("D", Some(1)), Some(3), "đ counts as d");
        assert_eq!(to("đ", Some(4)), Some(1), "around to the first");
        assert_eq!(to("a", Some(3)), Some(2), "a tone mark is no other letter");
        for key in ["x", "Enter", " ", ""] {
            assert_eq!(to(key, Some(0)), None, "{key:?}");
        }
    }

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
