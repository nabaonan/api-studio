//! End-to-end check that 检查更新 and 去下载 both take the system proxy.
//!
//! The person hit the original gap: the release check came back with a new
//! version, then the download failed because the downloader ignored the
//! system proxy. This test makes the proxy the only listener that can answer
//! (`update.test` does not resolve), so a direct connection cannot pass.
//!
//! It talks to an HTTP proxy the way reqwest does for an `http://` URL:
//! absolute-form request lines, one connection per request. HTTPS goes
//! through the same code path (the proxy module only changes which system
//! entry it reads).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use apifox_studio::update::{check_latest, download, Download};

const ASSET: &[u8] = b"RustAPI Studio proxy download test payload\n";

fn platform_asset_name() -> String {
    // The release picker wants the platform word and the extension; accept
    // whichever machine runs the test.
    if cfg!(target_os = "macos") {
        "RustAPI-Studio-9.9.9-macos-universal.dmg".to_string()
    } else if cfg!(target_os = "windows") {
        "RustAPI-Studio-9.9.9-windows-x86_64.zip".to_string()
    } else {
        "RustAPI-Studio-9.9.9-linux-x86_64.tar.gz".to_string()
    }
}

fn release_json() -> String {
    format!(
        r#"{{
          "tag_name": "v9.9.9",
          "name": "9.9.9",
          "body": "代理下载测试",
          "html_url": "https://example.test/releases/tag/v9.9.9",
          "published_at": "2026-12-25T00:00:00Z",
          "assets": [
            {{
              "name": "{}",
              "browser_download_url": "http://update.test/asset",
              "size": {},
              "digest": null
            }}
          ]
        }}"#,
        platform_asset_name(),
        ASSET.len()
    )
}

/// A proxy that answers the release endpoint and the asset itself. Every
/// request line it sees is kept so the test can prove the traffic arrived
/// here and not straight at a release server.
fn start_proxy() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        // check + download are two requests; a few extra accepts keep the
        // thread from exiting if a client opens a spare connection.
        for _ in 0..4 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut buffer = vec![0_u8; 16 * 1024];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let target = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("")
                .to_string();
            log.lock().unwrap().push(request);
            let (content_type, body): (&str, Vec<u8>) = if target.ends_with("/v1") {
                ("application/json", release_json().into_bytes())
            } else if target.ends_with("/asset") {
                ("application/octet-stream", ASSET.to_vec())
            } else {
                ("text/plain", b"not found".to_vec())
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    });
    (port, seen)
}

#[test]
fn update_check_and_download_go_through_the_system_proxy() {
    let (port, seen) = start_proxy();
    std::env::set_var("HTTP_PROXY", format!("http://127.0.0.1:{port}"));
    std::env::remove_var("http_proxy");
    std::env::remove_var("HTTPS_PROXY");
    std::env::remove_var("https_proxy");
    std::env::remove_var("ALL_PROXY");
    std::env::remove_var("all_proxy");
    std::env::remove_var("NO_PROXY");
    std::env::remove_var("no_proxy");
    // A name that only the proxy can resolve/answer: a direct connection
    // fails before any bytes leave this machine.
    std::env::set_var("RUSTAPI_UPDATE_API", "http://update.test/v1");

    let (release, asset) = check_latest("owner/repo").expect("check through the proxy");
    assert_eq!(release.tag, "v9.9.9");
    let asset = asset.expect("platform asset");
    assert_eq!(asset.url, "http://update.test/asset");
    assert_eq!(asset.size, ASSET.len() as u64);

    let dir = std::env::temp_dir().join(format!("rustapi-proxy-download-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("update.bin");
    let job = Download::new(asset.size);
    let written = download(&job, &asset.url, &dest, None).expect("download through the proxy");
    assert_eq!(std::fs::read(&written).unwrap(), ASSET);
    assert_eq!(job.snapshot().received, ASSET.len() as u64);

    let requests = seen.lock().unwrap().clone();
    assert!(
        requests.len() >= 2,
        "expected the check and the download, saw {} request(s)",
        requests.len()
    );
    let lines: Vec<&str> = requests
        .iter()
        .filter_map(|request| request.lines().next())
        .collect();
    assert!(
        lines.iter().any(|line| line.contains("/v1")),
        "the release check did not reach the proxy: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("/asset")),
        "the download did not reach the proxy: {lines:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
