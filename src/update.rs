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

use reqwest::blocking::Client;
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
    api_url_for(repo, has_prerelease(VERSION))
}

/// The release endpoint, chosen the way electron-updater chooses it: a build
/// that is itself a prerelease asks for the release list (which includes
/// prereleases), everything else asks for `releases/latest` (which excludes
/// them).
pub fn api_url_for(repo: &str, allow_prerelease: bool) -> String {
    // A development mirror or a GitHub-compatible endpoint can replace the
    // public API without rebuilding.
    if let Ok(url) = std::env::var("RUSTAPI_UPDATE_API") {
        if !url.trim().is_empty() {
            return url;
        }
    }
    let base = format!("https://api.github.com/repos/{repo}");
    if allow_prerelease {
        format!("{base}/releases?per_page=1")
    } else {
        format!("{base}/releases/latest")
    }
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
    /// The SHA-256 GitHub publishes for the asset (`digest: "sha256:…"`).
    /// electron-updater verifies the `sha512` in `latest-*.yml` the same way;
    /// this is the same check against the digest our release actually
    /// publishes.
    pub sha256: Option<String>,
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
    // A prerelease build asks for `/releases?per_page=1`, which answers with
    // an array; take its first entry, exactly like electron-updater's
    // prerelease channel does.
    let value = if value.is_array() {
        match value.as_array().and_then(|rows| rows.first()) {
            Some(first) => first.clone(),
            None => return Err("GitHub 上还没有发布版本".to_string()),
        }
    } else {
        value
    };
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
                    // GitHub's release API publishes `digest: "sha256:<hex>"`.
                    // Older/custom mirrors may omit it, so verification is
                    // skipped only when there is no digest to check against.
                    let sha256 = row
                        .get("digest")
                        .and_then(|v| v.as_str())
                        .and_then(|digest| digest.strip_prefix("sha256:"))
                        .map(|hex| hex.trim().to_ascii_lowercase())
                        .filter(|hex| !hex.is_empty());
                    Some(Asset {
                        name,
                        url,
                        size,
                        sha256,
                    })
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
    let response = update_client(&url)
        .get(&url)
        .header("User-Agent", user_agent())
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .map_err(|error| network_error(&error, &url))?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .map_err(|error| format!("读取 GitHub 的返回失败：{error}"))?;
    match status {
        200 => parse_release(&body, Platform::current()),
        404 => Err("GitHub 上还没有发布版本，或仓库地址不可访问".to_string()),
        403 | 429 => Err("GitHub 暂时限制了检查请求（触发频率限制），请稍后再试".to_string()),
        407 => Err(proxy_auth_error(&url)),
        _ => Err(format!("检查更新失败（GitHub 返回 HTTP {status}）")),
    }
}

/// The proxy that checking and downloading use, as the About page shows it.
pub fn proxy_label() -> Option<String> {
    crate::proxy::description_for("https://github.com")
}

/// The update client: always verifies TLS and follows redirects, and takes
/// the system proxy when the OS has one. It is built per request because the
/// proxy can change while the app is open and because the choice depends on
/// the URL's scheme (HTTPS and HTTP have separate system entries).
fn update_client(url: &str) -> Client {
    let builder = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::limited(10))
        .gzip(true);
    let builder = match crate::proxy::for_url(url) {
        Some(proxy) => match reqwest::Proxy::all(&proxy.url) {
            Ok(proxy) => builder.proxy(proxy),
            // A value the client cannot dial (for example a SOCKS address on
            // a build without the SOCKS transport) must not stop an update.
            Err(_) => builder.no_proxy(),
        },
        // No system proxy: go direct, with no second automatic lookup.
        None => builder.no_proxy(),
    };
    builder.build().expect("build update HTTP client")
}

fn proxy_auth_error(url: &str) -> String {
    match crate::proxy::for_url(url) {
        Some(proxy) => format!(
            "系统代理 {} 要求身份验证，请先在系统代理中允许本应用通过",
            proxy.description()
        ),
        None => "代理要求身份验证，请检查系统代理设置".to_string(),
    }
}

fn network_error(error: &reqwest::Error, url: &str) -> String {
    let base = if error.is_timeout() {
        "连接 GitHub 超时，请检查网络后重试".to_string()
    } else if error.is_connect() {
        "无法连接 GitHub，请检查网络后重试".to_string()
    } else {
        format!("检查更新失败：{error}")
    };
    // Name the route so a proxy that is down (or blocking GitHub) is visible
    // in the About page instead of looking like a broken update.
    if error.is_connect() || error.is_timeout() {
        if let Some(proxy) = crate::proxy::for_url(url) {
            return format!("{base}（已通过{}连接）", proxy.description());
        }
    }
    base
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

/// One dot-separated identifier of a semver prerelease (`beta` in
/// `1.0.13-beta.1`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum PreId {
    Numeric(u64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Semver {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PreId>,
}

/// Parse the semver grammar electron-updater uses (`semver.parse`): an
/// optional `v`, one to three dot-separated numbers, an optional `-prerelease`
/// and build metadata after `+` that never takes part in precedence.
fn parse_semver(version: &str) -> Option<Semver> {
    let text = version.trim().trim_start_matches(['v', 'V']);
    let text = text.split('+').next().unwrap_or("");
    let (core, prerelease) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut numbers = [0_u64; 3];
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        numbers[index] = part.parse().ok()?;
    }
    let mut identifiers = Vec::new();
    if let Some(pre) = prerelease {
        if pre.is_empty() {
            return None;
        }
        for part in pre.split('.') {
            if part.is_empty() {
                return None;
            }
            if part.bytes().all(|byte| byte.is_ascii_digit()) {
                identifiers.push(PreId::Numeric(part.parse().unwrap_or(u64::MAX)));
            } else {
                // semver compares alphanumeric identifiers as written
                // (`Beta` sorts before `alpha`), so keep the case.
                identifiers.push(PreId::Text(part.to_string()));
            }
        }
    }
    Some(Semver {
        major: numbers[0],
        minor: numbers[1],
        patch: numbers[2],
        prerelease: identifiers,
    })
}

/// semver precedence: a release is greater than any prerelease, numeric
/// identifiers compare numerically and sort before text, and a shorter
/// prerelease sorts first when all shared identifiers are equal.
fn compare_semver(left: &Semver, right: &Semver) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (left.major, left.minor, left.patch).cmp(&(right.major, right.minor, right.patch)) {
        Ordering::Equal => {}
        other => return other,
    }
    match (left.prerelease.is_empty(), right.prerelease.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        (false, false) => {}
    }
    for (left, right) in left.prerelease.iter().zip(&right.prerelease) {
        let ordering = match (left, right) {
            (PreId::Numeric(left), PreId::Numeric(right)) => left.cmp(right),
            (PreId::Text(left), PreId::Text(right)) => left.cmp(right),
            (PreId::Numeric(_), PreId::Text(_)) => Ordering::Less,
            (PreId::Text(_), PreId::Numeric(_)) => Ordering::Greater,
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    left.prerelease.len().cmp(&right.prerelease.len())
}

/// electron-updater's `allowPrerelease` is `prerelease(currentVersion).length
/// > 0`; a prerelease build follows the prerelease channel.
pub fn has_prerelease(version: &str) -> bool {
    parse_semver(version).is_some_and(|version| !version.prerelease.is_empty())
}

/// Is `latest` a newer semver than `current`? This is electron-updater's
/// `isUpdateAvailable` comparison (`semver.eq` → no update, `semver.gt` →
/// update, `semver.lt` → only with downgrades allowed, which this rebuild
/// does not allow). Build metadata is ignored; a release outranks its own
/// prereleases (`1.0.12 > 1.0.12-beta.1`).
pub fn is_newer(latest: &str, current: &str) -> bool {
    if let (Some(latest), Some(current)) = (parse_semver(latest), parse_semver(current)) {
        return compare_semver(&latest, &current) == std::cmp::Ordering::Greater;
    }
    // A tag the semver grammar rejects still compares by numbers, which is
    // better than silently calling an update "latest".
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

    /// Bytes per second so far, or 0 before the first byte. electron-updater
    /// reports `Math.round(transferred / ((now - start) / 1000))`, an average
    /// since the transfer started, so keep the same formula.
    pub fn speed(&self) -> u64 {
        let received = self.inner.received.load(Ordering::Relaxed);
        let elapsed = self.inner.started.elapsed().as_secs_f64();
        if received == 0 || elapsed <= 0.0 {
            0
        } else {
            (received as f64 / elapsed).round() as u64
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
/// out, so a failed or cancelled download never looks complete. When
/// `expected_sha256` is given the finished file is hashed before it is
/// renamed, the same integrity gate electron-updater applies with the
/// `sha512` from `latest-*.yml`.
pub fn download(
    job: &Download,
    url: &str,
    dest: &Path,
    expected_sha256: Option<&str>,
) -> Result<PathBuf, String> {
    job.set_state(DownloadState::Running);
    let result = download_inner(job, url, dest, expected_sha256);
    match &result {
        Ok(path) => job.finished(path.clone()),
        Err(error) if error == CANCELLED => job.cancelled(),
        Err(error) => job.fail(error.clone()),
    }
    result
}

const CANCELLED: &str = "已取消更新";

fn download_inner(
    job: &Download,
    url: &str,
    dest: &Path,
    expected_sha256: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建下载目录 {}：{error}", parent.display()))?;
    }
    let response = update_client(url)
        .get(url)
        .header("User-Agent", user_agent())
        .header("Accept", "application/octet-stream")
        // A release asset can be tens of megabytes; 10 minutes covers a slow
        // connection without hanging the transfer forever. Cancelling is
        // checked after every 64 KiB chunk, so it stays responsive.
        .timeout(Duration::from_secs(600))
        .send()
        .map_err(|error| network_error(&error, url))?;
    let status = response.status();
    if !status.is_success() {
        if status.as_u16() == 407 {
            return Err(proxy_auth_error(url));
        }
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
    if let Some(expected) = expected_sha256.map(str::trim).filter(|hex| !hex.is_empty()) {
        let actual = match sha256_file(&part) {
            Ok(actual) => actual,
            Err(error) => return Err(cleanup(error)),
        };
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(cleanup(format!(
                "更新包校验失败：SHA-256 应为 {expected}，实际为 {actual}"
            )));
        }
    }
    std::fs::rename(&part, dest)
        .map_err(|error| format!("无法保存下载文件 {}：{error}", dest.display()))?;
    Ok(dest.to_path_buf())
}

/// SHA-256 of a file, read in 1 MiB chunks (electron-updater hashes the
/// download with the same high-water mark).
fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::BufReader;

    let file = std::fs::File::open(path)
        .map_err(|error| format!("无法读取下载文件 {}：{error}", path.display()))?;
    let mut reader = BufReader::with_capacity(1024 * 1024, file);
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 1024 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("读取下载文件失败：{error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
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
    /// The release asset's published SHA-256, empty when the API gave none.
    pub asset_sha256: String,
    pub received: u64,
    pub total: u64,
    pub speed: u64,
    pub path: String,
    pub error: String,
    /// The route this check/download takes, e.g. `系统代理 127.0.0.1:7897`;
    /// empty means a direct connection.
    pub proxy: String,
    /// When the check finished, `HH:MM`.
    pub checked_at: String,
}

impl UpdateView {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            current: VERSION.to_string(),
            // Read the route once at startup so the About page names it even
            // before the first check (a check or a download refreshes it, so
            // changing the system proxy while the app is open still shows).
            proxy: proxy_label().unwrap_or_default(),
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
            asset_sha256: asset
                .as_ref()
                .and_then(|a| a.sha256.clone())
                .unwrap_or_default(),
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
        {"name": "RustAPI-Studio-1.0.13-linux-x86_64.tar.gz", "browser_download_url": "https://example.test/l", "size": 100, "digest": "sha256:aa11"},
        {"name": "RustAPI-Studio-1.0.13-macOS-universal.dmg", "browser_download_url": "https://example.test/m", "size": 200, "digest": "sha256:BB22"},
        {"name": "RustAPI-Studio-1.0.13-windows-x86_64.zip", "browser_download_url": "https://example.test/w", "size": 300, "digest": null},
        {"name": "SHA256SUMS.txt", "browser_download_url": "https://example.test/s", "size": 10}
      ]
    }"#####;

    #[test]
    fn parses_github_release_and_picks_the_platform_asset() {
        let (release, asset) = parse_release(RELEASE, Platform::Macos).unwrap();
        assert_eq!(release.tag, "v1.0.13");
        assert_eq!(release.version(), "1.0.13");
        assert_eq!(release.assets.len(), 4);
        let macos = asset.unwrap();
        assert_eq!(macos.name, "RustAPI-Studio-1.0.13-macOS-universal.dmg");
        assert_eq!(macos.sha256.as_deref(), Some("bb22"));
        let (_, windows) = parse_release(RELEASE, Platform::Windows).unwrap();
        let windows = windows.unwrap();
        assert_eq!(windows.size, 300);
        assert_eq!(windows.sha256, None);
        let (_, linux) = parse_release(RELEASE, Platform::Linux).unwrap();
        assert!(linux.unwrap().name.ends_with(".tar.gz"));
    }

    #[test]
    fn a_prerelease_build_accepts_the_release_list_answer() {
        let array = format!("[{RELEASE}]");
        let (release, asset) = parse_release(&array, Platform::Macos).unwrap();
        assert_eq!(release.tag, "v1.0.13");
        assert!(asset.is_some());
        assert!(api_url_for("owner/repo", false).ends_with("/releases/latest"));
        assert!(api_url_for("owner/repo", true).ends_with("/releases?per_page=1"));
        assert!(has_prerelease("1.0.13-beta.1"));
        assert!(!has_prerelease("1.0.13"));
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
    }

    #[test]
    fn semver_prerelease_precedence_matches_the_original() {
        // `semver.gt`, as electron-updater uses it.
        assert!(is_newer("1.0.13-beta.1", "1.0.12"));
        assert!(is_newer("1.0.12", "1.0.12-beta.1"));
        assert!(is_newer("1.0.12-beta.2", "1.0.12-beta.1"));
        assert!(is_newer("1.0.12-beta.10", "1.0.12-beta.2"));
        assert!(is_newer("1.0.12-rc.1", "1.0.12-beta.9"));
        assert!(!is_newer("1.0.12+build.7", "1.0.12"));
        assert!(!is_newer("1.0.12", "1.0.12+build.7"));
        assert!(is_newer("1.0.12-beta.1", "1.0.12-alpha.9"));
        assert!(!is_newer("1.0.12-beta", "1.0.12-beta.1"));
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
                None,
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
            None,
        );
        handle.join().unwrap();
        assert!(result.is_err());
        assert!(!dest.exists());
        assert!(matches!(job.snapshot().state, DownloadState::Cancelled));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_file_matches_the_published_vector() {
        let dir = std::env::temp_dir().join(format!(
            "rustapi-sha-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("abc.bin");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn one_shot_server(bytes: Vec<u8>) -> (u16, std::thread::JoinHandle<()>) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let size = bytes.len();
        let handle = std::thread::spawn(move || {
            let request = server.recv().unwrap();
            let response = tiny_http::Response::new(
                tiny_http::StatusCode(200),
                Vec::new(),
                std::io::Cursor::new(bytes),
                Some(size),
                None,
            );
            let _ = request.respond(response);
        });
        (port, handle)
    }

    #[test]
    fn download_accepts_the_published_digest() {
        let (port, handle) = one_shot_server(b"hello".to_vec());
        let dir = std::env::temp_dir().join(format!(
            "rustapi-digest-ok-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dest = dir.join("App.dmg");
        let job = Download::new(5);
        let expected = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let result = download(
            &job,
            &format!("http://127.0.0.1:{port}/file"),
            &dest,
            Some(expected),
        );
        handle.join().unwrap();
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(std::fs::read(&dest).unwrap(), b"hello");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_rejects_a_digest_mismatch_and_keeps_no_file() {
        let (port, handle) = one_shot_server(b"hello".to_vec());
        let dir = std::env::temp_dir().join(format!(
            "rustapi-digest-bad-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dest = dir.join("App.dmg");
        let job = Download::new(5);
        let wrong = "0".repeat(64);
        let result = download(
            &job,
            &format!("http://127.0.0.1:{port}/file"),
            &dest,
            Some(&wrong),
        );
        handle.join().unwrap();
        let error = result.unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        assert!(!dest.exists());
        assert!(!part_path(&dest).exists());
        assert!(matches!(job.snapshot().state, DownloadState::Failed(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
