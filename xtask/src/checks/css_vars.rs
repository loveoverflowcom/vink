//! Check that authored `var(--vk-*)` references have a declaration in their CSS bundle.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use cssparser::{ParseError, Parser, Token};

const UI_CSS: &str = "packages/ui-system/leptos/style/vink-ui.css";
/// Imported by the Web, Admin and Preview Tailwind entries, so its declarations are shared.
const PATTERNS_CSS: &str = "packages/ui-system/patterns/leptos/patterns.css";
const APP_STYLE_DIRS: &[&str] = &[
    "apps/vink-web/style",
    "apps/vink-admin-web/style",
    "apps/vink-preview/leptos/style",
];

pub(super) fn check(root: &Path, problems: &mut Vec<String>) -> Result<(), String> {
    let tokens = Stylesheet::read(root, Path::new(crate::ui_tokens::CSS_OUT))?;
    let ui_path = Path::new(UI_CSS);
    let ui = Stylesheet::read(root, ui_path)?;
    let patterns_path = Path::new(PATTERNS_CSS);
    let patterns = Stylesheet::read(root, patterns_path)?;
    let shared: BTreeSet<&str> = tokens
        .definitions
        .iter()
        .chain(&ui.definitions)
        .chain(&patterns.definitions)
        .map(String::as_str)
        .collect();
    ui.report_missing(ui_path, &shared, problems);
    patterns.report_missing(patterns_path, &shared, problems);

    for dir in APP_STYLE_DIRS {
        let dir = Path::new(dir);
        let paths = css_files(root, dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        let sheets = paths
            .iter()
            .map(|path| Stylesheet::read(root, path))
            .collect::<Result<Vec<_>, _>>()?;
        let mut defined = shared.clone();
        defined.extend(
            sheets
                .iter()
                .flat_map(|sheet| sheet.definitions.iter().map(String::as_str)),
        );
        for (path, sheet) in paths.iter().zip(&sheets) {
            sheet.report_missing(path, &defined, problems);
        }
    }
    Ok(())
}

fn css_files(root: &Path, dir: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(root.join(dir)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let path = dir.join(entry?.file_name());
        if path.extension().is_some_and(|ext| ext == "css") {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

#[derive(Default)]
struct Stylesheet {
    definitions: BTreeSet<String>,
    required: Vec<(u32, String)>,
}

impl Stylesheet {
    fn read(root: &Path, path: &Path) -> Result<Self, String> {
        let source = fs::read_to_string(root.join(path))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let mut sheet = Self::default();
        sheet
            .scan(&mut Parser::new(&source), false)
            .map_err(|error| {
                format!(
                    "{}: could not scan CSS custom properties: {:?}",
                    path.display(),
                    error.kind
                )
            })?;
        Ok(sheet)
    }

    fn scan(&mut self, input: &mut Parser<'_>, in_rule: bool) -> Result<(), ParseError<()>> {
        let mut at_declaration_start = in_rule;
        loop {
            input.skip_whitespace();
            let line = input.current_source_location().line + 1;
            let Ok(token) = input.next().cloned() else {
                return Ok(());
            };
            match &token {
                Token::Ident(name) if at_declaration_start && name.starts_with("--vk-") => {
                    if input.try_parse(Parser::expect_colon).is_ok() {
                        self.definitions.insert(name.to_string());
                    }
                }
                Token::Function(name) if name.eq_ignore_ascii_case("var") => {
                    input.parse_nested_block(|args| {
                        if let Ok(name) = args.try_parse(Parser::expect_ident_cloned)
                            && name.starts_with("--vk-")
                            && args.is_exhausted()
                        {
                            self.required.push((line, name.to_string()));
                        }
                        // Continue into the fallback, which can itself require another property.
                        self.scan(args, false)
                    })?;
                }
                Token::CurlyBracketBlock => {
                    input.parse_nested_block(|body| self.scan(body, true))?
                }
                Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock => {
                    input.parse_nested_block(|body| self.scan(body, false))?;
                }
                _ => {}
            }
            at_declaration_start =
                in_rule && matches!(token, Token::Semicolon | Token::CurlyBracketBlock);
        }
    }

    fn report_missing(&self, path: &Path, defined: &BTreeSet<&str>, problems: &mut Vec<String>) {
        for (line, name) in &self.required {
            if !defined.contains(name.as_str()) {
                problems.push(format!(
                    "{}:{line}: undefined CSS custom property `{name}`",
                    path.display()
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(files: &[(&str, &str)]) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let tokens = include_str!("../../../packages/ui-system/leptos/style/tokens.css");
        // Later entries overwrite the empty shared stylesheets a test does not supply.
        for (path, css) in [
            (crate::ui_tokens::CSS_OUT, tokens),
            (UI_CSS, ""),
            (PATTERNS_CSS, ""),
        ]
        .into_iter()
        .chain(files.iter().copied())
        {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, css).unwrap();
        }
        let mut problems = Vec::new();
        check(dir.path(), &mut problems).unwrap();
        problems
    }

    #[test]
    fn rejects_the_missing_spacing_token_from_the_emergency_banner() {
        let problems = fixture(&[
            (UI_CSS, ""),
            (
                "apps/vink-admin-web/style/admin.css",
                ".vk-admin-emergency-banner {\n  padding: var(--vk-space-4) var(--vk-space-5);\n}",
            ),
        ]);
        assert_eq!(
            problems,
            ["apps/vink-admin-web/style/admin.css:2: undefined CSS custom property `--vk-space-5`"]
        );
    }

    #[test]
    fn resolves_shared_and_same_app_declarations_and_checks_nested_fallbacks() {
        let problems = fixture(&[
            (UI_CSS, ".surface { --vk-ui-padding: var(--vk-space-4) }"),
            (
                "apps/vink-web/style/component.css",
                ".tile { --vk-web-inset: var(--vk-ui-padding) }",
            ),
            (
                "apps/vink-web/style/web.css",
                ".tile { padding: var(--vk-web-inset); content: 'var(--vk-quoted)'; }",
            ),
            (
                "apps/vink-preview/leptos/style/preview.css",
                "/* --vk-web-inset: 0; var(--vk-comment) */\n\
                 .tile { padding: var(--vk-optional, var(\n  /* runtime fallback */\n  --vk-web-inset)); }",
            ),
        ]);
        assert_eq!(
            problems,
            [
                "apps/vink-preview/leptos/style/preview.css:2: undefined CSS custom property `--vk-web-inset`"
            ]
        );
    }

    #[test]
    fn resolves_the_discussion_rail_declared_by_shared_patterns() {
        let problems = fixture(&[
            (
                PATTERNS_CSS,
                ".vk-discussion-reply-lane { --vk-discussion-rail-x: var(--vk-space-4) }",
            ),
            (
                "apps/vink-web/style/vink.css",
                ".composer::before { inset-inline-start: var(--vk-discussion-rail-x); }",
            ),
            (
                "apps/vink-admin-web/style/admin.css",
                ".row { inset-inline-start: var(--vk-discussion-rail-y); }",
            ),
        ]);
        assert_eq!(
            problems,
            [
                "apps/vink-admin-web/style/admin.css:1: undefined CSS custom property `--vk-discussion-rail-y`"
            ]
        );
    }
}
