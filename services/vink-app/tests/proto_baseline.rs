//! Reproducible Protobuf vs JSON baseline micro-benchmark and CHOICE-01 Unix-socket RPC probe.
//!
//! Run in release mode:
//! `cargo test --locked --release -p vink-app --test proto_baseline -- --ignored --nocapture`

use std::os::unix::fs::MetadataExt;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::connect_info::{ConnectInfo, Connected};
use axum::http::{HeaderValue, Method, Request, StatusCode, header};
use axum::routing::post;
use axum::serve::IncomingStream;
use http_body_util::{BodyExt, Full};
use hyper_util::rt::TokioIo;
use prost::Message;
use serde::{Deserialize, Serialize};
use tokio::net::{UnixListener, UnixStream};
use uuid::Uuid;

use vink_app::application::follow::{
    FollowObserved, PublicRelationshipList, PublicRelationships, SetFollowResponse,
};
use vink_app::application::handle::AuthorRef;
use vink_app::domain::follow::FollowDirection;
use vink_app::domain::profile::ProfilePolicies;
use vink_app::http::contract::{ErrorBody, ErrorEnvelope, FollowObservedDto};
use vink_app::http::proto::{common_pb, follow_pb};

#[derive(Clone, Copy)]
struct Stats {
    p50_ns: u128,
    p95_ns: u128,
    p99_ns: u128,
}

fn measure_ns(iterations: usize, mut f: impl FnMut()) -> Stats {
    for _ in 0..200 {
        f();
    }
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        f();
        samples.push(start.elapsed().as_nanos());
    }
    samples.sort_unstable();
    let idx = |pct: usize| (samples.len() - 1) * pct / 100;
    Stats {
        p50_ns: samples[idx(50)],
        p95_ns: samples[idx(95)],
        p99_ns: samples[idx(99)],
    }
}

fn compressed_sizes(bytes: &[u8]) -> (usize, usize) {
    let input = std::env::temp_dir().join(format!("vink-bench-{}.bin", std::process::id()));
    std::fs::write(&input, bytes).unwrap();
    let out = std::process::Command::new("node")
        .args([
            "-e",
            "const fs=require('fs'),z=require('zlib');const b=fs.readFileSync(process.argv[1]);const g=z.gzipSync(b,{level:6}).length;const br=z.brotliCompressSync(b,{params:{[z.constants.BROTLI_PARAM_QUALITY]:11}}).length;console.log(g+' '+br);",
            input.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&input);
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.split_whitespace();
    (
        parts.next().unwrap().parse().unwrap(),
        parts.next().unwrap().parse().unwrap(),
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BenchPageDto {
    state: String,
    author: BenchAuthorDto,
    direction: String,
    count: Option<i64>,
    people: Vec<BenchAuthorDto>,
    next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BenchAuthorDto {
    pen_name: String,
    handle: String,
    href: String,
}

fn make_author_ref(pen_name: String, handle: String) -> AuthorRef {
    AuthorRef {
        href: format!("/@{handle}"),
        pen_name,
        handle,
        avatar: None,
        is_moderator: None,
    }
}

fn make_20_followers() -> (PublicRelationshipList, BenchPageDto) {
    let people: Vec<AuthorRef> = (0..20)
        .map(|i| {
            make_author_ref(
                format!("Nguyễn Văn Ánh Trường {i}"),
                format!("nguyen-van-anh-truong-{i:02}"),
            )
        })
        .collect();
    let list = PublicRelationshipList::Page {
        author: make_author_ref("An Mây".into(), "an-may-27".into()),
        direction: FollowDirection::Followers,
        count: Some(420),
        people: people.clone(),
        next_cursor: Some("cur_0192f3a1_0000_7000_8000_000000000294".into()),
    };
    let dto = BenchPageDto {
        state: "page".into(),
        author: BenchAuthorDto {
            pen_name: "An Mây".into(),
            handle: "an-may-27".into(),
            href: "/@an-may-27".into(),
        },
        direction: "followers".into(),
        count: Some(420),
        people: people
            .into_iter()
            .map(|p| BenchAuthorDto {
                pen_name: p.pen_name,
                handle: p.handle,
                href: p.href,
            })
            .collect(),
        next_cursor: Some("cur_0192f3a1_0000_7000_8000_000000000294".into()),
    };
    (list, dto)
}

#[test]
#[ignore]
fn measure_payload_and_cpu_baseline() {
    let (list20, dto20) = make_20_followers();
    let json20 = serde_json::to_vec(&list20).unwrap();
    let pb20 = follow_pb::PublicRelationshipListResponse::from(&list20).encode_to_vec();
    let (gz_j20, br_j20) = compressed_sizes(&json20);
    let (gz_p20, br_p20) = compressed_sizes(&pb20);

    let set_res = SetFollowResponse {
        target_handle: "an-may-27".into(),
        outcome: "accepted",
        following: true,
        mutual: true,
        pair_version: 1,
        accepted_order: 1,
        committed: None,
        relationships: PublicRelationships::from_policies(
            ProfilePolicies::default(),
            "an-may-27",
            Some(1),
            None,
        ),
    };
    let json_set = serde_json::to_vec(&set_res).unwrap();
    let pb_set = follow_pb::SetFollowResponse::from(&set_res).encode_to_vec();
    let (gz_js, br_js) = compressed_sizes(&json_set);
    let (gz_ps, br_ps) = compressed_sizes(&pb_set);

    let conflict_err = ErrorEnvelope {
        error: ErrorBody {
            issues: Vec::new(),
            code: "version_conflict",
            message: "Trạng thái theo dõi đã thay đổi.".into(),
            current_version: None,
            field: None,
            current_revision_id: None,
            endorsement: None,
            tags: None,
            tag_id: None,
            successor_id: None,
            follow: Some(FollowObservedDto::from(FollowObserved {
                target_handle: "an-may-27".into(),
                following: false,
                mutual: false,
                pair_version: 2,
                accepted_order: 2,
            })),
            asset_ids: Vec::new(),
        },
    };
    let json_err = serde_json::to_vec(&conflict_err).unwrap();
    let pb_err = common_pb::ErrorEnvelope::from(&conflict_err).encode_to_vec();

    let n = 2000;
    let enc_j20 = measure_ns(n, || {
        let _ = std::hint::black_box(serde_json::to_vec(&list20).unwrap());
    });
    let enc_p20 = measure_ns(n, || {
        let _ = std::hint::black_box(
            follow_pb::PublicRelationshipListResponse::from(&list20).encode_to_vec(),
        );
    });
    let dec_j20 = measure_ns(n, || {
        let _ = std::hint::black_box(serde_json::from_slice::<BenchPageDto>(&json20).unwrap());
    });
    let dec_p20 = measure_ns(n, || {
        let _ = std::hint::black_box(
            follow_pb::PublicRelationshipListResponse::decode(pb20.as_slice()).unwrap(),
        );
    });
    let _ = dto20;

    println!(
        "PAYLOAD followers_20_vn: json raw={} gz6={} br11={} | pb raw={} gz6={} br11={}",
        json20.len(),
        gz_j20,
        br_j20,
        pb20.len(),
        gz_p20,
        br_p20
    );
    println!(
        "PAYLOAD set_follow_resp: json raw={} gz6={} br11={} | pb raw={} gz6={} br11={}",
        json_set.len(),
        gz_js,
        br_js,
        pb_set.len(),
        gz_ps,
        br_ps
    );
    println!(
        "PAYLOAD conflict_error:  json raw={} | pb raw={}",
        json_err.len(),
        pb_err.len()
    );
    println!(
        "CPU enc_20 (ns, N={n}): json p50={} p95={} p99={} | pb p50={} p95={} p99={}",
        enc_j20.p50_ns,
        enc_j20.p95_ns,
        enc_j20.p99_ns,
        enc_p20.p50_ns,
        enc_p20.p95_ns,
        enc_p20.p99_ns
    );
    println!(
        "CPU dec_20 (ns, N={n}): json p50={} p95={} p99={} | pb p50={} p95={} p99={}",
        dec_j20.p50_ns,
        dec_j20.p95_ns,
        dec_j20.p99_ns,
        dec_p20.p50_ns,
        dec_p20.p95_ns,
        dec_p20.p99_ns
    );
}

#[derive(Clone, Copy)]
struct Peer(u32);

impl Connected<IncomingStream<'_, UnixListener>> for Peer {
    fn connect_info(target: IncomingStream<'_, UnixListener>) -> Self {
        Self(target.io().peer_cred().map(|c| c.uid()).unwrap_or(u32::MAX))
    }
}

#[tokio::test]
#[ignore]
async fn measure_unix_socket_rpc_choice_01() {
    let sock_path =
        std::env::temp_dir().join(format!("vink-rpc-bench-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path).unwrap();
    let expected_uid = std::fs::metadata(&sock_path).unwrap().uid();

    let app = Router::new().route(
        "/bench",
        post(
            move |ConnectInfo(peer): ConnectInfo<Peer>,
                  headers: axum::http::HeaderMap,
                  body: Bytes| async move {
                if peer.0 != expected_uid {
                    return (StatusCode::FORBIDDEN, Vec::new());
                }
                let is_pb = headers
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    == Some("application/protobuf");
                if is_pb {
                    let msg = follow_pb::SetFollowRequest::decode(body).unwrap();
                    let resp = follow_pb::SetFollowResponse {
                        target_handle: msg.command_id.unwrap_or_default(),
                        outcome: follow_pb::SetFollowOutcome::Accepted as i32,
                        following: msg.following.unwrap_or(false),
                        mutual: false,
                        pair_version: 1,
                        accepted_order: msg.expected_order.unwrap_or(0) + 1,
                        committed: None,
                        relationships: None,
                    };
                    (StatusCode::OK, resp.encode_to_vec())
                } else {
                    let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    let out = serde_json::to_vec(&serde_json::json!({
                        "target_handle": val["command_id"],
                        "outcome": "accepted",
                        "following": val["following"],
                        "mutual": false,
                        "pair_version": 1,
                        "accepted_order": 1
                    }))
                    .unwrap();
                    (StatusCode::OK, out)
                }
            },
        ),
    );

    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app.into_make_service_with_connect_info::<Peer>()).await;
    });

    async fn rpc_roundtrip(
        sock_path: &std::path::Path,
        expected_uid: u32,
        content_type: &'static str,
        payload: Vec<u8>,
    ) -> Duration {
        let start = Instant::now();
        let stream = UnixStream::connect(sock_path).await.unwrap();
        assert_eq!(stream.peer_cred().unwrap().uid(), expected_uid);
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .unwrap();
        let driver = tokio::spawn(conn);
        let req = Request::builder()
            .method(Method::POST)
            .uri("/bench")
            .header(header::HOST, "rpc")
            .header(header::CONTENT_TYPE, HeaderValue::from_static(content_type))
            .body(Full::new(Bytes::from(payload)))
            .unwrap();
        let resp = tokio::time::timeout(Duration::from_secs(2), sender.send_request(req))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let _ = resp.into_body().collect().await.unwrap().to_bytes();
        driver.abort();
        start.elapsed()
    }

    let req_json = serde_json::to_vec(&serde_json::json!({
        "command_id": Uuid::now_v7(),
        "expected_order": 0,
        "following": true
    }))
    .unwrap();
    let req_pb = follow_pb::SetFollowRequest {
        command_id: Some(Uuid::now_v7().to_string()),
        expected_order: Some(0),
        following: Some(true),
    }
    .encode_to_vec();

    for _ in 0..20 {
        let _ = rpc_roundtrip(
            &sock_path,
            expected_uid,
            "application/json",
            req_json.clone(),
        )
        .await;
        let _ = rpc_roundtrip(
            &sock_path,
            expected_uid,
            "application/protobuf",
            req_pb.clone(),
        )
        .await;
    }

    let runs = 200;
    let mut json_us = Vec::with_capacity(runs);
    let mut pb_us = Vec::with_capacity(runs);
    for _ in 0..runs {
        json_us.push(
            rpc_roundtrip(
                &sock_path,
                expected_uid,
                "application/json",
                req_json.clone(),
            )
            .await
            .as_micros(),
        );
        pb_us.push(
            rpc_roundtrip(
                &sock_path,
                expected_uid,
                "application/protobuf",
                req_pb.clone(),
            )
            .await
            .as_micros(),
        );
    }
    json_us.sort_unstable();
    pb_us.sort_unstable();
    let idx = |pct: usize| (runs - 1) * pct / 100;
    println!(
        "UNIX_SOCKET_RPC (us, N={runs}): http1_json p50={} p95={} p99={} | http1_pb p50={} p95={} p99={}",
        json_us[idx(50)],
        json_us[idx(95)],
        json_us[idx(99)],
        pb_us[idx(50)],
        pb_us[idx(95)],
        pb_us[idx(99)]
    );

    server.abort();
    let _ = std::fs::remove_file(&sock_path);
}
