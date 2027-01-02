//! #235: real Leptos/Axum response boundary with a labelled synthetic public-read port.
//! This isolates scheduling/serialization; PostgreSQL authority is covered by the Web review lane.
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use leptos::prelude::*;
use leptos_axum::{LeptosRoutes, generate_route_list};
use tower::ServiceExt;
use vink_web::api::LoadError;
use vink_web::contract::{Publication, ReaderResponse, TagList, WorkList};
use vink_web::server::{PortFuture, PublicReads, SharedPublicReads, SiteOrigin};
use vink_web::{App, shell};

const WORK: &str = "33333333-3333-4333-8333-333333333333";
const PRIVATE: &str = "PRIVATE-DRAFT-MUST-NOT-ENTER-HTML";

#[derive(Clone)]
struct Probe {
    reader: Result<ReaderResponse, LoadError>,
    delay: Option<Duration>,
    critical_delay: Duration,
    entered: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Semaphore>,
}

impl PublicReads for Probe {
    fn works(
        &self,
        _: vink_web::discovery::ExploreQuery,
    ) -> PortFuture<Result<WorkList, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    fn catalog(&self) -> PortFuture<Result<TagList, LoadError>> {
        Box::pin(std::future::ready(Err(LoadError::Unavailable)))
    }
    fn publication(&self, _: String) -> PortFuture<Result<Publication, LoadError>> {
        // A private or obsolete alternate representation must never be used for Reader.
        let mut p = publication();
        p.title = PRIVATE.into();
        Box::pin(std::future::ready(Ok(p)))
    }
    fn reader(&self, _: String) -> PortFuture<Result<ReaderResponse, LoadError>> {
        let (answer, delay) = (self.reader.clone(), self.critical_delay);
        Box::pin(async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            answer
        })
    }
    fn discussion(
        &self,
        _: String,
    ) -> PortFuture<Result<vink_web::contract::PublicDiscussionPage, LoadError>> {
        let delay = self.delay;
        let entered = self.entered.clone();
        let release = self.release.clone();
        Box::pin(async move {
            if let Some(delay) = delay {
                tokio::time::sleep(delay).await;
            } else {
                entered.notify_one();
                let _permit = release.acquire().await.unwrap();
            }
            // A failed secondary read must not replace the critical article/status.
            Err(LoadError::Unavailable)
        })
    }
}

fn publication() -> Publication {
    serde_json::from_str(include_str!(
        "../contracts/http/v1/fixtures/publication.get.json"
    ))
    .unwrap()
}

fn probe(reader: Result<ReaderResponse, LoadError>) -> Probe {
    Probe {
        reader,
        delay: None,
        critical_delay: Duration::ZERO,
        entered: Arc::default(),
        release: Arc::new(tokio::sync::Semaphore::new(0)),
    }
}

fn router(probe: Probe) -> Router {
    router_with_reads(Arc::new(probe), generate_route_list(App))
}

fn router_with_routes(probe: Probe, routes: Vec<leptos_axum::AxumRouteListing>) -> Router {
    router_with_reads(Arc::new(probe), routes)
}

fn router_with_reads(
    reads: SharedPublicReads,
    routes: Vec<leptos_axum::AxumRouteListing>,
) -> Router {
    let options = LeptosOptions::builder().output_name("vink").build();
    let rendered = options.clone();
    Router::new()
        .leptos_routes_with_context(
            &options,
            routes,
            move || {
                provide_context(reads.clone());
                provide_context(SiteOrigin("http://vink.test".into()));
            },
            move || shell(rendered.clone()),
        )
        .with_state(options)
}

fn reader_route_retains_async_as_the_rollback_baseline() {
    let routes = generate_route_list(App);
    for pattern in ["/sketches", "/sketches/{id}", "/sketches/{id}/{slug}"] {
        let sketch = routes
            .iter()
            .find(|r| r.path() == pattern)
            .expect("Nét route");
        assert_eq!(format!("{:?}", sketch.mode()), "Async");
    }
    let reader = routes
        .iter()
        .find(|r| r.path() == "/tac-pham/{id}")
        .expect("Reader route");
    assert_eq!(format!("{:?}", reader.mode()), "Async");
}

async fn reader_async_waits_for_secondary_before_committing_headers() {
    for delay_ms in [0, 200, 1000] {
        let mut work = publication();
        let title = r#"Mưa </script><img src=x> &amp; "gió" 👩‍💻"#;
        work.title = title.into();
        let probe = probe(Ok(ReaderResponse::Published(work)));
        let request = router(probe.clone()).oneshot(
            Request::get(format!("/tac-pham/{WORK}"))
                .body(Body::empty())
                .unwrap(),
        );
        tokio::pin!(request);
        tokio::select! {
            _ = probe.entered.notified() => {},
            result = &mut request => panic!("headers committed before secondary resolved: {:?}", result.unwrap().status()),
            _ = tokio::time::sleep(Duration::from_secs(10)) => panic!("secondary never started"),
        }
        // A bounded synthetic hold, not a latency threshold or a production benchmark.
        assert!(
            tokio::time::timeout(Duration::from_millis(delay_ms + 1), &mut request)
                .await
                .is_err()
        );
        probe.release.add_permits(1);
        let response = tokio::time::timeout(Duration::from_secs(10), request)
            .await
            .expect("response after release")
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = String::from_utf8(
            response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        assert!(body.contains("Phố cũ mưa giăng sợi mỏng,"));
        let head = body.split_once("</head>").unwrap().0;
        assert_eq!(head.matches("<title>").count(), 1);
        assert!(!head.contains("</script><img src=x>"));
        let schema = head
            .split_once("type=\"application/ld+json\"")
            .unwrap()
            .1
            .split_once('>')
            .unwrap()
            .1
            .split_once("</script>")
            .unwrap()
            .0;
        let schema: serde_json::Value =
            serde_json::from_str(schema).unwrap_or_else(|error| panic!("{error}: {schema}"));
        assert_eq!(schema["@type"], "CreativeWork");
        assert_eq!(schema["name"], title);
        let description =
            "Phố cũ mưa giăng sợi mỏng, / mái ngói rêu xanh lặng thầm. đã theo mưa về rất lâu.";
        assert_eq!(schema["description"], description);
        assert_eq!(
            head.matches(&format!(r#"content="{description}""#)).count(),
            2
        );
        assert!(head.contains(" — Tác giả mẫu (dữ liệu phát triển) | Vink</title>"));
        for property in ["title", "type", "url", "description", "site_name", "image"] {
            assert_eq!(
                head.matches(&format!("property=\"og:{property}\"")).count(),
                1
            );
        }
        assert_eq!(head.matches("name=\"description\"").count(), 1);
        assert_eq!(head.matches("rel=\"canonical\"").count(), 1);
        assert!(body.contains(
            "http://vink.test/w/33333333-3333-4333-8333-333333333333/mua-script-img-src-x-amp-gio"
        ));
        assert!(body.contains("name=\"description\""));
        assert!(body.contains("Không tải được nhận xét."));
        assert!(!body.contains("Chưa có nhận xét nào được hiển thị."));
        let retry = body
            .split("<button")
            .find(|button| {
                button
                    .split('>')
                    .next()
                    .is_some_and(|tag| tag.contains("id=\"discussion-load-retry\""))
            })
            .expect("secondary failure offers a retry control")
            .split('>')
            .next()
            .unwrap();
        assert!(
            retry.contains("aria-disabled=\"true\""),
            "client-only retry must be unavailable before hydration: {retry}"
        );
        assert!(!body.contains(PRIVATE));
        println!(
            "#235 synthetic secondary hold {delay_ms}ms: final article/meta/status before response PASS"
        );
    }
}

async fn reader_control_and_errors_commit_safe_status_and_metadata() {
    for (reader, expected, notice, no_store) in [
        (
            Ok(ReaderResponse::Hidden {
                work_id: WORK.into(),
            }),
            StatusCode::OK,
            "Nội dung đã được ẩn",
            true,
        ),
        (
            Ok(ReaderResponse::AuthorDeleted {
                work_id: WORK.into(),
            }),
            StatusCode::OK,
            "Tác phẩm đã bị xóa",
            true,
        ),
        (
            Ok(ReaderResponse::ReviewWithdrawn {
                work_id: WORK.into(),
                author_name: "Tác giả mẫu".into(),
                account_kind: None,
            }),
            StatusCode::OK,
            "Bản này đã bị gỡ sau khi kiểm duyệt.",
            true,
        ),
        (
            Ok(ReaderResponse::ReviewWithdrawn {
                work_id: WORK.into(),
                author_name: "Tác giả tự động".into(),
                account_kind: Some(vink_web::contract::AccountKind::Bot),
            }),
            StatusCode::OK,
            "Bản này đã bị gỡ sau khi kiểm duyệt.",
            true,
        ),
        (
            Err(LoadError::NotFound),
            StatusCode::NOT_FOUND,
            "Không tìm thấy trang này.",
            false,
        ),
        (
            Err(LoadError::Unavailable),
            StatusCode::SERVICE_UNAVAILABLE,
            "Tạm thời chưa đọc được",
            false,
        ),
    ] {
        println!("#235 rendering control {notice}");
        let probe = probe(reader);
        probe.release.add_permits(1);
        let response = router(probe)
            .oneshot(
                Request::get(format!("/tac-pham/{WORK}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
        if no_store {
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
        let body = String::from_utf8(
            response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        assert!(body.contains(notice), "{notice}");
        assert!(!body.contains(PRIVATE));
        assert!(!body.contains("Phố cũ mưa giăng sợi mỏng,"));
        assert!(!body.contains("[Mẫu] Mưa trên phố cũ"));
        assert!(!body.contains("application/ld+json"));
        assert!(!body.contains("property=\"og:"));
        assert!(!body.contains("name=\"description\""));
        assert!(!body.contains("rel=\"canonical\""));
        if no_store {
            assert!(body.contains("content=\"noindex\""));
        }
    }
}

async fn reader_long_default_document_ssr_streams_full_chunked_html() {
    let mut work = publication();
    let mut blocks = Vec::with_capacity(320);
    for i in 1..=320 {
        match i {
            1 => blocks.push("CHUNK_PROBE_START\n  \tdòng thơ lùi đầu dòng".to_string()),
            100 => blocks.push("CHUNK_BOUNDARY_100 Vie\u{0323}\u{0302}t 👩‍👩‍👧‍👦".to_string()),
            101 => {
                blocks.push("CHUNK_BOUNDARY_101 <script>alert(1)</script> & \"quote\"".to_string())
            }
            320 => blocks.push("CHUNK_PROBE_END".to_string()),
            _ => blocks.push(format!("Đoạn số {i}")),
        }
    }
    work.document.source = blocks.join("\n\n");
    let expected_revision = work.revision_id.clone();

    let probe = probe(Ok(ReaderResponse::Published(work)));
    probe.release.add_permits(1);
    let response = router(probe)
        .oneshot(
            Request::get(format!("/tac-pham/{WORK}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains(&format!("data-revision=\"{expected_revision}\"")));
    let doc_start = body
        .find("class=\"vk-document\"")
        .expect("Reader SSR HTML must render .vk-document");
    let tag_start = body[..doc_start]
        .rfind("<div")
        .expect("Reader SSR .vk-document must be a <div>");
    let tag_end = body[tag_start..]
        .find('>')
        .expect("Reader SSR .vk-document opening tag must close");
    let open_tag = &body[tag_start..tag_start + tag_end + 1];
    assert!(
        open_tag.contains("data-format=\"default\""),
        "unexpected .vk-document opening tag: {open_tag}"
    );
    let rest = &body[tag_start + tag_end + 1..];
    // Find the matching `</div>` closing `.vk-document` (excluding `<footer class="vk-reader-footer">`).
    let mut depth = 1usize;
    let mut cursor = 0usize;
    let doc_end = loop {
        let next_open = rest[cursor..].find("<div").map(|i| cursor + i);
        let next_close = rest[cursor..].find("</div>").map(|i| cursor + i);
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                depth += 1;
                cursor = o + 4;
            }
            (_, Some(c)) => {
                depth -= 1;
                if depth == 0 {
                    break c;
                }
                cursor = c + 6;
            }
            _ => panic!("Reader SSR .vk-document must have balanced <div> tags"),
        }
    };
    let doc_html = &rest[..doc_end];
    assert_eq!(doc_html.matches("<div class=\"vk-doc-chunk\">").count(), 4);
    assert_eq!(doc_html.matches("<p>").count(), 320);
    assert!(!doc_html.contains("<!>"));
    assert!(doc_html.contains("CHUNK_PROBE_START\n  \tdòng thơ lùi đầu dòng"));
    assert!(doc_html.contains("CHUNK_BOUNDARY_100 Vie\u{0323}\u{0302}t 👩‍👩‍👧‍👦"));
    assert!(
        doc_html
            .contains("CHUNK_BOUNDARY_101 &lt;script&gt;alert(1)&lt;/script&gt; &amp; \"quote\"")
    );
    assert!(!doc_html.contains("<script>"));
    assert!(doc_html.contains("CHUNK_PROBE_END"));
}

/// #490: the server's text paints when the stylesheet arrives, so nothing in `<head>` may take
/// its bandwidth. Fonts wait for CSS and the hydration bundle is hinted at low priority.
async fn head_downloads_yield_to_the_stylesheet() {
    let probe = probe(Ok(ReaderResponse::Published(publication())));
    probe.release.add_permits(1);
    let response = router(probe)
        .oneshot(
            Request::get(format!("/tac-pham/{WORK}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let body = std::str::from_utf8(&body).unwrap();
    let head = body.split_once("</head>").unwrap().0;
    let links: Vec<_> = head
        .split("<link")
        .skip(1)
        .map(|link| link.split_once('>').unwrap().0)
        .collect();
    assert!(links.iter().any(|link| link.contains("rel=\"stylesheet\"")));
    assert!(
        !links.iter().any(|link| link.contains("as=\"font\"")),
        "font preloads delay the first paint: {links:?}"
    );
    for file in ["/pkg/vink.js\"", "/pkg/vink_bg.wasm\""] {
        let hints: Vec<_> = links.iter().filter(|link| link.contains(file)).collect();
        assert!(
            matches!(hints[..], [hint] if hint.contains("fetchpriority=\"low\"")),
            "{file} needs one low-priority hint: {hints:?}"
        );
    }
}

/// #1494: SSR resolves every public read strictly per request without touching any browser tab
/// store, so withdrawal or changing data between two separate or overlapping requests never leaks.
async fn two_separate_ssr_requests_stay_isolated_for_reader_and_discovery() {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    type ReaderReply = (
        Option<Arc<tokio::sync::Barrier>>,
        Result<ReaderResponse, LoadError>,
    );

    struct SequencedReads {
        overlapping_read_started: Arc<tokio::sync::Notify>,
        readers: Mutex<VecDeque<ReaderReply>>,
        works: Mutex<VecDeque<Result<WorkList, LoadError>>>,
    }

    impl PublicReads for SequencedReads {
        fn works(
            &self,
            _: vink_web::discovery::ExploreQuery,
        ) -> PortFuture<Result<WorkList, LoadError>> {
            let answer = self
                .works
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(LoadError::Unavailable));
            Box::pin(std::future::ready(answer))
        }
        fn catalog(&self) -> PortFuture<Result<TagList, LoadError>> {
            Box::pin(std::future::ready(Ok(TagList {
                tags: Vec::new(),
                truncated: false,
                next_cursor: None,
                parent: None,
            })))
        }
        fn publication(&self, _: String) -> PortFuture<Result<Publication, LoadError>> {
            Box::pin(std::future::ready(Err(LoadError::Unavailable)))
        }
        fn reader(&self, _: String) -> PortFuture<Result<ReaderResponse, LoadError>> {
            let (barrier, answer) = self
                .readers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or((None, Err(LoadError::Unavailable)));
            let started = self.overlapping_read_started.clone();
            Box::pin(async move {
                if let Some(barrier) = barrier {
                    started.notify_one();
                    barrier.wait().await;
                }
                answer
            })
        }
        fn discussion(
            &self,
            _: String,
        ) -> PortFuture<Result<vink_web::contract::PublicDiscussionPage, LoadError>> {
            Box::pin(std::future::ready(Err(LoadError::Unavailable)))
        }
    }

    let mut pub_one = publication();
    pub_one.title = "Bản công khai đợt một".into();
    pub_one.document.source = "Đoạn văn chỉ thuộc lượt một.".into();

    let mut pub_concurrent_a = publication();
    pub_concurrent_a.title = "Lượt đồng thời A".into();
    pub_concurrent_a.document.source = "Nội dung riêng A.".into();

    let mut pub_concurrent_b = publication();
    pub_concurrent_b.title = "Lượt đồng thời B".into();
    pub_concurrent_b.document.source = "Nội dung riêng B.".into();

    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let base_list: WorkList = serde_json::from_str(include_str!(
        "../contracts/http/v1/fixtures/works.list.json"
    ))
    .unwrap();
    let mut list_one = base_list.clone();
    list_one.works.truncate(1);
    list_one.works[0].work_id = "11111111-1111-4111-8111-111111111111".into();
    list_one.works[0].title = "Bài Khám phá lượt một".into();
    let mut list_two = base_list;
    list_two.works.truncate(1);
    list_two.works[0].work_id = "22222222-2222-4222-8222-222222222222".into();
    list_two.works[0].title = "Bài Khám phá lượt hai".into();

    let overlapping_read_started = Arc::new(tokio::sync::Notify::new());
    let reads: SharedPublicReads = Arc::new(SequencedReads {
        overlapping_read_started: overlapping_read_started.clone(),
        readers: Mutex::new(VecDeque::from([
            (None, Ok(ReaderResponse::Published(pub_one))),
            (
                None,
                Ok(ReaderResponse::Hidden {
                    work_id: WORK.into(),
                }),
            ),
            (None, Err(LoadError::NotFound)),
            (
                Some(barrier.clone()),
                Ok(ReaderResponse::Published(pub_concurrent_a)),
            ),
            (
                Some(barrier),
                Ok(ReaderResponse::Published(pub_concurrent_b)),
            ),
        ])),
        works: Mutex::new(VecDeque::from([Ok(list_one), Ok(list_two)])),
    });
    let app = router_with_reads(reads, generate_route_list(App));

    let fetch = |app: Router, uri: String| async move {
        let response = app
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let cache = response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, cache, String::from_utf8(bytes.to_vec()).unwrap())
    };

    // 1. Sequential Reader requests to the same URL: published -> hidden -> 404.
    let (s1, _, b1) = fetch(app.clone(), format!("/w/{WORK}")).await;
    assert_eq!(s1, StatusCode::OK);
    assert!(b1.contains("Bản công khai đợt một"));
    assert!(b1.contains("Đoạn văn chỉ thuộc lượt một."));

    let (s2, c2, b2) = fetch(app.clone(), format!("/w/{WORK}")).await;
    assert_eq!(s2, StatusCode::OK);
    assert_eq!(c2.as_deref(), Some("no-store"));
    assert!(b2.contains("Nội dung đã được ẩn"));
    assert!(!b2.contains("Bản công khai đợt một"));
    assert!(!b2.contains("Đoạn văn chỉ thuộc lượt một."));

    let (s3, _, b3) = fetch(app.clone(), format!("/w/{WORK}")).await;
    assert_eq!(s3, StatusCode::NOT_FOUND);
    assert!(!b3.contains("Bản công khai đợt một"));
    assert!(!b3.contains("Đoạn văn chỉ thuộc lượt một."));

    // 2. Concurrent overlapping Reader requests on the same URL stay isolated.
    let ((sa, _, ba), (sb, _, bb)) =
        tokio::join!(fetch(app.clone(), format!("/w/{WORK}")), async {
            // Bind A to the first request independently of how the executor polls the two.
            overlapping_read_started.notified().await;
            fetch(app.clone(), format!("/w/{WORK}")).await
        },);
    assert_eq!(sa, StatusCode::OK);
    assert_eq!(sb, StatusCode::OK);
    assert!(ba.contains("Lượt đồng thời A") && ba.contains("Nội dung riêng A."));
    assert!(!ba.contains("Lượt đồng thời B") && !ba.contains("Nội dung riêng B."));
    assert!(bb.contains("Lượt đồng thời B") && bb.contains("Nội dung riêng B."));
    assert!(!bb.contains("Lượt đồng thời A") && !bb.contains("Nội dung riêng A."));

    // 3. Two separate Discovery requests to `/`: withdrawn card never carries over.
    let (d1, _, db1) = fetch(app.clone(), "/".into()).await;
    assert_eq!(d1, StatusCode::OK);
    assert!(db1.contains("Bài Khám phá lượt một"));
    assert!(!db1.contains("Bài Khám phá lượt hai"));

    let (d2, _, db2) = fetch(app, "/".into()).await;
    assert_eq!(d2, StatusCode::OK);
    assert!(db2.contains("Bài Khám phá lượt hai"));
    assert!(!db2.contains("Bài Khám phá lượt một"));
}

// Leptos 0.8.8 SuppressResourceLoad uses a process-global AtomicBool while generating
// routes. Keep this HTTP/scheduling matrix in its own integration-test process: concurrent
// library tests generate the real App route list and can otherwise suppress a pending read.
#[tokio::test]
async fn reader_ssr_boundary() {
    reader_route_retains_async_as_the_rollback_baseline();
    tokio::time::timeout(Duration::from_secs(30), async {
        reader_async_waits_for_secondary_before_committing_headers().await;
        reader_long_default_document_ssr_streams_full_chunked_html().await;
        reader_control_and_errors_commit_safe_status_and_metadata().await;
        head_downloads_yield_to_the_stylesheet().await;
        two_separate_ssr_requests_stay_isolated_for_reader_and_discovery().await;
    })
    .await
    .expect("SSR matrix must complete within 30 seconds");
}

/// Loopback HTTP fixture for the opt-in direct/proxy comparison. The runtime route is unchanged.
#[tokio::test]
#[ignore = "opt-in #235 chunk probe; use the evidence recipe with VINK_SSR_PROBE_FILE"]
async fn reader_chunk_probe() {
    use leptos_router::SsrMode;
    let file = std::env::var("VINK_SSR_PROBE_FILE").expect("path for the chosen loopback port");
    let delay: u64 = std::env::var("VINK_SSR_PROBE_DELAY")
        .unwrap()
        .parse()
        .unwrap();
    let mode = std::env::var("VINK_SSR_PROBE_MODE").unwrap();
    let answer = match std::env::var("VINK_SSR_PROBE_CASE").unwrap().as_str() {
        "published" => Ok(ReaderResponse::Published(publication())),
        "hidden" => Ok(ReaderResponse::Hidden {
            work_id: WORK.into(),
        }),
        "withdrawn" => Ok(ReaderResponse::ReviewWithdrawn {
            work_id: WORK.into(),
            author_name: "Tác giả mẫu".into(),
            account_kind: None,
        }),
        "missing" => Err(LoadError::NotFound),
        "error" => Err(LoadError::Unavailable),
        _ => panic!("unknown probe case"),
    };
    let mut port = probe(answer);
    port.delay = Some(Duration::from_millis(delay));
    port.critical_delay = Duration::from_millis(
        std::env::var("VINK_SSR_PROBE_CRITICAL_MS")
            .unwrap()
            .parse()
            .unwrap(),
    );
    let routes = generate_route_list(App)
        .into_iter()
        .map(|r| {
            if r.path() != "/tac-pham/{id}" || mode == "async" {
                return r;
            }
            assert_eq!(mode, "out-of-order");
            leptos_axum::AxumRouteListing::new(
                r.path().into(),
                SsrMode::OutOfOrder,
                r.methods(),
                vec![],
            )
        })
        .collect();
    let app = router_with_routes(port, routes);
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(file, socket.local_addr().unwrap().to_string()).unwrap();
    axum::serve(socket, app).await.unwrap();
}
