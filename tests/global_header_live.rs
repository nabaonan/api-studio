//! End-to-end check that 全局参数 really leave the app: build the exact
//! request the debugger builds, send it to a socket, and inspect the bytes.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use apifox_studio::http::{prepare_with, send_prepared};
use apifox_studio::model::{ApiDef, Environment, GlobalParam, KvRow};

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
fn global_header_reaches_the_wire() {
    let (port, server) = capture_once();
    let mut api = ApiDef::empty(1, 1, "ping");
    api.url = format!("http://127.0.0.1:{port}/ping");
    api.method = "GET".to_string();
    let env = Environment {
        id: 1,
        name: "开发环境".to_string(),
        vars: vec![KvRow::new("baseUrl", "http://127.0.0.1", "")],
    };
    let globals = vec![
        GlobalParam::new("Header", "x-project-id", "21229642152", "全局项目号"),
        GlobalParam::new("Header", "platform-token", "abc123", ""),
        // Values with non-ASCII characters are common in Chinese projects.
        GlobalParam::new("Header", "platform-user", "张三", ""),
    ];
    let request = prepare_with(&api, Some(&env), &globals).unwrap();
    let response = send_prepared(&request).expect("request should be sent");
    assert_eq!(response.status, 200);
    let raw = server.join().unwrap();
    let lower = raw.to_ascii_lowercase();
    assert!(lower.contains("x-project-id: 21229642152"), "wire: {raw}");
    assert!(lower.contains("platform-token: abc123"), "wire: {raw}");
    // If this assert fails the header was silently dropped by reqwest.
    assert!(raw.contains("platform-user"), "wire: {raw}");
}
