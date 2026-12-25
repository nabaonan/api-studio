//! Opt-in live check: the real machine's *system* proxy carries both the
//! release check and the asset download.
//!
//! `tests/update_proxy_live.rs` proves the routing with a stand-in HTTP proxy
//! in `HTTP_PROXY`. This one is the person's own situation: no proxy
//! environment variable at all, only the operating system's proxy settings
//! (macOS `scutil --proxy`, Windows Internet Settings). It talks to GitHub,
//! so it is ignored by default:
//!
//! ```text
//! cargo test --test update_system_proxy_live -- --ignored --nocapture
//! ```
//!
//! A machine with no system proxy is skipped with a message rather than
//! failed: there is nothing to route.

use apifox_studio::proxy;
use apifox_studio::update::{check_latest, download, Download, DEFAULT_REPO};

#[test]
#[ignore = "network: checks and downloads a GitHub release through this machine's system proxy"]
fn the_system_proxy_carries_the_check_and_the_download() {
    let route = match proxy::for_url("https://api.github.com") {
        Some(route) => route,
        None => {
            eprintln!("skipped: this machine reports no system proxy");
            return;
        }
    };
    println!("route: {}", route.description());

    let (release, asset) =
        check_latest(DEFAULT_REPO).expect("the release check should reach GitHub through the proxy");
    let asset = asset.expect("a release asset for this platform");
    println!(
        "check: {} / {} ({} bytes)",
        release.tag, asset.name, asset.size
    );

    let dir = std::env::temp_dir().join(format!("rustapi-real-proxy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join(&asset.name);
    let job = Download::new(asset.size);
    let written = download(&job, &asset.url, &dest, asset.sha256.as_deref())
        .expect("the asset download should reach GitHub through the proxy");
    let written = std::fs::metadata(&written).expect("downloaded file");
    assert_eq!(written.len(), asset.size, "the whole asset arrived");
    assert_eq!(job.snapshot().received, asset.size);
    println!("download: {} bytes verified", written.len());
    let _ = std::fs::remove_dir_all(&dir);
}
