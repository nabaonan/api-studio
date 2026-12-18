//! Checking GitHub releases and downloading an update inside the app.
//!
//! The About page always shows the running version (`VERSION`, injected by
//! `build.rs` from `RUSTAPI_VERSION` at release time). 检查更新 asks
//! `releases/latest` for this repository, compares the tag with the running
//! version, and offers the asset built for this platform. The download itself
//! streams to a `.part` file so the UI can show real progress, then renames it
//! into place. Nothing is installed automatically: the finished file is
//! opened (or revealed) for the person, which is what the original's
//! "去下载" manual fallback does as well.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the releases live. `RUSTAPI_UPDATE_REPO` overrides it, which is
/// useful for a mirror and for tests.
pub const DEFAULT_REPO: &str = "nabaonan/api-studio";

/// The version this binary was built as. `build.rs` reads `RUSTAPI_VERSION`
/// (set by the release workflow to the tag's version) and falls back to the
/// package version for local builds.
pub const VERSION: &str = env!("RUSTAPI_BUILD_VERSION");

pub fn repo() -> String {
    std::env::var("RUSTAPI_UPDATE_REPO").unwrap_or_else(|_| DEFAULT_REPO.to_string())
}

pub fn releases_url(repo: &str) -> String {
    format!("https://github.com/{repo}/releases")
}

pub fn api_url(repo: &str) -> String {
    // A development mirror or a GitHub-compatible endpoint can replace the
    // public API without rebuilding.
    if let Ok(url) = std::env::var("RUSTAPI_UPDATE_API") {
        if !url.trim().is_empty() {
            return url;
        }
    }
    format!("https://api.github.com/repos/{repo}/releases/latest")
}

fn user_agent() -> String {
    format!("RustAPI-Studio/{VERSION}")
}

// ---------------------------------------------------------------------------
// Release metadata
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub published_at: String,
    pub assets: Vec<Asset>,
}

impl Release {
    /// The tag without its leading `v`, for display.
    pub fn version(&self) -> &str {
        self.tag.trim_start_matches(['v', 'V'])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Macos,
    Windows,
    Linux,
}

impl Platform {
    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Platform::Macos
        }
        #[cfg(target_os = "windows")]
        {
            Platform::Windows
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Platform::Linux
        }
    }

    /// The words the release workflow puts in each asset's name.
    fn marker(self) -> &'static str {
        match self {
            Platform::Macos => "macos",
            Platform::Windows => "windows",
            Platform::Linux => "linux",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Platform::Macos => ".dmg",
            Platform::Windows => ".zip",
            Platform::Linux => ".tar.gz",
        }
    }
}

/// Pick the package for this platform from a release's assets. The workflow
/// names them `RustAPI-Studio-<version>-<platform>-<arch>.<ext>`, so the
/// platform word plus the extension is enough; the extension alone is the
/// fallback for a differently named release.
pub fn pick_asset(assets: &[Asset], platform: Platform) -> Option<Asset> {
    let ext = platform.extension();
    let marker = platform.marker();
    assets
        .iter()
        .find(|a| {
            let name = a.name.to_ascii_lowercase();
            name.ends_with(ext) && name.contains(marker)
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(ext))
        })
        .cloned()
}

/// Parse the JSON from `GET /repos/{owner}/{repo}/releases/latest`. A GitHub
/// error object (`{"message": ...}`) becomes a readable error instead of an
/// empty release.
pub fn parse_release(body: &str, platform: Platform) -> Result<(Release, Option<Asset>), String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|error| format!("无法解析 GitHub 的返回：{error}"))?;
    let Some(tag) = value.get("tag_name").and_then(|v| v.as_str()) else {
        let message = value
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("GitHub 没有返回版本信息");
        return Err(format!("GitHub：{message}"));
    };
    let text = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let assets: Vec<Asset> = value
        .get("assets")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let name = row.get("name")?.as_str()?.to_string();
                    let url = row.get("browser_download_url")?.as_str()?.to_string();
                    let size = row.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                    Some(Asset { name, url, size })
                })
                .collect()
        })
        .unwrap_or_default();
    let asset = pick_asset(&assets, platform);
    let release = Release {
        tag: tag.to_string(),
        name: {
            let name = text("name");
            if name.trim().is_empty() {
                tag.to_string()
            } else {
                name
            }
        },
        notes: text("body"),
        html_url: text("html_url"),
        published_at: text("published_at"),
        assets,
    };
    Ok((release, asset))
}

/// Ask GitHub for the latest release. Runs on a blocking thread.
pub fn check_latest(repo: &str) -> Result<(Release, Option<Asset>), String> {
    let url = api_url(repo);
    let response = crate::http::client()
        .get(&url)
        .header("User-Agent", user_agent())
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .map_err(|error| network_error(&error))?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .map_err(|error| format!("读取 GitHub 的返回失败：{error}"))?;
    match status {
        200 => parse_release(&body, Platform::current()),
        404 => Err("GitHub 上还没有发布版本，或仓库地址不可访问".to_string()),
        403 | 429 => Err("GitHub 暂时限制了检查请求（触发频率限制），请稍后再试".to_string()),
        _ => Err(format!("检查更新失败（GitHub 返回 HTTP {status}）")),
    }
}

fn network_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "连接 GitHub 超时，请检查网络后重试".to_string()
    } else if error.is_connect() {
        "无法连接 GitHub，请检查网络后重试".to_string()
    } else {
        format!("检查更新失败：{error}")
    }
}

// ---------------------------------------------------------------------------
// Version comparison
// ---------------------------------------------------------------------------

fn version_numbers(version: &str) -> Vec<u64> {
    let core = version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("");
    core.split('.')
        .map(|part| {
            part.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        })
        .collect()
}

/// Is `latest` a newer numeric version than `current`? Compares dot-separated
/// numbers, padding the shorter side with zeroes (`1.0` == `1.0.0`).
pub fn is_newer(latest: &str, current: &str) -> bool {
    let latest = version_numbers(latest);
    let current = version_numbers(current);
    for index in 0..latest.len().max(current.len()) {
        let a = latest.get(index).copied().unwrap_or(0);
        let b = current.get(index).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Download with progress
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DownloadState {
    #[default]
    Pending,
    Running,
    Done(PathBuf),
    Failed(String),
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub received: u64,
    pub total: u64,
    pub state: DownloadState,
}

struct Inner {
    received: AtomicU64,
    total: AtomicU64,
    cancel: AtomicBool,
    state: Mutex<DownloadState>,
    started: Instant,
}

/// A shared handle to one in-progress download. The blocking thread writes
/// byte counts into it; the UI reads [`Snapshot`]s on its own thread.
#[derive(Clone)]
pub struct Download {
    inner: Arc<Inner>,
}

impl Default for Download {
    fn default() -> Self {
        Self::new(0)
    }
}

impl PartialEq for Download {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Download {
    pub fn new(expected: u64) -> Self {
        Self {
            inner: Arc::new(Inner {
                received: AtomicU64::new(0),
                total: AtomicU64::new(expected),
                cancel: AtomicBool::new(false),
                state: Mutex::new(DownloadState::Pending),
                started: Instant::now(),
            }),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            received: self.inner.received.load(Ordering::Relaxed),
            total: self.inner.total.load(Ordering::Relaxed),
            state: self.state(),
        }
    }

    /// Bytes per second so far, or 0 before the first byte.
    pub fn speed(&self) -> u64 {
        let received = self.inner.received.load(Ordering::Relaxed);
        let elapsed = self.inner.started.elapsed().as_secs_f64();
        if received == 0 || elapsed <= 0.0 {
            0
        } else {
            (received as f64 / elapsed) as u64
        }
    }

    fn state(&self) -> DownloadState {
        self.inner
            .state
            .lock()
            .map(|state| state.clone())
            .unwrap_or_else(|poison| poison.into_inner().clone())
    }

    fn set_state(&self, next: DownloadState) {
        if let Ok(mut state) = self.inner.state.lock() {
            *state = next;
        }
    }

    pub fn cancel(&self) {
        self.inner.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancel.load(Ordering::SeqCst)
    }

    fn add(&self, bytes: u64) {
        self.inner.received.fetch_add(bytes, Ordering::Relaxed);
    }

    fn set_total(&self, total: u64) {
        self.inner.total.store(total, Ordering::Relaxed);
    }

    /// Mark the transfer as failed, so the UI stops waiting even if the
    /// blocking task itself went away.
    pub fn fail(&self, message: impl Into<String>) {
        self.set_state(DownloadState::Failed(message.into()));
    }

    fn finished(&self, path: PathBuf) {
        self.set_state(DownloadState::Done(path));
    }

    fn cancelled(&self) {
        self.set_state(DownloadState::Cancelled);
    }
}

/// The folder downloads go into, beside the saved workspace.
pub fn download_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("RUSTAPI_UPDATE_DOWNLOAD_DIR") {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    nsh_core::element::data_dir().map(|dir| dir.join("updates"))
}

/// A file name safe for the download folder: the asset name without any path
/// separators, falling back to the URL's last segment.
pub fn safe_file_name(asset_name: &str, url: &str) -> String {
    let base = {
        let name = asset_name.trim();
        if name.is_empty() {
            url.rsplit('/').next().unwrap_or("update")
        } else {
            name
        }
    };
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '\0' => '_',
            other => other,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "update".to_string()
    } else {
        cleaned
    }
}

/// Stream `url` into `dest`, reporting progress into `job`. Returns the
/// written path. A partial file is kept as `<name>.part` until the size checks
/// out, so a failed or cancelled download never looks complete.
pub fn download(job: &Download, url: &str, dest: &Path) -> Result<PathBuf, String> {
    job.set_state(DownloadState::Running);
    let result = download_inner(job, url, dest);
    match &result {
        Ok(path) => job.finished(path.clone()),
        Err(error) if error == CANCELLED => job.cancelled(),
        Err(error) => job.fail(error.clone()),
    }
    result
}

const CANCELLED: &str = "已取消更新";

fn download_inner(job: &Download, url: &str, dest: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建下载目录 {}：{error}", parent.display()))?;
    }
    let response = crate::http::client()
        .get(url)
        .header("User-Agent", user_agent())
        .header("Accept", "application/octet-stream")
        // A release asset can be tens of megabytes; 10 minutes covers a slow
        // connection without hanging the transfer forever. Cancelling is
        // checked after every 64 KiB chunk, so it stays responsive.
        .timeout(Duration::from_secs(600))
        .send()
        .map_err(|error| network_error(&error))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("下载失败（服务器返回 HTTP {}）", status.as_u16()));
    }
    let expected = if job.snapshot().total == 0 {
        response.content_length().unwrap_or(0)
    } else {
        job.snapshot().total
    };
    if expected > 0 {
        job.set_total(expected);
    }

    let part = part_path(dest);
    let mut file = std::fs::File::create(&part)
        .map_err(|error| format!("无法写入 {}：{error}", part.display()))?;
    let cleanup = |error: String| {
        let _ = std::fs::remove_file(&part);
        error
    };

    let mut response = response;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        if job.is_cancelled() {
            return Err(cleanup(CANCELLED.to_string()));
        }
        let read = match response.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if job.is_cancelled() => {
                return Err(cleanup(format!("{CANCELLED}（{error}）")));
            }
            Err(error) => return Err(cleanup(format!("下载中断：{error}"))),
        };
        if let Err(error) = file.write_all(&buffer[..read]) {
            return Err(cleanup(format!("写入下载文件失败：{error}")));
        }
        job.add(read as u64);
    }
    if let Err(error) = file.flush() {
        return Err(cleanup(format!("写入下载文件失败：{error}")));
    }
    drop(file);

    if expected > 0 {
        let written = job.snapshot().received;
        if written != expected {
            return Err(cleanup(format!(
                "下载不完整：收到 {written} 字节，应为 {expected} 字节"
            )));
        }
    }
    std::fs::rename(&part, dest)
        .map_err(|error| format!("无法保存下载文件 {}：{error}", dest.display()))?;
    Ok(dest.to_path_buf())
}

fn part_path(dest: &Path) -> PathBuf {
    let name = dest
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "update".to_string());
    dest.with_file_name(format!(".{name}.part"))
}

// ---------------------------------------------------------------------------
// Opening the downloaded file
// ---------------------------------------------------------------------------

/// Open the downloaded package with the system's default handler.
pub fn open_downloaded(path: &Path) -> Result<(), String> {
    let path = path.as_os_str();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd")
        .args(["/C", "start", ""])
        .arg(path)
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = std::process::Command::new("xdg-open").arg(path).spawn();
    result
        .map(|_| ())
        .map_err(|error| format!("无法打开下载的文件：{error}"))
}

/// Open a release page (or any help link) in the system's browser.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd")
        .args(["/C", "start", ""])
        .arg(url)
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();
    result
        .map(|_| ())
        .map_err(|error| format!("无法在浏览器中打开链接：{error}"))
}

/// Show the downloaded file in the system's file manager.
pub fn reveal_downloaded(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer")
        .arg("/select,")
        .arg(path)
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = std::process::Command::new("xdg-open")
        .arg(path.parent().unwrap_or(Path::new(".")))
        .spawn();
    result
        .map(|_| ())
        .map_err(|error| format!("无法打开下载目录：{error}"))
}

// ---------------------------------------------------------------------------
// The About page's state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Never checked in this session.
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Downloaded,
    Failed,
}

/// A plain snapshot for the UI. Every field is owned so the state signal can
/// compare and repaint cheaply.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateView {
    pub phase: Phase,
    pub current: String,
    pub latest: String,
    pub notes: String,
    pub html_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub received: u64,
    pub total: u64,
    pub speed: u64,
    pub path: String,
    pub error: String,
    /// When the check finished, `HH:MM`.
    pub checked_at: String,
}

impl UpdateView {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            current: VERSION.to_string(),
            ..Default::default()
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            phase: Phase::Failed,
            current: VERSION.to_string(),
            error: message.into(),
            ..Default::default()
        }
    }

    pub fn fraction(&self) -> f32 {
        let total = if self.total == 0 {
            self.asset_size
        } else {
            self.total
        };
        if total == 0 {
            0.0
        } else {
            (self.received as f64 / total as f64).clamp(0.0, 1.0) as f32
        }
    }

    pub fn percent(&self) -> u32 {
        (self.fraction() * 100.0).round() as u32
    }
}

/// Turn a checked release into the About page's view. `current` is the
/// running version; the result is `UpToDate` or `Available`.
pub fn view_for(release: Release, asset: Option<Asset>, current: &str) -> UpdateView {
    let checked_at = chrono::Local::now().format("%H:%M").to_string();
    if is_newer(&release.tag, current) {
        let asset = asset.or_else(|| pick_asset(&release.assets, Platform::current()));
        UpdateView {
            phase: Phase::Available,
            current: current.to_string(),
            latest: release.version().to_string(),
            notes: plain_summary(&release.notes),
            html_url: release.html_url,
            asset_name: asset.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
            asset_url: asset.as_ref().map(|a| a.url.clone()).unwrap_or_default(),
            asset_size: asset.as_ref().map(|a| a.size).unwrap_or(0),
            checked_at,
            ..Default::default()
        }
    } else {
        UpdateView {
            phase: Phase::UpToDate,
            current: current.to_string(),
            latest: release.version().to_string(),
            html_url: release.html_url,
            checked_at,
            ..Default::default()
        }
    }
}

/// GitHub release notes are Markdown. The About card shows plain lines, so
/// drop the syntax that would otherwise show as punctuation: heading marks,
/// table rules, emphasis, inline code and link targets. Link text is kept.
pub fn plain_summary(body: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for raw in body.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.starts_with("|--") || trimmed.starts_with("|:--") {
            continue;
        }
        if trimmed == "|" || trimmed == "---" {
            continue;
        }
        let mut text = if let Some(rest) = trimmed.strip_prefix('#') {
            rest.trim_start_matches('#').trim().to_string()
        } else if let Some(rest) = trimmed.strip_prefix('>') {
            rest.trim().to_string()
        } else if trimmed.starts_with('|') {
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            // A Markdown table rule (`| --- | :---: |`) carries no text.
            if !cells.is_empty()
                && cells.iter().all(|cell| {
                    !cell.is_empty()
                        && cell
                            .chars()
                            .all(|c| c == '-' || c == ':' || c.is_whitespace())
                })
            {
                continue;
            }
            let cells: Vec<&str> = cells
                .iter()
                .copied()
                .filter(|cell| !cell.is_empty())
                .collect();
            cells.join(" · ")
        } else {
            trimmed.to_string()
        };
        text = strip_links(&text);
        text = text
            .replace("**", "")
            .replace("__", "")
            .replace('`', "")
            .trim()
            .to_string();
        if text.is_empty() {
            if out.last().is_some_and(|last| !last.is_empty()) {
                out.push(String::new());
            }
            continue;
        }
        out.push(text);
    }
    while out.last().is_some_and(|line| line.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

fn strip_links(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'[' {
            if let Some(close) = line[index + 1..].find(']') {
                let text = &line[index + 1..index + 1 + close];
                let after = index + 1 + close + 1;
                if bytes.get(after) == Some(&b'(') {
                    if let Some(end) = line[after + 1..].find(')') {
                        out.push_str(text);
                        index = after + 1 + end + 1;
                        continue;
                    }
                }
            }
        }
        let ch = line[index..].chars().next().unwrap_or(' ');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    const RELEASE: &str = r#####"{
      "tag_name": "v1.0.13",
      "name": "v1.0.13",
      "body": "## v1.0.13\n\n### 新功能\n\n- 检查更新（`abc1234`）\n\n| 平台 | 文件 |\n| --- | --- |\n| macOS | dmg |\n",
      "html_url": "https://github.com/nabaonan/api-studio/releases/tag/v1.0.13",
      "published_at": "2026-12-19T00:00:00Z",
      "assets": [
        {"name": "RustAPI-Studio-1.0.13-linux-x86_64.tar.gz", "browser_download_url": "https://example.test/l", "size": 100},
        {"name": "RustAPI-Studio-1.0.13-macOS-universal.dmg", "browser_download_url": "https://example.test/m", "size": 200},
        {"name": "RustAPI-Studio-1.0.13-windows-x86_64.zip", "browser_download_url": "https://example.test/w", "size": 300},
        {"name": "SHA256SUMS.txt", "browser_download_url": "https://example.test/s", "size": 10}
      ]
    }"#####;

    #[test]
    fn parses_github_release_and_picks_the_platform_asset() {
        let (release, asset) = parse_release(RELEASE, Platform::Macos).unwrap();
        assert_eq!(release.tag, "v1.0.13");
        assert_eq!(release.version(), "1.0.13");
        assert_eq!(release.assets.len(), 4);
        assert_eq!(
            asset.unwrap().name,
            "RustAPI-Studio-1.0.13-macOS-universal.dmg"
        );
        let (_, windows) = parse_release(RELEASE, Platform::Windows).unwrap();
        assert_eq!(windows.unwrap().size, 300);
        let (_, linux) = parse_release(RELEASE, Platform::Linux).unwrap();
        assert!(linux.unwrap().name.ends_with(".tar.gz"));
    }

    #[test]
    fn a_github_error_object_is_readable() {
        let error = parse_release(r#"{"message":"Not Found"}"#, Platform::Macos).unwrap_err();
        assert!(error.contains("Not Found"));
    }

    #[test]
    fn version_compare_handles_v_prefix_and_shorter_versions() {
        assert!(is_newer("v1.0.13", "1.0.12"));
        assert!(is_newer("1.1", "1.0.9"));
        assert!(!is_newer("1.0.12", "1.0.12"));
        assert!(!is_newer("1.0", "1.0.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("1.0.12", "1.0.12-beta.1"));
    }

    #[test]
    fn checked_release_becomes_available_or_up_to_date() {
        let (release, asset) = parse_release(RELEASE, Platform::Macos).unwrap();
        let view = view_for(release.clone(), asset, "1.0.12");
        assert_eq!(view.phase, Phase::Available);
        assert_eq!(view.latest, "1.0.13");
        assert_eq!(view.asset_size, 200);
        assert!(view.notes.contains("检查更新"));
        assert!(!view.notes.contains('#'));
        assert!(!view.notes.contains("---"));

        let view = view_for(release, None, "1.0.13");
        assert_eq!(view.phase, Phase::UpToDate);
    }

    #[test]
    fn plain_summary_strips_markdown_and_keeps_link_text() {
        let summary = plain_summary(
            "# 标题\n\n- 修复了 [相对路径](https://example.test/x) 的拼接\n\n| 平台 | 文件 |\n| --- | --- |\n| macOS | `.dmg` |\n",
        );
        assert!(summary.contains("标题"));
        assert!(summary.contains("修复了 相对路径 的拼接"));
        assert!(summary.contains("macOS · .dmg"));
        assert!(!summary.contains("https://example.test"));
    }

    #[test]
    fn safe_file_name_never_escapes_the_folder() {
        assert_eq!(safe_file_name("../../evil.dmg", ""), "_.._evil.dmg");
        assert_eq!(safe_file_name("", "https://x/y/App.zip"), "App.zip");
        assert_eq!(safe_file_name("  ", ""), "update");
    }

    struct Slow {
        data: Vec<u8>,
        at: usize,
    }

    impl Read for Slow {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            if self.at >= self.data.len() {
                return Ok(0);
            }
            let take = out.len().min(16 * 1024).min(self.data.len() - self.at);
            out[..take].copy_from_slice(&self.data[self.at..self.at + take]);
            self.at += take;
            std::thread::sleep(Duration::from_millis(4));
            Ok(take)
        }
    }

    #[test]
    fn download_streams_to_a_part_file_and_reports_progress() {
        let bytes = vec![7_u8; 256 * 1024];
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let body = bytes.clone();
        let handle = std::thread::spawn(move || {
            let request = server.recv().unwrap();
            let response = tiny_http::Response::new(
                tiny_http::StatusCode(200),
                Vec::new(),
                Slow { data: body, at: 0 },
                Some(256 * 1024),
                None,
            );
            request.respond(response).unwrap();
        });

        let dir = std::env::temp_dir().join(format!(
            "rustapi-update-test-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let dest = dir.join("App.dmg");
        let job = Download::new(256 * 1024);
        let worker = job.clone();
        let dest_for_task = dest.clone();
        let downloader = std::thread::spawn(move || {
            download(
                &worker,
                &format!("http://127.0.0.1:{port}/file"),
                &dest_for_task,
            )
        });

        let mut saw_partial = false;
        let mut waited = 0;
        while !downloader.is_finished() && waited < 10_000 {
            let snapshot = job.snapshot();
            if snapshot.received > 0 && snapshot.received < 256 * 1024 {
                saw_partial = true;
                assert_eq!(snapshot.total, 256 * 1024);
            }
            std::thread::sleep(Duration::from_millis(2));
            waited += 2;
        }
        let result = downloader.join().unwrap();
        handle.join().unwrap();
        assert!(result.is_ok(), "{result:?}");
        assert!(saw_partial, "progress never showed a partial count");
        assert_eq!(std::fs::read(&dest).unwrap(), bytes);
        assert!(!part_path(&dest).exists());
        assert!(matches!(job.snapshot().state, DownloadState::Done(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_download_leaves_no_finished_file() {
        let bytes = vec![1_u8; 128 * 1024];
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let body = bytes.clone();
        let handle = std::thread::spawn(move || {
            let request = server.recv().unwrap();
            let response = tiny_http::Response::new(
                tiny_http::StatusCode(200),
                Vec::new(),
                Slow { data: body, at: 0 },
                Some(128 * 1024),
                None,
            );
            let _ = request.respond(response);
        });

        let dir = std::env::temp_dir().join(format!(
            "rustapi-cancel-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dest = dir.join("App.zip");
        let job = Download::new(128 * 1024);
        job.cancel();
        let worker = job.clone();
        let dest_for_task = dest.clone();
        let result = download(
            &worker,
            &format!("http://127.0.0.1:{port}/file"),
            &dest_for_task,
        );
        handle.join().unwrap();
        assert!(result.is_err());
        assert!(!dest.exists());
        assert!(matches!(job.snapshot().state, DownloadState::Cancelled));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
