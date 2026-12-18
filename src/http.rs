//! Turning an [`ApiDef`] into a real HTTP request and reading the response.

use std::io::Read;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use reqwest::blocking::{Client, RequestBuilder};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use reqwest::Method;

use crate::model::{
    ApiDef, AuthAddTo, AuthKind, BodyMode, Environment, GlobalParam, KvRow, ResponseData,
    SentRequest,
};

#[derive(Clone, Debug)]
pub enum RequestBody {
    None,
    Raw(Vec<u8>),
    Multipart(Vec<KvRow>),
}

#[derive(Clone, Debug)]
pub struct PreparedRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: RequestBody,
    pub timeout_ms: u64,
}

pub fn client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::limited(10))
            .gzip(true)
            .build()
            .expect("build HTTP client")
    })
}

/// Replace `{{variable}}` with environment values and built-in dynamic values.
///
/// Values may themselves contain `{{…}}`, so a token such as
/// `Bearer {{apikey}}` resolves against the environment and then against the
/// project's global variables (the caller passes both as one environment).
pub fn resolve_vars(input: &str, env: Option<&Environment>) -> String {
    resolve_vars_at(input, env, 0)
}

fn resolve_vars_at(input: &str, env: Option<&Environment>, depth: usize) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'{' && bytes[i + 1] == b'{' {
            if let Some(end) = input[i + 2..].find("}}") {
                let key = input[i + 2..i + 2 + end].trim();
                let value = match key {
                    "$timestamp" => Some(
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_secs().to_string())
                            .unwrap_or_default(),
                    ),
                    "$randomInt" => Some(
                        (SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.subsec_nanos())
                            .unwrap_or(0)
                            % 10_000)
                            .to_string(),
                    ),
                    _ => env.and_then(|e| e.get(key)).map(|v| v.to_string()),
                };
                if let Some(value) = value {
                    // A variable can point at another variable; stop after a
                    // few hops so a self-reference cannot loop forever.
                    if depth < 6 && value.contains("{{") {
                        out.push_str(&resolve_vars_at(&value, env, depth + 1));
                    } else {
                        out.push_str(&value);
                    }
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn push_query(url: &mut String, key: &str, value: &str) {
    if key.is_empty() {
        return;
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    url.push(sep);
    url.push_str(&encode(key));
    url.push('=');
    url.push_str(&encode(value));
}

fn encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// The JSON value of a form row. Arrays become JSON arrays of their elements
/// and objects become JSON objects of their keyed fields, so nested form-data
/// values can actually be sent instead of only being edited.
fn row_json(row: &KvRow) -> serde_json::Value {
    match row.kind.as_str() {
        "array" => serde_json::Value::Array(row.children.iter().map(row_json).collect()),
        "object" => {
            let mut map = serde_json::Map::new();
            for child in &row.children {
                if child.key.trim().is_empty() {
                    continue;
                }
                map.insert(child.key.trim().to_string(), row_json(child));
            }
            serde_json::Value::Object(map)
        }
        "integer" => row
            .value
            .trim()
            .parse::<i64>()
            .map(serde_json::Value::from)
            .unwrap_or_else(|_| serde_json::Value::String(row.value.clone())),
        "number" => row
            .value
            .trim()
            .parse::<f64>()
            .map(serde_json::Value::from)
            .unwrap_or_else(|_| serde_json::Value::String(row.value.clone())),
        "boolean" => match row.value.trim() {
            "true" => serde_json::Value::Bool(true),
            "false" => serde_json::Value::Bool(false),
            other => serde_json::Value::String(other.to_string()),
        },
        _ => serde_json::Value::String(row.value.clone()),
    }
}

fn row_wire_value(row: &KvRow) -> String {
    if row.kind == "array" || row.kind == "object" {
        serde_json::to_string(&row_json(row)).unwrap_or_else(|_| row.value.clone())
    } else {
        row.value.clone()
    }
}

impl SentRequest {
    /// Describe a prepared request for the 请求 tab: the final address after
    /// variables and global query parameters, every header that will be sent,
    /// and the body as readable text.
    pub fn from_prepared(req: &PreparedRequest) -> Self {
        let body = match &req.body {
            RequestBody::None => String::new(),
            RequestBody::Raw(bytes) => String::from_utf8_lossy(bytes).to_string(),
            RequestBody::Multipart(rows) => rows
                .iter()
                .map(|row| {
                    if row.kind == "file" {
                        format!("{} = 文件 {}", row.key, row.value)
                    } else {
                        format!("{} = {}", row.key, row_wire_value(row))
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"),
        };
        Self {
            method: req.method.clone(),
            url: req.url.clone(),
            headers: req.headers.clone(),
            body,
        }
    }
}

pub fn prepare(api: &ApiDef, env: Option<&Environment>) -> Result<PreparedRequest, String> {
    prepare_with(api, env, &[])
}

/// The address a request actually goes to: the environment's 前置 URL in
/// front of a relative interface path.
///
/// This mirrors the original's `getRequestBaseUrl`
/// (`dist/renderer/18375.66daf0bc.async.js`, module 501434, function `l` at
/// byte 996): a path that starts with `{{`, `http://` or `https://` is used
/// as written, and only a relative path receives the environment's base
/// address. The original leaves the join to its caller; here it is one
/// function so the debug send, the automated test runner and the WebSocket
/// handshake all agree.
pub fn resolve_request_url(raw: &str, env: Option<&Environment>) -> String {
    let raw = raw.trim();
    let url = resolve_vars(raw, env);
    // `getRequestBaseUrl` tests the stored path before variables are
    // substituted (byte 996: `if(!l||u&&(u.startsWith("{{")||…))return""`), so
    // a path that starts with `{{` never gets the prefix, even when the
    // variable later resolves to a relative segment.
    let literal_path = raw.starts_with("{{")
        || raw.starts_with("http://")
        || raw.starts_with("https://");
    if url.is_empty()
        || literal_path
        || url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("ws://")
        || url.starts_with("wss://")
    {
        return url;
    }
    let base = env
        .map(|e| resolve_vars(e.base_url().trim().trim_end_matches('/'), env))
        .unwrap_or_default();
    let base = base.trim().trim_end_matches('/');
    if base.is_empty()
        || !(base.starts_with("http://")
            || base.starts_with("https://")
            || base.starts_with("ws://")
            || base.starts_with("wss://"))
    {
        // No usable prefix: leave the path visible so the error can show it.
        return url;
    }
    if url.starts_with('/') {
        format!("{base}{url}")
    } else {
        format!("{base}/{url}")
    }
}

/// Build a request with the project's global parameters attached: shared
/// headers, Cookies, query flags and JSON body fields. Interface-level values
/// win, so a global parameter never overwrites what the person typed.
pub fn prepare_with(
    api: &ApiDef,
    env: Option<&Environment>,
    global_params: &[GlobalParam],
) -> Result<PreparedRequest, String> {
    let mut url = resolve_request_url(api.url.trim(), env);
    if url.is_empty() {
        return Err("请求地址为空".to_string());
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!(
            "地址需要以 http:// 或 https:// 开头：{url}。请检查当前环境的前置 URL 是否已填写；接口地址只填路径（例如 /users）时会自动拼上前置 URL。"
        ));
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    for row in api.headers.iter().filter(|r| r.enabled) {
        if row.key.trim().is_empty() {
            continue;
        }
        headers.push((
            row.key.trim().to_string(),
            resolve_vars(row.value.trim(), env),
        ));
    }

    // Path parameters: {name} inside the URL is replaced from the params table.
    let mut used_path = Vec::new();
    for row in api.params.iter().filter(|r| r.enabled) {
        let key = row.key.trim();
        if key.is_empty() {
            continue;
        }
        let pattern = format!("{{{key}}}");
        if url.contains(&pattern) {
            let value = resolve_vars(row.value.trim(), env);
            url = url.replace(&pattern, &value);
            used_path.push(key.to_string());
        }
    }
    for row in api.params.iter().filter(|r| r.enabled) {
        let key = row.key.trim();
        if key.is_empty() || used_path.iter().any(|k| k == key) {
            continue;
        }
        push_query(&mut url, key, &resolve_vars(row.value.trim(), env));
    }

    let mut auth_header: Option<(String, String)> = None;
    let mut query_auth: Option<(String, String)> = None;
    match api.auth.kind {
        AuthKind::None => {}
        AuthKind::Bearer => {
            let token = resolve_vars(&api.auth.token, env);
            if !token.is_empty() {
                auth_header = Some(("Authorization".to_string(), format!("Bearer {token}")));
            }
        }
        AuthKind::Basic => {
            let user = resolve_vars(&api.auth.username, env);
            let pass = resolve_vars(&api.auth.password, env);
            let encoded =
                base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
            auth_header = Some(("Authorization".to_string(), format!("Basic {encoded}")));
        }
        AuthKind::ApiKey => {
            let key = resolve_vars(&api.auth.key, env);
            let value = resolve_vars(&api.auth.value, env);
            if !key.is_empty() {
                match api.auth.add_to {
                    AuthAddTo::Header => {
                        auth_header = Some((key, value));
                    }
                    AuthAddTo::Query => {
                        query_auth = Some((key, value));
                    }
                }
            }
        }
    }
    if let Some((k, v)) = query_auth {
        push_query(&mut url, &k, &v);
    }
    if let Some((k, v)) = auth_header {
        headers.retain(|(name, _)| !name.eq_ignore_ascii_case(&k));
        headers.push((k, v));
    }

    // The interface's Cookie tab travels as one Cookie header, the same way
    // the original packs it. A Cookie header typed by hand is kept and the
    // rows are appended, so neither silently wins.
    let mut cookie_pairs: Vec<String> = Vec::new();
    for row in api.cookies.iter().filter(|r| r.enabled) {
        let key = row.key.trim();
        if key.is_empty() {
            continue;
        }
        cookie_pairs.push(format!("{key}={}", resolve_vars(row.value.trim(), env)));
    }
    if !cookie_pairs.is_empty() {
        append_cookie_header(&mut headers, &cookie_pairs.join("; "));
    }

    apply_global_params(&mut url, &mut headers, global_params, env);

    let has_content_type = headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));

    let form_rows = || -> Vec<KvRow> {
        if !api.body_rows.is_empty() {
            return api
                .body_rows
                .iter()
                .filter(|r| r.enabled && !r.key.trim().is_empty())
                .map(|r| KvRow {
                    enabled: true,
                    key: r.key.trim().to_string(),
                    value: resolve_vars(r.value.trim(), env),
                    desc: r.desc.clone(),
                    kind: r.kind.clone(),
                    required: r.required,
                    children: r.children.clone(),
                })
                .collect();
        }
        // Older workspaces stored key=value lines in the body text.
        let mut rows = Vec::new();
        for line in api.body.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line.split_once('=').unwrap_or((line, ""));
            rows.push(KvRow::new(k.trim(), &resolve_vars(v.trim(), env), ""));
        }
        rows
    };

    let body = match api.body_mode {
        BodyMode::None => RequestBody::None,
        BodyMode::Json
        | BodyMode::Text
        | BodyMode::Xml
        | BodyMode::Binary
        | BodyMode::GraphQL
        | BodyMode::Msgpack => {
            let raw = resolve_vars(&api.body, env);
            if !has_content_type {
                headers.push((
                    "Content-Type".to_string(),
                    api.body_mode.content_type().to_string(),
                ));
            }
            if raw.is_empty() {
                RequestBody::None
            } else {
                RequestBody::Raw(raw.into_bytes())
            }
        }
        BodyMode::FormUrlEncoded => {
            let mut body = String::new();
            for row in form_rows() {
                if !body.is_empty() {
                    body.push('&');
                }
                body.push_str(&encode(&row.key));
                body.push('=');
                body.push_str(&encode(&row_wire_value(&row)));
            }
            if !has_content_type {
                headers.push((
                    "Content-Type".to_string(),
                    "application/x-www-form-urlencoded".to_string(),
                ));
            }
            if body.is_empty() {
                RequestBody::None
            } else {
                RequestBody::Raw(body.into_bytes())
            }
        }
        BodyMode::Multipart => RequestBody::Multipart(form_rows()),
    };
    let mut body = body;
    if api.body_mode == BodyMode::Json {
        merge_global_body_params(&mut body, global_params, env);
    }

    Ok(PreparedRequest {
        method: api.method.to_ascii_uppercase(),
        url,
        headers,
        body,
        timeout_ms: api.timeout_ms.max(1000),
    })
}

/// Append a Cookie payload to the request headers, keeping any Cookie header
/// that is already there instead of replacing it.
pub(crate) fn append_cookie_header(headers: &mut Vec<(String, String)>, payload: &str) {
    if let Some(existing) = headers
        .iter_mut()
        .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
    {
        if !existing.1.is_empty() {
            existing.1.push_str("; ");
        }
        existing.1.push_str(payload);
    } else {
        headers.push(("Cookie".to_string(), payload.to_string()));
    }
}

pub(crate) fn apply_global_params(
    url: &mut String,
    headers: &mut Vec<(String, String)>,
    params: &[GlobalParam],
    env: Option<&Environment>,
) {
    let mut cookies: Vec<String> = Vec::new();
    for param in params.iter().filter(|p| p.enabled) {
        let key = param.key.trim();
        if key.is_empty() {
            continue;
        }
        let value = resolve_vars(param.value.trim(), env);
        match param.location.to_ascii_lowercase().as_str() {
            "header" => {
                if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(key)) {
                    headers.push((key.to_string(), value));
                }
            }
            "query" => {
                let marker = format!("{key}=");
                if !url.contains(&marker) {
                    push_query(url, key, &value);
                }
            }
            "cookie" => {
                if !value.is_empty() {
                    cookies.push(format!("{key}={value}"));
                }
            }
            _ => {}
        }
    }
    if !cookies.is_empty() {
        append_cookie_header(headers, &cookies.join("; "));
    }
}

/// Append 全局参数 Body rows to a JSON object body. Only fields that are not
/// already present are added, so the interface keeps control of its own body.
fn merge_global_body_params(
    body: &mut RequestBody,
    params: &[GlobalParam],
    env: Option<&Environment>,
) {
    let RequestBody::Raw(bytes) = body else {
        return;
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    let Ok(serde_json::Value::Object(mut map)) = serde_json::from_str(text) else {
        return;
    };
    for param in params.iter().filter(|p| p.enabled) {
        if !param.location.eq_ignore_ascii_case("body") {
            continue;
        }
        let key = param.key.trim();
        if key.is_empty() || map.contains_key(key) {
            continue;
        }
        let value = resolve_vars(param.value.trim(), env);
        map.insert(key.to_string(), serde_json::Value::String(value));
    }
    if let Ok(text) = serde_json::to_string(&map) {
        *body = RequestBody::Raw(text.into_bytes());
    }
}

pub fn send_prepared(req: &PreparedRequest) -> Result<ResponseData, String> {
    let method = Method::from_bytes(req.method.as_bytes())
        .map_err(|_| format!("不支持的请求方法：{}", req.method))?;

    let mut builder: RequestBuilder = client()
        .request(method, &req.url)
        .timeout(Duration::from_millis(req.timeout_ms));

    let mut header_map = HeaderMap::new();
    for (k, v) in &req.headers {
        let name = HeaderName::from_bytes(k.as_bytes())
            .map_err(|_| format!("请求头名称不合法：{k}（只能包含字母、数字和 - _ . 等符号）"))?;
        // Write the value as UTF-8 bytes instead of `HeaderValue::from_str`,
        // which rejects everything above ASCII. A global header such as
        // `platform-user: 张三` used to be dropped here without any message,
        // so the request looked like it never carried the global parameters.
        let value = HeaderValue::from_bytes(v.as_bytes())
            .map_err(|_| format!("请求头 {k} 的值包含不能发送的字符：{v}"))?;
        header_map.append(name, value);
    }
    builder = builder.headers(header_map);

    builder = match &req.body {
        RequestBody::None => builder,
        RequestBody::Raw(bytes) => builder.body(bytes.clone()),
        RequestBody::Multipart(rows) => {
            let mut form = reqwest::blocking::multipart::Form::new();
            for row in rows {
                if row.kind == "file" && !row.value.trim().is_empty() {
                    let path = std::path::PathBuf::from(row.value.trim());
                    let bytes = std::fs::read(&path).map_err(|error| {
                        format!("无法读取文件 {}：{error}", path.to_string_lossy())
                    })?;
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "file".to_string());
                    let part = reqwest::blocking::multipart::Part::bytes(bytes)
                        .file_name(name)
                        .mime_str("application/octet-stream")
                        .map_err(|error| format!("无法准备文件上传：{error}"))?;
                    form = form.part(row.key.clone(), part);
                } else {
                    form = form.text(row.key.clone(), row_wire_value(row));
                }
            }
            builder.multipart(form)
        }
    };

    let started = Instant::now();
    let resp = builder.send().map_err(|e| friendly_error(&e))?;
    let elapsed = started.elapsed().as_millis() as u64;

    let status = resp.status();
    let status_text = status.canonical_reason().unwrap_or("").to_string();
    let headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    let content_type = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    let mut reader = resp.take(4 * 1024 * 1024);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("读取响应失败：{e}"))?;
    let size = bytes.len() as u64;
    let mut body = String::from_utf8_lossy(&bytes).to_string();
    if body.len() > 1_500_000 {
        let mut cut = 1_500_000;
        while cut > 0 && !body.is_char_boundary(cut) {
            cut -= 1;
        }
        body.truncate(cut);
        body.push_str("\n\n… 响应体过大，已截断显示（完整大小见响应摘要）");
    }

    Ok(ResponseData {
        status: status.as_u16(),
        status_text,
        headers,
        body,
        time_ms: elapsed,
        size,
        content_type,
        url: req.url.clone(),
    })
}

fn friendly_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "请求超时，请检查服务是否可访问".to_string()
    } else if e.is_connect() {
        format!("连接失败：{e}")
    } else if e.is_request() {
        format!("请求无法发送：{e}")
    } else {
        format!("请求失败：{e}")
    }
}

pub fn curl_command(req: &PreparedRequest) -> String {
    let mut parts = vec!["curl".to_string()];
    if req.method != "GET" {
        parts.push("-X".to_string());
        parts.push(req.method.clone());
    }
    for (k, v) in &req.headers {
        parts.push("-H".to_string());
        parts.push(shell_quote(&format!("{k}: {v}")));
    }
    match &req.body {
        RequestBody::None => {}
        RequestBody::Raw(bytes) => {
            parts.push("--data-raw".to_string());
            parts.push(shell_quote(&String::from_utf8_lossy(bytes)));
        }
        RequestBody::Multipart(rows) => {
            for row in rows {
                parts.push("-F".to_string());
                parts.push(shell_quote(&format!("{}={}", row.key, row.value)));
            }
        }
    }
    parts.push(shell_quote(&req.url));
    parts.join(" ")
}

fn shell_quote(s: &str) -> String {
    if !s.contains('\'') {
        format!("'{s}'")
    } else {
        format!("\"{}\"", s.replace('"', "\\\""))
    }
}

pub fn code_snippet(req: &PreparedRequest, language: usize) -> String {
    match language {
        1 => rust_snippet(req),
        2 => python_snippet(req),
        3 => javascript_snippet(req),
        4 => go_snippet(req),
        _ => curl_command(req),
    }
}

fn rust_quote(s: &str) -> String {
    format!("{:?}", s)
}

fn rust_snippet(req: &PreparedRequest) -> String {
    let mut out = String::new();
    out.push_str("use std::time::Duration;\n\n");
    out.push_str("fn main() -> Result<(), Box<dyn std::error::Error>> {\n");
    out.push_str("    let client = reqwest::blocking::Client::builder()\n");
    out.push_str(&format!(
        "        .timeout(Duration::from_millis({}))\n",
        req.timeout_ms
    ));
    out.push_str("        .build()?;\n");
    out.push_str("    let response = client\n");
    out.push_str(&format!(
        "        .request(reqwest::Method::{}, {})\n",
        req.method,
        rust_quote(&req.url)
    ));
    for (k, v) in &req.headers {
        out.push_str(&format!(
            "        .header({}, {})\n",
            rust_quote(k),
            rust_quote(v)
        ));
    }
    match &req.body {
        RequestBody::None => {}
        RequestBody::Raw(bytes) => {
            out.push_str(&format!(
                "        .body({})\n",
                rust_quote(&String::from_utf8_lossy(bytes))
            ));
        }
        RequestBody::Multipart(rows) => {
            out.push_str("        .multipart({\n");
            out.push_str("            let mut form = reqwest::blocking::multipart::Form::new();\n");
            for row in rows {
                out.push_str(&format!(
                    "            form = form.text({}, {});\n",
                    rust_quote(&row.key),
                    rust_quote(&row.value)
                ));
            }
            out.push_str("            form\n        })\n");
        }
    }
    out.push_str("        .send()?;\n\n");
    out.push_str("    println!(\"status: {}\", response.status());\n");
    out.push_str("    println!(\"{}\", response.text()?);\n");
    out.push_str("    Ok(())\n}\n");
    out
}

fn python_quote(s: &str) -> String {
    format!("{s:?}")
}

fn python_snippet(req: &PreparedRequest) -> String {
    let body = match &req.body {
        RequestBody::None => String::new(),
        RequestBody::Raw(bytes) => format!(
            ",\n    data={}",
            python_quote(&String::from_utf8_lossy(bytes))
        ),
        RequestBody::Multipart(rows) => {
            let fields: Vec<String> = rows
                .iter()
                .map(|r| format!("{}: {}", python_quote(&r.key), python_quote(&r.value)))
                .collect();
            format!(
                ",\n    files={{\n        {}\n    }}",
                fields.join(",\n        ")
            )
        }
    };
    let mut headers = String::from("{");
    for (i, (k, v)) in req.headers.iter().enumerate() {
        if i > 0 {
            headers.push_str(", ");
        }
        headers.push_str(&format!("{}: {}", python_quote(k), python_quote(v)));
    }
    headers.push('}');
    format!(
        "import requests\n\nresponse = requests.request(\n    {},\n    {},\n    headers={}{},\n    timeout={:.1},\n)\n\nprint(response.status_code)\nprint(response.text)\n",
        python_quote(&req.method),
        python_quote(&req.url),
        headers,
        body,
        req.timeout_ms as f64 / 1000.0
    )
}

fn js_quote(s: &str) -> String {
    format!("{s:?}")
}

fn javascript_snippet(req: &PreparedRequest) -> String {
    let mut headers = String::from("{");
    for (i, (k, v)) in req.headers.iter().enumerate() {
        if i > 0 {
            headers.push_str(", ");
        }
        headers.push_str(&format!("{}: {}", js_quote(k), js_quote(v)));
    }
    headers.push('}');
    let body = match &req.body {
        RequestBody::None => String::new(),
        RequestBody::Raw(bytes) => {
            format!(",\n  body: {}", js_quote(&String::from_utf8_lossy(bytes)))
        }
        RequestBody::Multipart(rows) => {
            let fields: Vec<String> = rows
                .iter()
                .map(|r| format!("{}: {}", js_quote(&r.key), js_quote(&r.value)))
                .collect();
            format!(",\n  body: new URLSearchParams({{{}}})", fields.join(", "))
        }
    };
    format!(
        "const response = await fetch({}, {{\n  method: {},\n  headers: {}{},\n}});\n\nconsole.log(response.status);\nconsole.log(await response.text());\n",
        js_quote(&req.url),
        js_quote(&req.method),
        headers,
        body
    )
}

fn go_quote(s: &str) -> String {
    format!("{s:?}")
}

fn go_snippet(req: &PreparedRequest) -> String {
    let mut out = String::new();
    out.push_str("package main\n\n");
    out.push_str(
        "import (\n    \"fmt\"\n    \"io\"\n    \"net/http\"\n    \"strings\"\n    \"time\"\n)\n\n",
    );
    out.push_str("func main() {\n");
    let body = match &req.body {
        RequestBody::None => "nil".to_string(),
        RequestBody::Raw(bytes) => format!(
            "strings.NewReader({})",
            go_quote(&String::from_utf8_lossy(bytes))
        ),
        RequestBody::Multipart(rows) => {
            let fields: Vec<String> = rows
                .iter()
                .map(|r| format!("{}={}", r.key, r.value))
                .collect();
            format!("strings.NewReader({})", go_quote(&fields.join("&")))
        }
    };
    out.push_str(&format!(
        "    req, err := http.NewRequest({}, {}, {})\n",
        go_quote(&req.method),
        go_quote(&req.url),
        body
    ));
    out.push_str("    if err != nil {\n        panic(err)\n    }\n");
    for (k, v) in &req.headers {
        out.push_str(&format!(
            "    req.Header.Set({}, {})\n",
            go_quote(k),
            go_quote(v)
        ));
    }
    out.push_str("    client := &http.Client{Timeout: ");
    out.push_str(&format!("{} * time.Millisecond", req.timeout_ms));
    out.push_str("}\n");
    out.push_str("    resp, err := client.Do(req)\n");
    out.push_str("    if err != nil {\n        panic(err)\n    }\n");
    out.push_str("    defer resp.Body.Close()\n");
    out.push_str("    data, _ := io.ReadAll(resp.Body)\n");
    out.push_str("    fmt.Println(resp.Status)\n");
    out.push_str("    fmt.Println(string(data))\n");
    out.push_str("}\n");
    out
}

/// A readable byte size, e.g. `1.2 KB`.
pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ApiDef, AssertKind, Assertion, Auth, AuthKind, Environment, KvRow};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn env() -> Environment {
        Environment {
            id: 1,
            name: "test".to_string(),
            vars: vec![
                KvRow::new("baseUrl", "http://127.0.0.1:1", ""),
                KvRow::new("id", "42", ""),
            ],
        }
    }

    #[test]
    fn resolves_variables_path_and_query() {
        let mut api = ApiDef::empty(1, 1, "detail");
        api.url = "{{baseUrl}}/users/{id}".to_string();
        api.params = vec![
            KvRow::new("id", "{{id}}", ""),
            KvRow::new("expand", "posts", ""),
        ];
        api.auth = Auth {
            kind: AuthKind::Bearer,
            token: "{{token}}".to_string(),
            ..Default::default()
        };
        let env = Environment {
            vars: vec![
                KvRow::new("baseUrl", "https://api.test", ""),
                KvRow::new("id", "42", ""),
                KvRow::new("token", "abc", ""),
            ],
            ..env()
        };
        let req = prepare(&api, Some(&env)).unwrap();
        assert_eq!(req.url, "https://api.test/users/42?expand=posts");
        assert!(req
            .headers
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "Bearer abc"));
    }

    #[test]
    fn resolves_global_variables_and_nested_values() {
        // A token defined in the environment may itself reference a
        // project-wide variable; both levels resolve before sending.
        let env = Environment {
            vars: vec![
                KvRow::new("baseUrl", "https://api.test", ""),
                KvRow::new("token", "Bearer {{apikey}}", ""),
                KvRow::new("apikey", "global-key", ""),
            ],
            ..env()
        };
        assert_eq!(resolve_vars("{{token}}", Some(&env)), "Bearer global-key");
        // An unknown name is left visible so the person can spot the typo.
        assert_eq!(resolve_vars("{{missing}}", Some(&env)), "{{missing}}");
    }

    #[test]
    fn attaches_global_parameters_without_overwriting_interface_values() {
        let env = Environment {
            vars: vec![
                KvRow::new("baseUrl", "https://api.test", ""),
                KvRow::new("apikey", "global-key", ""),
            ],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "global params");
        api.url = "{{baseUrl}}/users".to_string();
        api.headers = vec![KvRow::new("X-Client", "interface-value", "")];
        api.body_mode = BodyMode::Json;
        api.body = "{\"name\":\"Ada\"}".to_string();
        let params = vec![
            GlobalParam::new("Header", "X-Client", "global-value", ""),
            GlobalParam::new("Header", "Authorization", "Bearer {{apikey}}", ""),
            GlobalParam::new("Query", "source", "rustapi", ""),
            GlobalParam::new("Cookie", "session", "{{apikey}}", ""),
            GlobalParam::new("Body", "trace", "{{apikey}}", ""),
        ];
        let req = prepare_with(&api, Some(&env), &params).unwrap();
        // The interface's own header wins; the other global headers join it.
        assert!(req
            .headers
            .iter()
            .any(|(k, v)| k == "X-Client" && v == "interface-value"));
        assert!(req
            .headers
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "Bearer global-key"));
        assert!(req.url.contains("source=rustapi"));
        let cookie = req
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
            .map(|(_, v)| v.as_str())
            .unwrap_or_default();
        assert!(cookie.contains("session=global-key"));
        let RequestBody::Raw(bytes) = &req.body else {
            panic!("expected a JSON body");
        };
        let text = String::from_utf8_lossy(bytes);
        assert!(text.contains("\"trace\":\"global-key\""));
        assert!(text.contains("\"name\":\"Ada\""));
    }

    #[test]
    fn interface_cookie_rows_pack_into_one_cookie_header() {
        let env = Environment {
            vars: vec![
                KvRow::new("baseUrl", "https://api.test", ""),
                KvRow::new("id", "42", ""),
            ],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "cookies");
        api.url = "{{baseUrl}}/users".to_string();
        // A hand-typed Cookie header is kept; the rows are appended.
        api.headers = vec![KvRow::new("Cookie", "typed=1", "")];
        api.cookies = vec![
            KvRow::new("session", "{{id}}", ""),
            KvRow::new("theme", "dark", ""),
            KvRow::new("skip", "me", ""),
        ];
        api.cookies[2].enabled = false;
        let req = prepare(&api, Some(&env)).unwrap();
        let cookie = req
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
            .map(|(_, v)| v.as_str())
            .unwrap_or_default();
        assert_eq!(cookie, "typed=1; session=42; theme=dark");
        // Empty names are ignored and only one Cookie header goes out.
        assert_eq!(
            req.headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("cookie"))
                .count(),
            1
        );
    }

    #[test]
    fn disabled_global_parameters_are_not_attached() {
        let env = Environment {
            id: 0,
            name: "test".to_string(),
            vars: Vec::new(),
        };
        let mut api = ApiDef::empty(1, 1, "toggle");
        api.url = "https://api.test/ping".to_string();
        let mut off = GlobalParam::new("Header", "x-muted", "nope", "");
        off.enabled = false;
        let params = vec![
            off,
            GlobalParam::new("Header", "x-live", "yes", ""),
            GlobalParam::new("Query", "debug", "0", ""),
        ];
        let req = prepare_with(&api, Some(&env), &params).unwrap();
        assert!(
            !req.headers.iter().any(|(k, _)| k == "x-muted"),
            "a disabled global header must stay off the wire"
        );
        assert!(req.headers.iter().any(|(k, v)| k == "x-live" && v == "yes"));
        assert!(req.url.contains("debug=0"));
    }

    #[test]
    fn sent_request_shows_final_url_and_global_headers() {
        let env = Environment {
            vars: vec![
                KvRow::new("baseUrl", "https://api.test", ""),
                KvRow::new("apikey", "global-key", ""),
            ],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "global params");
        api.url = "{{baseUrl}}/users".to_string();
        let params = vec![
            GlobalParam::new("Header", "x-project-id", "21229642152", ""),
            // A non-ASCII value must reach the wire, not vanish.
            GlobalParam::new("Header", "platform-user", "张三", ""),
            GlobalParam::new("Header", "platform-token", "{{apikey}}", ""),
            GlobalParam::new("Query", "source", "rustapi", ""),
        ];
        let req = prepare_with(&api, Some(&env), &params).unwrap();
        let sent = SentRequest::from_prepared(&req);
        assert_eq!(sent.method, "GET");
        assert!(sent.url.contains("/users?source=rustapi"), "{}", sent.url);
        let header = |name: &str| {
            sent.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone())
        };
        assert_eq!(header("x-project-id"), Some("21229642152".to_string()));
        assert_eq!(header("platform-user"), Some("张三".to_string()));
        assert_eq!(header("platform-token"), Some("global-key".to_string()));
    }

    #[test]
    fn invalid_header_name_is_reported_instead_of_dropped() {
        let req = PreparedRequest {
            method: "GET".to_string(),
            url: "http://127.0.0.1:1/ping".to_string(),
            headers: vec![("坏名字".to_string(), "value".to_string())],
            body: RequestBody::None,
            timeout_ms: 1_000,
        };
        let error = send_prepared(&req).expect_err("a header name with Chinese is invalid");
        assert!(error.contains("请求头名称不合法"), "{error}");
    }

    #[test]
    fn sends_a_real_http_request() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            assert!(request.starts_with("POST /echo"));
            let body = "{\"ok\":true,\"name\":\"Ada\"}";
            let response = format!(
                "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        });

        let mut api = ApiDef::empty(1, 1, "echo");
        api.method = "POST".to_string();
        api.url = format!("http://{addr}/echo");
        api.body_mode = BodyMode::Json;
        api.body = "{\"name\":\"Ada\"}".to_string();
        api.tests = vec![
            Assertion::new(AssertKind::StatusEquals, "", "201"),
            Assertion::new(AssertKind::JsonPathEquals, "$.name", "Ada"),
        ];
        let req = prepare(&api, None).unwrap();
        let resp = send_prepared(&req).unwrap();
        assert_eq!(resp.status, 201);
        assert!(resp.body.contains("\"ok\":true"));
        assert!(resp.header("content-type").unwrap().contains("json"));
        assert!(api
            .tests
            .iter()
            .all(|a| crate::model::evaluate(a, &resp).passed));
        server.join().unwrap();
    }

    #[test]
    fn nested_form_rows_serialize_their_children() {
        let mut array = KvRow::new("tags", "", "");
        array.kind = "array".to_string();
        array.children = vec![KvRow::new("", "alpha", ""), KvRow::new("", "beta", "")];
        let mut object = KvRow::new("meta", "", "");
        object.kind = "object".to_string();
        let mut file = KvRow::new("attachment", "/tmp/a.txt", "");
        file.kind = "file".to_string();
        object.children = vec![KvRow::new("note", "hello", ""), file];

        let mut api = ApiDef::empty(1, 1, "form");
        api.url = "http://api.test/form".to_string();
        api.body_mode = BodyMode::FormUrlEncoded;
        api.body_rows = vec![array, object];
        let req = prepare(&api, None).unwrap();
        match req.body {
            RequestBody::Raw(bytes) => {
                let body = String::from_utf8(bytes).unwrap();
                assert!(
                    body.contains("tags=%5B%22alpha%22%2C%22beta%22%5D"),
                    "{body}"
                );
                assert!(
                    body.contains("meta=%7B%22note%22%3A%22hello%22%2C%22attachment%22%3A%22%2Ftmp%2Fa.txt%22%7D"),
                    "{body}"
                );
            }
            other => panic!("expected a raw urlencoded body, got {other:?}"),
        }
    }

    #[test]
    fn form_bodies_use_the_typed_rows() {
        let mut api = ApiDef::empty(1, 1, "form");
        api.url = "http://api.test/form".to_string();
        api.body_mode = BodyMode::FormUrlEncoded;
        let mut count = KvRow::new("count", "2", "");
        count.kind = "integer".to_string();
        api.body_rows = vec![KvRow::new("name", "Ada Lovelace", ""), count];
        let req = prepare(&api, None).unwrap();
        match req.body {
            RequestBody::Raw(bytes) => {
                let body = String::from_utf8(bytes).unwrap();
                assert!(
                    body.contains("name=Ada+Lovelace") || body.contains("name=Ada%20Lovelace"),
                    "{body}"
                );
                assert!(body.contains("count=2"), "{body}");
            }
            other => panic!("expected a raw urlencoded body, got {other:?}"),
        }
        assert!(req
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Type" && v.contains("x-www-form-urlencoded")));

        api.body_mode = BodyMode::Multipart;
        let req = prepare(&api, None).unwrap();
        match req.body {
            RequestBody::Multipart(rows) => {
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[1].kind, "integer");
            }
            other => panic!("expected a multipart body, got {other:?}"),
        }

        api.body_mode = BodyMode::Xml;
        api.body = "<a/>".to_string();
        let req = prepare(&api, None).unwrap();
        assert!(req
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Type" && v == "application/xml"));
    }

    #[test]
    fn rejects_relative_urls() {
        let mut api = ApiDef::empty(1, 1, "bad");
        api.url = "/only/a/path".to_string();
        assert!(prepare(&api, None).is_err());
    }

    #[test]
    fn relative_path_gets_the_environment_prefix() {
        // The person's report: the 前置 URL is configured, the interface
        // stores only its path, and sending used to fail with "地址需要以
        // http:// 或 https:// 开头" because the prefix was never joined.
        let env = Environment {
            vars: vec![
                // A trailing slash on the base must not double the path slash.
                KvRow::new("baseUrl", "https://api.test/", "前置 URL"),
                KvRow::new("id", "42", ""),
            ],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "detail");
        api.url = "/users/{id}".to_string();
        api.params = vec![KvRow::new("id", "{{id}}", "")];
        let req = prepare(&api, Some(&env)).unwrap();
        assert_eq!(req.url, "https://api.test/users/42");
    }

    #[test]
    fn relative_path_without_a_leading_slash_still_joins() {
        let env = Environment {
            vars: vec![KvRow::new("baseUrl", "https://api.test/v1", "")],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "posts");
        api.url = "posts?limit=5".to_string();
        let req = prepare(&api, Some(&env)).unwrap();
        assert_eq!(req.url, "https://api.test/v1/posts?limit=5");
    }

    #[test]
    fn a_variable_path_is_never_prefixed() {
        // The original checks the stored path before substitution: any path
        // starting with `{{` gets no environment prefix. A variable that
        // resolves to a relative segment therefore stays unprefixed (and the
        // normal address check reports it), instead of silently becoming a
        // different URL.
        let env = Environment {
            vars: vec![
                KvRow::new("baseUrl", "https://api.test", "前置 URL"),
                KvRow::new("version", "v1", ""),
            ],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "variable path");
        api.url = "{{version}}/users".to_string();
        let error = prepare(&api, Some(&env)).expect_err("relative after substitution");
        assert!(error.contains("v1/users"), "{error}");
    }

    #[test]
    fn absolute_address_is_not_prefixed() {
        let env = Environment {
            vars: vec![KvRow::new("baseUrl", "https://api.test", "")],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "other");
        api.url = "https://other.test/ping".to_string();
        let req = prepare(&api, Some(&env)).unwrap();
        assert_eq!(req.url, "https://other.test/ping");
    }

    #[test]
    fn unresolved_variable_path_is_not_prefixed() {
        // The original returns an empty base when the path starts with `{{`,
        // so an unknown variable stays visible instead of producing a
        // nonsense prefixed address.
        let env = Environment {
            vars: vec![KvRow::new("baseUrl", "https://api.test", "")],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "missing");
        api.url = "{{missing}}/users".to_string();
        let error = prepare(&api, Some(&env)).expect_err("no scheme in the resolved path");
        assert!(error.contains("{{missing}}/users"), "{error}");
    }

    #[test]
    fn prefix_can_itself_reference_a_variable() {
        let env = Environment {
            vars: vec![
                KvRow::new("baseUrl", "{{origin}}/v1", "前置 URL"),
                KvRow::new("origin", "https://api.test", ""),
            ],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "nested base");
        api.url = "/users".to_string();
        let req = prepare(&api, Some(&env)).unwrap();
        assert_eq!(req.url, "https://api.test/v1/users");
    }

    #[test]
    fn base_url_variable_still_resolves() {
        let env = Environment {
            vars: vec![KvRow::new("baseUrl", "https://api.test", "")],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "variable base");
        api.url = "{{baseUrl}}/users".to_string();
        let req = prepare(&api, Some(&env)).unwrap();
        assert_eq!(req.url, "https://api.test/users");
    }
}
