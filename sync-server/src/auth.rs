use crate::{ApiResult, App, INTERNAL};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use tokio::task;

const DENIED: StatusCode = StatusCode::UNAUTHORIZED;
const LIMITED: StatusCode = StatusCode::TOO_MANY_REQUESTS;
const LIFETIME: i64 = 90 * 86400;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Credentials {
    username: String,
    password: String,
}

#[derive(Serialize)]
pub(crate) struct Session {
    token: String,
}

// Bound both memory and hashing work behind a reverse proxy without relying
// on client-supplied forwarding headers. Intended for a small private server.
#[derive(Default)]
pub(crate) struct Attempts(Vec<(Instant, String)>);

impl Attempts {
    fn admit(&mut self, name: &str) -> ApiResult<()> {
        self.0
            .retain(|(at, _)| at.elapsed() < Duration::from_secs(60));
        if self.0.len() >= 30 || self.0.iter().filter(|(_, n)| n == name).count() >= 8 {
            return Err(LIMITED);
        }
        self.0.push((Instant::now(), name.to_owned()));
        Ok(())
    }
}

fn token_digest(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

pub(crate) fn bearer(headers: &HeaderMap) -> ApiResult<[u8; 32]> {
    let value = headers.get(header::AUTHORIZATION).ok_or(DENIED)?;
    let (scheme, token) = value
        .to_str()
        .map_err(|_| DENIED)?
        .split_once(' ')
        .ok_or(DENIED)?;
    if !scheme.eq_ignore_ascii_case("Bearer")
        || token.len() != 64
        || !token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(DENIED);
    }
    Ok(token_digest(token))
}

pub(crate) fn account(db: &Connection, digest: &[u8; 32]) -> ApiResult<i64> {
    db.query_row(
        "SELECT account FROM sessions WHERE digest=?1 AND expires>unixepoch()",
        [digest],
        |row| row.get(0),
    )
    .optional()
    .map_err(|_| INTERNAL)?
    .ok_or(DENIED)
}

pub(crate) async fn register(
    State(app): State<App>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> ApiResult<Json<Session>> {
    if !app.registration {
        return Err(StatusCode::FORBIDDEN);
    }
    authenticate(app, body, true).await
}

pub(crate) async fn login(
    State(app): State<App>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> ApiResult<Json<Session>> {
    authenticate(app, body, false).await
}

async fn authenticate(
    app: App,
    body: Result<Json<Credentials>, JsonRejection>,
    create: bool,
) -> ApiResult<Json<Session>> {
    let Json(Credentials {
        mut username,
        password,
    }) = body.map_err(|err| match err.status() {
        StatusCode::UNPROCESSABLE_ENTITY => StatusCode::BAD_REQUEST,
        other => other,
    })?;
    username.make_ascii_lowercase();
    if !(3..=64).contains(&username.len())
        || !username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || !(12..=256).contains(&password.len())
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    app.attempts
        .lock()
        .map_err(|_| INTERNAL)?
        .admit(&username)?;
    let permit = app
        .hashing
        .clone()
        .try_acquire_owned()
        .map_err(|_| LIMITED)?;
    let lookup = username.clone();
    let existing: Option<(i64, String)> = app
        .query(move |db| {
            db.query_row(
                "SELECT id, password_hash FROM accounts WHERE username=?1",
                [lookup],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|_| INTERNAL)
        })
        .await?;

    // Keep Argon2id outside the database lock. An unknown username also pays
    // the hashing cost and gets the same response as a password mismatch.
    let identity = task::spawn_blocking(move || {
        let _permit = permit;
        let argon = Argon2::default();
        if let Some((id, encoded)) = existing {
            if create {
                return Err(StatusCode::CONFLICT);
            }
            let parsed = PasswordHash::new(&encoded).map_err(|_| INTERNAL)?;
            argon
                .verify_password(password.as_bytes(), &parsed)
                .map_err(|_| DENIED)?;
            return Ok(Identity::Existing(id));
        }
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).map_err(|_| INTERNAL)?;
        let salt = SaltString::encode_b64(&salt).map_err(|_| INTERNAL)?;
        let hash = argon
            .hash_password(password.as_bytes(), &salt)
            .map_err(|_| INTERNAL)?;
        if create {
            Ok(Identity::New(username, hash.to_string()))
        } else {
            Err(DENIED)
        }
    })
    .await
    .map_err(|_| INTERNAL)??;

    app.query(move |db| issue(db, identity)).await.map(Json)
}

enum Identity {
    Existing(i64),
    New(String, String),
}

fn issue(db: &mut Connection, identity: Identity) -> ApiResult<Session> {
    let mut random = [0u8; 32];
    getrandom::fill(&mut random).map_err(|_| INTERNAL)?;
    let token = hex::encode(random);
    let tx = db.transaction().map_err(|_| INTERNAL)?;
    let id = match identity {
        Identity::Existing(id) => id,
        Identity::New(username, hash) => tx
            .query_row(
                "INSERT INTO accounts(username,password_hash) VALUES(?1,?2)
             ON CONFLICT(username) DO NOTHING RETURNING id",
                params![username, hash],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| INTERNAL)?
            .ok_or(StatusCode::CONFLICT)?,
    };
    tx.execute("DELETE FROM sessions WHERE expires<=unixepoch()", [])
        .map_err(|_| INTERNAL)?;
    tx.execute(
        "INSERT INTO sessions(digest,account,expires) VALUES(?1,?2,unixepoch()+?3)",
        params![token_digest(&token), id, LIFETIME],
    )
    .map_err(|_| INTERNAL)?;
    tx.commit().map_err(|_| INTERNAL)?;
    Ok(Session { token })
}

pub(crate) async fn logout(State(app): State<App>, headers: HeaderMap) -> ApiResult<StatusCode> {
    let digest = bearer(&headers)?;
    app.query(move |db| {
        let deleted = db
            .execute(
                "DELETE FROM sessions WHERE digest=?1 AND expires>unixepoch()",
                [digest],
            )
            .map_err(|_| INTERNAL)?;
        if deleted == 0 {
            return Err(DENIED);
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[test]
fn sync_attempts_rate_limited_per_name_and_service() {
    let mut attempts = Attempts::default();
    for _ in 0..8 {
        attempts.admit("sample").unwrap();
    }
    assert_eq!(attempts.admit("sample"), Err(LIMITED));
    for i in 0..22 {
        attempts.admit(&i.to_string()).unwrap();
    }
    assert_eq!(attempts.admit("other"), Err(LIMITED));
    for (time, _) in &mut attempts.0 {
        *time -= Duration::from_secs(61);
    }
    attempts.admit("sample").unwrap();
}
