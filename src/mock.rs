//! A tiny local mock server: serves example responses for every interface.
//!
//! In Apifox an interface has a Mock address that anyone can open; opening it
//! returns a generated example response. This module keeps that promise: the
//! server starts with the workspace, every interface gets a stable address,
//! and an interface without a saved example gets deterministic sample data.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{json, Map, Value};
use tiny_http::{Header, Response, Server, StatusCode};

use crate::model::{ApiDef, MockCondition, MockExpectation, Workspace};

#[derive(Clone, Debug)]
pub struct MockRoute {
    pub api_id: u64,
    /// The owning module's Mock id, so `/m1/<module-id>/…` routes precisely.
    pub mock_id: String,
    pub name: String,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub body: String,
    pub delay_ms: u64,
    /// Conditional responses configured on the Mock tab. The first enabled
    /// expectation whose conditions all match wins over the default body.
    pub expectations: Vec<MockExpectation>,
    /// 3 = saved Mock body, 2 = documented example, 1 = last real response,
    /// 0 = generated sample data. Higher ranks win ties on the same path.
    pub saved_rank: u8,
}

#[derive(Clone, Debug)]
pub struct MockHit {
    pub at: String,
    pub method: String,
    pub path: String,
    pub status: u16,
}

pub struct MockServer {
    pub port: u16,
    stop: Arc<AtomicBool>,
    routes: Arc<Mutex<Vec<MockRoute>>>,
    pub log: Arc<Mutex<Vec<MockHit>>>,
    handle: Option<JoinHandle<()>>,
}

impl MockServer {
    pub fn start(port: u16, routes: Vec<MockRoute>) -> Result<Self, String> {
        let server =
            Server::http(("127.0.0.1", port)).map_err(|e| format!("无法启动 Mock 服务：{e}"))?;
        let actual_port = server
            .server_addr()
            .to_ip()
            .map(|a| a.port())
            .unwrap_or(port);
        let stop = Arc::new(AtomicBool::new(false));
        let routes = Arc::new(Mutex::new(routes));
        let log = Arc::new(Mutex::new(Vec::new()));

        let stop_thread = stop.clone();
        let routes_thread = routes.clone();
        let log_thread = log.clone();
        let handle = std::thread::spawn(move || {
            while !stop_thread.load(Ordering::Relaxed) {
                match server.recv_timeout(Duration::from_millis(150)) {
                    Ok(Some(mut request)) => {
                        let method = request.method().as_str().to_ascii_uppercase();
                        let full_url = request.url().to_string();
                        let path = full_url.split('?').next().unwrap_or("/").to_string();
                        let query = full_url
                            .split_once('?')
                            .map(|(_, q)| q.to_string())
                            .unwrap_or_default();
                        let req_headers: Vec<(String, String)> = request
                            .headers()
                            .iter()
                            .map(|h| {
                                (
                                    h.field.as_str().as_str().to_string(),
                                    h.value.as_str().to_string(),
                                )
                            })
                            .collect();
                        let mut request_body = String::new();
                        let _ = request.as_reader().read_to_string(&mut request_body);
                        let routes_snapshot =
                            routes_thread.lock().map(|r| r.clone()).unwrap_or_default();
                        if method == "OPTIONS" {
                            let response = Response::from_string("")
                                .with_status_code(StatusCode(204))
                                .with_header(content_type())
                                .with_header(cors_origin())
                                .with_header(cors_headers())
                                .with_header(cors_methods());
                            let _ = request.respond(response);
                            continue;
                        }
                        let matched = routes_snapshot
                            .iter()
                            .filter_map(|r| route_score(r, &method, &path).map(|score| (score, r)))
                            .max_by_key(|(score, _)| *score)
                            .map(|(_, r)| r);
                        let matched_id = matched.map(|r| r.api_id).unwrap_or(0);
                        let expectation = matched.and_then(|route| {
                            route.expectations.iter().find(|expectation| {
                                expectation.enabled
                                    && conditions_match(
                                        &expectation.conditions,
                                        &query,
                                        &req_headers,
                                        &path,
                                        &route.path,
                                        &request_body,
                                    )
                            })
                        });
                        let (status, body, delay) = match matched {
                            Some(route) => {
                                let (status, body) = match expectation {
                                    Some(expectation) => (
                                        expectation.status.max(100),
                                        if expectation.body.trim().is_empty() {
                                            "{}".to_string()
                                        } else {
                                            expectation.body.clone()
                                        },
                                    ),
                                    None => (
                                        route.status.max(100),
                                        if route.body.trim().is_empty() {
                                            "{}".to_string()
                                        } else {
                                            route.body.clone()
                                        },
                                    ),
                                };
                                (status, body, route.delay_ms)
                            }
                            None => (
                                404,
                                format!(
                                    "{{\"error\":\"mock route not found\",\"method\":\"{method}\",\"path\":\"{path}\"}}"
                                ),
                                0,
                            ),
                        };
                        if delay > 0 {
                            std::thread::sleep(Duration::from_millis(delay));
                        }
                        let mut response = Response::from_string(body)
                            .with_status_code(StatusCode(status))
                            .with_header(content_type())
                            .with_header(cors_origin())
                            .with_header(cors_headers())
                            .with_header(cors_methods())
                            .with_header(header("X-Mock-Server", "RustAPI Studio"))
                            .with_header(header("X-Mock-Api-Id", &matched_id.to_string()));
                        if let Some(expectation) = expectation {
                            for row in &expectation.headers {
                                if row.enabled && !row.key.trim().is_empty() {
                                    if let Ok(h) = Header::from_bytes(
                                        row.key.trim().as_bytes(),
                                        row.value.as_bytes(),
                                    ) {
                                        response = response.with_header(h);
                                    }
                                }
                            }
                        }
                        if method == "HEAD" {
                            response = Response::from_string("")
                                .with_status_code(StatusCode(status))
                                .with_header(content_type())
                                .with_header(cors_origin());
                        }
                        let _ = request.respond(response);
                        let hit = MockHit {
                            at: chrono::Local::now().format("%H:%M:%S").to_string(),
                            method,
                            path,
                            status,
                        };
                        if let Ok(mut list) = log_thread.lock() {
                            list.insert(0, hit);
                            list.truncate(50);
                        }
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            port: actual_port,
            stop,
            routes,
            log,
            handle: Some(handle),
        })
    }

    /// Start on `preferred`, falling back to any free local port. Opening the
    /// Mock address must work even when another copy already holds the port.
    pub fn start_with_fallback(preferred: u16, routes: Vec<MockRoute>) -> Result<Self, String> {
        match Self::start(preferred, routes.clone()) {
            Ok(server) => Ok(server),
            Err(first) if preferred != 0 => Self::start(0, routes).map_err(|_| first),
            Err(error) => Err(error),
        }
    }

    pub fn update_routes(&self, routes: Vec<MockRoute>) {
        if let Ok(mut guard) = self.routes.lock() {
            *guard = routes;
        }
    }

    pub fn hits(&self) -> Vec<MockHit> {
        self.log.lock().map(|l| l.clone()).unwrap_or_default()
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

fn content_type() -> Header {
    header("Content-Type", "application/json; charset=utf-8")
}

fn cors_origin() -> Header {
    header("Access-Control-Allow-Origin", "*")
}

fn cors_headers() -> Header {
    header("Access-Control-Allow-Headers", "*")
}

fn cors_methods() -> Header {
    header(
        "Access-Control-Allow-Methods",
        "GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS",
    )
}

fn path_matches(pattern: &str, actual: &str) -> bool {
    let mut p = pattern.trim_end_matches('/').split('/');
    let mut a = actual.trim_end_matches('/').split('/');
    loop {
        match (p.next(), a.next()) {
            (None, None) => return true,
            (Some(part), Some(seg)) => {
                if part.starts_with('{') && part.ends_with('}') {
                    if seg.is_empty() {
                        return false;
                    }
                } else if part != seg {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

/// Strip the prefixes gateways commonly add, so `/api/v1/users` and `/users`
/// reach the same interface.
fn normalize_path(path: &str) -> String {
    let mut path = path.trim_end_matches('/').to_string();
    if path.is_empty() {
        return "/".to_string();
    }
    for prefix in ["/api/v1", "/api/v2", "/api", "/v1", "/v2"] {
        if let Some(rest) = path.strip_prefix(prefix) {
            if rest.is_empty() {
                return "/".to_string();
            }
            if rest.starts_with('/') {
                path = rest.to_string();
                break;
            }
        }
    }
    path
}

/// How well a route answers a request. Higher wins. The method is tried
/// first, but a path match with another method still answers: the Mock
/// address belongs to the interface, not to one HTTP verb, and a person who
/// opens the link expects the saved example even if the method was edited.
fn route_score(route: &MockRoute, method: &str, actual: &str) -> Option<i32> {
    let same_method = route.method.eq_ignore_ascii_case(method);
    let bonus = i32::from(route.saved_rank) * 5;
    let id_path = format!("/mock/{}", route.api_id);
    if actual == id_path || actual == format!("{id_path}/") {
        return Some(120 + bonus);
    }
    // Apifox-style `/m1/<module-id>/<path>`: when the id matches this
    // route's module, the remainder is the interface path and wins over any
    // path-only guess. Two modules can therefore hold the same path.
    if let Some(rest) = strip_module_prefix(actual) {
        if rest.0 == route.mock_id {
            let path = route.path.trim_end_matches('/');
            let target = if rest.1.is_empty() {
                "/".to_string()
            } else {
                format!("/{}", rest.1)
            };
            let target = target.trim_end_matches('/');
            if path == target || path_matches(&route.path, target) {
                return Some(bonus + 130 + if same_method { 4 } else { 0 });
            }
        }
    }
    let path = route.path.trim_end_matches('/');
    let actual_trimmed = actual.trim_end_matches('/');
    if path == actual_trimmed {
        return Some(bonus + if same_method { 100 } else { 92 });
    }
    if path_matches(&route.path, actual) {
        return Some(bonus + if same_method { 96 } else { 88 });
    }
    // A gateway/project prefix before the real path, or a request with a
    // prefix the route lacks.
    if !path.is_empty() && actual_trimmed.len() > path.len() && actual_trimmed.ends_with(path) {
        return Some(bonus + if same_method { 74 } else { 66 });
    }
    if normalize_path(actual_trimmed) == normalize_path(path) {
        return Some(bonus + if same_method { 80 } else { 70 });
    }
    None
}

/// Split `/m1/<module-id>/<rest>` into its id and remaining path. The id
/// itself may contain dashes but never a slash.
fn strip_module_prefix(actual: &str) -> Option<(&str, &str)> {
    let rest = actual.strip_prefix("/m1/")?;
    match rest.split_once('/') {
        Some((id, tail)) if !id.is_empty() => Some((id, tail)),
        None if !rest.is_empty() => Some((rest, "/")),
        _ => None,
    }
}

/// Everything a Mock condition can read from one request.
fn conditions_match(
    conditions: &[MockCondition],
    query: &str,
    headers: &[(String, String)],
    path: &str,
    route_path: &str,
    body: &str,
) -> bool {
    conditions.iter().all(|condition| {
        let Some(actual) = condition_value(condition, query, headers, path, route_path, body)
        else {
            return matches!(condition.comparator.as_str(), "不存在");
        };
        match condition.comparator.as_str() {
            "不等于" => actual != condition.value,
            "包含" => actual.contains(&condition.value),
            "存在" => !actual.is_empty(),
            "不存在" => false,
            // 等于, and a lenient fallback for an unknown comparator.
            _ => actual == condition.value,
        }
    })
}

fn condition_value(
    condition: &MockCondition,
    query: &str,
    headers: &[(String, String)],
    path: &str,
    route_path: &str,
    body: &str,
) -> Option<String> {
    let key = condition.key.trim();
    if key.is_empty() {
        return Some(String::new());
    }
    match condition.location.as_str() {
        "Header" | "Headers" => headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.clone()),
        "Path" => {
            let pattern: Vec<&str> = route_path
                .trim_matches('/')
                .split('/')
                .filter(|part| !part.is_empty())
                .collect();
            let all: Vec<&str> = path
                .trim_matches('/')
                .split('/')
                .filter(|part| !part.is_empty())
                .collect();
            // The request may carry a `/m1/<id>` prefix; compare from the
            // end so the interface path lines up with its template.
            let start = all.len().saturating_sub(pattern.len());
            let actual = &all[start..];
            let index = pattern
                .iter()
                .position(|part| part.trim_matches(|c| c == '{' || c == '}') == key)?;
            actual.get(index).map(|value| value.to_string())
        }
        "Body" => {
            let value: serde_json::Value = serde_json::from_str(body).ok()?;
            json_path(&value, key).map(|v| match v {
                serde_json::Value::String(text) => text.clone(),
                other => other.to_string(),
            })
        }
        // Query is the default.
        _ => url::form_urlencoded::parse(query.as_bytes())
            .find(|(name, _)| name.as_ref() == key)
            .map(|(_, value)| value.into_owned()),
    }
}

fn json_path(value: &serde_json::Value, key: &str) -> Option<serde_json::Value> {
    let mut current = value;
    for part in key.split('.') {
        current = match current {
            serde_json::Value::Object(map) => map.get(part)?,
            serde_json::Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current.clone())
}

/// Build the mock route table from every interface whose Mock switch is on.
/// New interfaces start with it on, so the link works as soon as it is opened.
pub fn routes_from_workspace(ws: &Workspace) -> Vec<MockRoute> {
    ws.apis
        .iter()
        .filter(|a| a.mock_enabled)
        .map(|a| MockRoute {
            api_id: a.id,
            mock_id: ws.api_mock_id(a),
            name: a.name.clone(),
            method: a.method.to_ascii_uppercase(),
            path: api_path(&a.url),
            status: a.mock_status.max(100),
            body: example_body(a),
            delay_ms: a.mock_delay_ms,
            expectations: a
                .mock_expectations
                .iter()
                .filter(|e| e.enabled)
                .cloned()
                .collect(),
            saved_rank: saved_rank(a),
        })
        .collect()
}

fn saved_rank(api: &ApiDef) -> u8 {
    if !api.mock_body.trim().is_empty() {
        3
    } else if !api.response_example.trim().is_empty() {
        2
    } else if api
        .last_response
        .as_ref()
        .map(|r| !r.body.trim().is_empty())
        .unwrap_or(false)
    {
        1
    } else {
        0
    }
}

/// What a Mock request returns: the saved Mock body, the documented example,
/// the last real response, or generated sample data, in that order.
pub fn example_body(api: &ApiDef) -> String {
    for candidate in [
        &api.mock_body,
        &api.response_example,
        &api.last_response
            .as_ref()
            .map(|r| &r.body)
            .unwrap_or(&String::new()),
    ] {
        if !candidate.trim().is_empty() {
            return format_json(candidate);
        }
    }
    generated_body(api)
}

/// A fresh sample generated from the interface's documented responses, its
/// example body or its last response, rather than from the body the person
/// may already have typed. This is what 自动生成 puts in the editor.
pub fn generated_example(api: &ApiDef) -> String {
    for response in &api.responses {
        let example = response
            .examples
            .get(response.selected_example)
            .or_else(|| response.examples.first());
        if let Some(example) = example {
            if !example.body.trim().is_empty() {
                return format_json(&example.body);
            }
        }
    }
    if !api.response_example.trim().is_empty() {
        return format_json(&api.response_example);
    }
    if let Some(response) = &api.last_response {
        if !response.body.trim().is_empty() {
            return format_json(&response.body);
        }
    }
    generated_body(api)
}

/// Pretty-print JSON with two-space indentation; leave text that is not JSON
/// exactly as it is, so form / raw bodies still work.
pub fn format_json(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(value) => serde_json::to_string_pretty(&value).unwrap_or_else(|_| text.to_string()),
        Err(_) => text.to_string(),
    }
}

fn generated_body(api: &ApiDef) -> String {
    let path = api_path(&api.url).to_ascii_lowercase();
    let name = api.name.to_ascii_lowercase();
    let method = api.method.to_ascii_uppercase();
    let kind = entity_kind(&name, &path);
    if method == "DELETE" {
        return pretty(json!({
            "code": 0,
            "message": "deleted",
            "id": 1
        }));
    }
    if method == "POST" || method == "PUT" || method == "PATCH" {
        let mut object = match entity(kind, 1) {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        for key in request_body_keys(api) {
            object.insert(key.clone(), sample_value(&key));
        }
        object.insert("id".to_string(), json!(1));
        return pretty(Value::Object(object));
    }
    if is_list(&path, &name) {
        return pretty(json!([entity(kind, 1), entity(kind, 2)]));
    }
    pretty(entity(kind, 1))
}

fn pretty(value: Value) -> String {
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
}

fn is_list(path: &str, name: &str) -> bool {
    !path.contains('{')
        && !name.contains("详情")
        && !name.contains("detail")
        && (name.contains("列表")
            || name.contains("list")
            || name.ends_with('s')
            || path.ends_with('s'))
}

fn entity_kind(name: &str, path: &str) -> &'static str {
    let text = format!("{name} {path}");
    if text.contains("用户") || text.contains("user") || text.contains("member") {
        "user"
    } else if text.contains("订单") || text.contains("order") {
        "order"
    } else if text.contains("文章") || text.contains("post") || text.contains("article") {
        "post"
    } else if text.contains("商品") || text.contains("product") || text.contains("item") {
        "product"
    } else if text.contains("评论") || text.contains("comment") {
        "comment"
    } else {
        "generic"
    }
}

fn entity(kind: &str, index: u64) -> Value {
    let suffix = if index == 1 { "示例" } else { "样例" };
    match kind {
        "user" => json!({
            "id": index,
            "name": format!("用户{suffix}{index}"),
            "username": format!("user{index}"),
            "email": format!("user{index}@example.com"),
            "phone": "13800000000",
            "website": "https://example.com",
            "avatar": "https://example.com/avatar.png",
            "status": "active"
        }),
        "order" => json!({
            "id": index,
            "orderNo": format!("ORD2025010{index}"),
            "status": "created",
            "amount": 198.00,
            "currency": "CNY",
            "createdAt": "2025-01-01T10:00:00Z"
        }),
        "post" => json!({
            "id": index,
            "userId": 1,
            "title": format!("示例文章标题 {index}"),
            "body": "这是一段用于联调的示例正文。",
            "author": "RustAPI",
            "createdAt": "2025-01-01T10:00:00Z"
        }),
        "product" => json!({
            "id": index,
            "name": format!("示例商品 {index}"),
            "price": 99.00,
            "stock": 100,
            "status": "on_sale"
        }),
        "comment" => json!({
            "id": index,
            "postId": 1,
            "name": format!("访客 {index}"),
            "email": format!("guest{index}@example.com"),
            "body": "这是一条示例评论。"
        }),
        _ => json!({
            "id": index,
            "name": format!("示例数据 {index}"),
            "status": "active",
            "createdAt": "2025-01-01T10:00:00Z"
        }),
    }
}

fn request_body_keys(api: &ApiDef) -> Vec<String> {
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&api.body) else {
        return Vec::new();
    };
    map.keys().take(8).cloned().collect()
}

fn sample_value(key: &str) -> Value {
    let key = key.to_ascii_lowercase();
    if key == "id" || key.ends_with("id") {
        json!(1)
    } else if key.contains("email") {
        json!("user@example.com")
    } else if key.contains("phone") || key.contains("mobile") {
        json!("13800000000")
    } else if key.contains("url") || key.contains("avatar") || key.contains("image") {
        json!("https://example.com/image.png")
    } else if key.contains("price") || key.contains("amount") || key.contains("total") {
        json!(99.00)
    } else if key.contains("count") || key.contains("page") || key.contains("stock") {
        json!(1)
    } else if key.contains("status") {
        json!("active")
    } else if key.contains("time") || key.contains("date") || key.contains("at") {
        json!("2025-01-01T10:00:00Z")
    } else if key.contains("currency") {
        json!("CNY")
    } else {
        json!("示例值")
    }
}

/// Extract the path portion of a possibly-templated API URL.
pub fn api_path(url: &str) -> String {
    let url = url.trim();
    let without_scheme = if let Some(pos) = url.find("://") {
        &url[pos + 3..]
    } else {
        url
    };
    let path = if let Some(pos) = without_scheme.find('/') {
        &without_scheme[pos..]
    } else {
        "/"
    };
    let path = path.split('?').next().unwrap_or("/");
    let path = path.split('#').next().unwrap_or("/");
    if path.is_empty() {
        "/".to_string()
    } else if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    }
}

/// The address shown in the Mock tab and copied to the clipboard. Each
/// module has its own Stable id, so the `/m1/` segment differs between
/// modules exactly like the original's.
pub fn mock_url(port: u16, api: &ApiDef, module_mock_id: &str) -> String {
    let path = api_path(&api.url);
    if module_mock_id.trim().is_empty() {
        format!("http://127.0.0.1:{port}{path}")
    } else {
        format!("http://127.0.0.1:{port}/m1/{}{path}", module_mock_id.trim())
    }
}

/// The stable id address, handy when two interfaces share a path.
pub fn mock_url_by_id(port: u16, api_id: u64) -> String {
    format!("http://127.0.0.1:{}/mock/{}", port, api_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ApiDef, BodyMode, ResponseData};

    fn api() -> ApiDef {
        let mut api = ApiDef::empty(7, 1, "查询用户列表");
        api.method = "GET".to_string();
        api.url = "{{baseUrl}}/users".to_string();
        api
    }

    #[test]
    fn matches_templated_paths() {
        assert!(path_matches("/users/{id}", "/users/42"));
        assert!(!path_matches("/users/{id}", "/users"));
        assert!(path_matches("/users", "/users/"));
        assert!(!path_matches("/users", "/posts"));
    }

    #[test]
    fn serves_mock_responses_by_path_and_id() {
        let server = MockServer::start(
            0,
            vec![MockRoute {
                api_id: 7,
                mock_id: String::new(),
                name: "用户详情".to_string(),
                method: "GET".to_string(),
                path: "/users/{id}".to_string(),
                status: 201,
                body: "{\"ok\":true}".to_string(),
                delay_ms: 0,
                expectations: Vec::new(),
                saved_rank: 3,
            }],
        )
        .unwrap();
        let base = server.base_url();
        let resp = reqwest::blocking::get(format!("{base}/users/7")).unwrap();
        assert_eq!(resp.status().as_u16(), 201);
        assert!(resp.text().unwrap().contains("\"ok\":true"));
        let resp = reqwest::blocking::get(format!("{base}/mock/7")).unwrap();
        assert_eq!(resp.status().as_u16(), 201);
        assert!(resp.text().unwrap().contains("\"ok\":true"));
        assert_eq!(server.hits().len(), 2);
        drop(server);
        assert!(reqwest::blocking::get(format!("{base}/users/7")).is_err());
    }

    #[test]
    fn generates_data_when_nothing_is_saved() {
        let mut api = api();
        api.response_example.clear();
        api.mock_body.clear();
        let body = example_body(&api);
        assert!(body.contains("\"id\""));
        assert!(body.contains("用户"));
        assert!(serde_json::from_str::<Value>(&body).is_ok());

        api.method = "POST".to_string();
        api.body_mode = BodyMode::Json;
        api.body = "{\"name\":\"Ada\",\"email\":\"a@b.c\"}".to_string();
        let body = example_body(&api);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["id"], 1);
        assert_eq!(value["email"], "user@example.com");
    }

    #[test]
    fn json_examples_are_pretty_printed() {
        let mut api = api();
        api.mock_body = r#"{"a":1,"b":[2,3]}"#.to_string();
        let body = example_body(&api);
        assert_eq!(body, "{\n  \"a\": 1,\n  \"b\": [\n    2,\n    3\n  ]\n}");
        assert_eq!(format_json("plain text"), "plain text");
        assert_eq!(format_json(""), "");
    }

    #[test]
    fn generated_example_ignores_the_saved_mock_body() {
        let mut api = api();
        api.mock_body = r#"{"saved":true}"#.to_string();
        api.response_example = r#"{"doc":{"x":1}}"#.to_string();
        let generated = generated_example(&api);
        assert!(generated.contains("\"doc\""));
        assert!(!generated.contains("saved"));
        assert!(generated.lines().count() > 1);
    }

    #[test]
    fn saved_examples_win() {
        let mut api = api();
        api.mock_body = "{\"saved\":true}".to_string();
        api.response_example = "{\"doc\":true}".to_string();
        api.last_response = Some(ResponseData {
            body: "{\"last\":true}".to_string(),
            ..Default::default()
        });
        assert!(example_body(&api).contains("saved"));
        api.mock_body.clear();
        assert!(example_body(&api).contains("doc"));
        api.response_example.clear();
        assert!(example_body(&api).contains("last"));
    }

    #[test]
    fn extracts_api_paths() {
        assert_eq!(api_path("{{baseUrl}}/users"), "/users");
        assert_eq!(api_path("https://api.test/users/1?x=1"), "/users/1");
        assert_eq!(api_path("{{baseUrl}}"), "/");
    }

    #[test]
    fn workspace_links_return_generated_json() {
        let ws = crate::seed::demo_workspace();
        let generated = ws
            .apis
            .iter()
            .find(|a| a.mock_body.is_empty())
            .expect("demo has an interface without a saved mock body")
            .clone();
        let routes = routes_from_workspace(&ws);
        let server = MockServer::start(0, routes).unwrap();
        let base = server.base_url();

        let resp = reqwest::blocking::get(format!("{base}/users")).unwrap();
        assert_eq!(resp.status().as_u16(), 200);
        assert!(resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .contains("json"));

        let resp = reqwest::blocking::Client::new()
            .request(
                reqwest::Method::from_bytes(generated.method.as_bytes()).unwrap(),
                format!("{base}/mock/{}", generated.id),
            )
            .send()
            .unwrap();
        assert_eq!(resp.status().as_u16(), generated.mock_status.max(100));
        let value: Value = resp.json().unwrap();
        assert!(value.is_object() || value.is_array());
        assert!(server.hits().len() >= 2);
    }

    #[test]
    fn path_prefixes_and_method_fallbacks_still_serve() {
        let route = MockRoute {
            api_id: 7,
            mock_id: "111-222-333".to_string(),
            name: "用户列表".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/users".to_string(),
            status: 200,
            body: "[{\"id\":1}]".to_string(),
            delay_ms: 0,
            expectations: Vec::new(),
            saved_rank: 3,
        };
        assert!(route_score(&route, "GET", "/users").is_some());
        assert!(route_score(&route, "GET", "/api/users").is_some());
        assert!(route_score(&route, "POST", "/m1/123-456/api/v1/users").is_some());
        assert!(route_score(&route, "GET", "/orders").is_none());
    }

    #[test]
    fn mock_urls_carry_each_modules_own_id() {
        let mut ws = crate::seed::demo_workspace();
        ws.migrate();
        let mut module_ids = std::collections::HashSet::new();
        for api in &ws.apis {
            let module_id = ws.api_mock_id(api);
            assert!(!module_id.trim().is_empty());
            assert!(
                mock_url(3666, api, &module_id)
                    .starts_with(&format!("http://127.0.0.1:3666/m1/{module_id}/")),
                "the Mock URL of {} must use its module's id",
                api.name
            );
            module_ids.insert(module_id);
        }
        assert!(
            module_ids.len() >= 2,
            "demo interfaces span several modules with distinct ids"
        );
    }

    #[test]
    fn mock_urls_are_clickable_addresses() {
        let api = api();
        assert_eq!(
            mock_url(3666, &api, "7573896-7311617-8920703"),
            "http://127.0.0.1:3666/m1/7573896-7311617-8920703/users"
        );
        assert_eq!(mock_url(3666, &api, ""), "http://127.0.0.1:3666/users");
        assert_eq!(mock_url_by_id(3666, 7), "http://127.0.0.1:3666/mock/7");
    }
}

#[cfg(test)]
mod expectation_tests {
    use super::*;
    use crate::model::{ApiDef, MockCondition, MockExpectation};

    fn route(api_id: u64, mock_id: &str, body: &str) -> MockRoute {
        MockRoute {
            api_id,
            mock_id: mock_id.to_string(),
            name: "用户列表".to_string(),
            method: "GET".to_string(),
            path: "/users".to_string(),
            status: 200,
            body: body.to_string(),
            delay_ms: 0,
            expectations: Vec::new(),
            saved_rank: 3,
        }
    }

    #[test]
    fn module_ids_disambiguate_identical_paths() {
        let first = route(1, "111-222-333", "{\"module\":1}");
        let second = route(2, "444-555-666", "{\"module\":2}");
        let server = MockServer::start(0, vec![first, second]).unwrap();
        let base = server.base_url();
        let body = reqwest::blocking::get(format!("{base}/m1/111-222-333/users"))
            .unwrap()
            .text()
            .unwrap();
        assert!(body.contains("\"module\":1"), "{body}");
        let body = reqwest::blocking::get(format!("{base}/m1/444-555-666/users"))
            .unwrap()
            .text()
            .unwrap();
        assert!(body.contains("\"module\":2"), "{body}");
        let hit = server
            .hits()
            .into_iter()
            .find(|h| h.path.contains("111-222-333"))
            .unwrap();
        assert_eq!(hit.path, "/m1/111-222-333/users");
        assert_eq!(server.hits().len(), 2);
    }

    #[test]
    fn conditions_pick_the_matching_expectation() {
        let mut only_ten = MockExpectation::empty(11);
        only_ten.name = "limit=10".to_string();
        only_ten.body = "{\"tier\":\"ten\"}".to_string();
        only_ten.status = 202;
        only_ten.conditions = vec![MockCondition {
            location: "Query".to_string(),
            key: "limit".to_string(),
            comparator: "等于".to_string(),
            value: "10".to_string(),
        }];
        let mut with_header = MockExpectation::empty(12);
        with_header.name = "header".to_string();
        with_header.body = "{\"tier\":\"header\"}".to_string();
        with_header.conditions = vec![MockCondition {
            location: "Header".to_string(),
            key: "X-Tier".to_string(),
            comparator: "等于".to_string(),
            value: "gold".to_string(),
        }];
        let mut route = route(7, "111-222-333", "{\"tier\":\"default\"}");
        route.expectations = vec![only_ten, with_header];
        let server = MockServer::start(0, vec![route]).unwrap();
        let base = server.base_url();
        let resp = reqwest::blocking::get(format!("{base}/users?limit=10")).unwrap();
        assert_eq!(resp.status().as_u16(), 202);
        assert!(resp.text().unwrap().contains("\"ten\""));
        let resp = reqwest::blocking::Client::new()
            .get(format!("{base}/users"))
            .header("X-Tier", "gold")
            .send()
            .unwrap();
        assert!(resp.text().unwrap().contains("\"header\""));
        let body = reqwest::blocking::get(format!("{base}/users?limit=1"))
            .unwrap()
            .text()
            .unwrap();
        assert!(body.contains("\"default\""));
        let _ = ApiDef::empty(1, 1, "unused");
    }
}

#[cfg(test)]
mod fallback_tests {
    use super::*;

    #[test]
    fn serves_saved_body_when_the_request_verb_differs() {
        let server = MockServer::start(
            0,
            vec![MockRoute {
                api_id: 8,
                mock_id: "111-222-333".to_string(),
                name: "获取用户列表".to_string(),
                method: "POST".to_string(),
                path: "/users".to_string(),
                status: 200,
                body: "[{\"id\":1,\"name\":\"Leanne Graham\",\"username\":\"Bret\"}]".to_string(),
                delay_ms: 0,
                expectations: Vec::new(),
                saved_rank: 3,
            }],
        )
        .unwrap();
        let response = reqwest::blocking::get(format!("{}/users", server.base_url())).unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert!(response.text().unwrap().contains("Leanne Graham"));
        let response =
            reqwest::blocking::get(format!("{}/m1/123-456/api/users", server.base_url())).unwrap();
        assert_eq!(response.status().as_u16(), 200);
        drop(server);
    }
}
