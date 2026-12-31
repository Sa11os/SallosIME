//! Blocking GitHub Releases requests. Call only from the desktop's background executor.
use anyhow::{Context, Result, ensure};
use reqwest::{
    Url,
    blocking::{Client, Response},
    header::LOCATION,
    redirect::Policy,
};
use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

const MAX_INSTALLER: u64 = 256 * 1024 * 1024;
const CHECKSUMS: &str = "SHA256SUMS.txt";

pub fn repository() -> Option<&'static str> {
    option_env!("SALLOS_IME_REPOSITORY").filter(|repo| valid_repository(repo))
}

fn valid_repository(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    (1..=39).contains(&owner.len())
        && owner
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
        && (1..=100).contains(&name.len())
        && !matches!(name, "." | "..")
        && !name.to_ascii_lowercase().ends_with(".git")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn client() -> Result<Client> {
    Client::builder()
        .user_agent(concat!("SallosIME/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .context("初始化更新客户端失败")
}

#[derive(Default)]
pub struct DownloadProgress {
    pub received: AtomicU64,
    /// Zero while the server has yet to provide a size or uses chunked encoding.
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

impl DownloadProgress {
    fn ensure_active(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "已取消下载");
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct Release {
    repo: &'static str,
    pub version: String,
    pub notes: String,
}

impl Release {
    fn from_tag(repo: &'static str, tag: &str) -> Result<Self> {
        let version = tag.strip_prefix('v').context("缺少版本标签前缀")?;
        let parsed = Version::parse(version).context("版本号格式错误")?;
        ensure!(
            parsed.pre.is_empty() && parsed.build.is_empty(),
            "仅支持正式版标签"
        );
        Ok(Self {
            repo,
            version: version.into(),
            notes: String::new(),
        })
    }

    fn from_redirect(repo: &'static str, location: &str) -> Result<Self> {
        let path = location
            .strip_prefix("https://github.com")
            .unwrap_or(location);
        let tag = path
            .strip_prefix(&format!("/{repo}/releases/tag/"))
            .context("发布页跳转目标异常")?;
        Self::from_tag(repo, tag)
    }

    fn newer_than(self, current: &Version) -> Result<Option<Self>> {
        let newer = Version::parse(&self.version)?
            .cmp_precedence(current)
            .is_gt();
        Ok(newer.then_some(self))
    }

    fn from_metadata(repo: &'static str, json: &Value, current: &Version) -> Result<Option<Self>> {
        ensure!(
            json["draft"] == false && json["prerelease"] == false,
            "仅支持已发布的正式版"
        );
        let tag = json["tag_name"].as_str().context("缺少发布标签")?;
        // Older releases used a different set of assets.
        let Some(mut release) = Self::from_tag(repo, tag)?.newer_than(current)? else {
            return Ok(None);
        };
        release.notes = json["body"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(4000)
            .collect();
        let assets = json["assets"].as_array().context("缺少发布文件")?;
        ensure!(assets.len() == 2, "发布附件应仅含安装包和校验清单");
        for name in [release.filename().as_str(), CHECKSUMS] {
            let expected = release.asset_url(name);
            ensure!(
                assets
                    .iter()
                    .any(|a| a["name"] == name && a["browser_download_url"] == expected),
                "缺少当前版本的 {name}"
            );
        }
        Ok(Some(release))
    }

    pub fn page_url(&self) -> String {
        format!(
            "https://github.com/{}/releases/tag/v{}",
            self.repo, self.version
        )
    }

    fn filename(&self) -> String {
        format!("SallosIME-Setup-{}-x64.exe", self.version)
    }

    fn asset_url(&self, name: &str) -> String {
        format!(
            "https://github.com/{}/releases/download/v{}/{name}",
            self.repo, self.version
        )
    }

    pub fn download(&self, dir: &Path, progress: &DownloadProgress) -> Result<Installer> {
        ensure!(dir.is_absolute(), "请选择绝对下载路径");
        progress.ensure_active()?;
        progress.received.store(0, Ordering::Relaxed);
        progress.total.store(0, Ordering::Relaxed);
        let client = client()?;
        let name = self.filename();
        let manifest = asset(
            &client,
            &self.asset_url(CHECKSUMS),
            Duration::from_secs(20),
            progress,
        )?;
        let sums = read_limited(manifest, 64 * 1024)?;
        progress.ensure_active()?;
        let expected = checksum(std::str::from_utf8(&sums)?, &name)?;
        let response = asset(
            &client,
            &self.asset_url(&name),
            Duration::from_secs(180),
            progress,
        )?;
        let length = response.content_length().unwrap_or_default();
        ensure!(length <= MAX_INSTALLER, "安装包过大");
        progress.total.store(length, Ordering::Relaxed);
        fs::create_dir_all(dir).context("创建更新目录失败")?;
        Installer::save(response, dir.join(name), expected, progress)
    }
}

pub fn check() -> Result<Option<Release>> {
    let repo = repository().context("此构建尚未配置更新仓库")?;
    let client = client()?;
    let api = format!("https://api.github.com/repos/{repo}/releases/latest");
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    match client.get(api).send() {
        Ok(response) if response.status().is_success() => {
            let metadata = read_limited(response, 2 * 1024 * 1024)?;
            Release::from_metadata(
                repo,
                &serde_json::from_slice(&metadata).context("发布信息格式错误")?,
                &current,
            )
        }
        _ => {
            // Public API quotas can be exhausted by other clients behind the same proxy.
            let page = client
                .get(format!("https://github.com/{repo}/releases/latest"))
                .send()
                .context("连接 GitHub 发布页失败")?;
            ensure!(page.status().is_redirection(), "暂未获取到正式版发布信息");
            Release::from_redirect(repo, location(&page)?)?.newer_than(&current)
        }
    }
}

fn location(response: &Response) -> Result<&str> {
    response
        .headers()
        .get(LOCATION)
        .and_then(|v| v.to_str().ok())
        .context("缺少有效跳转地址")
}

fn trusted_asset_host(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
        )
}

// The initial URL always comes from asset_url, never from a remote manifest.
fn asset(
    client: &Client,
    url: &str,
    timeout: Duration,
    progress: &DownloadProgress,
) -> Result<Response> {
    let mut url = Url::parse(url)?;
    let started = Instant::now();
    for _ in 0..=5 {
        progress.ensure_active()?;
        let remaining = timeout
            .checked_sub(started.elapsed())
            .context("下载请求超时")?;
        let response = client
            .get(url.clone())
            .timeout(remaining)
            .send()
            .context("连接下载服务器失败")?;
        progress.ensure_active()?;
        if !response.status().is_redirection() {
            ensure!(
                response.status().is_success(),
                "下载请求失败，HTTP {}",
                response.status()
            );
            return Ok(response);
        }
        url = url.join(location(&response)?)?;
        ensure!(trusted_asset_host(&url), "下载地址超出 GitHub 发布资源范围");
    }
    anyhow::bail!("下载跳转次数超限")
}

fn read_limited(input: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .context("接收更新信息失败")?;
    ensure!(bytes.len() as u64 <= limit, "更新信息超出大小限制");
    Ok(bytes)
}

fn checksum(text: &str, name: &str) -> Result<String> {
    let mut lines = text.lines();
    let (hash, file) = lines
        .next()
        .and_then(|line| line.split_once("  "))
        .context("校验清单格式异常")?;
    ensure!(
        lines.next().is_none()
            && file == name
            && hash.len() == 64
            && hash.bytes().all(|c| c.is_ascii_hexdigit()),
        "安装包校验记录异常"
    );
    Ok(hash.to_ascii_lowercase())
}

#[derive(Debug, Clone)]
pub struct Installer {
    path: PathBuf,
    sha256: String,
}

impl Installer {
    fn save(
        mut input: impl Read,
        path: PathBuf,
        sha256: String,
        progress: &DownloadProgress,
    ) -> Result<Self> {
        progress.ensure_active()?;
        let mut tmp = NamedTempFile::new_in(path.parent().context("缺少下载目录")?)?;
        let mut hash = Sha256::new();
        let mut total = 0u64;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            progress.ensure_active()?;
            let count = input.read(&mut buffer).context("接收安装包失败")?;
            progress.ensure_active()?;
            if count == 0 {
                break;
            }
            total += count as u64;
            ensure!(total <= MAX_INSTALLER, "安装包过大");
            tmp.write_all(&buffer[..count]).context("写入安装包失败")?;
            hash.update(&buffer[..count]);
            progress.received.store(total, Ordering::Relaxed);
        }
        ensure!(
            total > 0 && format!("{:x}", hash.finalize()) == sha256,
            "安装包 SHA-256 校验失败"
        );
        progress.ensure_active()?;
        tmp.persist(&path).context("保存安装包失败")?;
        Ok(Self { path, sha256 })
    }

    fn verified_file(&self) -> Result<File> {
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1); // FILE_SHARE_READ only, until the installer starts.
        }
        let mut file = options
            .open(&self.path)
            .context("读取安装包失败，请重新下载")?;
        let mut hash = Sha256::new();
        let size = std::io::copy(&mut (&mut file).take(MAX_INSTALLER + 1), &mut hash)?;
        ensure!(
            size <= MAX_INSTALLER && format!("{:x}", hash.finalize()) == self.sha256,
            "安装包已改变，请重新下载"
        );
        Ok(file)
    }

    pub fn launch(&self) -> Result<()> {
        let _verified = self.verified_file()?;
        launch_installer(&self.path).context("启动安装程序失败")
    }
}

// Inno Setup requires elevation for the system-wide TSF registration.
// Keep the verified file open through the shell's UAC confirmation.
#[cfg(windows)]
fn launch_installer(path: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{
            Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };
    use windows_sys::core::w;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut request = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpVerb: w!("open"),
        lpFile: file.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    unsafe {
        let status = CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        ensure!(
            status >= 0 || status == RPC_E_CHANGED_MODE,
            "Windows COM 初始化失败 ({status:#x})"
        );
        let failed = (ShellExecuteExW(&mut request) == 0).then(std::io::Error::last_os_error);
        if status >= 0 {
            CoUninitialize();
        }
        if let Some(error) = failed {
            return Err(error.into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn launch_installer(_: &Path) -> Result<()> {
    anyhow::bail!("请在 Windows 中运行安装程序")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const REPO: &str = "owner/SallosIME";

    #[test]
    fn source_is_a_single_github_repository() {
        assert!(valid_repository("team-1/my_app.2"));
        for invalid in [
            "",
            "-test/demo",
            "o--r/demo",
            "o/..",
            "o/x.git",
            "o/提",
            "o/r/x",
            "o/r?x",
            "o/r#x",
        ] {
            assert!(!valid_repository(invalid), "{invalid}");
        }
    }

    #[test]
    fn release_has_matching_stable_tag_and_both_assets() {
        let mut metadata = json!({
            "tag_name": "v1.2.3", "draft": false, "prerelease": false, "body": "更新内容",
            "assets": [
                {"name": "SallosIME-Setup-1.2.3-x64.exe",
                 "browser_download_url": "https://github.com/owner/SallosIME/releases/download/v1.2.3/SallosIME-Setup-1.2.3-x64.exe"},
                {"name": "SHA256SUMS.txt",
                 "browser_download_url": "https://github.com/owner/SallosIME/releases/download/v1.2.3/SHA256SUMS.txt"}
            ]
        });
        let current = Version::new(1, 2, 2);
        let parse = |data: &Value| Release::from_metadata(REPO, data, &current);
        let release = parse(&metadata).unwrap().unwrap();
        assert_eq!(release.notes, "更新内容");
        assert_eq!(
            release.page_url(),
            "https://github.com/owner/SallosIME/releases/tag/v1.2.3"
        );
        for flag in ["draft", "prerelease"] {
            metadata[flag] = json!(true);
            assert!(parse(&metadata).is_err());
            metadata[flag] = json!(false);
        }
        metadata["assets"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": "extra.txt"}));
        assert!(parse(&metadata).is_err());
        for installed in [Version::new(1, 2, 3), Version::new(1, 3, 0)] {
            assert!(
                Release::from_metadata(REPO, &metadata, &installed)
                    .unwrap()
                    .is_none()
            );
        }
        metadata["assets"].as_array_mut().unwrap().pop();
        metadata["assets"][1]["browser_download_url"] =
            json!("https://github.com/other/SallosIME/releases/download/v1.2.3/SHA256SUMS.txt");
        assert!(parse(&metadata).is_err());
        metadata["assets"].as_array_mut().unwrap().pop();
        assert!(parse(&metadata).is_err());
    }

    #[test]
    fn fallback_and_asset_redirects_are_scoped() {
        assert!(
            Release::from_redirect(
                REPO,
                "https://github.com/owner/SallosIME/releases/tag/v1.2.3"
            )
            .is_ok()
        );
        for path in [
            "/other/SallosIME/releases/tag/v1.2.3",
            "/owner/SallosIME/releases/tag/v1.2.3-beta.1",
            "/owner/SallosIME/releases/tag/v1.2.3+local",
            "/owner/SallosIME/releases/tag/v1.2.3/../x",
            "https://github.com.evil.test/owner/SallosIME/releases/tag/v1.2.3",
        ] {
            assert!(Release::from_redirect(REPO, path).is_err(), "{path}");
        }
        assert!(trusted_asset_host(
            &Url::parse("https://release-assets.githubusercontent.com/file?q=1").unwrap()
        ));
        for url in [
            "https://objects.githubusercontent.com.example.org/file",
            "https://user@objects.githubusercontent.com/file",
            "http://objects.githubusercontent.com/file",
            "https://objects.githubusercontent.com:8080/file",
        ] {
            assert!(!trusted_asset_host(&Url::parse(url).unwrap()), "{url}");
        }
    }

    #[test]
    fn incomplete_or_ambiguous_checksums_are_rejected() {
        let hash = "A".repeat(64);
        let line = format!("{hash}  app.exe");
        for ending in ["", "\n", "\r\n"] {
            assert_eq!(
                checksum(&format!("{line}{ending}"), "app.exe").unwrap(),
                hash.to_lowercase()
            );
        }
        for invalid in [
            format!("{hash} app.exe"),
            format!("{hash}   app.exe"),
            format!("{hash} *app.exe"),
            format!("{line}\n{hash}  other.exe"),
            format!("{line}\r\n\r\n"),
        ] {
            assert!(checksum(&invalid, "app.exe").is_err());
        }
        assert!(checksum(&line, "another.exe").is_err());
        assert!(checksum("abcd  app.exe", "app.exe").is_err());
        assert!(checksum(&format!("{line}\n{line}"), "app.exe").is_err());
        assert!(read_limited(&b"abc"[..], 2).is_err());
    }

    #[test]
    fn cancellation_before_download_skips_the_first_request() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let release = Release::from_tag(REPO, "v1.2.3")?;
        let progress = DownloadProgress::default();
        progress.cancel.store(true, Ordering::Relaxed);
        let err = release.download(folder.path(), &progress).unwrap_err();
        assert_eq!(err.to_string(), "已取消下载");
        assert_eq!(folder.path().read_dir()?.count(), 0);
        Ok(())
    }

    #[test]
    fn cancellation_during_a_read_skips_that_write_and_cleans_up() -> Result<()> {
        struct CancelOnSecondBlock<'a> {
            progress: &'a DownloadProgress,
            reads: u8,
        }

        impl Read for CancelOnSecondBlock<'_> {
            fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
                self.reads += 1;
                if self.reads == 2 {
                    assert_eq!(self.progress.received.load(Ordering::Relaxed), 3);
                    self.progress.cancel.store(true, Ordering::Relaxed);
                }
                assert!(self.reads <= 2);
                output[..3].copy_from_slice(b"abc");
                Ok(3)
            }
        }

        let folder = tempfile::tempdir()?;
        let progress = DownloadProgress::default();
        let error = Installer::save(
            CancelOnSecondBlock {
                progress: &progress,
                reads: 0,
            },
            folder.path().join("sample.exe"),
            String::new(),
            &progress,
        )
        .unwrap_err();
        assert_eq!(error.to_string(), "已取消下载");
        assert_eq!(progress.received.load(Ordering::Relaxed), 3);
        assert_eq!(folder.path().read_dir()?.count(), 0);
        Ok(())
    }

    #[test]
    fn only_verified_files_persist_and_launch_requires_recheck() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("test.exe");
        let data = b"offline fixture";
        let hash = format!("{:x}", Sha256::digest(data));
        let progress = DownloadProgress::default();
        assert!(Installer::save(&b"bad"[..], path.clone(), hash.clone(), &progress).is_err());
        assert_eq!(folder.path().read_dir()?.count(), 0);
        let installer = Installer::save(&data[..], path.clone(), hash, &progress)?;
        assert_eq!(progress.received.load(Ordering::Relaxed), data.len() as u64);
        drop(installer.verified_file()?);
        fs::write(path, b"modified")?;
        assert!(installer.verified_file().is_err());
        Ok(())
    }
}
