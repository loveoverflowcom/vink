//! Static, Vietnamese views of the provider-owned catalog.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const CONTRACT: &str = "services/vink-app/contracts/http/v1";
const ALLOWLIST_FILE: &str = "services/vink-app/contracts/http/v1/protobuf-baseline-allowlist.toml";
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
struct BaselineAllowlist {
    baseline_sha: String,
    baseline_total: usize,
    operation_ids: Vec<String>,
}

#[derive(Clone, Deserialize)]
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
    provider: String,
    callers: Vec<String>,
    migration_pr: String,
    wire_status: String,
    wire_status_reason: Option<String>,
    proto_schema: Option<String>,
    proto_request: Option<String>,
    /// Media types of a body that is raw bytes, not a message (#1215). The answer and every
    /// refusal stay Protobuf.
    #[serde(default)]
    raw_request_types: Vec<String>,
    /// Media types of a success answer that is raw bytes, not a message (#1216). Every refusal
    /// stays Protobuf.
    #[serde(default)]
    raw_response_types: Vec<String>,
    proto_response: Option<String>,
    proto_error: Option<String>,
    #[serde(default)]
    proto_fixtures: Vec<String>,
    max_request_bytes: Option<usize>,
    cacheable: Option<bool>,
}

fn load(root: &Path) -> Result<Catalog, String> {
    let file = format!("{CONTRACT}/catalog.toml");
    let source = fs::read_to_string(root.join(&file)).map_err(|e| format!("{file}: {e}"))?;
    let source = format!(
        "{source}\n{}",
        include_str!("../../services/vink-identity/contracts/rpc/v1/catalog.toml")
    );
    toml::from_str(&source).map_err(|e| format!("{file}: {e}"))
}

fn load_allowlist(root: &Path) -> Result<BaselineAllowlist, String> {
    let source = fs::read_to_string(root.join(ALLOWLIST_FILE))
        .map_err(|e| format!("{ALLOWLIST_FILE}: {e}"))?;
    toml::from_str(&source).map_err(|e| format!("{ALLOWLIST_FILE}: {e}"))
}

fn contract_dir(surface: &str) -> &str {
    match surface {
        "identity-rpc" => "services/vink-identity/contracts/rpc/v1",
        "notifications-rpc" => "services/vink-notifications/contracts/rpc/v1",
        _ => CONTRACT,
    }
}

fn proto_dir(surface: &str) -> &str {
    match surface {
        "identity-rpc" => "services/vink-identity/contracts/rpc/v1/proto",
        "notifications-rpc" => "services/vink-notifications/contracts/rpc/v1/proto",
        _ => "services/vink-app/contracts/http/v1/proto",
    }
}

fn validate(root: &Path, catalog: &Catalog) -> Result<(), String> {
    let allowlist = load_allowlist(root)?;
    if allowlist.operation_ids.len() != allowlist.baseline_total {
        return Err(format!(
            "{ALLOWLIST_FILE}: baseline_total={} differs from {} entries",
            allowlist.baseline_total,
            allowlist.operation_ids.len()
        ));
    }
    let allowlist_ids: BTreeSet<&str> =
        allowlist.operation_ids.iter().map(String::as_str).collect();
    if allowlist_ids.len() != allowlist.operation_ids.len() {
        return Err(format!("{ALLOWLIST_FILE}: duplicate operation_id"));
    }

    let mut ids = BTreeSet::new();
    let mut routes = BTreeMap::new();
    let mut fixtures = BTreeSet::new();
    let mut proto_fixtures = BTreeSet::new();
    for path in [GUIDE, RPC_OWNERS[0], RPC_OWNERS[1]] {
        if !root.join(path).is_file() {
            return Err(format!("missing {path}"));
        }
    }
    for op in &catalog.operation {
        let id = &op.operation_id;
        let (prefix, owner_prefix, mounts, expected_provider) = match op.surface.as_str() {
            "product" => (
                if op.domain == "health" {
                    "/health/"
                } else {
                    "/api/v1/"
                },
                "services/vink-app/src/http/",
                &["always", "taxonomy_playground", "contract_only"][..],
                "vink-app",
            ),
            "staff" => (
                "/api/v1/staff/",
                "services/vink-app/src/http/",
                &["staff_origin"][..],
                "vink-app",
            ),
            "identity-rpc" => (
                if op.domain == "health" {
                    "/health/"
                } else {
                    "/identity/v1/"
                },
                "services/vink-identity/src/",
                &["always"][..],
                "vink-identity",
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
                    &["inbox_socket", "ingest_socket", "contract_only"][..]
                },
                "vink-notifications",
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
        if op.mount.as_deref() == Some("contract_only")
            && (op.domain != "notifications" || op.wire_status != "protobuf_default")
        {
            return Err(format!(
                "{id}: contract_only requires a Notifications Protobuf contract"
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
        if op.provider != expected_provider {
            return Err(format!(
                "{id}: invalid provider `{}` (expected `{expected_provider}`)",
                op.provider
            ));
        }
        if op.callers.is_empty() || op.callers.iter().any(|c| c.trim().is_empty()) {
            return Err(format!("{id}: callers must be a non-empty list"));
        }
        if !matches!(
            op.migration_pr.as_str(),
            "PR-01" | "PR-02" | "PR-03" | "PR-04" | "PR-05" | "PR-06" | "PR-07"
        ) {
            return Err(format!("{id}: invalid migration_pr `{}`", op.migration_pr));
        }
        match op.wire_status.as_str() {
            "protobuf_dual" | "protobuf_default" => {
                let schema = op
                    .proto_schema
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| format!("{id}: missing proto_schema"))?;
                if schema.contains("..")
                    || !root.join(proto_dir(&op.surface)).join(schema).is_file()
                {
                    return Err(format!("{id}: missing proto schema `{schema}`"));
                }
                let answers_message = op
                    .proto_response
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                match (answers_message, op.raw_response_types.is_empty()) {
                    (true, true) => {}
                    (false, true) => return Err(format!("{id}: missing proto_response")),
                    (true, false) => {
                        return Err(format!(
                            "{id}: an answer is either proto_response or raw_response_types"
                        ));
                    }
                    (false, false) if op.cacheable == Some(true) => {
                        return Err(format!("{id}: raw bytes are never cacheable"));
                    }
                    (false, false) => {}
                }
                if op
                    .proto_error
                    .as_deref()
                    .is_none_or(|s| s.trim().is_empty())
                {
                    return Err(format!("{id}: missing proto_error"));
                }
                let message = op
                    .proto_request
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                if !op.raw_request_types.is_empty() {
                    if message {
                        return Err(format!(
                            "{id}: a body is either proto_request or raw_request_types"
                        ));
                    }
                    if op.max_request_bytes.is_none() {
                        return Err(format!("{id}: a raw body needs max_request_bytes"));
                    }
                } else if matches!(op.method.as_str(), "PUT" | "POST" | "PATCH") && !message {
                    return Err(format!("{id}: missing proto_request for {}", op.method));
                }
                if let Some(max_bytes) = op.max_request_bytes
                    && max_bytes == 0
                {
                    return Err(format!("{id}: max_request_bytes must be positive"));
                }
                if op.cacheable == Some(true) && op.method != "GET" {
                    return Err(format!(
                        "{id}: only GET operations may set cacheable = true"
                    ));
                }
                if op.proto_fixtures.is_empty() {
                    return Err(format!("{id}: missing proto_fixtures"));
                }
                let dir = contract_dir(&op.surface);
                for name in &op.proto_fixtures {
                    if name.contains('/') || !name.ends_with(".pb") {
                        return Err(format!("{id}: invalid proto fixture name {name}"));
                    }
                    if proto_fixtures.insert((dir, name.as_str())) {
                        let path = root.join(dir).join("fixtures").join(name);
                        let data = fs::read(&path).map_err(|e| format!("{id}: {name}: {e}"))?;
                        if data.is_empty() {
                            return Err(format!("{id}: {name}: empty protobuf fixture"));
                        }
                    }
                }
            }
            "pending_migration" => {
                if !allowlist_ids.contains(id.as_str()) {
                    return Err(format!(
                        "{id}: new business API outside baseline allowlist cannot use wire_status = pending_migration; add a Protobuf schema"
                    ));
                }
            }
            "compat_alias_pending_retire" => {
                if !allowlist_ids.contains(id.as_str()) || op.disposition != "DEPRECATE" {
                    return Err(format!(
                        "{id}: compat_alias_pending_retire requires baseline allowlist membership and disposition = DEPRECATE"
                    ));
                }
                if op
                    .wire_status_reason
                    .as_deref()
                    .is_none_or(|s| s.trim().is_empty())
                {
                    return Err(format!("{id}: missing wire_status_reason"));
                }
            }
            "non_business_probe" => {
                if op.domain != "health" {
                    return Err(format!(
                        "{id}: non_business_probe is reserved for domain = health"
                    ));
                }
                if op
                    .wire_status_reason
                    .as_deref()
                    .is_none_or(|s| s.trim().is_empty())
                {
                    return Err(format!("{id}: missing wire_status_reason"));
                }
            }
            "non_business_scratch" => {
                if op.mount.as_deref() != Some("taxonomy_playground") {
                    return Err(format!(
                        "{id}: non_business_scratch requires explicit scratch mount"
                    ));
                }
                if op
                    .wire_status_reason
                    .as_deref()
                    .is_none_or(|s| s.trim().is_empty())
                {
                    return Err(format!("{id}: missing wire_status_reason"));
                }
            }
            "http_redirect" => {
                if op.method != "GET" {
                    return Err(format!("{id}: http_redirect is reserved for GET"));
                }
                if op.proto_request.is_some()
                    || op.proto_response.is_some()
                    || !op.raw_response_types.is_empty()
                {
                    return Err(format!("{id}: http_redirect carries no DTO"));
                }
                if op.cacheable == Some(true) {
                    return Err(format!("{id}: http_redirect is never cacheable"));
                }
                if op
                    .wire_status_reason
                    .as_deref()
                    .is_none_or(|s| s.trim().is_empty())
                {
                    return Err(format!("{id}: missing wire_status_reason"));
                }
            }
            other => return Err(format!("{id}: invalid wire_status `{other}`")),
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
        // Resource fixtures belong to an operation. Shared error examples can also
        // serve the consumer's classifier across routes and are linked where documented.
        if !name.starts_with("error.")
            && name.ends_with(".json")
            && !fixtures.contains(&(CONTRACT, name.as_ref()))
        {
            return Err(format!("unlisted HTTP fixture: {name}"));
        }
        if name.ends_with(".pb") && !proto_fixtures.contains(&(CONTRACT, name.as_ref())) {
            return Err(format!("unlisted Protobuf fixture: {name}"));
        }
    }
    for (label, surface) in [
        ("Notifications RPC", "notifications-rpc"),
        ("Identity RPC", "identity-rpc"),
    ] {
        let rpc = contract_dir(surface);
        for entry in fs::read_dir(root.join(rpc).join("fixtures")).map_err(|e| e.to_string())? {
            let name = entry.map_err(|e| e.to_string())?.file_name();
            let name = name.to_string_lossy();
            if surface == "notifications-rpc"
                && name.ends_with(".json")
                && !fixtures.contains(&(rpc, name.as_ref()))
            {
                return Err(format!("unlisted {label} fixture: {name}"));
            }
            if name.ends_with(".pb") && !proto_fixtures.contains(&(rpc, name.as_ref())) {
                return Err(format!("unlisted {label} Protobuf fixture: {name}"));
            }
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
        writeln!(out, "{}.\n", op.admission.trim_end_matches('.')).unwrap();
        writeln!(
            out,
            "- `{}` · {} · {} · [mã nguồn](../../{})",
            op.operation_id, op.domain, op.disposition, op.owner
        )
        .unwrap();
        writeln!(out, "- Bộ lọc test: `{}`", op.test_selector).unwrap();
        if let Some(mount) = &op.mount {
            if mount == "contract_only" {
                out.push_str("- Route dự thảo, chưa mount (`contract_only`).\n");
            } else {
                writeln!(out, "- Điều kiện mount: `{mount}`").unwrap();
            }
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
        if !op.raw_request_types.is_empty() {
            writeln!(
                out,
                "- Body là byte thô `{}`, tối đa {} byte. Kết quả và lỗi vẫn theo `Accept`.",
                op.raw_request_types.join("`, `"),
                op.max_request_bytes.unwrap_or_default()
            )
            .unwrap();
        }
        if !op.raw_response_types.is_empty() {
            writeln!(
                out,
                "- Kết quả là byte thô `{}`. `Accept` chỉ chọn cách ghi lỗi.",
                op.raw_response_types.join("`, `")
            )
            .unwrap();
        }
        if surface == "staff"
            && let (Some(schema), Some(response), Some(error)) =
                (&op.proto_schema, &op.proto_response, &op.proto_error)
        {
            let request = op.proto_request.as_deref().unwrap_or("không có body");
            writeln!(out,
                "- [Schema](../../{contract}/proto/{schema}) · Request `{request}` · Success `{response}` · Refusal `{error}`"
            ).unwrap();
            let fixtures: Vec<_> = op
                .proto_fixtures
                .iter()
                .map(|name| format!("[{name}](../../{contract}/fixtures/{name})"))
                .collect();
            writeln!(out, "- Fixture Protobuf · {}", fixtures.join(", ")).unwrap();
        }
        writeln!(out).unwrap();
    }
    out.trim_end().to_owned() + "\n"
}

fn protobuf_inventory_page(catalog: &Catalog, allowlist: &BaselineAllowlist) -> String {
    let mut out = page("Inventory chuyển đổi Protobuf (Epic #884)");
    out.push_str(
        "[Danh mục API](README.md) · [ADR Protobuf](../architecture/protobuf-api-contracts.md)\n\n",
    );
    writeln!(
        out,
        "Mốc khởi điểm đối chiếu từ `{}` gồm **{} operation** (`baseline_total = {}`).\n",
        allowlist.baseline_sha,
        catalog.operation.len(),
        allowlist.baseline_total
    )
    .unwrap();

    let mut by_surface: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by_pr: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by_status: BTreeMap<&str, usize> = BTreeMap::new();
    for op in &catalog.operation {
        *by_surface.entry(op.surface.as_str()).or_default() += 1;
        *by_pr.entry(op.migration_pr.as_str()).or_default() += 1;
        *by_status.entry(op.wire_status.as_str()).or_default() += 1;
    }

    out.push_str("## Tổng hợp theo bề mặt và lát PR\n\n");
    out.push_str("| Phân nhóm | Số lượng |\n| --- | ---: |\n");
    for (surface, count) in by_surface {
        writeln!(out, "| Surface `{surface}` | {count} |").unwrap();
    }
    for (pr, count) in by_pr {
        writeln!(out, "| Nhóm `{pr}` | {count} |").unwrap();
    }
    for (status, count) in by_status {
        writeln!(out, "| Trạng thái `{status}` | {count} |").unwrap();
    }

    out.push_str("\n## Ngoại biên ngoài phạm vi API nghiệp vụ\n\n");
    out.push_str("- **HTML SSR:** các trang Leptos SSR (`GET /`, `/@handle`, `/w/:id/:slug`, …) thuộc bề mặt trình duyệt HTML, không nằm trong hợp đồng Protobuf.\n");
    out.push_str("- **Tài nguyên tĩnh:** `/pkg/*`, `/assets/*`, font WOFF2, WebP avatar, biểu tượng thương hiệu giữ nguyên HTTP tĩnh bất biến.\n");
    out.push_str("- **Giao thức bên ngoài:** TLS/HTTP edge (Cloudflare), PostgreSQL wire protocol, và email outbox giữ nguyên theo chủ sở hữu tương ứng.\n\n");

    out.push_str("## Danh mục chi tiết\n\n");
    out.push_str("| `operation_id` | Surface | Provider | Callers | PR | Trạng thái wire | Schema / Lý do |\n");
    out.push_str("| --- | --- | --- | --- | --- | --- | --- |\n");
    let mut ops: Vec<_> = catalog.operation.iter().collect();
    ops.sort_by_key(|op| (&op.migration_pr, &op.surface, &op.operation_id));
    for op in ops {
        let callers = op.callers.join(", ");
        let detail = if op.wire_status == "non_business_probe" {
            let reason = op
                .wire_status_reason
                .as_deref()
                .unwrap_or("Probe phi nghiệp vụ");
            format!("{reason} (kiểm: `{}`)", op.test_selector)
        } else {
            op.proto_schema
                .as_deref()
                .or(op.wire_status_reason.as_deref())
                .unwrap_or("Chờ chuyển theo PR")
                .to_owned()
        };
        writeln!(
            out,
            "| `{}` | `{}` | `{}` | `{}` | `{}` | `{}` | {} |",
            op.operation_id,
            op.surface,
            op.provider,
            callers,
            op.migration_pr,
            op.wire_status,
            detail
        )
        .unwrap();
    }
    out
}

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let catalog = load(root)?;
    validate(root, &catalog)?;
    let allowlist = load_allowlist(root)?;
    let mut index = page("Tra cứu API Vink");
    writeln!(
        index,
        "Danh mục gồm {} thao tác HTTP và RPC. Các đường dẫn tương thích đang mount có mục riêng.\n",
        catalog.operation.len()
    )
    .unwrap();
    writeln!(index, "- [Product HTTP](product.md) — các route Product và probe sức khỏe App.\n- [Staff HTTP](staff.md) — xác thực, phiên và kiểm duyệt.\n- [Private RPC](private-rpc.md) — hợp đồng của hai dịch vụ qua Unix socket.\n- [Inventory chuyển đổi Protobuf](protobuf-inventory.md) — gắn từng operation với surface, provider, caller, nhóm PR và trạng thái schema.\n- [Kịch bản gọi thử bằng `curl`](curl-examples.md) — 7 hành trình caller trên stack scratch loopback (không lưu secret).\n\n[Catalog của provider](../../{CONTRACT}/catalog.toml) · [Quy trình cập nhật](../../{GUIDE})").unwrap();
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
        (
            "protobuf-inventory.md",
            protobuf_inventory_page(&catalog, &allowlist),
        ),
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

    #[test]
    fn new_business_api_without_protobuf_schema_is_rejected() {
        let root = crate::root();
        let mut catalog = load(&root).unwrap();
        let mut new_op = catalog
            .operation
            .iter()
            .find(|op| op.operation_id == "product.auth.start")
            .unwrap()
            .clone();
        new_op.operation_id = "product.auth.new_unmigrated_probe".into();
        new_op.path = "/api/v1/auth/new-unmigrated".into();
        new_op.proto_schema = None;
        catalog.operation.push(new_op.clone());
        assert_eq!(
            validate(&root, &catalog).unwrap_err(),
            "product.auth.new_unmigrated_probe: missing proto_schema"
        );

        new_op.wire_status = "pending_migration".into();
        *catalog.operation.last_mut().unwrap() = new_op;
        let err = validate(&root, &catalog).unwrap_err();
        assert!(
            err.contains("outside baseline allowlist"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn a_raw_body_is_bounded_and_never_also_a_message() {
        let root = crate::root();
        let mut catalog = load(&root).unwrap();
        validate(&root, &catalog).unwrap();
        let index = catalog
            .operation
            .iter()
            .position(|op| op.operation_id == "product.drafts.receive_image")
            .unwrap();
        let raw = catalog.operation[index].clone();
        type Edit = fn(&mut Operation);
        let cases: [(Edit, &str); 3] = [
            (
                |op| op.max_request_bytes = None,
                "a raw body needs max_request_bytes",
            ),
            (
                |op| op.proto_request = Some("vink.product.writing.v1.SaveDraftRequest".into()),
                "a body is either proto_request or raw_request_types",
            ),
            (
                |op| op.raw_request_types.clear(),
                "missing proto_request for PUT",
            ),
        ];
        for (edit, expected) in cases {
            catalog.operation[index] = raw.clone();
            edit(&mut catalog.operation[index]);
            assert_eq!(
                validate(&root, &catalog).unwrap_err(),
                format!("product.drafts.receive_image: {expected}")
            );
        }
    }

    #[test]
    fn a_raw_answer_is_private_and_never_also_a_message() {
        let root = crate::root();
        let mut catalog = load(&root).unwrap();
        let index = catalog
            .operation
            .iter()
            .position(|op| op.operation_id == "product.drafts.read_image")
            .unwrap();
        let raw = catalog.operation[index].clone();
        type Edit = fn(&mut Operation);
        let cases: [(Edit, &str); 3] = [
            (
                |op| op.cacheable = Some(true),
                "raw bytes are never cacheable",
            ),
            (
                |op| op.proto_response = Some("vink.product.writing.v1.DraftImage".into()),
                "an answer is either proto_response or raw_response_types",
            ),
            (|op| op.raw_response_types.clear(), "missing proto_response"),
        ];
        for (edit, expected) in cases {
            catalog.operation[index] = raw.clone();
            edit(&mut catalog.operation[index]);
            assert_eq!(
                validate(&root, &catalog).unwrap_err(),
                format!("product.drafts.read_image: {expected}")
            );
        }
    }

    #[test]
    fn http_redirect_is_a_get_without_dto_cache_or_missing_reason() {
        let root = crate::root();
        let mut catalog = load(&root).unwrap();
        validate(&root, &catalog).unwrap();
        let index = catalog
            .operation
            .iter()
            .position(|op| op.operation_id == "product.auth.google_callback")
            .unwrap();
        let redirect = catalog.operation[index].clone();
        type Edit = fn(&mut Operation);
        let cases: [(Edit, &str); 4] = [
            (|op| op.method = "POST".into(), "reserved for GET"),
            (
                |op| op.proto_response = Some("vink.product.auth.v1.SessionState".into()),
                "carries no DTO",
            ),
            (|op| op.cacheable = Some(true), "never cacheable"),
            (
                |op| op.wire_status_reason = Some(" ".into()),
                "missing wire_status_reason",
            ),
        ];
        for (edit, expected) in cases {
            catalog.operation[index] = redirect.clone();
            edit(&mut catalog.operation[index]);
            let error = validate(&root, &catalog).unwrap_err();
            assert!(error.contains(expected), "{expected}: {error}");
        }
    }

    #[test]
    fn non_business_probe_requires_health_domain_and_reason() {
        let root = crate::root();
        let mut catalog = load(&root).unwrap();
        let op = catalog
            .operation
            .iter_mut()
            .find(|op| op.operation_id == "product.auth.start")
            .unwrap();
        op.wire_status = "non_business_probe".into();
        assert!(validate(&root, &catalog).is_err());
    }
}
