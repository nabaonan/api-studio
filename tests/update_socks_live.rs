//! End-to-end check that 检查更新 and 去下载 work when the only proxy the
//! environment offers is SOCKS5.
//!
//! The original's proxy settings offer `http` and `socks5` as the proxy
//! server's protocol (`9995.26ac0519.async.js` byte 54,205/54,221), so a
//! SOCKS-only configuration is a route the app really supports. The rebuild
//! used to treat it as "no proxy" and go direct.
//!
//! The test starts a minimal SOCKS5 server (no auth, CONNECT only) which
//! answers the release endpoint and the asset itself. The host names it is
//! asked to dial are recorded, so the test proves the traffic really went
//! through the SOCKS tunnel rather than straight to a release server
//! (`update.test` does not resolve).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use apifox_studio::update::{check_latest, download, Download};

const ASSET: &[u8] = b"RustAPI Studio SOCKS5 download test payload\n";

fn platform_asset_name() -> String {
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
          "body": "SOCKS5 代理下载测试",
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

fn read_exact(stream: &mut std::net::TcpStream, buffer: &mut [u8]) -> std::io::Result<()> {
    let mut filled = 0;
    while filled < buffer.len() {
        let read = stream.read(&mut buffer[filled..])?;
        if read == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "socks5 peer closed",
            ));
        }
        filled += read;
    }
    Ok(())
}

/// A SOCKS5 server that logs the `host:port` each request asks for, then
/// serves a plain HTTP response for `/v1` (the release) or `/asset`.
fn start_socks() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let dialled: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let log = dialled.clone();
    std::thread::spawn(move || {
        for _ in 0..4 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));

            // Greeting: version 5, one method, no authentication offered.
            let mut greeting = [0_u8; 2];
            if read_exact(&mut stream, &mut greeting).is_err() || greeting[0] != 5 {
                continue;
            }
            let mut methods = vec![0_u8; greeting[1] as usize];
            if read_exact(&mut stream, &mut methods).is_err() {
                continue;
            }
            if stream.write_all(&[5, 0]).is_err() {
                continue;
            }

            // Request: CONNECT, address type 1/3/4, then the port.
            let mut head = [0_u8; 4];
            if read_exact(&mut stream, &mut head).is_err() || head[1] != 1 {
                continue;
            }
            let host = match head[3] {
                1 => {
                    let mut address = [0_u8; 4];
                    if read_exact(&mut stream, &mut address).is_err() {
                        continue;
                    }
                    std::net::Ipv4Addr::from(address).to_string()
                }
                3 => {
                    let mut length = [0_u8; 1];
                    if read_exact(&mut stream, &mut length).is_err() {
                        continue;
                    }
                    let mut name = vec![0_u8; length[0] as usize];
                    if read_exact(&mut stream, &mut name).is_err() {
                        continue;
                    }
                    String::from_utf8_lossy(&name).to_string()
                }
                4 => {
                    let mut address = [0_u8; 16];
                    if read_exact(&mut stream, &mut address).is_err() {
                        continue;
                    }
                    std::net::Ipv6Addr::from(address).to_string()
                }
                _ => continue,
            };
            let mut port_bytes = [0_u8; 2];
            if read_exact(&mut stream, &mut port_bytes).is_err() {
                continue;
            }
            let port = u16::from_be_bytes(port_bytes);
            log.lock().unwrap().push(format!("{host}:{port}"));

            // Success, bound address 0.0.0.0:0.
            if stream
                .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])
                .is_err()
            {
                continue;
            }

            // The tunnelled HTTP request: origin-form target, not absolute.
            let mut request = Vec::new();
            let mut byte = [0_u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(1) => request.push(byte[0]),
                    _ => break,
                }
            }
            let text = String::from_utf8_lossy(&request).to_string();
            let target = text
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("")
                .to_string();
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
    (port, dialled)
}

#[test]
fn update_check_and_download_go_through_a_socks5_proxy() {
    let (port, dialled) = start_socks();
    // Only SOCKS is offered; nothing may take an HTTP proxy route.
    std::env::set_var("ALL_PROXY", format!("socks5h://127.0.0.1:{port}"));
    for name in [
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        std::env::remove_var(name);
    }
    std::env::set_var("RUSTAPI_UPDATE_API", "http://update.test/v1");

    let (release, asset) = check_latest("owner/repo").expect("check through the SOCKS proxy");
    assert_eq!(release.tag, "v9.9.9");
    let asset = asset.expect("platform asset");

    let dir = std::env::temp_dir().join(format!("rustapi-socks-download-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("update.bin");
    let job = Download::new(asset.size);
    let written = download(&job, &asset.url, &dest, None).expect("download through the SOCKS proxy");
    assert_eq!(std::fs::read(&written).unwrap(), ASSET);

    // Both requests asked the SOCKS server to dial update.test — the tunnel
    // carried the traffic, and the hostname was left to the proxy.
    let hosts = dialled.lock().unwrap().clone();
    assert!(
        hosts.len() >= 2,
        "expected the check and the download through SOCKS, saw {hosts:?}"
    );
    assert!(
        hosts.iter().any(|host| host.starts_with("update.test:")),
        "the SOCKS server was not asked for update.test: {hosts:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
