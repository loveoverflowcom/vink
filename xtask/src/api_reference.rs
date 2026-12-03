//! Static, Vietnamese views of the provider-owned catalog.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const CONTRACT: &str = "services/vink-app/contracts/http/v1";
const GUIDE: &str = "docs/engineering/api-engineering.md";
const RPC_OWNERS: [&str; 2] = [
    "services/vink-identity/contracts/rpc/v1/README.md",
    "services/vink-notifications/contracts/rpc/v1/README.md",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    operation: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    operation_id: String,
    domain: String,
    owner: String,
    surface: String,
    method: String,
    path: String,
    admission: String,
    fixtures: Vec<String>,
    test_selector: String,
    disposition: String,
    mount: Option<String>,
}

fn load(root: &Path) -> Result<Catalog, String> {
    let file = format!("{CONTRACT}/catalog.toml");
    let source = fs::read_to_string(root.join(&file)).map_err(|e| format!("{file}: {e}"))?;
    toml::from_str(&source).map_err(|e| format!("{file}: {e}"))
}

fn contract_dir(surface: &str) -> &str {
    match surface {
        "identity-rpc" => "services/vink-identity/contracts/rpc/v1",
        "notifications-rpc" => "services/vink-notifications/contracts/rpc/v1",
        _ => CONTRACT,
    }
}

fn validate(root: &Path, catalog: &Catalog) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    let mut routes = BTreeMap::new();
    let mut fixtures = BTreeSet::new();
    for path in [GUIDE, RPC_OWNERS[0], RPC_OWNERS[1]] {
        if !root.join(path).is_file() {
            return Err(format!("missing {path}"));
        }
    }
    for op in &catalog.operation {
        let id = &op.operation_id;
        let (prefix, owner_prefix, mounts) = match op.surface.as_str() {
            "product" => (
                if op.domain == "health" {
                    "/health/"
                } else {
                    "/api/v1/"
                },
                "services/vink-app/src/http/",
                &["always", "taxonomy_playground"][..],
            ),
            "staff" => (
                "/api/v1/staff/",
                "services/vink-app/src/http/",
                &["staff_origin"][..],
            ),
            "identity-rpc" => (
                if op.domain == "health" {
                    "/health/"
                } else {
                    "/identity/v1/"
                },
                "services/vink-identity/src/",
                &["always"][..],
            ),
            "notifications-rpc" => (
                if op.domain == "health" {
                    "/health/"
                } else {
                    "/v1/"
                },
                "services/vink-notifications/src/",
                if op.domain == "health" {
                    &["always"][..]
                } else {
                    &["inbox_socket", "ingest_socket"][..]
                },
            ),
            _ => return Err(format!("{id}: invalid surface {}", op.surface)),
        };
        if !ids.insert(id)
            || routes
                .insert(
                    (op.surface.as_str(), op.method.as_str(), op.path.as_str()),
                    op,
                )
                .is_some()
        {
            return Err(format!(
                "duplicate operation {id}: {} {}",
                op.method, op.path
            ));
        }
        if !op.path.starts_with(prefix)
            || (op.surface == "product" && op.path.starts_with("/api/v1/staff/"))
            || !mounts.contains(&op.mount.as_deref().unwrap_or("always"))
            || !id.starts_with(&format!("{}.{}.", op.surface, op.domain))
            || !matches!(
                op.method.as_str(),
                "GET" | "POST" | "DELETE" | "PUT" | "PATCH"
            )
        {
            return Err(format!(
                "{id}: invalid surface or route {} {}",
                op.method, op.path
            ));
        }
        if !op.owner.starts_with(owner_prefix)
            || op.owner.contains("..")
            || !root.join(&op.owner).is_file()
        {
            return Err(format!("{id}: missing HTTP owner {}", op.owner));
        }
        if op.domain.trim().is_empty()
            || op.admission.trim().is_empty()
            || op.test_selector.trim().is_empty()
            || op.disposition.trim().is_empty()
        {
            return Err(format!("{id}: missing catalog metadata"));
        }
        for name in &op.fixtures {
            if name.contains('/') || !name.ends_with(".json") {
                return Err(format!("{id}: invalid fixture name {name}"));
            }
            let dir = contract_dir(&op.surface);
            if fixtures.insert((dir, name.as_str())) {
                let path = root.join(dir).join("fixtures").join(name);
                let data = fs::read(&path).map_err(|e| format!("{id}: {name}: {e}"))?;
                serde_json::from_slice::<serde_json::Value>(&data)
                    .map_err(|e| format!("{id}: {name}: {e}"))?;
            }
        }
    }
    let dir = root.join(CONTRACT).join("fixtures");
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let name = entry.map_err(|e| e.to_string())?.file_name();
        let name = name.to_string_lossy();
        if [
            "auth.",
            "staff.",
            "snapshot.",
            "publication.",
            "moderation.",
            "profile.",
            "author.profile.",
            "following-feed.",
            "saved-works.",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
            && name.ends_with(".json")
            && !fixtures.contains(&(CONTRACT, name.as_ref()))
        {
            return Err(format!("unlisted HTTP fixture: {name}"));
        }
    }
    let rpc = contract_dir("notifications-rpc");
    for entry in fs::read_dir(root.join(rpc).join("fixtures")).map_err(|e| e.to_string())? {
        let name = entry.map_err(|e| e.to_string())?.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".json") && !fixtures.contains(&(rpc, name.as_ref())) {
            return Err(format!("unlisted Notifications RPC fixture: {name}"));
        }
    }
    // The contract's endpoint tables also associate shared fixtures (login requests, errors)
    // with individual operations. Mentioning a fixture on another row cannot satisfy that link.
    let reference =
        fs::read_to_string(root.join(CONTRACT).join("README.md")).map_err(|e| e.to_string())?;
    for row in reference.lines().filter_map(|line| line.strip_prefix("| ")) {
        let Some((endpoint, cells)) = row.split_once('|') else {
            continue;
        };
        let mut words = endpoint.trim_start_matches('`').split_whitespace();
        let (Some(method), Some(path)) = (words.next(), words.next()) else {
            continue;
        };
        let path = path.trim_end_matches('`');
        let surface = if path.starts_with("/api/v1/staff/") {
            "staff"
        } else {
            "product"
        };
        let Some(op) = routes.get(&(surface, method, path)) else {
            continue;
        };
        for link in cells.split("](fixtures/").skip(1) {
            let Some((name, _)) = link.split_once(')') else {
                continue;
            };
            if !op.fixtures.iter().any(|fixture| fixture == name) {
                return Err(format!(
                    "{}: missing documented fixture {name}",
                    op.operation_id
                ));
            }
        }
    }
    Ok(())
}

fn page(title: &str) -> String {
    format!("# {title}\n\n<!-- Sinh bằng cargo xtask api-reference. -->\n\n")
}

fn surface_page(catalog: &Catalog, surface: &str, label: &str) -> String {
    let mut out = page(label);
    out.push_str("[Danh mục API](README.md)\n\n");
    let mut ops: Vec<_> = catalog
        .operation
        .iter()
        .filter(|op| op.surface == surface || (surface == "rpc" && op.surface.ends_with("-rpc")))
        .collect();
    ops.sort_by_key(|op| (&op.surface, &op.domain, &op.path, &op.method));
    for op in ops {
        if surface == "rpc" {
            let service = if op.surface == "identity-rpc" {
                "Identity"
            } else {
                "Notifications"
            };
            writeln!(out, "## {service} · `{} {}`\n", op.method, op.path).unwrap();
        } else {
            writeln!(out, "## `{} {}`\n", op.method, op.path).unwrap();
        }
        writeln!(out, "{}.\n", op.admission).unwrap();
        writeln!(
            out,
            "- `{}` · {} · {} · [mã nguồn](../../{})",
            op.operation_id, op.domain, op.disposition, op.owner
        )
        .unwrap();
        writeln!(out, "- Bộ lọc test: `{}`", op.test_selector).unwrap();
        if let Some(mount) = &op.mount {
            writeln!(out, "- Điều kiện mount: `{mount}`").unwrap();
        }
        let contract = contract_dir(&op.surface);
        let links: Vec<_> = op
            .fixtures
            .iter()
            .map(|name| format!("[{name}](../../{contract}/fixtures/{name})"))
            .collect();
        if !links.is_empty() {
            writeln!(out, "- Fixture: {}", links.join(", ")).unwrap();
        }
        writeln!(out).unwrap();
    }
    out.trim_end().to_owned() + "\n"
}

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let catalog = load(root)?;
    validate(root, &catalog)?;
    let mut index = page("Tra cứu API Vink");
    writeln!(
        index,
        "Danh mục gồm {} thao tác HTTP và RPC. Các đường dẫn tương thích đang mount có mục riêng.\n",
        catalog.operation.len()
    )
    .unwrap();
    writeln!(index, "- [Product HTTP](product.md) — các route Product và probe sức khỏe App.\n- [Staff HTTP](staff.md) — xác thực, phiên và kiểm duyệt.\n- [Private RPC](private-rpc.md) — hợp đồng của hai dịch vụ qua Unix socket.\n- [Kịch bản gọi thử bằng `curl`](curl-examples.md) — 7 hành trình caller trên stack scratch loopback (không lưu secret).\n\n[Catalog của provider](../../{CONTRACT}/catalog.toml) · [Quy trình cập nhật](../../{GUIDE})").unwrap();
    let mut rpc = surface_page(&catalog, "rpc", "Private RPC");
    writeln!(
        rpc,
        "\n[Hợp đồng Identity](../../{}) · [Hợp đồng Notifications](../../{})",
        RPC_OWNERS[0], RPC_OWNERS[1]
    )
    .unwrap();
    let dir = root.join("docs/api");
    if !check {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    for (name, expected) in [
        ("README.md", index),
        (
            "product.md",
            surface_page(&catalog, "product", "Product HTTP"),
        ),
        ("staff.md", surface_page(&catalog, "staff", "Staff HTTP")),
        ("private-rpc.md", rpc),
    ] {
        let path = dir.join(name);
        if check {
            if fs::read_to_string(&path).ok().as_ref() != Some(&expected) {
                return Err(format!(
                    "docs/api/{name}: regenerate with cargo xtask api-reference"
                ));
            }
        } else {
            fs::write(&path, expected).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_fixture_must_still_belong_to_the_documented_route() {
        let root = crate::root();
        let mut catalog = load(&root).unwrap();
        let login = catalog
            .operation
            .iter_mut()
            .find(|op| op.operation_id == "staff.auth.login")
            .unwrap();
        login
            .fixtures
            .retain(|name| name != "auth.login.request.json");
        assert_eq!(
            validate(&root, &catalog).unwrap_err(),
            "staff.auth.login: missing documented fixture auth.login.request.json"
        );
    }

    #[test]
    fn catalog_rejects_an_omitted_http_fixture() {
        let root = crate::root();
        let mut catalog = load(&root).unwrap();
        validate(&root, &catalog).unwrap();
        for op in &mut catalog.operation {
            op.fixtures
                .retain(|name| name != "publication.children.json");
        }
        assert_eq!(
            validate(&root, &catalog).unwrap_err(),
            "unlisted HTTP fixture: publication.children.json"
        );
    }
}
