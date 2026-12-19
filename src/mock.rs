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

use serde::Serialize;
use serde_json::{json, Map, Value};
use tiny_http::{Header, Response, Server, StatusCode};

use crate::model::{ApiDef, MockCondition, MockExpectation, Workspace};

/// The original's local Mock default port: `M = Number("4523")` in
/// `dist/renderer/index.0bd97205c9f6a349.js`, module 169508 at byte 143,534.
/// It is only the first choice: `MockServer::start_with_fallback` moves to a
/// free port when another program (the original Apifox included) already
/// holds it.
pub const DEFAULT_PORT: u16 = 4523;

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
    /// Every documented response, in the interface's own order. The first one
    /// is the default; the others are selected with `?apifoxResponseId=<code>`
    /// exactly like the original Mock table does.
    pub responses: Vec<MockResponse>,
    pub delay_ms: u64,
    /// Conditional responses configured on the Mock tab. The first enabled
    /// expectation whose conditions all match wins over the default body.
    pub expectations: Vec<MockExpectation>,
    /// 3 = saved Mock body, 2 = documented example, 1 = last real response,
    /// 0 = generated sample data. Higher ranks win ties on the same path.
    pub saved_rank: u8,
}

/// One documented response as the Mock server serves it.
#[derive(Clone, Debug)]
pub struct MockResponse {
    pub status: u16,
    pub body: String,
    pub headers: Vec<(String, String)>,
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
                        let selected = query_value(&query, "apifoxResponseId")
                            .and_then(|value| value.parse::<u16>().ok())
                            .and_then(|code| {
                                matched.and_then(|route| {
                                    route.responses.iter().find(|r| r.status == code)
                                })
                            });
                        let selected_headers = selected
                            .map(|response| response.headers.clone())
                            .unwrap_or_default();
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
                                    None => match selected {
                                        Some(response) => (
                                            response.status.max(100),
                                            if response.body.trim().is_empty() {
                                                "{}".to_string()
                                            } else {
                                                response.body.clone()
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
                                    },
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
                        for (name, value) in &selected_headers {
                            if let Ok(h) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
                                response = response.with_header(h);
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

/// One query parameter's value, without decoding `%XX` (the status selector
/// and identity fields are plain digits or slugs). The first occurrence wins,
/// as the original's query handling does.
fn query_value(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then(|| value.to_string())
    })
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
    // The id-mode address is `/m2/<module-id>/<api-id>`: the interface is
    // chosen by its id, not by its path. The original calls this base
    // `idMode` (`index.0bd97205c9f6a349.js` @ 603,111).
    if let Some((module, id)) = strip_id_mode_prefix(actual) {
        if id == route.api_id.to_string() {
            let module_bonus = if module == route.mock_id { 6 } else { 0 };
            return Some(bonus + 130 + module_bonus + if same_method { 4 } else { 0 });
        }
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

/// Split `/m2/<module-id>/<api-id>` into its module id and interface id.
fn strip_id_mode_prefix(actual: &str) -> Option<(&str, &str)> {
    let rest = actual.strip_prefix("/m2/")?.trim_end_matches('/');
    match rest.rsplit_once('/') {
        Some((module, id)) if !id.is_empty() => Some((module, id)),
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
        .map(|a| {
            let responses = a
                .responses
                .iter()
                .map(|response| {
                    let documented = response.selected_body().trim();
                    let body = if documented.is_empty() {
                        generated_response_body(
                            response.status,
                            &response.description,
                            &response.name,
                        )
                    } else {
                        format_json(documented)
                    };
                    let headers = response
                        .headers
                        .iter()
                        .filter(|header| !header.example.trim().is_empty())
                        .map(|header| (header.name.clone(), header.example.clone()))
                        .collect();
                    MockResponse {
                        status: response.status,
                        body,
                        headers,
                    }
                })
                .collect();
            MockRoute {
                api_id: a.id,
                mock_id: ws.api_mock_id(a),
                name: a.name.clone(),
                method: a.method.to_ascii_uppercase(),
                path: api_path(&a.url),
                status: a.mock_status.max(100),
                body: example_body(a),
                responses,
                delay_ms: a.mock_delay_ms,
                expectations: a
                    .mock_expectations
                    .iter()
                    .filter(|e| e.enabled)
                    .cloned()
                    .collect(),
                saved_rank: saved_rank(a),
            }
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

/// A readable example for a status the document only described, matching the
/// behaviour the docs page uses: error statuses get `{"error": {...}}`, a code
/// in the description such as "Locked (SESSION_BUSY)" is kept, and a success
/// status gets `{"status": n, "message": ...}`.
pub fn generated_response_body(status: u16, description: &str, name: &str) -> String {
    let line = description.split(['。', '\n']).next().unwrap_or("").trim();
    let message = if line.is_empty() {
        if name.trim().is_empty() {
            "Response".to_string()
        } else {
            name.trim().to_string()
        }
    } else {
        line.to_string()
    };
    let code = description
        .split(['(', '（'])
        .nth(1)
        .map(|inside| {
            inside
                .trim_start_matches("e.g. ")
                .trim_start_matches("例如 ")
                .trim_end_matches([')', '）'])
                .trim()
                .to_string()
        })
        .filter(|token| {
            !token.is_empty()
                && token
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        })
        .unwrap_or_else(|| format!("HTTP_{status}"));
    let value = if status >= 400 {
        json!({
            "error": {
                "code": code,
                "message": message,
            }
        })
    } else {
        json!({
            "status": status,
            "message": message,
        })
    };
    serde_json::to_string_pretty(&value).unwrap_or_default()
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
///
/// The docs response body uses this width (`JSON.stringify(..., null, 2)` in
/// module 17951), but the example dialog does not: the original saves with
/// four spaces there (see [`format_json_indented`]).
pub fn format_json(text: &str) -> String {
    format_json_indented(text, 2)
}

/// Pretty-print JSON with an explicit indent width. The original example
/// dialog does `JSON.stringify(JSON.parse(data), null, 4)` on save
/// (75562.4355bffa.async.js at byte 60,991) and the same four spaces when it
/// auto-generates a body from the schema (byte 60,370). Non-JSON text is left
/// untouched, matching the `try/catch` around the parse.
pub fn format_json_indented(text: &str, indent: usize) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(value) => {
            let pad = vec![b' '; indent];
            let formatter = serde_json::ser::PrettyFormatter::with_indent(&pad);
            let mut out = Vec::new();
            let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
            match value.serialize(&mut serializer) {
                Ok(()) => String::from_utf8(out).unwrap_or_else(|_| text.to_string()),
                Err(_) => text.to_string(),
            }
        }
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

/// Whether another interface in `apis` uses the same method and path. The
/// original calls this `hasPathConflict`; its Mock URL then carries
/// `apifoxApiId=<id>` so the server can tell the two apart
/// (`dist/renderer/79800.a2ab59eb.async.js`, module 502594 at byte 44,035,
/// function `d` at byte 44,290: `hasPathConflict && identityPattern.type === "methodAndPath"`
/// adds `${A3}ApiId`, i.e. `apifoxApiId`).
pub fn path_conflict(apis: &[ApiDef], api: &ApiDef) -> bool {
    let method = api.method.trim();
    let path = api_path(&api.url);
    apis.iter().any(|other| {
        other.id != api.id
            && other.method.trim().eq_ignore_ascii_case(method)
            && api_path(&other.url) == path
    })
}

/// Whether an enabled Mock expectation is a catch-all: it has no condition
/// rows, or every row's key is blank. The original's Mock table builder sets
/// `t = true` for such an expectation and then skips the first default
/// response row (`else if (!t || 0 !== l)`), because the catch-all expectation
/// always answers before that response. See module 450620 in
/// `79800.a2ab59eb.async.js` at bytes 6,448 and 6,910.
pub fn has_catch_all_expectation(expectations: &[MockExpectation]) -> bool {
    expectations.iter().any(|expectation| {
        expectation.enabled
            && (expectation.conditions.is_empty()
                || expectation
                    .conditions
                    .iter()
                    .all(|condition| condition.key.trim().is_empty()))
    })
}

/// Whether the Mock table lists the response at `index`. With a catch-all
/// expectation the original omits the first (`index == 0`) default response,
/// and every later response keeps its `apifoxResponseId` selector.
pub fn mock_row_is_listed(index: usize, catch_all: bool) -> bool {
    !(catch_all && index == 0)
}

/// Split an interface URL into its path (as written, so a relative path is
/// still relative) and its query string. `{{baseUrl}}/users/{id}?a=1` gives
/// (`/users/{id}`, `a=1`).
fn split_api_url(url: &str) -> (String, String) {
    let url = url.trim();
    let without_scheme = if let Some(pos) = url.find("://") {
        &url[pos + 3..]
    } else {
        url
    };
    let without_fragment = without_scheme.split('#').next().unwrap_or("");
    let (before_query, query) = match without_fragment.split_once('?') {
        Some((path, query)) => (path, query),
        None => (without_fragment, ""),
    };
    let path = if let Some(pos) = before_query.find('/') {
        &before_query[pos..]
    } else {
        before_query
    };
    (path.to_string(), query.to_string())
}

/// Replace every `{name}` left in a path with `1`, the original's
/// `p.replace(/\{[^{}]+\}/g, "1")` in module 502594 function `d` at byte
/// 44,035. This is what makes a templated Mock address openable at all.
fn replace_path_templates(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(start) = rest.find('{') {
        let Some(close) = rest[start..].find('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push('1');
        rest = &rest[start + close + 1..];
    }
    out.push_str(rest);
    out
}

/// The Mock base URL and the API's own query, kept apart so the caller can
/// put `apifoxApiId` first and `apifoxResponseId` last. A path that starts
/// with `/` uses the path-mode base (`${pathModeBase}${path}`); any other
/// path uses the id-mode base (`${idModeBase}/${api.id}`), exactly the branch
/// in module 502594 function `d` at byte 44,035.
fn split_mock_url(port: u16, api: &ApiDef, module_mock_id: &str) -> (String, String) {
    let (raw_path, query) = split_api_url(&api.url);
    let module = module_mock_id.trim();
    let host = format!("http://127.0.0.1:{port}");
    // The original's two bases are
    // `http://127.0.0.1:{port}/m1/{projectId}-{version}-{service}` and
    // `http://127.0.0.1:{port}/m2/{projectId}-{version}-{service}`
    // (`index.0bd97205c9f6a349.js` module 169508 `S` @ 602,982 / `T` @
    // 603,111). A path that starts with `/` appends the path to the m1 base;
    // any other path uses the m2 base plus the interface id. The earlier
    // rebuild invented `/idMode/{id}` for the second case.
    let base = if raw_path.starts_with('/') {
        let prefix = if module.is_empty() {
            host
        } else {
            format!("{host}/m1/{module}")
        };
        format!("{prefix}{}", replace_path_templates(&raw_path))
    } else if module.is_empty() {
        format!("{host}/m2/{}", api.id)
    } else {
        format!("{host}/m2/{module}/{}", api.id)
    };
    (base, query)
}

fn join_url(base: String, parts: &[String]) -> String {
    if parts.is_empty() {
        base
    } else {
        format!("{base}?{}", parts.join("&"))
    }
}

/// The address shown in the Mock tab and copied to the clipboard. Each
/// module has its own Stable id, so the `/m1/` segment differs between
/// modules exactly like the original's. Path templates become `1` and the
/// interface's own query string is kept; see §2.6 of MECHANICS.md.
pub fn mock_url(port: u16, api: &ApiDef, module_mock_id: &str) -> String {
    let (base, query) = split_mock_url(port, api, module_mock_id);
    let mut parts = Vec::new();
    if !query.is_empty() {
        parts.push(query);
    }
    join_url(base, &parts)
}

/// The default Mock address, with `?apifoxApiId=<id>` when the interface's
/// method+path is shared with another one. `apifoxApiId` is inserted before
/// the API's own query, matching the original's `u = {[m]: e.id, ...u}`.
pub fn mock_url_with_conflict(
    port: u16,
    api: &ApiDef,
    module_mock_id: &str,
    conflict_api_id: Option<u64>,
) -> String {
    let (base, query) = split_mock_url(port, api, module_mock_id);
    let mut parts = Vec::new();
    if let Some(id) = conflict_api_id {
        parts.push(format!("apifoxApiId={id}"));
    }
    if !query.is_empty() {
        parts.push(query);
    }
    join_url(base, &parts)
}

/// The address of one response status. The first documented response is the
/// interface's default and needs no selector; every later one carries
/// `apifoxResponseId=<status>`, the parameter the original Mock table shows.
/// `apifoxApiId` (when the path conflicts) is first, the API's own query is
/// kept in the middle, and the response id is last, because the original
/// takes `apifoxResponseId` out of the query object, stringifies the rest and
/// appends `&apifoxResponseId=...` (module 502594 function `d` at byte
/// 44,035).
pub fn mock_url_for_status(
    port: u16,
    api: &ApiDef,
    module_mock_id: &str,
    conflict_api_id: Option<u64>,
    status: u16,
    index: usize,
) -> String {
    let (base, query) = split_mock_url(port, api, module_mock_id);
    let mut parts = Vec::new();
    if let Some(id) = conflict_api_id {
        parts.push(format!("apifoxApiId={id}"));
    }
    if !query.is_empty() {
        parts.push(query);
    }
    if index != 0 {
        parts.push(format!("apifoxResponseId={status}"));
    }
    join_url(base, &parts)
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
                mock_id: "m".to_string(),
                name: "用户详情".to_string(),
                method: "GET".to_string(),
                path: "/users/{id}".to_string(),
                status: 201,
                body: "{\"ok\":true}".to_string(),
                responses: Vec::new(),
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
        let resp = reqwest::blocking::get(format!("{base}/m2/m/7")).unwrap();
        assert_eq!(resp.status().as_u16(), 201);
        assert!(resp.text().unwrap().contains("\"ok\":true"));
        assert_eq!(server.hits().len(), 2);
        drop(server);
        assert!(reqwest::blocking::get(format!("{base}/users/7")).is_err());
    }

    #[test]
    fn selects_a_documented_status_by_apifox_response_id() {
        let server = MockServer::start(
            0,
            vec![MockRoute {
                api_id: 9,
                mock_id: "111-222-333".to_string(),
                name: "创建会话".to_string(),
                method: "POST".to_string(),
                path: "/v1/responses".to_string(),
                status: 200,
                body: "{\"default\":true}".to_string(),
                responses: vec![
                    MockResponse {
                        status: 200,
                        body: "{\"default\":true}".to_string(),
                        headers: Vec::new(),
                    },
                    MockResponse {
                        status: 423,
                        body: "{\"error\":{\"code\":\"SESSION_BUSY\"}}".to_string(),
                        headers: vec![("Retry-After".to_string(), "1".to_string())],
                    },
                ],
                delay_ms: 0,
                expectations: Vec::new(),
                saved_rank: 3,
            }],
        )
        .unwrap();
        let base = server.base_url();
        let default = reqwest::blocking::get(format!("{base}/v1/responses")).unwrap();
        assert_eq!(default.status().as_u16(), 200);
        assert!(default.text().unwrap().contains("default"));

        let locked =
            reqwest::blocking::get(format!("{base}/v1/responses?apifoxResponseId=423")).unwrap();
        assert_eq!(locked.status().as_u16(), 423);
        assert_eq!(
            locked
                .headers()
                .get("Retry-After")
                .and_then(|value| value.to_str().ok()),
            Some("1")
        );
        assert!(locked.text().unwrap().contains("SESSION_BUSY"));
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
    fn the_example_dialog_reformats_with_four_spaces() {
        // 75562.4355bffa.async.js: JSON.stringify(JSON.parse(data), null, 4)
        // at byte 60,991 (save) and byte 60,370 (auto-generate).
        assert_eq!(
            format_json_indented(r#"{"a":1,"b":[2,3]}"#, 4),
            "{\n    \"a\": 1,\n    \"b\": [\n        2,\n        3\n    ]\n}"
        );
        assert_eq!(format_json_indented("not json", 4), "not json");
        assert_eq!(format_json_indented("", 4), "");
        // The docs body keeps its two-space width.
        assert_eq!(format_json_indented(r#"{"a":1}"#, 2), "{\n  \"a\": 1\n}");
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
                format!(
                    "{base}/m2/{}/{}",
                    ws.api_mock_id(&generated),
                    generated.id
                ),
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
            responses: Vec::new(),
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
        assert_eq!(
            mock_url_for_status(3666, &api, "7573896-7311617-8920703", None, 200, 0),
            "http://127.0.0.1:3666/m1/7573896-7311617-8920703/users"
        );
        assert_eq!(
            mock_url_for_status(3666, &api, "7573896-7311617-8920703", None, 423, 5),
            "http://127.0.0.1:3666/m1/7573896-7311617-8920703/users?apifoxResponseId=423"
        );
    }

    #[test]
    fn mock_urls_fill_path_templates_and_keep_the_api_query() {
        let mut api = api();
        api.url = "{{baseUrl}}/users/{id}?verbose=true&lang=zh".to_string();
        let module = "7573896-7311617-8920703";
        assert_eq!(
            mock_url(3666, &api, module),
            format!("http://127.0.0.1:3666/m1/{module}/users/1?verbose=true&lang=zh")
        );
        assert_eq!(
            mock_url_for_status(3666, &api, module, None, 423, 1),
            format!(
                "http://127.0.0.1:3666/m1/{module}/users/1?verbose=true&lang=zh&apifoxResponseId=423"
            )
        );
    }

    #[test]
    fn mock_url_puts_apifox_api_id_first_and_the_response_id_last() {
        let mut api = api();
        api.url = "{{baseUrl}}/users/{id}?verbose=true".to_string();
        assert_eq!(
            mock_url_for_status(3666, &api, "m", Some(7), 409, 3),
            "http://127.0.0.1:3666/m1/m/users/1?apifoxApiId=7&verbose=true&apifoxResponseId=409"
        );
    }

    #[test]
    fn an_unconditional_expectation_hides_the_first_default_response() {
        let mut catch_all = MockExpectation::empty(1);
        // `MockExpectation::empty` starts with one blank condition row. The
        // original checks `0 !== conditions.length`; a blank row has the same
        // effect (the Mock server ignores a condition with an empty key), so
        // the rebuild treats it as no condition too.
        assert!(has_catch_all_expectation(&[catch_all.clone()]));
        assert!(!mock_row_is_listed(0, true));
        assert!(mock_row_is_listed(1, true));

        catch_all.conditions[0].key = "limit".to_string();
        assert!(!has_catch_all_expectation(&[catch_all.clone()]));
        assert!(mock_row_is_listed(0, false));

        catch_all.enabled = false;
        catch_all.conditions[0].key.clear();
        assert!(!has_catch_all_expectation(&[catch_all]));
    }

    #[test]
    fn a_relative_path_uses_the_id_mode_address() {
        let mut api = api();
        api.url = "users".to_string();
        // Module 169508 builds the id-mode base as
        // `http://127.0.0.1:{port}/m2/{projectId}-{version}-{service}`, then
        // function `d` appends `/${api.id}` (module 502594 @ 44,290).
        assert_eq!(mock_url(3666, &api, "m"), "http://127.0.0.1:3666/m2/m/7");
    }

    #[test]
    fn the_id_mode_address_is_served_by_interface_id() {
        let server = MockServer::start(
            0,
            vec![MockRoute {
                api_id: 7,
                mock_id: "m".to_string(),
                name: "相对路径".to_string(),
                method: "GET".to_string(),
                path: "users".to_string(),
                status: 200,
                body: "{\"id\":7}".to_string(),
                responses: vec![MockResponse {
                    status: 200,
                    body: "{\"id\":7}".to_string(),
                    headers: Vec::new(),
                }],
                delay_ms: 0,
                expectations: Vec::new(),
                saved_rank: 0,
            }],
        )
        .expect("start Mock server");
        let body = reqwest::blocking::get(format!("{}/m2/m/7", server.base_url()))
            .unwrap()
            .text()
            .unwrap();
        assert_eq!(body, "{\"id\":7}");
    }

    #[test]
    fn a_shared_method_and_path_adds_apifox_api_id_before_the_response_id() {
        let mut first = api();
        first.id = 7;
        let mut second = api();
        second.id = 8;
        let mut different = api();
        different.id = 9;
        different.method = "POST".to_string();

        assert!(path_conflict(&[first.clone(), second.clone()], &first));
        assert!(!path_conflict(&[first.clone(), different], &first));
        assert_eq!(
            mock_url_with_conflict(
                3666,
                &first,
                "7573896-7311617-8920703",
                path_conflict(&[first.clone(), second], &first).then_some(first.id),
            ),
            "http://127.0.0.1:3666/m1/7573896-7311617-8920703/users?apifoxApiId=7"
        );
        assert_eq!(
            mock_url_for_status(3666, &first, "7573896-7311617-8920703", Some(7), 409, 3),
            "http://127.0.0.1:3666/m1/7573896-7311617-8920703/users?apifoxApiId=7&apifoxResponseId=409"
        );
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
            responses: Vec::new(),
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
                responses: Vec::new(),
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
