//! The input service has no HTTP dependencies. Only the desktop can fetch
//! public data, and only after an explicit user action. Search runs locally.
use anyhow::{Context, Result, ensure};
use reqwest::{Url, blocking::Client, redirect::Policy};
use sallos_ime_server::catalog::{self, CATALOG_LIMIT, Catalog, Listing, PACK_LIMIT, Pack};
use std::{io::Read, time::Duration};

pub const SAMPLES: [&[u8]; 4] = [
    include_bytes!("../dictionaries/packs/robotics-1.0.0.json"),
    include_bytes!("../dictionaries/packs/software-1.1.0.json"),
    include_bytes!("../dictionaries/packs/minecraft-1.0.1.json"),
    include_bytes!("../dictionaries/packs/wuthering-waves-1.0.0.json"),
];

fn url(repo: &str, file: &str) -> Result<Url> {
    ensure!(catalog::repository(repo), "请输入 GitHub 用户名/仓库名");
    ensure!(
        file == "index.json"
            || file
                .strip_prefix("packs/")
                .is_some_and(|s| s.ends_with(".json")
                    && !s.contains("..")
                    && s.bytes().all(|c| c.is_ascii_lowercase()
                        || c.is_ascii_digit()
                        || b".-".contains(&c))),
        "无效的词库路径"
    );
    let url = Url::parse(&format!(
        "https://raw.githubusercontent.com/{repo}/HEAD/dictionaries/{file}"
    ))?;
    ensure!(
        url.host_str() == Some("raw.githubusercontent.com")
            && url.query().is_none()
            && url.fragment().is_none(),
        "仓库地址不正确"
    );
    Ok(url)
}

fn download(repo: &str, path: &str, limit: usize) -> Result<Vec<u8>> {
    let response = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .user_agent(concat!(
            "SallosIME-Dictionaries/",
            env!("CARGO_PKG_VERSION")
        ))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(25))
        .build()?
        .get(url(repo, path)?)
        .send()
        .context("无法连接 GitHub，请检查网络或导入本地文件")?;
    ensure!(
        response.status() == reqwest::StatusCode::OK,
        "GitHub 响应 {}，请检查公开仓库和目录文件",
        response.status().as_u16()
    );
    let mut data = Vec::new();
    response.take((limit + 1) as u64).read_to_end(&mut data)?;
    ensure!(data.len() <= limit, "下载文件过大");
    Ok(data)
}

pub fn catalog(repo: &str) -> Result<Catalog> {
    Catalog::parse(&download(repo, "index.json", CATALOG_LIMIT)?)
}

pub fn pack(repo: &str, item: &Listing) -> Result<Pack> {
    item.meta.validate()?;
    item.verify(&download(repo, &item.path(), PACK_LIMIT)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_urls_and_embedded_packs() -> Result<()> {
        for bad in [
            "../x", "a/b/c", "o/p?x", "o/p#bad", "o/%2e", "a/b.git", "a@b/x",
        ] {
            assert!(url(bad, "index.json").is_err())
        }
        for bad in [
            "/x",
            "../x",
            "packs/../x.json",
            "packs/a.json?b",
            "https://example.org",
        ] {
            assert!(url("o/repo", bad).is_err())
        }
        assert_eq!(
            url("o/repo", "index.json")?.as_str(),
            "https://raw.githubusercontent.com/o/repo/HEAD/dictionaries/index.json"
        );
        let catalog = Catalog::parse(include_bytes!("../dictionaries/index.json"))?;
        for bytes in SAMPLES {
            let id = Pack::parse(bytes)?.meta.id;
            catalog
                .dictionaries
                .iter()
                .find(|item| item.meta.id == id)
                .context("精选词库未列入目录")?
                .verify(bytes)?;
        }
        Ok(())
    }
}
