//! End-to-end check that 通用设置 → 请求 really changes what leaves the app:
//! the redirect policy, the implicit `Cache-Control: no-cache` header, and the
//! timeout. The values come from the original's `GeneralOptions`
//! (`92801.9aa60961.async.js` module 856294 @ byte 466,747) and its request
//! runner (`dist/offline/main/runner.js` @ byte 1,986,580).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use apifox_studio::http::{prepare, send_prepared, PreparedRequest, RequestSettings};
use apifox_studio::model::ApiDef;

/// Serve `responses` in order, one connection each, and return the raw
/// request text of every connection.
fn serve(responses: Vec<String>) -> (u16, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let mut seen = Vec::new();
        for response in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut buf = vec![0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            seen.push(String::from_utf8_lossy(&buf[..n]).to_string());
            stream.write_all(response.as_bytes()).unwrap();
            let _ = stream.flush();
        }
        seen
    });
    (port, handle)
}

fn ok_response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
}

fn redirect_response(location: &str) -> String {
    format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

fn settings() -> RequestSettings {
    RequestSettings {
        timeout_ms: 5_000,
        follow_redirects: true,
        ssl_validate: false,
        send_no_cache: false,
    }
}

fn api_at(port: u16) -> ApiDef {
    let mut api = ApiDef::empty(1, 1, "settings");
    api.url = format!("http://127.0.0.1:{port}/start");
    api.method = "GET".to_string();
    api
}

fn prepared(api: &ApiDef, settings: &RequestSettings) -> PreparedRequest {
    prepare(api, None).unwrap().with_settings(settings)
}

#[test]
fn following_redirects_is_on_by_default_and_off_when_cleared() {
    // Follow on: two connections, the second asks for /final.
    let (port, server) = serve(vec![
        redirect_response("/final"),
        ok_response("{\"ok\":true}"),
    ]);
    let response = send_prepared(&prepared(&api_at(port), &settings())).unwrap();
    assert_eq!(response.status, 200);
    let seen = server.join().unwrap();
    assert_eq!(seen.len(), 2, "the client should follow the redirect");
    assert!(
        seen[1].starts_with("GET /final "),
        "second request: {}",
        seen[1]
    );

    // Follow off: the 302 itself comes back.
    let (port, server) = serve(vec![redirect_response("/final")]);
    let no_follow = RequestSettings {
        follow_redirects: false,
        ..settings()
    };
    let response = send_prepared(&prepared(&api_at(port), &no_follow)).unwrap();
    assert_eq!(response.status, 302);
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn the_no_cache_header_is_only_sent_when_the_setting_is_on() {
    let (port, server) = serve(vec![ok_response("{}")]);
    let with_cache = RequestSettings {
        send_no_cache: true,
        ..settings()
    };
    send_prepared(&prepared(&api_at(port), &with_cache)).unwrap();
    let seen = server.join().unwrap();
    assert!(
        seen[0]
            .to_ascii_lowercase()
            .contains("cache-control: no-cache"),
        "wire: {}",
        seen[0]
    );

    let (port, server) = serve(vec![ok_response("{}")]);
    send_prepared(&prepared(&api_at(port), &settings())).unwrap();

    let seen = server.join().unwrap();
    assert!(
        !seen[0].to_ascii_lowercase().contains("cache-control"),
        "wire: {}",
        seen[0]
    );
}

#[test]
fn a_hand_typed_cache_header_wins_over_the_implicit_one() {
    let (port, server) = serve(vec![ok_response("{}")]);
    let mut api = api_at(port);
    api.headers.push(apifox_studio::model::KvRow::new(
        "Cache-Control",
        "max-age=60",
        "",
    ));
    let with_cache = RequestSettings {
        send_no_cache: true,
        ..settings()
    };
    send_prepared(&prepared(&api, &with_cache)).unwrap();
    let seen = server.join().unwrap();
    let lower = seen[0].to_ascii_lowercase();
    assert!(
        lower.contains("cache-control: max-age=60"),
        "wire: {}",
        seen[0]
    );
    assert!(
        !lower.contains("cache-control: no-cache"),
        "wire: {}",
        seen[0]
    );
}

#[test]
fn a_request_that_exceeds_the_setting_times_out() {
    // The server accepts but never answers, so only the timeout ends it.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        std::thread::sleep(Duration::from_millis(1_500));
        drop(stream);
    });
    let short = RequestSettings {
        timeout_ms: 250,
        ..settings()
    };
    let failure = send_prepared(&prepared(&api_at(port), &short)).expect_err("must time out");
    assert!(failure.contains("超时"), "{failure}");
    let _ = server.join();
}
