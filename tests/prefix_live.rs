//! End-to-end check for the person's report: an interface that stores only a
//! path must reach the wire with the environment's 前置 URL in front of it.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use apifox_studio::http::{prepare, send_prepared};
use apifox_studio::model::{ApiDef, Environment, KvRow};

fn capture_once() -> (u16, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut buf = vec![0u8; 8192];
        let n = stream.read(&mut buf).unwrap();
        let request = String::from_utf8_lossy(&buf[..n]).to_string();
        let body = "{\"ok\":true}";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
        request
    });
    (port, handle)
}

#[test]
fn relative_interface_path_reaches_the_wire_with_the_prefix() {
    let (port, server) = capture_once();
    let mut api = ApiDef::empty(1, 1, "user detail");
    // The interface stores only the path, exactly like the debug address bar
    // shows below the read-only prefix chip.
    api.url = "/users/7?expand=posts".to_string();
    api.method = "GET".to_string();
    let env = Environment {
        id: 1,
        name: "开发环境".to_string(),
        vars: vec![KvRow::new(
            "baseUrl",
            &format!("http://127.0.0.1:{port}/api/"),
            "前置 URL",
        )],
    };
    let request = prepare(&api, Some(&env)).expect("prefix must be joined before sending");
    assert_eq!(
        request.url,
        format!("http://127.0.0.1:{port}/api/users/7?expand=posts")
    );
    let response = send_prepared(&request).expect("request should be sent");
    assert_eq!(response.status, 200);
    let raw = server.join().unwrap();
    let first = raw.lines().next().unwrap_or_default();
    assert!(
        first.contains("/api/users/7?expand=posts"),
        "request line was: {first}"
    );
}
