use super::{read, rel};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::path::{Path, PathBuf};

const AREAS: [&str; 7] = [
    "apps/vink-admin-web",
    "apps/vink-mobile",
    "apps/vink-preview",
    "apps/vink-web",
    "packages",
    "services/vink-app",
    "xtask",
];
const HEADINGS: [&str; 4] = [
    "## Entry points",
    "## Authoritative contracts",
    "## Do not hand-edit & boundaries",
    "## Fastest local verify",
];

pub(super) fn check(root: &Path, files: &[PathBuf], problems: &mut Vec<String>) {
    for area in std::iter::once("").chain(AREAS) {
        for name in ["AGENTS.md", "CLAUDE.md", "GEMINI.md"] {
            let path = root.join(area).join(name);
            if !path.is_file() {
                problems.push(format!("{}: missing instruction file", rel(root, &path)));
            }
        }
    }
    for file in files {
        let name = file.file_name().and_then(|name| name.to_str());
        if !matches!(name, Some("AGENTS.md" | "CLAUDE.md" | "GEMINI.md")) {
            continue;
        }
        let path = rel(root, file);
        let Some(text) = read(file) else {
            problems.push(format!("{path}: unreadable instruction file"));
            continue;
        };
        if path == "AGENTS.md" {
            if text.len() >= 24_000 {
                problems.push(format!(
                    "{path}: must stay below 24000 bytes for Antigravity"
                ));
            }
            check_routes(&text, problems);
        } else if name == Some("AGENTS.md") {
            if !AREAS
                .iter()
                .any(|area| file.parent() == Some(&root.join(area)))
            {
                problems.push(format!("{path}: unexpected local guide"));
            }
            if text.lines().count() > 35 {
                problems.push(format!("{path}: exceeds 35 lines"));
            }
            let headings: Vec<_> = Parser::new(&text)
                .into_offset_iter()
                .filter(|(event, _)| matches!(event, Event::Start(Tag::Heading { .. })))
                .map(|(_, span)| text[span].trim())
                .collect();
            if headings != HEADINGS {
                problems.push(format!(
                    "{path}: expected headings {HEADINGS:?}, found {headings:?}"
                ));
            }
        } else {
            if text.lines().count() > 15 {
                problems.push(format!("{path}: pointer exceeds 15 lines"));
            }
            let has_import = Parser::new(&text).into_offset_iter().any(|(event, span)| {
                matches!(event, Event::Start(Tag::Paragraph))
                    && text[span].lines().any(|line| line.trim() == "@AGENTS.md")
            });
            if !has_import || !file.with_file_name("AGENTS.md").is_file() {
                problems.push(format!(
                    "{path}: must import a sibling AGENTS.md with @AGENTS.md"
                ));
            }
        }
    }
}

fn check_routes(text: &str, problems: &mut Vec<String>) {
    let mut in_section = false;
    let mut tables = 0;
    let mut in_row = false;
    let mut targets = Vec::new();
    let mut row = Vec::new();
    for (event, span) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { .. }) => {
                in_section = text[span].trim() == "## Local instructions"
            }
            Event::Start(Tag::Table(_)) if in_section => tables += 1,
            Event::Start(Tag::TableRow) if in_section => in_row = true,
            Event::Start(Tag::Link { dest_url, .. }) if in_row => row.push(dest_url.into_string()),
            Event::End(TagEnd::TableRow) if in_section => {
                if row.len() != 1 {
                    problems.push("AGENTS.md: each routing row needs one local guide link".into());
                }
                targets.append(&mut row);
                in_row = false;
            }
            _ => {}
        }
    }
    targets.sort();
    let expected = AREAS.map(|area| format!("{area}/AGENTS.md"));
    if tables != 1 || targets != expected {
        problems.push(format!(
            "AGENTS.md: expected routing table {expected:?}, found {targets:?}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::markdown;
    use std::fs;

    const WEB: &str = "apps/vink-web/AGENTS.md";
    const GUIDE: &str = "## Entry points\n\n## Authoritative contracts\n\n## Do not hand-edit & boundaries\n\n## Fastest local verify\n";
    const TABLE: &str = "## Local instructions\n\n| Area | Guide |\n| --- | --- |\n";

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut table = TABLE.to_owned();
        for area in AREAS {
            fs::create_dir_all(root.join(area)).unwrap();
            fs::write(root.join(area).join("AGENTS.md"), GUIDE).unwrap();
            table.push_str(&format!("| {area} | [Guide]({area}/AGENTS.md) |\n"));
        }
        fs::write(root.join("AGENTS.md"), table).unwrap();
        for area in std::iter::once("").chain(AREAS) {
            for name in ["CLAUDE.md", "GEMINI.md"] {
                fs::write(root.join(area).join(name), "@AGENTS.md\n").unwrap();
            }
        }
        dir
    }

    fn problems(root: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        let files = markdown::files(root);
        check(root, &files, &mut problems);
        markdown::links(root, &files, &mut problems);
        problems
    }

    fn rejects(root: &Path, expected: &str) {
        let found = problems(root);
        assert!(
            found.iter().any(|p| p.contains(expected)),
            "expected {expected:?} in {found:?}"
        );
    }

    #[test]
    fn guides_and_pointers_allow_their_line_limits() {
        let dir = fixture();
        let root = dir.path();
        let guide = format!("{GUIDE}{}", "\n".repeat(35 - GUIDE.lines().count()));
        fs::write(root.join(WEB), &guide).unwrap();
        fs::write(
            root.join("GEMINI.md"),
            format!("@AGENTS.md{}", "\n".repeat(15)),
        )
        .unwrap();
        assert_eq!(problems(root), Vec::<String>::new());
    }

    #[test]
    fn local_guides_reject_length_headings_and_unchecked_paths() {
        for (guide, expected) in [
            (
                format!("{GUIDE}{}", "\n".repeat(36 - GUIDE.lines().count())),
                "exceeds 35 lines",
            ),
            (
                GUIDE.replace("## Entry points", "```\n## Entry points\n```"),
                "expected headings",
            ),
            (format!("{GUIDE}\n## Extra"), "expected headings"),
            (
                format!("{GUIDE}\n[missing](src/missing.rs)"),
                "broken link `src/missing.rs`",
            ),
            (
                format!("{GUIDE}\n`src/missing.rs`"),
                "use a relative Markdown link",
            ),
            (
                format!("{GUIDE}\n`docs/development/old.md`"),
                "retired instruction path",
            ),
        ] {
            let dir = fixture();
            fs::write(dir.path().join(WEB), guide).unwrap();
            rejects(dir.path(), expected);
        }
    }

    #[test]
    fn required_files_and_the_root_size_are_checked() {
        for file in [WEB, "xtask/CLAUDE.md", "GEMINI.md", "AGENTS.md"] {
            let dir = fixture();
            fs::remove_file(dir.path().join(file)).unwrap();
            rejects(dir.path(), &format!("{file}: missing instruction file"));
        }
        let dir = fixture();
        fs::write(dir.path().join(WEB), [0xff]).unwrap();
        rejects(dir.path(), "unreadable instruction file");
        fs::write(dir.path().join("AGENTS.md"), "é".repeat(12_000)).unwrap();
        rejects(dir.path(), "below 24000 bytes");
    }

    #[test]
    fn checks_imports_even_in_pointers_outside_the_six_areas() {
        for (file, text, expected) in [
            ("GEMINI.md", "see AGENTS.md".into(), "must import"),
            (
                "xtask/CLAUDE.md",
                "```\n@AGENTS.md\n```".into(),
                "must import",
            ),
            (
                "xtask/CLAUDE.md",
                format!("@AGENTS.md{}", "\n".repeat(16)),
                "exceeds 15 lines",
            ),
            ("other/CLAUDE.md", "@AGENTS.md".into(), "must import"),
            (
                "xtask/GEMINI.md",
                "@AGENTS.md\n`prd/old.md`".into(),
                "retired instruction path",
            ),
        ] {
            let dir = fixture();
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
            rejects(dir.path(), expected);
        }
    }

    #[test]
    fn routes_require_one_row_per_local_guide_in_the_table() {
        let dir = fixture();
        let root = dir.path();
        let index = root.join("AGENTS.md");
        let table = fs::read_to_string(&index).unwrap();
        let row = table.lines().last().unwrap();
        for (text, expected) in [
            (
                table.replace(row, "\n[Outside](xtask/AGENTS.md)"),
                "expected routing table",
            ),
            (format!("{table}{row}\n"), "expected routing table"),
            (
                format!("{table}| other | [root](AGENTS.md) |"),
                "expected routing table",
            ),
            (format!("{table}| other | no link |"), "each routing row"),
        ] {
            fs::write(&index, text).unwrap();
            rejects(root, expected);
        }
        fs::create_dir(root.join("other")).unwrap();
        fs::write(root.join("other/AGENTS.md"), GUIDE).unwrap();
        fs::write(
            index,
            format!("{table}| Other | [Other](other/AGENTS.md) |"),
        )
        .unwrap();
        rejects(root, "other/AGENTS.md: unexpected local guide");
    }
}
