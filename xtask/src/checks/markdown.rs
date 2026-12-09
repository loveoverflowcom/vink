use super::{read, rel, retired_documentation_root, skill_sections};
use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

type AnchorCache = BTreeMap<PathBuf, BTreeSet<String>>;

fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            // Keep checking Markdown in other linked directories; stop cyclic traversals.
            let cycle = path.is_symlink()
                && path.canonicalize().is_ok_and(|target| {
                    dir.ancestors()
                        .any(|ancestor| ancestor.canonicalize().as_ref().ok() == Some(&target))
                });
            if !cycle && !matches!(name.as_ref(), ".git" | "target" | "node_modules") {
                markdown_files(&path, out);
            }
        } else if name.ends_with(".md") {
            out.push(path);
        }
    }
}

pub(super) fn files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    markdown_files(root, &mut files);
    files.sort();
    files
}

pub(super) fn links(root: &Path, files: &[PathBuf], problems: &mut Vec<String>) {
    let mut cache = AnchorCache::new();
    for file in files {
        let Some(text) = read(file) else { continue };
        check(root, file, &text, problems, &mut cache);
    }
}

#[cfg(test)]
pub(super) fn check_markdown_links(
    root: &Path,
    file: &Path,
    text: &str,
    problems: &mut Vec<String>,
) {
    check(root, file, text, problems, &mut AnchorCache::new());
}

fn check(
    root: &Path,
    file: &Path,
    text: &str,
    problems: &mut Vec<String>,
    cache: &mut AnchorCache,
) {
    let is_skill = file.file_name().is_some_and(|name| name == "SKILL.md");
    let body = if is_skill && let Ok((_, body)) = skill_sections(text) {
        body
    } else {
        text
    };
    let name = file.file_name().and_then(|name| name.to_str());
    let local_guide = name == Some("AGENTS.md") && file.parent() != Some(root);
    let is_instruction = file.strip_prefix(root).is_ok_and(|path| {
        path.starts_with(".agents/skills")
            || path == Path::new("README.md")
            || matches!(name, Some("AGENTS.md" | "CLAUDE.md" | "GEMINI.md"))
    });
    let header_len = text.len() - body.len();
    for (event, range) in Parser::new_ext(body, Options::ENABLE_TABLES).into_offset_iter() {
        let location = || {
            let offset = header_len + range.start;
            let line = 1 + text[..offset].bytes().filter(|&b| b == b'\n').count();
            format!("{}:{line}", rel(root, file))
        };
        let target = match event {
            Event::Start(Tag::Link {
                link_type: LinkType::Email,
                ..
            }) => continue,
            Event::Start(Tag::Link { dest_url, .. }) => {
                if is_skill && body[range.clone()].starts_with("[$vink-") {
                    problems.push(format!(
                        "{}: use a runtime-neutral skill link label",
                        location()
                    ));
                }
                dest_url
            }
            Event::Start(Tag::Image { dest_url, .. }) => dest_url,
            Event::Code(code)
                if is_instruction
                    && code.contains('/')
                    && (retired_documentation_root(&code)
                        || code.starts_with("docs/development/")) =>
            {
                problems.push(format!("{}: retired instruction path `{code}`", location()));
                continue;
            }
            Event::Code(code) if local_guide && code.contains('/') => {
                problems.push(format!(
                    "{}: use a relative Markdown link for `{code}`",
                    location()
                ));
                continue;
            }
            _ => continue,
        };
        if let Some(missing) = broken(cache, file, &target) {
            problems.push(format!("{}: broken link `{missing}`", location()));
        }
    }
}

pub(super) fn broken(cache: &mut AnchorCache, file: &Path, target: &str) -> Option<String> {
    if target.is_empty() || target.contains("://") || target.starts_with("mailto:") {
        return None;
    }
    let (path, fragment) = target.split_once('#').unwrap_or((target, ""));
    let path = match path.rsplit_once(':') {
        Some((head, line)) if !line.is_empty() && line.bytes().all(|c| c.is_ascii_digit()) => head,
        _ => path,
    };
    let path = percent_decode_str(path).decode_utf8_lossy();
    let mut resolved = if path.is_empty() {
        file.to_owned()
    } else {
        file.parent()?.join(path.as_ref())
    };
    if !resolved.exists() {
        return Some(target.to_owned());
    }
    if fragment.is_empty() {
        return None;
    }
    if resolved.is_dir() {
        resolved.push("README.md");
    }
    if resolved.extension().is_none_or(|ext| ext != "md") {
        return None;
    }
    let key = resolved.canonicalize().unwrap_or(resolved);
    let anchors = cache.entry(key).or_insert_with_key(|path| {
        read(path)
            .map(|text| markdown_anchors(&text))
            .unwrap_or_default()
    });
    let fragment = percent_decode_str(fragment).decode_utf8_lossy();
    (!anchors.contains(fragment.as_ref())).then(|| target.to_owned())
}

fn markdown_anchors(text: &str) -> BTreeSet<String> {
    let mut anchors = BTreeSet::new();
    let mut heading = None;
    let mut slugs = BTreeSet::new();
    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::Heading { .. }) => heading = Some(String::new()),
            Event::Text(value) | Event::Code(value) => {
                if let Some(text) = &mut heading {
                    text.push_str(&value);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                let text = heading.take().unwrap_or_default();
                let base: String = text
                    .trim()
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
                    .map(|c| if c == ' ' { '-' } else { c })
                    .collect();
                let mut slug = base.clone();
                let mut suffix = 0;
                while !slugs.insert(slug.clone()) {
                    suffix += 1;
                    slug = format!("{base}-{suffix}");
                }
                anchors.insert(slug);
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                for tag in html
                    .lines()
                    .filter_map(|line| line.trim_start().strip_prefix("<a "))
                {
                    let attrs = tag.split('>').next().unwrap_or_default();
                    for attr in attrs.split_whitespace() {
                        if let Some(id) = attr
                            .strip_prefix("id=")
                            .or_else(|| attr.strip_prefix("name="))
                        {
                            anchors.insert(id.trim_matches(['\'', '"']).to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    anchors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_vietnamese_headings_duplicate_suffixes_and_explicit_targets() {
        let anchors = markdown_anchors("# Điều *kiện*\n# Điều `kiện`\n<a name=\"view-01\"></a>\n");
        assert_eq!(
            anchors,
            ["view-01", "điều-kiện", "điều-kiện-1"]
                .map(String::from)
                .into()
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let file = root.join(".agents/skills/README.md");
        let mut problems = Vec::new();
        check_markdown_links(
            root,
            &file,
            "[missing](#absent-section) and `prd/requirements.md`",
            &mut problems,
        );
        assert_eq!(problems.len(), 2, "{problems:?}");
    }
}
