//! Writing prompt catalogue and per-visit rotation for Bàn viết.

#[cfg_attr(not(any(test, feature = "browser")), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptGroup {
    /// Thường nhật và quan sát (40%).
    Daily,
    /// Tâm tư và cảm xúc (20%).
    Feeling,
    /// Ý tưởng và sáng tác (20%).
    Creative,
    /// Suy ngẫm và câu hỏi (20%).
    Reflection,
}

#[cfg_attr(not(any(test, feature = "browser")), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PromptEntry {
    group: PromptGroup,
    text: &'static str,
    short: bool,
}

const PROMPTS: [PromptEntry; 20] = [
    // Nhóm 0 — Thường nhật và quan sát (40%)
    PromptEntry {
        group: PromptGroup::Daily,
        text: "Hôm nay bạn muốn ghi lại điều gì?",
        short: false,
    },
    PromptEntry {
        group: PromptGroup::Daily,
        text: "Có điều gì vừa khiến bạn dừng lại?",
        short: false,
    },
    PromptEntry {
        group: PromptGroup::Daily,
        text: "Một điều nhỏ bạn muốn nhớ…",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Daily,
        text: "Có gì đáng nhớ trong ngày hôm nay?",
        short: false,
    },
    PromptEntry {
        group: PromptGroup::Daily,
        text: "Một ý nghĩ vừa thoáng qua…",
        short: true,
    },
    // Nhóm 1 — Tâm tư và cảm xúc (20%)
    PromptEntry {
        group: PromptGroup::Feeling,
        text: "Lúc này, bạn muốn viết gì?",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Feeling,
        text: "Một vài dòng cho riêng mình…",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Feeling,
        text: "Có điều gì bạn vẫn nghĩ đến?",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Feeling,
        text: "Hôm nay của bạn thế nào?",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Feeling,
        text: "Một cảm xúc bạn muốn giữ lại…",
        short: true,
    },
    // Nhóm 2 — Ý tưởng và sáng tác (20%)
    PromptEntry {
        group: PromptGroup::Creative,
        text: "Có câu chuyện nào đang chờ bạn viết?",
        short: false,
    },
    PromptEntry {
        group: PromptGroup::Creative,
        text: "Một câu thơ vừa chợt đến…",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Creative,
        text: "Bắt đầu một trang viết mới…",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Creative,
        text: "Một nhân vật, một nơi chốn, một câu chuyện…",
        short: false,
    },
    PromptEntry {
        group: PromptGroup::Creative,
        text: "Ghi lại một ý tưởng vừa nảy ra…",
        short: true,
    },
    // Nhóm 3 — Suy ngẫm và câu hỏi (20%)
    PromptEntry {
        group: PromptGroup::Reflection,
        text: "Có điều gì khiến bạn tò mò?",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Reflection,
        text: "Một câu hỏi bạn vẫn mang theo…",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Reflection,
        text: "Bạn đang nghĩ gì về thế giới quanh mình?",
        short: false,
    },
    PromptEntry {
        group: PromptGroup::Reflection,
        text: "Có điều gì bạn muốn kể lại?",
        short: true,
    },
    PromptEntry {
        group: PromptGroup::Reflection,
        text: "Một góc nhìn bạn muốn viết ra…",
        short: true,
    },
];

#[cfg(feature = "browser")]
const LAST_PROMPT_STORAGE_KEY: &str = "vink.desk.last_prompt";

#[cfg(any(test, feature = "browser"))]
fn group_for_roll(roll_group: u8) -> PromptGroup {
    match roll_group % 100 {
        0..=39 => PromptGroup::Daily,
        40..=59 => PromptGroup::Feeling,
        60..=79 => PromptGroup::Creative,
        _ => PromptGroup::Reflection,
    }
}

/// Picks the prompt for a visit to Bàn viết.
///
/// The first visit (`last.is_none()`) always shows the opening prompt; later visits weight groups
/// 40/20/20/20, never repeat `last`, and prefer shorter lines on narrow viewports.
#[cfg(any(test, feature = "browser"))]
pub(super) fn pick_prompt(
    last: Option<usize>,
    narrow: bool,
    roll_group: u8,
    roll_item: usize,
) -> (usize, &'static str) {
    let Some(prev) = last.filter(|idx| *idx < PROMPTS.len()) else {
        return (0, PROMPTS[0].text);
    };
    let target_group = group_for_roll(roll_group);
    let mut candidates: Vec<usize> = PROMPTS
        .iter()
        .enumerate()
        .filter(|(idx, entry)| {
            *idx != prev && entry.group == target_group && (!narrow || entry.short)
        })
        .map(|(idx, _)| idx)
        .collect();
    if candidates.is_empty() {
        candidates = PROMPTS
            .iter()
            .enumerate()
            .filter(|(idx, entry)| *idx != prev && (!narrow || entry.short))
            .map(|(idx, _)| idx)
            .collect();
    }
    if candidates.is_empty() {
        candidates = (0..PROMPTS.len()).filter(|idx| *idx != prev).collect();
    }
    let chosen = candidates[roll_item % candidates.len()];
    (chosen, PROMPTS[chosen].text)
}

/// Chooses one prompt when Bàn viết mounts and stores only its catalogue index for the next visit.
pub(super) fn select_for_visit() -> &'static str {
    #[cfg(feature = "browser")]
    {
        let storage = leptos::prelude::window().local_storage().ok().flatten();
        let last = storage
            .as_ref()
            .and_then(|s| s.get_item(LAST_PROMPT_STORAGE_KEY).ok().flatten())
            .and_then(|raw| raw.parse::<usize>().ok())
            .filter(|idx| *idx < PROMPTS.len());
        let narrow = leptos::prelude::window()
            .inner_width()
            .ok()
            .and_then(|w| w.as_f64())
            .is_some_and(|w| w < 520.0);
        let roll_group = ((js_sys::Math::random() * 100.0).floor() as u8).min(99);
        let roll_item = (js_sys::Math::random() * 1024.0).floor() as usize;
        let (chosen, text) = pick_prompt(last, narrow, roll_group, roll_item);
        if let Some(storage) = storage {
            let _ = storage.set_item(LAST_PROMPT_STORAGE_KEY, &chosen.to_string());
        }
        text
    }
    #[cfg(not(feature = "browser"))]
    {
        PROMPTS[0].text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalogue_has_twenty_unique_non_empty_prompts() {
        assert_eq!(PROMPTS.len(), 20);
        let mut seen = HashSet::new();
        for entry in PROMPTS {
            assert!(!entry.text.trim().is_empty());
            assert!(seen.insert(entry.text), "duplicate prompt: {}", entry.text);
        }
    }

    #[test]
    fn first_visit_always_uses_opening_prompt() {
        for narrow in [false, true] {
            for roll_group in 0..100 {
                for roll_item in 0..5 {
                    let (idx, text) = pick_prompt(None, narrow, roll_group, roll_item);
                    assert_eq!(idx, 0);
                    assert_eq!(text, "Hôm nay bạn muốn ghi lại điều gì?");
                }
            }
        }
    }

    #[test]
    fn subsequent_visits_never_repeat_previous_prompt() {
        for prev in 0..PROMPTS.len() {
            for narrow in [false, true] {
                for roll_group in 0..100 {
                    for roll_item in 0..6 {
                        let (idx, text) = pick_prompt(Some(prev), narrow, roll_group, roll_item);
                        assert_ne!(idx, prev, "repeated {prev} at narrow={narrow}");
                        assert_eq!(text, PROMPTS[idx].text);
                    }
                }
            }
        }
    }

    #[test]
    fn group_weights_match_forty_twenty_twenty_twenty() {
        let mut counts = [0_usize; 4];
        for roll in 0..100_u8 {
            match group_for_roll(roll) {
                PromptGroup::Daily => counts[0] += 1,
                PromptGroup::Feeling => counts[1] += 1,
                PromptGroup::Creative => counts[2] += 1,
                PromptGroup::Reflection => counts[3] += 1,
            }
        }
        assert_eq!(counts, [40, 20, 20, 20]);
    }

    #[test]
    fn narrow_viewports_select_only_short_prompts_after_first_visit() {
        for prev in 0..PROMPTS.len() {
            for roll_group in 0..100 {
                for roll_item in 0..6 {
                    let (idx, text) = pick_prompt(Some(prev), true, roll_group, roll_item);
                    assert!(
                        PROMPTS[idx].short,
                        "expected short prompt at narrow viewport, got #{idx}: {text}"
                    );
                    assert_ne!(idx, 13, "long prompt #14 must not be selected on narrow");
                    assert_ne!(idx, 17, "long prompt #18 must not be selected on narrow");
                }
            }
        }
    }
}
