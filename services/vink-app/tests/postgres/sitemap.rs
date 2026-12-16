//! A previously loaded Reader and sitemap must observe the same committed pointer.
use super::*;
use vink_app::domain::ids::RevisionId;

async fn conditional_get(app: &Router, path: &str) -> (StatusCode, String) {
    let response = exchange(
        app,
        Request::get(path)
            .header(header::IF_NONE_MATCH, "*")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

async fn assert_projection(app: &Router, published: bool) -> String {
    let path = format!("/w/{}/mau-mua-tren-pho-cu", dev_seed::SAMPLE_WORK);
    let (status, xml) = conditional_get(app, "/sitemap-works.xml").await;
    assert_eq!(status, StatusCode::OK);
    assert!(xml.contains(&format!("<loc>{ORIGIN}/</loc>")));
    assert_eq!(
        xml.contains(&format!("<loc>{ORIGIN}{path}</loc>")),
        published
    );

    for method in ["GET", "HEAD"] {
        let legacy = format!("/tac-pham/{}", dev_seed::SAMPLE_WORK);
        let res = exchange(
            app,
            Request::builder()
                .method(method)
                .uri(legacy)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
        if published {
            assert_eq!(res.status(), StatusCode::MOVED_PERMANENTLY);
            assert_eq!(res.headers()[header::LOCATION], path);
        } else {
            assert_eq!(res.status(), StatusCode::OK);
            assert!(!res.headers().contains_key(header::LOCATION));
            assert!(!res.headers().contains_key("x-vink-public-path"));
            assert!(
                res.headers()["x-robots-tag"]
                    .to_str()
                    .unwrap()
                    .contains("noindex")
            );
        }
    }
    let (status, html) = conditional_get(app, &path).await;
    assert_eq!(status, StatusCode::OK);
    let head = html.split_once("</head>").unwrap().0;
    for field in [
        "property=\"og:title\"",
        "application/ld+json",
        "rel=\"canonical\"",
        dev_seed::SAMPLE_TITLE,
    ] {
        assert_eq!(head.contains(field), published, "{field}");
    }
    assert_eq!(head.contains("content=\"noindex\""), !published);
    assert_eq!(html.contains("Phố cũ mưa giăng sợi mỏng"), published);
    html
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn sitemap_tracks_hidden_republished_deleted_and_unavailable(pool: PgPool) {
    let vink = seeded(&pool).await;
    let app = app_router(&pool);
    let work = sample_work();
    assert_projection(&app, true).await;
    // Warm read, then force the SELECT to hit its statement timeout.
    let mut lock = pool.begin().await.unwrap();
    // Waiting behind a leftover lock fails here instead of stalling the lane (#1042).
    sqlx::query("SET LOCAL lock_timeout = '2s'")
        .execute(&mut *lock)
        .await
        .unwrap();
    sqlx::query("LOCK TABLE publications IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let (status, xml) = conditional_get(&app, "/sitemap-works.xml").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(!xml.contains("<loc>"));
    lock.rollback().await.unwrap();

    vink.set_private(author(), work, "sitemap-hide", 2)
        .await
        .unwrap();
    assert!(
        assert_projection(&app, false)
            .await
            .contains("reader-hidden")
    );
    vink.request_public(
        author(),
        work,
        "sitemap-republish",
        RevisionId::from_uuid(dev_seed::SAMPLE_REVISION),
        3,
    )
    .await
    .unwrap();
    assert_projection(&app, true).await;
    vink.delete_work(author(), work, "sitemap-delete", 4)
        .await
        .unwrap();
    assert!(
        assert_projection(&app, false)
            .await
            .contains("reader-author-deleted")
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn sitemap_tracks_moderation_withdrawal(pool: PgPool) {
    let app = app(&pool).await;
    assert_projection(&app, true).await;
    author_delete::withdraw(&app, &pool).await;
    let html = assert_projection(&app, false).await;
    let (_, _, reader) = call(
        &app,
        "GET",
        &format!("/api/v1/works/{}/reader", dev_seed::SAMPLE_WORK),
        None,
        None,
        None,
    )
    .await;
    let reader = json(&reader);
    assert_eq!(reader["status"], "review_withdrawn");
    assert!(html.contains(reader["author_name"].as_str().unwrap()));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn sitemap_two_renames_use_only_the_approved_revision(pool: PgPool) {
    let vink = seeded(&pool).await;
    let app = app_router(&pool);
    let work = sample_work();
    let id = dev_seed::SAMPLE_WORK;
    let mut previous = format!("/w/{id}/mau-mua-tren-pho-cu");
    let mut generation = 2;
    for (version, title, slug) in [
        (1, "Đêm — ở Huế!", "dem-o-hue"),
        (2, "Mưa đầu ngõ", "mua-dau-ngo"),
    ] {
        vink.save_draft(
            author(),
            save(work, version, title, doc(&[&["Một câu thơ mới."]])),
        )
        .await
        .unwrap();
        let snapshot = vink
            .capture_snapshot(
                author(),
                work,
                &format!("canonical-snapshot-{version}"),
                version + 1,
                1,
            )
            .await
            .unwrap();
        let request = vink
            .request_public(
                author(),
                work,
                &format!("canonical-submit-{version}"),
                snapshot.revision_id,
                generation,
            )
            .await
            .unwrap();
        generation = request.generation.get();
        let (_, xml) = conditional_get(&app, "/sitemap-works.xml").await;
        assert!(xml.contains(&previous) && !xml.contains(slug));
        sqlx::query(
            "UPDATE work_evaluation_jobs SET scenario='approve' WHERE work_id=$1 AND state='open'",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
        assert!(
            vink_worker::evaluation_worker::EvaluationWorker::run_once(&pool, "canonical-test")
                .await
                .unwrap()
        );
        let target = format!("/w/{id}/{slug}");
        for input in [
            previous.clone(),
            format!("/tac-pham/{id}"),
            format!("/w/{id}"),
            format!("/w/{id}/mau-mua-tren-pho-cu/"),
            format!("/w/{id}/wrong/"),
        ] {
            for method in ["GET", "HEAD"] {
                let response = exchange(
                    &app,
                    Request::builder()
                        .method(method)
                        .uri(format!(
                            "{input}?q=mua&tag=ma&tag=mua&nhan-xet={id}&next=https://example.org"
                        ))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await;
                assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
                assert_eq!(
                    response.headers()[header::LOCATION],
                    format!("{target}?q=mua&tag=ma&tag=mua&comment={id}")
                );
            }
        }
        let foreign = exchange(
            &app,
            Request::get(format!("/w/{id}"))
                .header(header::HOST, "outside.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(foreign.status(), StatusCode::NOT_FOUND);
        assert!(!foreign.headers().contains_key(header::LOCATION));
        let (status, html) = conditional_get(&app, &target).await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains(&format!("{ORIGIN}{target}")));
        assert_eq!(html.matches("rel=\"canonical\"").count(), 1);
        assert!(
            conditional_get(&app, "/sitemap-works.xml")
                .await
                .1
                .contains(&target)
        );
        previous = target;
    }
}
