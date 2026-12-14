//! Source boundaries of the mobile product (`apps/vink-mobile`, #1054). `:core` names no Compose,
//! HTTP, Protobuf, UI or platform package. In `:shared`, UI → runtime → data. Only data handles
//! generated messages or HTTP. Check qualified names in code as well as imports.
//! Comments and string text are skipped, while string templates,
//! backticks and names split across lines are read as code. The resolved Gradle graph has its
//! own guard (`verifyDependencyGraph` in each module).

use super::{kotlin_files, read, rel};
use std::path::Path;

const MOBILE: &str = "apps/vink-mobile";

const DATA_PACKAGE: &str = "vink.mobile.shared.data";
const RUNTIME_PACKAGE: &str = "vink.mobile.shared.runtime";
const UI_PACKAGE: &str = "vink.mobile.shared.ui";

/// Common transport roots, including the package declared by the provider's .proto files.
const TRANSPORT: &[&str] = &[
    "io.ktor",
    "okhttp3",
    "com.google.protobuf",
    "com.squareup.wire",
    "pbandk",
    "kotlinx.serialization.protobuf",
    "vink.product",
];

/// Roots `:core` may never name, in any source set.
const CORE_FORBIDDEN: &[&str] = &[
    "androidx",
    "org.jetbrains.compose",
    "vink.ui",
    "vink.patterns",
    "vink.mobile.shared",
];

/// Platform roots `:core` may never name outside test source sets.
const CORE_PLATFORM: &[&str] = &[
    "java",
    "javax",
    "android",
    "dalvik",
    "platform",
    "kotlinx.cinterop",
    "kotlinx.coroutines.swing",
];

/// Transport names specific to `:shared`. Core already rejects shared and platform packages.
const SHARED_TRANSPORT: &[&str] = &[
    "vink.mobile.shared.generated",
    "java.net",
    "javax.net",
    "android.net",
    "platform.Foundation.NSURLSession",
    "platform.Foundation.NSURLRequest",
    "platform.Foundation.NSMutableURLRequest",
    "platform.Foundation.NSURLConnection",
];

const PRESENTATION: &[&str] = &[
    UI_PACKAGE,
    "vink.ui",
    "vink.patterns",
    "androidx.compose",
    "org.jetbrains.compose",
];

type Boundary = (&'static [&'static str], &'static str);

fn boundaries(module: &str, test: bool, expected: &str, declared: Option<&str>) -> Vec<Boundary> {
    if module == "core" {
        let mut rules = vec![
            (CORE_FORBIDDEN, ":core is pure Kotlin"),
            (TRANSPORT, ":core is pure Kotlin"),
        ];
        if !test {
            rules.push((CORE_PLATFORM, ":core main code uses no platform API"));
        }
        return rules;
    }

    // A misplaced file cannot gain data privileges by changing just the package or directory.
    let belongs_to =
        |root| in_package(expected, root) || declared.is_some_and(|p| in_package(p, root));
    let mut rules = Vec::new();
    if !in_package(expected, DATA_PACKAGE) || declared != Some(expected) {
        let why = "only shared data handles generated messages and HTTP";
        rules.extend([(TRANSPORT, why), (SHARED_TRANSPORT, why)]);
    }
    if belongs_to(UI_PACKAGE) {
        rules.push((&[DATA_PACKAGE], "shared UI renders state and sends intents"));
    }
    if belongs_to(DATA_PACKAGE) || belongs_to(RUNTIME_PACKAGE) {
        rules.push((
            PRESENTATION,
            "data and runtime do not depend on presentation",
        ));
    }
    if belongs_to(DATA_PACKAGE) {
        rules.push((
            &[RUNTIME_PACKAGE],
            "data does not depend on its runtime caller",
        ));
    }
    rules
}

pub(super) fn check(root: &Path, problems: &mut Vec<String>) {
    for module in ["core", "shared"] {
        let src = root.join(MOBILE).join(module).join("src");
        let Ok(sets) = std::fs::read_dir(&src) else {
            continue;
        };
        for set in sets.filter_map(Result::ok).map(|e| e.path()) {
            let Some(name) = set.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
                continue;
            };
            let test = name.ends_with("Test");
            let kotlin = set.join("kotlin");
            let mut files = Vec::new();
            kotlin_files(&kotlin, &mut files);
            for file in files {
                let Some(text) = read(&file) else { continue };
                let path = rel(root, &file);
                let names = qualified_names(&code_of(&text));
                let package = package_of(&names);
                let declared = package.as_ref().map(|(_, p)| p.as_str());
                let expected = file
                    .parent()
                    .and_then(|dir| dir.strip_prefix(&kotlin).ok())
                    .map(|dir| {
                        dir.components()
                            .map(|c| c.as_os_str().to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                            .join(".")
                    })
                    .unwrap_or_default();
                if declared.unwrap_or("") != expected {
                    problems.push(format!(
                        "{path}: package `{}` must match its directory `{expected}`",
                        declared.unwrap_or("")
                    ));
                }
                let rules = boundaries(module, test, &expected, declared);
                let skip = package.as_ref().map(|(at, _)| *at);
                for (index, (line, name)) in names.iter().enumerate() {
                    if Some(index) == skip {
                        continue;
                    }
                    for (roots, why) in &rules {
                        if let Some(root_name) = roots.iter().find(|r| starts_with(name, r)) {
                            problems.push(format!(
                                "{path}:{line}: `{}` reaches `{root_name}`; {why}",
                                name.join(".")
                            ));
                        }
                    }
                }
            }
        }
    }
}

fn in_package(package: &str, parent: &str) -> bool {
    package == parent || package.starts_with(&format!("{parent}."))
}

fn starts_with(name: &[String], root: &str) -> bool {
    let parts: Vec<&str> = root.split('.').collect();
    name.len() >= parts.len() && name.iter().zip(&parts).all(|(a, b)| a == b)
}

enum Frame {
    /// Code; inside a `${…}` template, the depth of braces opened since.
    Code(Option<usize>),
    Str {
        raw: bool,
    },
}

/// The source with comments, string text and character literals blanked (newlines kept, so
/// line numbers hold) and backticks dropped. `${…}` templates stay, as they are code.
fn code_of(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut stack = vec![Frame::Code(None)];
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match stack.last_mut() {
            Some(Frame::Str { raw }) => {
                let raw = *raw;
                if raw && chars[i..].starts_with(&['"', '"', '"']) {
                    // The closing quotes of a raw string are the last three of any run.
                    let mut end = i + 3;
                    while chars.get(end) == Some(&'"') {
                        end += 1;
                    }
                    out.push_str(&" ".repeat(end - i));
                    i = end;
                    stack.pop();
                    continue;
                }
                if !raw && c == '"' {
                    out.push(' ');
                    stack.pop();
                } else if !raw && c == '\\' {
                    out.push(' ');
                    if let Some(n) = next {
                        out.push(blank(n));
                        i += 1;
                    }
                } else if c == '$' && next == Some('{') {
                    out.push_str("  ");
                    i += 1;
                    stack.push(Frame::Code(Some(0)));
                } else {
                    out.push(blank(c));
                }
            }
            Some(Frame::Code(depth)) => {
                if c == '/' && next == Some('/') {
                    while i < chars.len() && chars[i] != '\n' {
                        out.push(' ');
                        i += 1;
                    }
                    continue;
                }
                if c == '/' && next == Some('*') {
                    // Kotlin block comments nest.
                    let mut level = 0usize;
                    while i < chars.len() {
                        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                            level += 1;
                            out.push_str("  ");
                            i += 2;
                        } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                            level -= 1;
                            out.push_str("  ");
                            i += 2;
                            if level == 0 {
                                break;
                            }
                        } else {
                            out.push(blank(chars[i]));
                            i += 1;
                        }
                    }
                    continue;
                }
                if chars[i..].starts_with(&['"', '"', '"']) {
                    out.push_str("   ");
                    i += 3;
                    stack.push(Frame::Str { raw: true });
                    continue;
                }
                match c {
                    '"' => {
                        out.push(' ');
                        stack.push(Frame::Str { raw: false });
                    }
                    '\'' => {
                        out.push(' ');
                        i += 1;
                        while i < chars.len() && chars[i] != '\'' && chars[i] != '\n' {
                            if chars[i] == '\\' {
                                out.push(' ');
                                i += 1;
                            }
                            if i < chars.len() {
                                out.push(blank(chars[i]));
                                i += 1;
                            }
                        }
                        if i < chars.len() {
                            out.push(blank(chars[i]));
                        }
                    }
                    '`' => {}
                    '{' => {
                        if let Some(d) = depth {
                            *d += 1;
                        }
                        out.push(c);
                    }
                    '}' => match depth {
                        Some(0) => {
                            out.push(' ');
                            stack.pop();
                        }
                        Some(d) => {
                            *d -= 1;
                            out.push(c);
                        }
                        None => out.push(c),
                    },
                    _ => out.push(c),
                }
            }
            None => break,
        }
        i += 1;
    }
    out
}

/// Every chain `a.b.c` in code with the line it starts on. Whitespace and line breaks around a
/// dot do not split a chain; a safe call (`?.`) does.
fn qualified_names(code: &str) -> Vec<(usize, Vec<String>)> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    let ident_start = |c: char| c.is_alphabetic() || c == '_';
    let ident_char = |c: char| c.is_alphanumeric() || c == '_';
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        let preceded = i > 0 && (ident_char(chars[i - 1]) || chars[i - 1] == '.');
        if !ident_start(c) || preceded {
            i += 1;
            continue;
        }
        let start_line = line;
        let mut parts = Vec::new();
        loop {
            let begin = i;
            while i < chars.len() && ident_char(chars[i]) {
                i += 1;
            }
            parts.push(chars[begin..i].iter().collect::<String>());
            let mut j = i;
            let mut breaks = 0;
            while j < chars.len() && chars[j].is_whitespace() {
                breaks += usize::from(chars[j] == '\n');
                j += 1;
            }
            if chars.get(j) != Some(&'.') || (j > 0 && chars[j - 1] == '?') {
                break;
            }
            j += 1;
            while j < chars.len() && chars[j].is_whitespace() {
                breaks += usize::from(chars[j] == '\n');
                j += 1;
            }
            if !chars.get(j).copied().is_some_and(ident_start) {
                break;
            }
            line += breaks;
            i = j;
        }
        out.push((start_line, parts));
    }
    out
}

/// The declared package: the chain after the `package` keyword, and that chain's index.
fn package_of(names: &[(usize, Vec<String>)]) -> Option<(usize, String)> {
    let at = names
        .iter()
        .position(|(_, n)| n.len() == 1 && n[0] == "package")?;
    names.get(at + 1).map(|(_, n)| (at + 1, n.join(".")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("vink-mobile-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            Self(root)
        }

        fn file(&self, path: &str, text: &str) {
            let path = self.0.join(MOBILE).join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn problems(&self) -> Vec<String> {
            let mut problems = Vec::new();
            check(&self.0, &mut problems);
            problems
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn lawful_core_and_ui_pass() {
        let tree = Tree::new("lawful");
        tree.file(
            "core/src/commonMain/kotlin/vink/mobile/core/Ids.kt",
            "package vink.mobile.core\n\nimport kotlin.jvm.JvmInline\n\n\
             // androidx.compose and io.ktor are named in a comment only.\n\
             /* nested /* io.ktor.client */ still a comment: java.io.File */\n\
             @JvmInline value class WorkId(val value: String) {\n\
             \x20   val hint = \"io.ktor.client.HttpClient and $value\"\n\
             \x20   val raw = \"\"\"com.google.protobuf \"quoted\" \"\"\"\n\
             \x20   val quote = '\"'\n\
             \x20   fun platformName(platformSize: Int) = value.length + platformSize\n\
             }\n",
        );
        tree.file(
            "core/src/jvmTest/kotlin/vink/mobile/core/ShapeTest.kt",
            "package vink.mobile.core\n\nimport java.lang.reflect.Modifier\n",
        );
        tree.file(
            "shared/src/commonMain/kotlin/vink/mobile/shared/ui/Reader.kt",
            "package vink.mobile.shared.ui\n\nimport vink.ui.VinkTheme\nimport vink.mobile.core.WorkId\n\
             import vink.mobile.shared.runtime.ReaderRuntime\n",
        );
        tree.file(
            "shared/src/commonMain/kotlin/vink/mobile/shared/data/ReaderApi.kt",
            "package vink.mobile.shared.data\n\nimport io.ktor.client.HttpClient\n\
             import vink.product.publication.v1.ReaderResponse\n",
        );
        assert_eq!(tree.problems(), Vec::<String>::new());
    }

    #[test]
    fn core_refuses_compose_http_proto_ui_and_platform_even_fully_qualified() {
        let tree = Tree::new("core");
        tree.file(
            "core/src/commonMain/kotlin/vink/mobile/core/Bad.kt",
            "package vink.mobile.core\n\
             import androidx.compose.runtime.Composable\n\
             val client = io.ktor.client.HttpClient()\n\
             val split = io\n    .ktor\n    .client.HttpClient()\n\
             val ticks = `com`.`google`.protobuf.ByteString.EMPTY\n\
             val template = \"${vink.ui.LocalVink}\"\n\
             @org.jetbrains.compose.ui.tooling.preview.Preview fun p() {}\n\
             val uuid = java.util.UUID.randomUUID()\n\
             val shared = vink.mobile.shared.ui.Screen\n",
        );
        tree.file(
            "core/src/iosMain/kotlin/vink/mobile/core/Clock.kt",
            "package vink.mobile.core\nimport platform.Foundation.NSDate\n",
        );
        tree.file(
            "core/src/jvmTest/kotlin/vink/mobile/core/T.kt",
            "package vink.mobile.core\nimport io.ktor.client.HttpClient\nimport java.io.File\n",
        );
        let problems = tree.problems();
        for expected in [
            "Bad.kt:2: `androidx.compose.runtime.Composable` reaches `androidx`",
            "Bad.kt:3: `io.ktor.client.HttpClient` reaches `io.ktor`",
            "Bad.kt:4: `io.ktor.client.HttpClient` reaches `io.ktor`",
            "Bad.kt:7: `com.google.protobuf.ByteString.EMPTY` reaches `com.google.protobuf`",
            "Bad.kt:8: `vink.ui.LocalVink` reaches `vink.ui`",
            "Bad.kt:9: `org.jetbrains.compose.ui.tooling.preview.Preview` reaches `org.jetbrains.compose`",
            "Bad.kt:10: `java.util.UUID.randomUUID` reaches `java`",
            "Bad.kt:11: `vink.mobile.shared.ui.Screen` reaches `vink.mobile.shared`",
            "Clock.kt:2: `platform.Foundation.NSDate` reaches `platform`",
            "T.kt:2: `io.ktor.client.HttpClient` reaches `io.ktor`",
        ] {
            assert!(
                problems.iter().any(|p| p.contains(expected)),
                "{expected}\n{problems:#?}"
            );
        }
        assert!(
            !problems.iter().any(|p| p.contains("java.io.File")),
            "{problems:#?}"
        );
        assert_eq!(problems.len(), 10, "{problems:#?}");
    }

    #[test]
    fn shared_ui_refuses_data_generated_and_http_even_fully_qualified() {
        let tree = Tree::new("ui");
        tree.file(
            "shared/src/commonMain/kotlin/vink/mobile/shared/ui/Reader.kt",
            "package vink.mobile.shared.ui\n\
             import vink.mobile.shared.data.ReaderApi\n\
             val pb = vink.product.publication.v1.ReaderResponse()\n\
             val http = io.ktor\n  .client.HttpClient()\n\
             val url = java.net.URL(\"https://vink\")\n",
        );
        tree.file(
            "shared/src/iosMain/kotlin/vink/mobile/shared/ui/Open.kt",
            "package vink.mobile.shared.ui\nval s = platform.Foundation.NSURLSession.sharedSession\n",
        );
        // A UI file placed elsewhere is still UI by its package, and the mismatch is refused.
        tree.file(
            "shared/src/commonMain/kotlin/vink/mobile/shared/runtime/Sneak.kt",
            "package vink.mobile.shared.ui\nval api = vink.mobile.shared.data.ReaderApi()\n",
        );
        let problems = tree.problems();
        for expected in [
            "ui/Reader.kt:2: `vink.mobile.shared.data.ReaderApi` reaches `vink.mobile.shared.data`",
            "ui/Reader.kt:3: `vink.product.publication.v1.ReaderResponse` reaches `vink.product`",
            "ui/Reader.kt:4: `io.ktor.client.HttpClient` reaches `io.ktor`",
            "ui/Reader.kt:6: `java.net.URL` reaches `java.net`",
            "Open.kt:2: `platform.Foundation.NSURLSession.sharedSession` reaches `platform.Foundation.NSURLSession`",
            "Sneak.kt: package `vink.mobile.shared.ui` must match its directory `vink.mobile.shared.runtime`",
            "Sneak.kt:2: `vink.mobile.shared.data.ReaderApi` reaches `vink.mobile.shared.data`",
        ] {
            assert!(
                problems.iter().any(|p| p.contains(expected)),
                "{expected}\n{problems:#?}"
            );
        }
        assert_eq!(problems.len(), 7, "{problems:#?}");
    }

    #[test]
    fn only_data_handles_wire_generated_messages_and_http() {
        let tree = Tree::new("transport");
        let imports = "import com.squareup.wire.ProtoAdapter as Adapter\n\
                       import vink.product.publication.v1.*\n\
                       import io.ktor.client.HttpClient\n\
                       typealias Reply = vink.mobile.shared.generated.ReaderResponse\n";
        for layer in ["data.remote", "runtime", "ui.reader", "database"] {
            tree.file(
                &format!(
                    "shared/src/commonMain/kotlin/vink/mobile/shared/{}/Api.kt",
                    layer.replace('.', "/")
                ),
                &format!("package vink.mobile.shared.{layer}\n{imports}"),
            );
        }
        let problems = tree.problems();
        for layer in ["runtime", "ui/reader", "database"] {
            for (line, root) in [
                (2, "com.squareup.wire"),
                (3, "vink.product"),
                (4, "io.ktor"),
                (5, "vink.mobile.shared.generated"),
            ] {
                let location = format!("{layer}/Api.kt:{line}:");
                assert!(
                    problems
                        .iter()
                        .any(|p| p.contains(&location) && p.contains(root)),
                    "{location} expected {root} in {problems:#?}"
                );
            }
        }
        assert_eq!(problems.len(), 12, "{problems:#?}");
    }

    #[test]
    fn data_and_runtime_do_not_depend_on_their_callers() {
        let tree = Tree::new("direction");
        tree.file(
            "shared/src/commonMain/kotlin/vink/mobile/shared/data/Reader.kt",
            "package vink.mobile.shared.data\n\
             import vink.mobile.core.reader.ReaderOutcome\n\
             import vink.mobile.shared.runtime.*\n\
             import vink.ui.VinkTheme\n\
             import vink.patterns.*\n\
             import androidx.compose.runtime.Composable\n",
        );
        tree.file(
            "shared/src/commonMain/kotlin/vink/mobile/shared/runtime/Read.kt",
            "package vink.mobile.shared.runtime\n\
             import vink.mobile.shared.data.ReaderApi\n\
             import vink.mobile.shared.ui.Screen as Reader\n\
             import org.jetbrains.compose.resources.DrawableResource\n",
        );
        let problems = tree.problems();
        for expected in [
            "Reader.kt:3:",
            "Reader.kt:4:",
            "Reader.kt:5:",
            "Reader.kt:6:",
            "Read.kt:3:",
            "Read.kt:4:",
        ] {
            assert!(
                problems.iter().any(|p| p.contains(expected)),
                "{problems:#?}"
            );
        }
        assert_eq!(problems.len(), 6, "{problems:#?}");
    }

    #[test]
    fn data_needs_both_its_directory_and_package() {
        let tree = Tree::new("misplaced");
        for (dir, package) in [("data", "runtime"), ("runtime", "data")] {
            tree.file(
                &format!("shared/src/commonMain/kotlin/vink/mobile/shared/{dir}/Wire.kt"),
                &format!("package vink.mobile.shared.{package}\nimport com.squareup.wire.*\n"),
            );
        }
        let problems = tree.problems();
        assert_eq!(
            problems.iter().filter(|p| p.contains("must match")).count(),
            2
        );
        assert_eq!(
            problems.iter().filter(|p| p.contains("Wire.kt:2:")).count(),
            2
        );
    }

    #[test]
    fn wire_references_in_code_are_distinct_from_kdoc_and_literal_text() {
        let tree = Tree::new("wire");
        tree.file(
            "core/src/commonMain/kotlin/vink/mobile/core/Reader.kt",
            r#"package vink.mobile.core
import com.squareup.wire.*
import vink.product.publication.v1.ReaderResponse as WireReader
/** [com.squareup.wire.ProtoAdapter] and `${"vink.product"}` */
typealias Adapter = com.squareup.wire.ProtoAdapter<String>
@com.squareup.wire.WireField(tag = 1, adapter = "com.squareup.wire.ProtoAdapter#STRING")
val label = """text ${run { com.squareup.wire.ProtoAdapter.STRING }}"""
"#,
        );
        let problems = tree.problems();
        for line in [2, 3, 5, 6, 7] {
            assert!(
                problems
                    .iter()
                    .any(|p| p.contains(&format!("Reader.kt:{line}:"))),
                "{problems:#?}"
            );
        }
        assert_eq!(problems.len(), 5, "{problems:#?}");
    }

    #[test]
    fn code_of_blanks_text_but_keeps_templates_and_lines() {
        let code = code_of("a // io.ktor\n\"x ${io.ktor.A} y\" 'q' /* /* b */ c */ `d`.e");
        assert_eq!(code.lines().count(), 2);
        assert!(code.contains("io.ktor.A"));
        assert!(!code.contains("x "));
        assert!(code.contains("d.e"));
        let names: Vec<_> = qualified_names(&code)
            .into_iter()
            .map(|(l, n)| (l, n.join(".")))
            .collect();
        assert!(names.contains(&(2, "io.ktor.A".to_owned())), "{names:?}");
        assert!(
            !names.iter().any(|(_, n)| n == "b" || n == "c"),
            "{names:?}"
        );
    }
}
