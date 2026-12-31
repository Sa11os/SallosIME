use crate::{ApiResult, App, INTERNAL, auth};
use axum::{
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use rusqlite::params;
use std::time::Duration;

const LIMIT: usize = 32 * 1024 * 1024;
const BINARY: &str = "application/octet-stream";

fn etag(revision: i64) -> String {
    format!("\"{revision}\"")
}

fn precondition(headers: &HeaderMap) -> ApiResult<i64> {
    let mut values = headers.get_all(header::IF_MATCH).iter();
    let raw = values
        .next()
        .ok_or(StatusCode::PRECONDITION_REQUIRED)?
        .to_str()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let revision = raw
        .trim_matches('"')
        .parse::<i64>()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if revision < 0 || raw != etag(revision) || values.next().is_some() {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(revision)
}

pub(crate) async fn read(State(app): State<App>, headers: HeaderMap) -> ApiResult<Response> {
    download(app, headers, true).await
}

pub(crate) async fn head(State(app): State<App>, headers: HeaderMap) -> ApiResult<Response> {
    download(app, headers, false).await
}

async fn download(app: App, headers: HeaderMap, include_body: bool) -> ApiResult<Response> {
    let digest = auth::bearer(&headers)?;
    app.query(move |db| {
        let id = auth::account(db, &digest)?;
        // Polls only need metadata. SQLite can get a BLOB's length without
        // loading its contents, and CASE evaluates only the chosen branch.
        let (revision, size, data): (i64, Option<i64>, Option<Vec<u8>>) = db
            .query_row(
                "SELECT revision,length(snapshot),CASE WHEN ?2 THEN snapshot END
             FROM accounts WHERE id=?1",
                params![id, include_body],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|_| INTERNAL)?;
        let mut response = Response::builder().header(header::ETAG, etag(revision));
        if let Some(size) = size {
            response = response
                .header(header::CONTENT_TYPE, BINARY)
                .header(header::CONTENT_LENGTH, size);
        } else if include_body {
            response = response.status(StatusCode::NO_CONTENT);
        }
        response
            .body(Body::from(data.unwrap_or_default()))
            .map_err(|_| INTERNAL)
    })
    .await
}

pub(crate) async fn write(State(app): State<App>, request: Request) -> ApiResult<Response> {
    let headers = request.headers();
    let digest = auth::bearer(headers)?;
    app.query(move |db| auth::account(db, &digest)).await?;
    let expected = precondition(headers)?;
    if headers.get(header::CONTENT_TYPE).map(|v| v.as_bytes()) != Some(BINARY.as_bytes()) {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let _upload = app
        .uploads
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let body = tokio::time::timeout(
        Duration::from_secs(90),
        to_bytes(request.into_body(), LIMIT),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    if body.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    app.query(move |db| {
        // Recheck after upload in case another request revoked the token.
        let id = auth::account(db, &digest)?;
        let changed = db
            .execute(
                "UPDATE accounts SET revision=revision+1,snapshot=?1 WHERE id=?2 AND revision=?3",
                params![body.as_ref(), id, expected],
            )
            .map_err(|_| INTERNAL)?;
        if changed != 1 {
            return Err(StatusCode::PRECONDITION_FAILED);
        }
        Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(header::ETAG, etag(expected + 1))
            .body(Body::empty())
            .map_err(|_| INTERNAL)
    })
    .await
}
