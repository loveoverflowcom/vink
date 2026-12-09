//! Probe the production composition without running a business handler or connecting to a DB.
use super::*;
use axum::body::Body;
use axum::extract::MatchedPath;
use axum::http::{Method, Request, StatusCode};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tower::ServiceExt;

#[derive(serde::Deserialize)]
struct Catalog {
    operation: Vec<Operation>,
}

#[derive(serde::Deserialize)]
struct Operation {
    method: String,
    path: String,
    surface: String,
    mount: Option<String>,
}

type Mounts = BTreeMap<String, BTreeSet<String>>;

fn router_for(staff_enabled: bool, playground: bool, reads: bool) -> Router {
    let pool = crate::persistence::lazy_pool("postgres://unused@127.0.0.1:1/unused").unwrap();
    let state = AppState::new(
        Vink::new(PgStore::new(pool)),
        Arc::new(crate::identity::NoAuthority),
        "https://product.example",
        Path::new("target/site"),
    );
    let staff = StaffEntrance::new(
        "https://staff.example",
        IdentityClient::with_timeout("unused.sock".into(), 0, Duration::from_millis(10)),
        true,
    );
    let mut state = state
        .with_staff(staff_enabled.then_some(staff))
        .with_following_feed_enabled(reads)
        .with_reputation_reads(reads);
    state.taxonomy_playground = playground;
    api_router(state).method_not_allowed_fallback(|matched: MatchedPath| async move {
        matched.as_str().to_owned()
    })
}

// Include independently discovered paths so dropping the only row for a mounted path fails.
// Source literals only supply candidate URLs. Axum decides the template and methods.
fn candidate_paths() -> BTreeSet<String> {
    fn collect(dir: &Path, paths: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let file = entry.unwrap().path();
            if file.is_dir() {
                collect(&file, paths);
            } else if file.extension().is_some_and(|ext| ext == "rs") {
                let source = std::fs::read_to_string(file).unwrap();
                for route in source.split(".route(").skip(1) {
                    let Some((path, _)) = route
                        .trim_start()
                        .strip_prefix('"')
                        .and_then(|literal| literal.split_once('"'))
                    else {
                        continue;
                    };
                    // Root health routes belong to App. Playground HTML is a dev asset, and
                    // the Product/Staff routes are nested under their respective API roots.
                    if path.starts_with("/health/") {
                        paths.insert(path.to_owned());
                    } else if path.starts_with('/') && !path.starts_with("/taxonomy-playground/") {
                        paths.insert(format!("/api/v1{path}"));
                        paths.insert(format!("/api/v1/staff{path}"));
                    }
                }
            }
        }
    }
    let mut paths = BTreeSet::new();
    collect(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/http")
            .as_path(),
        &mut paths,
    );
    paths
}

async fn mounted(router: &Router, paths: BTreeSet<String>) -> Mounts {
    let mut mounts = Mounts::new();
    for path in paths {
        let url = path
            .split('/')
            .map(|part| {
                if part.starts_with('{') {
                    "example"
                } else {
                    part
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri(url)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let Some(allow) = response.headers().get(header::ALLOW) else {
            continue;
        };
        let methods: BTreeSet<String> = allow
            .to_str()
            .unwrap()
            .split(',')
            .map(str::trim)
            .filter(|m| *m != "HEAD" && !m.is_empty())
            .map(str::to_owned)
            .collect();
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        if body.as_ref() == path.as_bytes() {
            mounts.insert(path, methods);
        }
    }
    mounts
}

/// Static API checks run this module for catalog edits. Reading the file at run time, never
/// with `include_str!`, keeps a catalog-only change out of the App compilation and runtime
/// lanes in verify changed.
fn catalog() -> Catalog {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/http/v1/catalog.toml");
    toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[tokio::test]
async fn catalog_matches_api_router() {
    let catalog = catalog();
    let mut candidates = candidate_paths();
    candidates.extend(
        catalog
            .operation
            .iter()
            .filter(|op| matches!(op.surface.as_str(), "product" | "staff"))
            .map(|op| op.path.clone()),
    );
    for (staff, playground, reads) in [(true, true, true), (false, false, false)] {
        let mut expected = Mounts::new();
        for op in catalog
            .operation
            .iter()
            .filter(|op| match op.surface.as_str() {
                "product" => match op.mount.as_deref() {
                    Some("contract_only") => false,
                    Some("taxonomy_playground") => playground,
                    _ => true,
                },
                "staff" => staff,
                _ => false,
            })
        {
            expected
                .entry(op.path.clone())
                .or_default()
                .insert(op.method.clone());
        }
        let actual = mounted(&router_for(staff, playground, reads), candidates.clone()).await;
        let missing: Vec<_> = expected
            .iter()
            .filter(|(path, methods)| actual.get(*path) != Some(*methods))
            .collect();
        let extra: Vec<_> = actual
            .iter()
            .filter(|(path, methods)| expected.get(*path) != Some(*methods))
            .collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "staff={staff} playground={playground} missing={missing:?} extra={extra:?}"
        );
    }
}

#[tokio::test]
async fn every_mounted_staff_operation_negotiates_origin_refusals_with_no_store() {
    use prost::Message;
    let catalog = catalog();
    let router = router_for(true, false, false);
    for operation in catalog.operation.iter().filter(|op| op.surface == "staff") {
        let url = operation
            .path
            .split('/')
            .map(|part| {
                if part.starts_with('{') {
                    "example"
                } else {
                    part
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        for mime in ["application/json", "application/protobuf"] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(operation.method.as_str())
                        .uri(&url)
                        .header(header::ORIGIN, "https://product.example")
                        .header(header::ACCEPT, mime)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "{} {}",
                operation.method,
                url
            );
            assert_eq!(response.headers()[header::CONTENT_TYPE], mime);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            assert_eq!(response.headers()[header::VARY], "Accept");
            let bytes = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            if mime == "application/protobuf" {
                let error = proto::vink::staff::common::v1::ErrorEnvelope::decode(bytes)
                    .unwrap()
                    .error
                    .unwrap();
                assert_eq!(error.code, "forbidden");
            } else {
                let envelope: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(envelope["error"]["code"], "forbidden");
            }
        }
    }
}

#[tokio::test]
async fn catalog_probe_distinguishes_methods_and_missing_paths() {
    let paths = ["/api/v1/auth/session", "/api/v1/auth/nonexistent"].map(String::from);
    let actual = mounted(&router_for(true, false, false), paths.clone().into()).await;
    assert_eq!(actual[&paths[0]], ["DELETE".into(), "GET".into()].into());
    assert!(!actual.contains_key(&paths[1]));
}

#[tokio::test]
async fn password_login_paths_keep_product_guard() {
    let router = router_for(true, false, false);
    for path in ["/api/v1/auth/login", "/api/v1/auth/password/login"] {
        for (origin, status) in [
            ("https://product.example", StatusCode::NOT_IMPLEMENTED),
            ("https://staff.example", StatusCode::FORBIDDEN),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::post(path)
                        .header(header::ORIGIN, origin)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status, "{path} from {origin}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            assert!(!response.headers().contains_key(header::SET_COOKIE));
        }
    }
}

#[tokio::test]
async fn retired_aliases_return_not_found() {
    let router = router_for(false, false, false);
    for (method, alias) in [
        (
            "POST",
            "/api/v1/works/00000000-0000-4000-8000-000000000001/publication/private",
        ),
        (
            "GET",
            "/api/v1/works/00000000-0000-4000-8000-000000000001/publication/me",
        ),
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(alias)
                    .header(header::ORIGIN, "https://product.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{alias}");
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["error"]["code"], "not_found", "{alias}");
    }
}

#[tokio::test]
async fn non_business_probes_stay_json_and_taxonomy_scratch_stays_unmounted_in_production() {
    let prod = router_for(false, false, false);
    for probe in ["/health/live", "/health/ready"] {
        let response = prod
            .clone()
            .oneshot(
                Request::get(probe)
                    .header(header::ACCEPT, "application/protobuf")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/json",
            "{probe} stays minimal JSON probe"
        );
    }

    let scratch_routes = [
        ("GET", "/api/v1/internal/taxonomy"),
        ("GET", "/api/v1/internal/taxonomy/r1"),
        ("POST", "/api/v1/internal/taxonomy/r1"),
        ("POST", "/api/v1/internal/taxonomy/r1/override"),
    ];
    for (method, path) in scratch_routes {
        let response = prod
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header(header::ORIGIN, "https://product.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::NOT_FOUND,
            "{method} {path} must not mount when taxonomy_playground=false"
        );
    }

    let scratch = router_for(false, true, false);
    let paths: BTreeSet<String> = scratch_routes
        .iter()
        .map(|(_, p)| (*p).to_owned())
        .collect();
    let actual = mounted(&scratch, paths).await;
    assert_eq!(
        actual.get("/api/v1/internal/taxonomy"),
        Some(&BTreeSet::from(["GET".to_owned()]))
    );
    assert_eq!(
        actual.get("/api/v1/internal/taxonomy/{revision}"),
        None,
        "example segment matches template"
    );
    let templates = BTreeSet::from([
        "/api/v1/internal/taxonomy".to_owned(),
        "/api/v1/internal/taxonomy/{revision}".to_owned(),
        "/api/v1/internal/taxonomy/{revision}/override".to_owned(),
    ]);
    let actual_templates = mounted(&scratch, templates).await;
    assert_eq!(
        actual_templates.get("/api/v1/internal/taxonomy"),
        Some(&BTreeSet::from(["GET".to_owned()]))
    );
    assert_eq!(
        actual_templates.get("/api/v1/internal/taxonomy/{revision}"),
        Some(&BTreeSet::from(["GET".to_owned(), "POST".to_owned()]))
    );
    assert_eq!(
        actual_templates.get("/api/v1/internal/taxonomy/{revision}/override"),
        Some(&BTreeSet::from(["POST".to_owned()]))
    );
}
