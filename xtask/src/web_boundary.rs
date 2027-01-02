//! Admission of Web product routes, the resolved normal dependency graph and generated files.
mod navigation;
mod scripts;
use crate::process::cargo;
use std::{collections::BTreeSet, path::Path};

/// Root of the Preview app (#552): every package below it is preview-only, whatever its name.
const PREVIEW_APP: &str = "apps/vink-preview";
/// Root of Vink Admin (#747 Q01): the Staff surface's own app. Product never reaches it.
const ADMIN_APP: &str = "apps/vink-admin-web";

const APPROVED_ROUTES: &[&str] = &[
    "/",
    "/tags/:tagId/:slug",
    "/the/:slug",
    "/w/:id",
    "/w/:id/:slug",
    "/tac-pham/:id",
    "/sketches/:id",
    "/sketches/:id/:slug",
    "/collections/:id",
    "/collections/:id/:slug",
    "/bo-suu-tap/:id",
    "/desk",
    "/desk/collections",
    "/desk/:id",
    "/desk/:id/revisions/:revision",
    "/desk/:id/read",
    "/moderation",
    "/moderation/cases/:id",
    "/notifications",
    "/notifications/comments/:id/:version",
    "/notifications/works/:id/endorsers/:revision",
    "/me",
    "/me/saved",
    "/me/edit",
    "/settings",
    "/settings/account",
    "/settings/account/delete",
    "/settings/privacy",
    "/privacy",
    "/terms",
    "/:author",
    "/:author/followers",
    "/:author/nguoi-theo-doi",
    "/:author/following",
    "/:author/dang-theo-doi",
    "/:author/da-luu",
];

pub fn check(root: &Path) -> Result<(), String> {
    check_graphs(root, true)
}

pub fn product(root: &Path) -> Result<(), String> {
    check_graphs(root, false)
}

fn check_graphs(root: &Path, include_test_consumers: bool) -> Result<(), String> {
    let router = root.join("apps/vink-web/src/lib.rs");
    let source =
        std::fs::read_to_string(&router).map_err(|e| format!("read {}: {e}", router.display()))?;
    routes(&source)?;
    let admin = root.join(ADMIN_APP).join("src");
    inventory(
        &std::fs::read_to_string(admin.join("lib.rs")).map_err(|e| e.to_string())?,
        STAFF_ROUTES,
    )?;
    navigation::check(router.parent().unwrap(), APPROVED_ROUTES)?;
    navigation::check(&admin, STAFF_ROUTES)?;
    // Cargo resolves aliases, feature-activated edges and transitive normal dependencies.
    // Preview workspace members and lawful build/test dependencies are outside these trees.
    let mut web_owners = BTreeSet::new();
    for (label, args) in [
        (
            "Web SSR",
            &["-p", "vink-web", "--no-default-features", "-F", "ssr"][..],
        ),
        (
            "Web hydrate",
            &[
                "-p",
                "vink-web",
                "--no-default-features",
                "-F",
                "hydrate,wasm-split",
                "--target",
                "wasm32-unknown-unknown",
            ],
        ),
        (
            "Web CSR",
            &[
                "-p",
                "vink-web",
                "-F",
                "csr,wasm-split",
                "--target",
                "wasm32-unknown-unknown",
            ],
        ),
        (
            "Admin CSR",
            &[
                "-p",
                "vink-admin-web",
                "-F",
                "csr",
                "--target",
                "wasm32-unknown-unknown",
            ],
        ),
        (
            "Preview CSR",
            &[
                "-p",
                "vink-ui-preview",
                "-F",
                "csr",
                "--target",
                "wasm32-unknown-unknown",
            ],
        ),
        ("Intl", &["-p", "vink-intl", "--target", "all"]),
        // #733: the headless auth package stays below every UI, product and service crate.
        // The featureless core, the browser build and every optional edge on every target.
        ("Web auth core", &["-p", "vink-web-auth"]),
        (
            "Web auth browser",
            &[
                "-p",
                "vink-web-auth",
                "-F",
                "browser",
                "--target",
                "wasm32-unknown-unknown",
            ],
        ),
        (
            "Web auth all features",
            &["-p", "vink-web-auth", "--all-features", "--target", "all"],
        ),
        // #933: the read ticket owner shared by Product and Staff has no dependency at all.
        (
            "Read lifecycle",
            &[
                "-p",
                "vink-read-lifecycle",
                "--all-features",
                "--target",
                "all",
            ],
        ),
        // #1496: shared pure HTTP content negotiation and Unix socket binding stay dependency-free.
        (
            "Http negotiation",
            &[
                "-p",
                "vink-http-negotiation",
                "--all-features",
                "--target",
                "all",
            ],
        ),
        (
            "Unix socket",
            &[
                "-p",
                "vink-unix-socket",
                "--all-features",
                "--target",
                "all",
            ],
        ),
        (
            "API only",
            &[
                "-p",
                "vink-app",
                "--no-default-features",
                "--features",
                "api",
            ],
        ),
        ("Worker", &["-p", "vink-worker"]),
        ("App core", &["-p", "vink-app-core"]),
        ("App default", &["-p", "vink-app"]),
        ("Identity", &["-p", "vink-identity"]),
        ("Media", &["-p", "vink-media", "--all-features"]),
        ("Notifications", &["-p", "vink-notifications"]),
    ] {
        if !include_test_consumers && label == "Preview CSR" {
            continue;
        }
        let output = cargo(root)
            .args([
                "tree", "--locked", "--edges", "normal", "--prefix", "none", "--format", "{p}",
            ])
            .args(args)
            .output()
            .map_err(|e| format!("resolve {label} normal dependencies: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "{label} cargo tree: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let tree = String::from_utf8_lossy(&output.stdout);
        if matches!(
            label,
            "Web hydrate" | "Web CSR" | "Admin CSR" | "Preview CSR"
        ) {
            browser_graph(root, label, &tree)?;
        }
        if matches!(label, "Web hydrate" | "Web CSR") {
            for pin in [
                "leptos v0.8.23",
                "wasm_split_macros v0.2.2",
                "wasm_split_helpers v0.2.3",
            ] {
                if !tree.lines().any(|line| {
                    line.split_whitespace()
                        .take(2)
                        .collect::<Vec<_>>()
                        .join(" ")
                        == pin
                }) {
                    return Err(format!("review generated split FFI before changing {pin}"));
                }
            }
        }
        if label == "Preview CSR" {
            continue;
        }
        if matches!(
            label,
            "API only" | "Worker" | "App core" | "App default" | "Identity" | "Notifications"
        ) {
            service_graph(label, &tree)?;
        }
        if label == "Intl" {
            intl_graph(&String::from_utf8_lossy(&output.stdout))?;
        }
        if label == "Read lifecycle" {
            read_lifecycle_graph(&String::from_utf8_lossy(&output.stdout))?;
        }
        if label == "Http negotiation" {
            dependency_free_graph(
                "vink-http-negotiation",
                &String::from_utf8_lossy(&output.stdout),
            )?;
        }
        if label == "Unix socket" {
            dependency_free_graph("vink-unix-socket", &String::from_utf8_lossy(&output.stdout))?;
        }
        if label == "Media" {
            media_graph(&String::from_utf8_lossy(&output.stdout))?;
        }
        if label.starts_with("Web auth") {
            web_auth_graph(&String::from_utf8_lossy(&output.stdout))
                .map_err(|error| format!("{label}: {error}"))?;
        }
        if label.starts_with("Web ") {
            scripts::roots(
                root,
                &String::from_utf8_lossy(&output.stdout),
                &mut web_owners,
            );
        }
        graph(root, &String::from_utf8_lossy(&output.stdout))
            .map_err(|error| format!("{label}: {error}"))?;
    }
    scripts::check(root, &web_owners)
}

fn service_graph(label: &str, tree: &str) -> Result<(), String> {
    let self_pkg = match label {
        "Worker" => "vink-worker",
        "App core" => "vink-app-core",
        "Identity" => "vink-identity",
        "Notifications" => "vink-notifications",
        _ => "vink-app",
    };
    for line in tree.lines() {
        let Some(package) = line.split_whitespace().next() else {
            continue;
        };
        let forbidden_tooling = matches!(
            package,
            "prost-build"
                | "protox"
                | "protox-parse"
                | "protoc-bin-vendored"
                | "tonic"
                | "tonic-build"
                | "tonic-prost"
                | "tonic-reflection"
                | "prost-reflect"
        );
        let cross_service = package != self_pkg
            && matches!(
                package,
                "vink-worker" | "vink-app" | "vink-identity" | "vink-notifications"
            );
        let wrong_adapter = match package {
            "vink-app-core" => matches!(label, "Identity" | "Notifications"),
            "leptos" | "leptos_axum" | "vink-web" => label != "App default",
            "axum" | "tower-http" => matches!(label, "Worker" | "App core"),
            "hyper" | "prost" => label == "App core",
            "vink-http-negotiation" => matches!(label, "Worker" | "App core"),
            "vink-unix-socket" => !matches!(label, "Identity" | "Notifications"),
            // Only the API host stores uploads (#1215). The Worker reads and deletes files (#1217),
            // so it takes `vink-media` without its codecs.
            "vink-media" => matches!(label, "App core" | "Identity" | "Notifications"),
            "image-webp" | "libwebp-sys" | "moxcms" | "webp" | "zune-jpeg" => {
                !matches!(label, "API only" | "App default")
            }
            _ => false,
        };
        if forbidden_tooling || cross_service || wrong_adapter {
            return Err(format!(
                "{label} normal graph contains forbidden dependency {line}"
            ));
        }
    }
    Ok(())
}

/// Inspect resolved package names so aliases and transitive edges cannot hide a platform dependency.
fn intl_graph(tree: &str) -> Result<(), String> {
    for package in tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
    {
        if (package.starts_with("vink-") && package != "vink-intl")
            || matches!(
                package,
                "leptos" | "wasm-bindgen" | "js-sys" | "web-sys" | "sqlx" | "axum"
            )
        {
            return Err(format!("vink-intl normal graph contains {package}"));
        }
    }
    Ok(())
}

/// The auth package may reach serde and browser bindings, never a renderer, another Vink
/// crate (Web, UI, patterns, App, Identity, notifications) or a server framework. Resolved names
/// catch aliases and transitive edges; `cargo tree` prints a lawful `leptos` only for others.
fn web_auth_graph(tree: &str) -> Result<(), String> {
    for package in tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
    {
        if (package.starts_with("vink-") && package != "vink-web-auth")
            || package == "leptos"
            || package.starts_with("leptos_")
            || package.starts_with("leptos-")
            || matches!(package, "sqlx" | "axum" | "tower" | "tower-http")
        {
            return Err(format!("vink-web-auth graph contains {package}"));
        }
    }
    if !tree.lines().any(|line| line.starts_with("vink-web-auth ")) {
        return Err("vink-web-auth graph has no root".into());
    }
    Ok(())
}

/// Product and Staff share only which answer may commit. The owner may not reach a renderer,
/// DOM binding, transport, DTO crate or either app's policy, so its normal graph is the root alone.
fn read_lifecycle_graph(tree: &str) -> Result<(), String> {
    dependency_free_graph("vink-read-lifecycle", tree)
}

/// Shared pure infrastructure crates (`vink-read-lifecycle`, `vink-http-negotiation`,
/// `vink-unix-socket`) must have no normal dependencies at all on their resolved Cargo graph.
fn dependency_free_graph(expected_root: &str, tree: &str) -> Result<(), String> {
    let mut root = false;
    for line in tree.lines().filter(|line| !line.trim().is_empty()) {
        match line.split_whitespace().next() {
            Some(package) if package == expected_root => root = true,
            Some(package) => {
                return Err(format!("{expected_root} graph contains {package}"));
            }
            None => {}
        }
    }
    if root {
        Ok(())
    } else {
        Err(format!("{expected_root} graph has no root"))
    }
}

/// Internal media library (#1213): stays independent of App, other services, SQLx, Axum,
/// Leptos, Tokio, Protobuf tooling and UI crates across its entire resolved normal graph.
fn media_graph(tree: &str) -> Result<(), String> {
    let mut root = false;
    for line in tree.lines().filter(|line| !line.trim().is_empty()) {
        let Some(package) = line.split_whitespace().next() else {
            continue;
        };
        if package == "vink-media" {
            root = true;
            continue;
        }
        if package.starts_with("vink-")
            || package == "leptos"
            || package.starts_with("leptos_")
            || package.starts_with("leptos-")
            || package == "sqlx"
            || package.starts_with("sqlx-")
            || matches!(
                package,
                "axum"
                    | "axum-core"
                    | "tower"
                    | "tower-http"
                    | "tokio"
                    | "hyper"
                    | "prost"
                    | "tonic"
                    | "wasm-bindgen"
                    | "web-sys"
            )
        {
            return Err(format!(
                "vink-media normal graph contains forbidden dependency {line}"
            ));
        }
    }
    if root {
        Ok(())
    } else {
        Err("vink-media graph has no root".into())
    }
}

const STAFF_ROUTES: &[&str] = &[
    "/",
    "/members",
    "/members/:principal_id",
    "/members/:principal_id/last-seat",
    "/moderation",
    "/moderation/cases/:case_id",
    "/moderation/works/:work_id",
    "/moderation/appeals/:appeal_id",
    "/moderation/comments/:comment_id",
    "/feedback",
    "/feedback/:lane/:report_id",
    "/system",
    "/system/audit-log",
    "/system/analytics",
];

fn routes(source: &str) -> Result<(), String> {
    inventory(source, APPROVED_ROUTES)
}

fn inventory(source: &str, approved: &[&str]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    for tag in source
        .split("<Route")
        .skip(1)
        .filter(|suffix| suffix.starts_with(char::is_whitespace))
    {
        let path = tag
            .split_once("/>")
            .and_then(|(tag, _)| tag.split_once("path=path!(\""))
            .and_then(|(_, path)| path.split_once('"'))
            .map(|(path, _)| path)
            .ok_or("a Route must declare a literal path!(...)")?;
        order.push(path);
        if !approved.contains(&path) || !seen.insert(path) {
            return Err(format!("unreviewed or repeated route {path}"));
        }
    }
    if seen.len() != approved.len() {
        return Err("router and ownership inventory differ".into());
    }
    // Fail closed for paths outside `<Route …/>` (ParentRoute, nested routers, helpers).
    if navigation::path_macros(source)? != seen.len() {
        return Err("a path!(...) is declared outside a reviewed <Route>".into());
    }
    // Product's /:author is restricted to @handles. A concrete desk child must
    // precede the dynamic draft ID, otherwise /desk/collections is shadowed.
    for (index, path) in order.iter().enumerate() {
        if path.starts_with("/:author") {
            continue;
        }
        for later in &order[index + 1..] {
            if navigation::matches_path(path, later) {
                return Err(format!("{later} shadowed by {path}"));
            }
        }
    }
    Ok(())
}

/// Use Cargo's resolved package identity and local owner path, including transitive/renamed edges.
fn browser_graph(root: &Path, label: &str, tree: &str) -> Result<(), String> {
    for line in tree.lines() {
        let package = line.split_whitespace().next().unwrap_or_default();
        let owner = line
            .split_once(" (")
            .and_then(|(_, rest)| rest.split_once(')'))
            .and_then(|(path, _)| Path::new(path).strip_prefix(root).ok());
        let service = owner.is_some_and(|p| p.starts_with("services"))
            || matches!(
                package,
                "axum" | "axum-core" | "sqlx" | "vink-http-negotiation" | "vink-unix-socket"
            )
            || package.starts_with("sqlx-");
        let proto_tooling = matches!(
            package,
            "prost-build"
                | "protox"
                | "protox-parse"
                | "protoc-bin-vendored"
                | "tonic"
                | "tonic-build"
                | "tonic-prost"
                | "tonic-reflection"
                | "prost-reflect"
        );
        let foreign_app = match label {
            // Admin may use packages, never another app (Product, Preview) or its editor.
            "Admin CSR" => {
                owner.is_some_and(|p| p.starts_with("apps") && !p.starts_with(ADMIN_APP))
                    || matches!(package, "vink-web" | "vink-ui-preview")
            }
            "Preview CSR" => matches!(package, "vink-web" | "vink-admin-web"),
            _ => package == "vink-admin-web" || owner.is_some_and(|p| p.starts_with(ADMIN_APP)),
        };
        if service || proto_tooling || foreign_app {
            return Err(format!("{label} WASM contains forbidden dependency {line}"));
        }
    }
    Ok(())
}

fn graph(root: &Path, tree: &str) -> Result<(), String> {
    let mut count = 0;
    for line in tree.lines() {
        let Some(package) = line.split_whitespace().next() else {
            continue;
        };
        count += 1;
        let test_owner = line
            .split_once(" (")
            .and_then(|(_, path)| path.split_once(')'))
            .and_then(|(path, _)| Path::new(path).strip_prefix(root).ok())
            .is_some_and(|path| {
                path.starts_with(PREVIEW_APP)
                    || path.iter().any(|part| {
                        matches!(part.to_str(), Some("preview" | "examples" | "fixtures"))
                    })
            });
        if matches!(package, "vink-expressions" | "vink-ui-preview") || test_owner {
            return Err(format!(
                "Preview/Test package in product normal dependencies: {line}"
            ));
        }
    }
    if count == 0 {
        return Err("Cargo tree returned no packages".into());
    }
    Ok(())
}

/// Inspect the actual generated tree, including output left by older builds.
pub fn artifacts(pkg: &Path) -> Result<(), String> {
    fn walk(root: &Path, dir: &Path) -> Result<(), String> {
        for entry in std::fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| format!("read {}: {e}", dir.display()))?;
            let path = entry.path();
            let name = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy();
            let kind = entry
                .file_type()
                .map_err(|e| format!("inspect {}: {e}", path.display()))?;
            if kind.is_symlink() || forbidden_artifact(&name) {
                return Err(format!("forbidden product artifact {name}"));
            }
            if kind.is_dir() {
                walk(root, &path)?;
            }
        }
        Ok(())
    }
    walk(pkg, pkg)
}

fn forbidden_artifact(name: &str) -> bool {
    let name = name.replace('\\', "/");
    let parts: Vec<_> = name.split('/').collect();
    !scripts::shipped(&name)
        || parts.iter().any(|part| {
            matches!(*part, "expressions" | "preview" | "fixtures")
                || part.starts_with("vink-admin")
                || part.starts_with("vink_admin")
                || part.starts_with("vink-ui-preview-")
                || part.starts_with("vink-preview")
                || part.starts_with("vink_ui_preview")
                || part.starts_with("expression_hydration")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_app_code_stays_below_the_two_adapters() {
        assert!(service_graph("Worker", "vink-worker\nvink-app-core\nhyper\nprost").is_ok());
        assert!(service_graph("API only", "vink-app\nvink-app-core\naxum").is_ok());
        assert!(service_graph("API only", "vink-app\nvink-media\nlibwebp-sys").is_ok());
        assert!(service_graph("Worker", "vink-worker\nvink-media").is_ok());
        assert!(service_graph("API only", "vink-app\nvink-http-negotiation").is_ok());
        assert!(
            service_graph(
                "Identity",
                "vink-identity\nvink-http-negotiation\nvink-unix-socket"
            )
            .is_ok()
        );
        assert!(
            service_graph(
                "Notifications",
                "vink-notifications\nvink-http-negotiation\nvink-unix-socket"
            )
            .is_ok()
        );
        for (owner, dependency) in [
            ("Worker", "vink-app"),
            ("API only", "vink-worker"),
            ("Worker", "axum"),
            ("Worker", "tower-http"),
            ("API only", "vink-web"),
            ("App core", "vink-app"),
            ("App core", "prost"),
            ("App core", "hyper"),
            ("App core", "vink-identity"),
            ("App core", "vink-http-negotiation"),
            ("Worker", "vink-http-negotiation"),
            ("API only", "vink-unix-socket"),
            ("App default", "vink-unix-socket"),
            ("App core", "vink-unix-socket"),
            ("Worker", "vink-unix-socket"),
            ("Identity", "vink-app-core"),
            ("Notifications", "vink-app-core"),
            ("App core", "vink-media"),
            ("Identity", "vink-media"),
            ("Worker", "libwebp-sys"),
            ("Worker", "zune-jpeg"),
        ] {
            assert!(
                service_graph(owner, dependency).is_err(),
                "{owner}: {dependency}"
            );
        }
    }

    #[test]
    fn intl_rejects_renderer_browser_service_and_feature_edges() {
        assert!(intl_graph("vink-intl v0.1\ntime v0.3").is_ok());
        for owner in [
            "leptos",
            "wasm-bindgen",
            "vink-app",
            "vink-work-view-policy",
            "sqlx",
        ] {
            assert!(intl_graph(&format!("vink-intl v0.1\n{owner} v0.1")).is_err());
        }
    }

    #[test]
    fn media_rejects_transitive_service_runtime_and_ui_dependencies() {
        let tree = "vink-media v0.1.0\nsha2 v0.11.3\nrustix v1.1.6";
        assert!(media_graph(tree).is_ok());
        assert!(media_graph("uuid v1").is_err());
        for package in [
            "vink-app",
            "vink-ui",
            "sqlx-core",
            "axum",
            "tokio",
            "leptos",
        ] {
            assert!(
                media_graph(&format!("{tree}\n{package} v0.1")).is_err(),
                "{package}"
            );
        }
    }

    #[test]
    fn read_lifecycle_rejects_any_dependency() {
        let lawful = "vink-read-lifecycle v0.1.0 (/w/packages/read-lifecycle)";
        assert!(read_lifecycle_graph(lawful).is_ok());
        for owner in [
            "leptos v0.8",
            "web-sys v0.3",
            "gloo-net v0.7",
            "serde v1.0",
            "vink-web v0.1",
        ] {
            assert!(
                read_lifecycle_graph(&format!("{lawful}\n{owner}")).is_err(),
                "{owner}"
            );
        }
        assert!(read_lifecycle_graph("").is_err());
    }

    #[test]
    fn http_negotiation_and_unix_socket_reject_any_dependency() {
        for (pkg, bad_deps) in [
            (
                "vink-http-negotiation",
                &[
                    "axum v0.8",
                    "http v1.3",
                    "prost v0.14",
                    "serde v1.0",
                    "vink-app v0.1",
                    "vink-identity v0.1",
                ][..],
            ),
            (
                "vink-unix-socket",
                &[
                    "axum v0.8",
                    "hyper v1.13",
                    "tokio v1.54",
                    "tracing v0.1",
                    "vink-identity v0.1",
                    "vink-notifications v0.1",
                ][..],
            ),
        ] {
            let lawful = format!("{pkg} v0.1.0 (/w/packages/{pkg})");
            assert!(dependency_free_graph(pkg, &lawful).is_ok());
            assert!(dependency_free_graph(pkg, "").is_err());
            for dep in bad_deps {
                assert!(
                    dependency_free_graph(pkg, &format!("{lawful}\n{dep}")).is_err(),
                    "{pkg} should reject {dep}"
                );
            }
        }
    }

    #[test]
    fn web_auth_rejects_direct_optional_and_transitive_ui_or_service_edges() {
        let lawful =
            "vink-web-auth v0.1.0 (/w/packages/web-auth)\nserde v1.0\ngloo-net v0.7\nweb-sys v0.3";
        assert!(web_auth_graph(lawful).is_ok());
        // Direct, optional (exposed by --all-features), aliased or transitive: cargo tree
        // prints the resolved package name, so each surfaces as a line of the graph.
        for owner in [
            "leptos v0.8.22",
            "leptos_router v0.8.17",
            "vink-ui v0.1.0 (/w/packages/ui-system/leptos)",
            "vink-patterns v0.1.0 (/w/packages/ui-system/patterns/leptos)",
            "vink-web v0.1.0 (/w/apps/vink-web)",
            "vink-app v0.1.0 (/w/services/vink-app)",
            "vink-identity v0.1.0 (/w/services/vink-identity)",
            "sqlx v0.9.0",
        ] {
            assert!(
                web_auth_graph(&format!("{lawful}\n{owner}")).is_err(),
                "{owner}"
            );
        }
        assert!(
            web_auth_graph("serde v1.0").is_err(),
            "a tree without its root"
        );
        // Product's graph may contain Leptos; this guard is rooted at the auth package only.
        assert!(intl_graph("vink-intl v0.1\ntime v0.3").is_ok());
    }

    #[test]
    fn product_routes_require_explicit_admission() {
        let source = APPROVED_ROUTES
            .iter()
            .map(|route| format!("<Route path=path!(\"{route}\") view=RealPage />"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(routes(&source).is_ok());
        assert!(
            routes(&format!(
                "{source}<Route path=path!(\"/san-pham\") view=Preview />"
            ))
            .is_err()
        );
        for retired in [
            "/kiem-duyet",
            "/kiem-duyet/ca/:id",
            "/kiem-duyet/phan-doi/:id",
        ] {
            assert!(
                routes(&format!(
                    "{source}<Route path=path!(\"{retired}\") view=Staff />"
                ))
                .is_err()
            );
        }
        assert!(routes(&format!("{source}<Route path=SOME_FIXTURE view=Preview />")).is_err());
        assert!(
            routes(&format!(
                "{source}<ParentRoute path=path!(\"/mau\") view=Preview></ParentRoute>"
            ))
            .is_err()
        );
    }

    #[test]
    fn normal_graph_accepts_shared_packages_and_rejects_preview_edges() {
        let lawful = "vink-web v0.1 (/repo/apps/vink-web)\n\
                      vink-ui v0.1 (/repo/packages/ui-system/leptos)\n\
                      vink-patterns v0.1 (/repo/packages/ui-system/patterns/leptos)";
        let root = Path::new("/repo");
        assert!(graph(root, lawful).is_ok());
        for injected in [
            "vink-expressions v0.1",
            "vink-ui-preview v0.1",
            "specimen v0.1 (/repo/preview/specimen)",
            // Any crate of the Preview app, renamed or not, is rejected by its location.
            "gallery v0.1 (/repo/apps/vink-preview/leptos)",
            "mock-host v0.1 (/repo/apps/vink-preview/web/mock)",
        ] {
            assert!(graph(root, &format!("{lawful}\n{injected}")).is_err());
        }
    }

    #[test]
    fn wasm_consumers_refuse_each_other_and_resolved_server_dependencies() {
        let root = Path::new("/work");
        let admin = "vink-admin-web v0.1 (/work/apps/vink-admin-web)";
        let product = "vink-web v0.1 (/work/apps/vink-web)";
        for (label, lawful, other) in [
            ("Admin CSR", admin, product),
            ("Web CSR", product, admin),
            (
                "Admin CSR",
                admin,
                "gallery v0.1 (/work/apps/vink-preview/leptos)",
            ),
        ] {
            let tree = format!("{lawful}\nvink-web-auth v0.1 (/work/packages/web-auth)");
            assert!(browser_graph(root, label, &tree).is_ok());
            for denied in [
                other,
                "unknown v0.1 (/work/services/added)",
                "axum v0.8",
                "sqlx-core v0.9",
                "vink-http-negotiation v0.1",
                "vink-unix-socket v0.1",
                "prost-build v0.14",
                "protox v0.10",
                "tonic v0.14",
            ] {
                assert!(browser_graph(root, label, &format!("{tree}\n{denied}")).is_err());
            }
        }
        assert!(
            graph(
                root,
                &format!("vink-app v0.1 (/work/services/vink-app)\n{product}")
            )
            .is_ok()
        );
    }

    #[test]
    fn cargo_resolves_a_feature_gated_transitive_alias_for_the_guard() {
        // No registry packages. Resolve the same graph twice, toggling a renamed server edge.
        let dir = std::env::temp_dir().join(format!("vink-wasm-edges-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        struct Scratch<'a>(&'a Path);
        impl Drop for Scratch<'_> {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(self.0);
            }
        }
        let _scratch = Scratch(&dir);
        let root = dir.canonicalize().unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nresolver='3'\nmembers=['fixture','common','services/server']",
        )
        .unwrap();
        for (where_, name, extra) in [
            (
                "fixture",
                "vink-admin-web",
                "[dependencies]\ncommon={path='../common'}\n[features]\nextra=['common/extra']",
            ),
            (
                "common",
                "common",
                "[dependencies]\nwire={package='other',path='../services/server',optional=true}\n[features]\nextra=['dep:wire']",
            ),
            ("services/server", "other", ""),
        ] {
            let package = root.join(where_);
            std::fs::create_dir_all(package.join("src")).unwrap();
            std::fs::write(package.join("src/lib.rs"), "").unwrap();
            std::fs::write(
                package.join("Cargo.toml"),
                format!("[package]\nname='{name}'\nversion='0.1.0'\nedition='2024'\n{extra}"),
            )
            .unwrap();
        }
        for forbidden in [false, true] {
            let mut cargo = cargo(&root);
            cargo.args([
                "tree",
                "--offline",
                "-p",
                "vink-admin-web",
                "--target",
                "wasm32-unknown-unknown",
                "--edges",
                "normal",
                "--prefix",
                "none",
                "--format",
                "{p}",
            ]);
            if forbidden {
                cargo.args(["--features", "extra"]);
            }
            let result = cargo.output().unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert_eq!(
                browser_graph(&root, "Admin CSR", &String::from_utf8_lossy(&result.stdout))
                    .is_err(),
                forbidden
            );
        }
    }

    #[test]
    fn generated_snippets_and_retired_pilot_assets_are_detected() {
        for file in [
            "vink-admin-web_bg.wasm",
            "vink-admin-web-manifest.json",
            "vink-admin-web-boot.js",
            "snippets/vink-admin-web-f00/inline0.js",
            // Names from before #931 stay refused by the same prefix.
            "vink-admin_bg.wasm",
            "expressions/pilot.js",
            "snippets/vink-web-f00/expressions/bridge.js",
            "snippets/vink-ui-preview-f00/runtime.js",
            "expression_hydration_bg.wasm",
            "vink-preview.css",
        ] {
            assert!(forbidden_artifact(file));
        }
        for file in [
            "vink_bg.wasm",
            "snippets/vink-web-f00/editor/bridge.js",
            "vink.css",
        ] {
            assert!(!forbidden_artifact(file));
        }
    }
}
