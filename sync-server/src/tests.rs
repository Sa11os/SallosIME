use super::*;
use axum::body::{Body, to_bytes};
use serde_json::{Value, json};
use tower::ServiceExt;

const TEST_SECRET: &str = "synthetic-test-only";

async fn send(app: &Router, request: Request) -> Response {
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "private, no-store"
    );
    response
}

async fn account(app: &Router, action: &str, username: &str, password: &str) -> Response {
    let json = json!({ "username": username, "password": password });
    send(
        app,
        Request::post(format!("/v1/{action}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string()))
            .unwrap(),
    )
    .await
}

async fn session(app: &Router, action: &str, name: &str) -> String {
    let response = account(app, action, name, TEST_SECRET).await;
    assert_eq!(response.status(), StatusCode::OK);
    let data = to_bytes(response.into_body(), 1024).await.unwrap();
    let json: Value = serde_json::from_slice(&data).unwrap();
    let token = json["token"].as_str().unwrap();
    assert_eq!(token.len(), 64);
    format!("Bearer {token}")
}

async fn snapshot(app: &Router, method: &str, key: &str) -> Response {
    send(
        app,
        Request::builder()
            .method(method)
            .uri("/v1/snapshot")
            .header(header::AUTHORIZATION, key)
            .body(Body::empty())
            .unwrap(),
    )
    .await
}

async fn put(app: &Router, key: &str, etag: Option<&str>, body: impl Into<Body>) -> Response {
    let mut request = Request::put("/v1/snapshot")
        .header(header::AUTHORIZATION, key)
        .header(header::CONTENT_TYPE, "application/octet-stream");
    if let Some(etag) = etag {
        request = request.header(header::IF_MATCH, etag);
    }
    send(app, request.body(body.into()).unwrap()).await
}

#[tokio::test]
async fn sync_account_policy_hashes_and_session_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sync.sqlite3");
    let app = router(Connection::open(&path).unwrap(), true).unwrap();
    for (name, password) in [
        ("ab", TEST_SECRET),
        ("invalid/name", TEST_SECRET),
        ("alice", "short"),
    ] {
        assert_eq!(
            account(&app, "register", name, password).await.status(),
            400
        );
    }
    let first = session(&app, "register", "Alice").await;
    assert_eq!(
        account(&app, "register", "ALICE", TEST_SECRET)
            .await
            .status(),
        409
    );
    drop(app);

    let app = router(Connection::open(&path).unwrap(), false).unwrap();
    assert_eq!(
        account(&app, "register", "bob", TEST_SECRET).await.status(),
        403
    );
    assert_eq!(
        account(&app, "login", "alice", "synthetic-bad-key")
            .await
            .status(),
        401
    );
    assert_eq!(
        account(&app, "login", "bob", TEST_SECRET).await.status(),
        401
    );
    let second = session(&app, "login", "alice").await;
    assert!(first != second);
    let db = Connection::open(&path).unwrap();
    let hash: String = db
        .query_row("SELECT password_hash FROM accounts", [], |row| row.get(0))
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
    let digests: i64 = db
        .query_row(
            "SELECT count(*) FROM sessions WHERE typeof(digest)='blob' AND length(digest)=32",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(digests, 2);
    let logout = Request::post("/v1/logout")
        .header(header::AUTHORIZATION, &first)
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, logout).await.status(), 204);
    assert_eq!(snapshot(&app, "HEAD", &first).await.status(), 401);
    assert_eq!(snapshot(&app, "HEAD", &second).await.status(), 200);
    db.execute("UPDATE sessions SET expires=0", []).unwrap();
    assert_eq!(snapshot(&app, "GET", &second).await.status(), 401);
}

#[tokio::test]
async fn sync_snapshot_isolated_atomic_and_persistent() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sync.sqlite3");
    let app = router(Connection::open(&path).unwrap(), true).unwrap();
    let alice = session(&app, "register", "test_alice").await;
    let bob = session(&app, "register", "test_bob").await;
    let head = snapshot(&app, "HEAD", &alice).await;
    assert_eq!(head.status(), 200);
    assert_eq!(head.headers()[header::ETAG], "\"0\"");
    assert_eq!(snapshot(&app, "GET", &alice).await.status(), 204);
    let (a, b) = tokio::join!(
        put(&app, &alice, Some("\"0\""), "first"),
        put(&app, &alice, Some("\"0\""), "second")
    );
    let (success, stale, expected) = if a.status() == 204 {
        (a, b, "first")
    } else {
        (b, a, "second")
    };
    assert_eq!(success.status(), 204);
    assert_eq!(success.headers()[header::ETAG], "\"1\"");
    assert_eq!(stale.status(), 412);
    let empty = snapshot(&app, "GET", &bob).await;
    assert_eq!(empty.status(), 204);
    assert_eq!(empty.headers()[header::ETAG], "\"0\"");
    assert_eq!(put(&app, &bob, Some("\"0\""), "bob").await.status(), 204);
    drop(app);

    let app = router(Connection::open(path).unwrap(), false).unwrap();
    let head = snapshot(&app, "HEAD", &alice).await;
    assert_eq!(head.headers()[header::ETAG], "\"1\"");
    assert!(to_bytes(head.into_body(), 0).await.unwrap().is_empty());
    for (key, payload) in [(&alice, expected), (&bob, "bob")] {
        let get = snapshot(&app, "GET", key).await;
        assert_eq!(get.status(), 200);
        assert_eq!(get.headers()[header::ETAG], "\"1\"");
        assert_eq!(
            get.headers()[header::CONTENT_TYPE],
            "application/octet-stream"
        );
        assert_eq!(to_bytes(get.into_body(), 64).await.unwrap(), payload);
    }
    let replaced = put(&app, &alice, Some("\"1\""), "replacement").await;
    assert_eq!(replaced.status(), 204);
    assert_eq!(replaced.headers()[header::ETAG], "\"2\"");
}

#[tokio::test]
async fn sync_snapshot_requires_auth_precondition_and_bounded_body() {
    let app = router(Connection::open_in_memory().unwrap(), true).unwrap();
    let health = Request::get("/healthz").body(Body::empty()).unwrap();
    assert_eq!(send(&app, health).await.status(), 200);
    let key = session(&app, "register", "test_user").await;
    let fake = format!("Bearer {}", "0".repeat(64));
    assert_eq!(snapshot(&app, "HEAD", &fake).await.status(), 401);
    assert_eq!(put(&app, &fake, Some("\"0\""), "data").await.status(), 401);
    assert_eq!(put(&app, &key, None, "data").await.status(), 428);
    for invalid in ["*", "0", "\"-1\"", "\"01\"", "W/\"0\""] {
        assert_eq!(put(&app, &key, Some(invalid), "data").await.status(), 400);
    }
    assert_eq!(put(&app, &key, Some("\"0\""), "").await.status(), 400);
    let oversized = vec![0u8; 32 * 1024 * 1024 + 1];
    assert_eq!(
        put(&app, &key, Some("\"0\""), oversized).await.status(),
        413
    );
    assert_eq!(snapshot(&app, "GET", &key).await.status(), 204);
}
