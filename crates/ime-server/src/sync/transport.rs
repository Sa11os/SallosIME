//! The sync origin is independent of the update and AI origins. Only encrypted
//! snapshots leave this process. No URL, payload or raw HTTP error enters status.
use super::Document;
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    StatusCode, Url,
    blocking::{Client, Response},
    header::{CONTENT_TYPE, ETAG, IF_MATCH},
    redirect::Policy,
};
use ring::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{io::Read, time::Duration};

#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Account {
    pub server: String,
    pub username: String,
    pub token: String,
    key: [u8; 32],
}

const INVALID: &str = "服务器响应无效，请核对服务版本与反向代理";
const NETWORK: &str = "连接同步服务失败，请检查地址、证书和网络";
const DAMAGED: &str = "快照验证失败，已保留本机数据";
const FORMAT: &[u8] = b"SallosIME\x01";
const LIMIT: usize = 32 * 1024 * 1024;

fn origin(raw: &str) -> Result<Url> {
    let msg = "请填写 HTTPS 服务根地址，本机可用 HTTP。请移除凭据、查询参数和片段";
    ensure!(
        raw.len() <= 512 && !raw.contains(['\\', '@']) && !raw.contains(char::is_whitespace),
        "{msg}"
    );
    let url = Url::parse(raw).ok().context(msg)?;
    ensure!(
        url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && (url.scheme() == "https"
                || (url.scheme() == "http"
                    && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")))),
        "{msg}"
    );
    Ok(url)
}

fn http(server: &str) -> Result<Client> {
    let url = origin(server)?;
    let mut client = Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(30));
    if url.scheme() == "http" {
        client = client.no_proxy();
    }
    client.build().ok().context(NETWORK)
}

fn bytes(response: Response, limit: usize) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    response
        .take(limit as u64 + 1)
        .read_to_end(&mut result)
        .ok()
        .context(NETWORK)?;
    ensure!(result.len() <= limit, "{INVALID}");
    Ok(result)
}

// The high 32 bytes are used only for authentication, the low 32 only for AEAD.
// Fix KDF parameters on the wire, independent of future library defaults.
fn derive(username: &str, password: &str) -> Result<(String, [u8; 32])> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let error = "同步密码处理失败";
    let mut output = [0; 64];
    let params = Params::new(19456, 2, 1, Some(64)).ok().context(error)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(
            password.as_bytes(),
            format!("SallosIME-sync-v1/{username}").as_bytes(),
            &mut output,
        )
        .ok()
        .context(error)?;
    let verifier = crate::catalog::digest(&output[..32]);
    let mut key = [0; 32];
    key.copy_from_slice(&output[32..]);
    output.fill(0);
    Ok((verifier, key))
}

pub(super) fn login(raw: &str, name: &str, password: &str, register: bool) -> Result<Account> {
    let server = origin(raw.trim())?
        .as_str()
        .trim_end_matches('/')
        .to_owned();
    let username = name.trim().to_ascii_lowercase();
    ensure!(
        (3..=64).contains(&username.len())
            && username
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
        "用户名请使用 3 至 64 位英文字母、数字、点、下划线或连字符"
    );
    ensure!(
        (12..=256).contains(&password.len()),
        "密码长度须为 12 至 256 个 UTF-8 字节"
    );
    let (verifier, key) = derive(&username, password)?;
    let action = if register { "register" } else { "login" };
    let body = serde_json::json!({"username":username, "password":verifier});
    let response = http(&server)?
        .post(format!("{server}/v1/{action}"))
        .header(CONTENT_TYPE, "application/json")
        .body(body.to_string())
        .send()
        .ok()
        .context(NETWORK)?;
    match response.status().as_u16() {
        200 => {}
        401 => bail!("用户名或密码错误"),
        403 => bail!("此服务器已关闭注册，请联系管理员"),
        409 => bail!("用户名已被使用，请登录或换一个用户名"),
        429 => bail!("请求频繁，请稍后重试"),
        _ => bail!("{INVALID}"),
    }
    #[derive(Deserialize)]
    struct Reply {
        token: String,
    }
    let reply: Reply = serde_json::from_slice(&bytes(response, 4096)?)
        .ok()
        .context(INVALID)?;
    ensure!(
        reply.token.len() == 64 && reply.token.bytes().all(|c| c.is_ascii_hexdigit()),
        "{INVALID}"
    );
    Ok(Account {
        server,
        username,
        token: reply.token,
        key,
    })
}

fn etag(response: &Response) -> Result<u64> {
    response
        .headers()
        .get(ETAG)
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.strip_prefix('"')?.strip_suffix('"')?.parse().ok())
        .context(INVALID)
}

#[derive(Debug)]
pub(super) struct Expired;
impl std::fmt::Display for Expired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("登录已过期，请重新登录")
    }
}
impl std::error::Error for Expired {}

fn checked(response: reqwest::Result<Response>) -> Result<Response> {
    let response = response.ok().context(NETWORK)?;
    match response.status().as_u16() {
        401 => Err(Expired.into()),
        429 => bail!("请求频繁，稍后自动重试"),
        500..=599 => bail!("同步服务器暂时无法处理请求，稍后自动重试"),
        _ => Ok(response),
    }
}

impl Account {
    fn cipher(&self) -> Result<LessSafeKey> {
        Ok(LessSafeKey::new(
            UnboundKey::new(&aead::AES_256_GCM, &self.key)
                .ok()
                .context(DAMAGED)?,
        ))
    }
    fn aad(&self, rev: u64) -> Aad<Vec<u8>> {
        Aad::from(format!("SallosIME-sync-v1/{}/{rev}", self.username).into_bytes())
    }
    fn seal(&self, rev: u64, document: &Document) -> Result<Vec<u8>> {
        document.validate()?;
        let mut payload = serde_json::to_vec(document)?;
        let mut nonce = [0u8; 12];
        SystemRandom::new()
            .fill(&mut nonce)
            .ok()
            .context("无法生成随机数")?;
        self.cipher()?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                self.aad(rev),
                &mut payload,
            )
            .ok()
            .context("加密同步快照失败")?;
        let result = [FORMAT, &nonce, &payload].concat();
        ensure!(result.len() <= LIMIT, "同步快照超过 32 MiB");
        Ok(result)
    }
    fn open(&self, rev: u64, body: &mut [u8]) -> Result<Document> {
        ensure!(
            body.starts_with(FORMAT) && body.len() >= FORMAT.len() + 12 + 16 && body.len() <= LIMIT,
            "{DAMAGED}"
        );
        let (nonce, payload) = body[FORMAT.len()..].split_at_mut(12);
        let plain = self
            .cipher()?
            .open_in_place(
                Nonce::try_assume_unique_for_key(nonce)
                    .ok()
                    .context(DAMAGED)?,
                self.aad(rev),
                payload,
            )
            .ok()
            .context(DAMAGED)?;
        let doc: Document = serde_json::from_slice(plain).ok().context(DAMAGED)?;
        doc.validate().ok().context(DAMAGED)?;
        Ok(doc)
    }
    pub fn sign_out(&self) -> Result<()> {
        let result = http(&self.server)?
            .post(format!("{}/v1/logout", self.server))
            .bearer_auth(&self.token)
            .send()
            .ok()
            .context(NETWORK)?;
        ensure!(matches!(result.status().as_u16(), 204 | 401), "{INVALID}");
        Ok(())
    }
    pub fn remote(&self) -> Result<Remote<'_>> {
        Ok(Remote {
            client: http(&self.server)?,
            url: format!("{}/v1/snapshot", self.server),
            account: self,
        })
    }
}

pub(super) struct Remote<'a> {
    client: Client,
    url: String,
    account: &'a Account,
}
impl Remote<'_> {
    pub fn revision(&self) -> Result<u64> {
        let r = checked(
            self.client
                .head(&self.url)
                .bearer_auth(&self.account.token)
                .send(),
        )?;
        ensure!(r.status() == StatusCode::OK, "{INVALID}");
        etag(&r)
    }
    pub fn download(&self, rev: u64) -> Result<Document> {
        let r = checked(
            self.client
                .get(&self.url)
                .bearer_auth(&self.account.token)
                .send(),
        )?;
        ensure!(
            r.status() == StatusCode::OK && etag(&r)? == rev,
            "服务器资料已变化，请重新同步"
        );
        self.account.open(rev, &mut bytes(r, LIMIT)?)
    }
    /// A definite precondition failure is safe to retry. A transport failure
    /// could have occurred *after* commit, and needs reconciliation first.
    pub fn upload(&self, old: u64, doc: &Document) -> Result<bool> {
        let next = old.checked_add(1).context(INVALID)?;
        let body = self.account.seal(next, doc)?;
        let r = checked(
            self.client
                .put(&self.url)
                .bearer_auth(&self.account.token)
                .header(CONTENT_TYPE, "application/octet-stream")
                .header(IF_MATCH, format!("\"{old}\""))
                .body(body)
                .send(),
        )?;
        if r.status() == StatusCode::PRECONDITION_FAILED {
            return Ok(false);
        }
        ensure!(
            r.status() == StatusCode::NO_CONTENT && etag(&r)? == next,
            "{INVALID}"
        );
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_secure_origins() {
        for bad in [
            "http://192.168.1.3",
            "https://a@host",
            "https://host?a",
            "http://localhost.example.com",
            "https://host/#a",
            "file://host",
        ] {
            assert!(origin(bad).is_err());
        }
        for good in [
            "https://example.com/ime",
            "http://127.0.0.1:8787",
            "http://[::1]",
        ] {
            assert!(origin(good).is_ok());
        }
    }
    #[test]
    fn encrypted_snapshot_is_bound_to_account_and_revision() -> Result<()> {
        let mut account = Account {
            server: String::new(),
            username: "alpha".into(),
            token: String::new(),
            key: [9; 32],
        };
        let doc = Document::default();
        let mut sealed = account.seal(3, &doc)?;
        assert!(sealed != account.seal(3, &doc)?);
        assert!(account.open(3, &mut sealed.clone())? == doc);
        assert!(account.open(4, &mut sealed.clone()).is_err());
        account.username = "beta".into();
        assert!(account.open(3, &mut sealed.clone()).is_err());
        account.username = "alpha".into();
        *sealed.last_mut().unwrap() ^= 1;
        assert!(account.open(3, &mut sealed).is_err());
        Ok(())
    }
}
