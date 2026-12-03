//! Probe the production composition without running a business handler or connecting to a DB.
use super::*;
use axum::body::Body;
use axum::extract::MatchedPath;
use axum::http::{Method, Request};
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
}

type Mounts = BTreeMap<String, BTreeSet<String>>;

fn router_with_staff() -> Router {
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
    api_router(state.with_staff(Some(staff))).method_not_allowed_fallback(
        |matched: MatchedPath| async move { matched.as_str().to_owned() },
    )
}

// Include independently discovered paths so dropping the only row for a mounted path fails.
// Source literals only supply candidate URLs. Axum decides the template and methods.
fn candidate_paths() -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    for source in [
        include_str!("auth.rs"),
        include_str!("auth/staff.rs"),
        include_str!("api.rs"),
        include_str!("moderation.rs"),
        include_str!("collections.rs"),
        include_str!("appeals.rs"),
    ] {
        for part in source
            .split('"')
            .filter(|s| s.starts_with('/') && !s.contains(char::is_whitespace))
        {
            if part.starts_with("/auth/") {
                paths.insert(format!("/api/v1{part}"));
                paths.insert(format!("/api/v1/staff{part}"));
            } else if part.starts_with("/moderation/") {
                paths.insert(format!("/api/v1/staff{part}"));
            } else if part.starts_with("/works/")
                && (part.contains("/publication")
                    || ["/reader", "/snapshots", "/delete", "/appeals"]
                        .iter()
                        .any(|suffix| part.ends_with(suffix)))
            {
                paths.insert(format!("/api/v1{part}"));
            }
        }
    }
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

#[tokio::test]
async fn catalog_matches_api_router() {
    let catalog: Catalog =
        toml::from_str(include_str!("../../contracts/http/v1/catalog.toml")).unwrap();
    let mut expected = Mounts::new();
    for op in catalog.operation {
        expected.entry(op.path).or_default().insert(op.method);
    }
    let mut candidates = candidate_paths();
    candidates.extend(expected.keys().cloned());
    assert_eq!(mounted(&router_with_staff(), candidates).await, expected);
}

#[tokio::test]
async fn catalog_probe_distinguishes_methods_and_missing_paths() {
    let paths = ["/api/v1/auth/session", "/api/v1/auth/nonexistent"].map(String::from);
    let actual = mounted(&router_with_staff(), paths.clone().into()).await;
    assert_eq!(actual[&paths[0]], ["DELETE".into(), "GET".into()].into());
    assert!(!actual.contains_key(&paths[1]));
}
