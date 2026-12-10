//! Keep authority labels inside the vocabulary of the four status dimensions
//! (`docs/README.md#bốn-chiều-trạng-thái`). A home-made `*_CONFIRMED` label reads as a
//! decision that the registry never recorded (`OWNER_CONFIRMED` in Collections R3.2 and R4).

use super::{read, rel};
use std::path::{Path, PathBuf};

/// The only `*_CONFIRMED` labels a document may use. `PRODUCT_CONFIRMED` is a registry status;
/// the two `*_DIRECTION_CONFIRMED` labels record an owner's direction in a brief, beside a
/// `PENDING` proposal. `docs/README.md` names all three.
const CONFIRMED_LABELS: [&str; 3] = [
    "PRODUCT_CONFIRMED",
    "PRODUCT_DIRECTION_CONFIRMED",
    "ARCHITECTURE_DIRECTION_CONFIRMED",
];

pub(super) fn check(root: &Path, files: &[PathBuf], problems: &mut Vec<String>) {
    for file in files {
        let Some(text) = read(file) else { continue };
        for (line, label) in unknown_labels(&text) {
            problems.push(format!(
                "{}:{line}: `{label}` is not a status label; use the four status dimensions \
                 (docs/README.md) and record an owner's choice as a PENDING proposal \
                 (`cargo xtask decision propose`)",
                rel(root, file)
            ));
        }
    }
}

/// `(line, label)` for each upper-snake `*_CONFIRMED` token outside [`CONFIRMED_LABELS`].
fn unknown_labels(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let tokens =
            line.split(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'));
        for token in tokens {
            let token = token.trim_matches('_');
            if token.ends_with("_CONFIRMED")
                && token.starts_with(|c: char| c.is_ascii_uppercase())
                && !CONFIRMED_LABELS.contains(&token)
            {
                found.push((index + 1, token));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_home_made_confirmed_labels_and_keeps_the_vocabulary() {
        let text = "CTA OWNER_CONFIRMED · khác DESIGN_PROPOSED\n\
                    Hướng `PRODUCT_DIRECTION_CONFIRMED`, registry `PENDING`.\n\
                    (`USER_CONFIRMED`, Epic #554) và `PRODUCT_CONFIRMED`; ARCHITECTURE_DIRECTION_CONFIRMED.\n\
                    confirmed và Confirmed không phải nhãn; _CONFIRMED đứng một mình cũng không.";
        assert_eq!(
            unknown_labels(text),
            vec![(1, "OWNER_CONFIRMED"), (3, "USER_CONFIRMED")]
        );
        assert!(unknown_labels("Không có nhãn nào ở đây.").is_empty());
    }

    #[test]
    fn the_documentation_map_names_every_allowed_label() {
        let map = include_str!("../../../docs/README.md");
        for label in CONFIRMED_LABELS {
            assert!(
                map.contains(&format!("`{label}`")),
                "{label} is allowed but docs/README.md does not define it"
            );
        }
    }
}
