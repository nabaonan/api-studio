//! Turning an [`ApiDef`] into a real HTTP request and reading the response.

use std::io::Read;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use reqwest::blocking::{Client, RequestBuilder};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_LENGTH, CONTENT_TYPE};
use reqwest::Method;

use crate::model::{
    ApiDef, AuthAddTo, AuthKind, BodyMode, Environment, GlobalParam, KvRow, RequestError,
    ResponseData, SentParam, SentRequest,
};

/// The response viewer refuses anything larger than this. The original's
/// module 558654 exports it as `Y` (`v=0x3200000`, byte 33,345) and the
/// viewer compares `(responseSize||0) > A.Y` (`33800.12b6aa79.async.js`
/// byte 26,177). The locale text `response.responseSizeThreshold` says
/// "返回响应超过 50MB 不显示".
pub const RESPONSE_MAX_BYTES: u64 = 0x3200_000;

/// Byte size in the response summary bar's units (module 48791 in
/// `56760.806e386f.async.js`): `0`, `512 B`, `1.23 K`, `1.23 M`.
pub fn format_response_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} M", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.2} K", bytes as f64 / 1024.0)
    } else if bytes == 0 {
        "0".to_string()
    } else {
        format!("{bytes} B")
    }
}

/// Duration in the response summary bar's format (module 48791): blank
/// when unknown, `123 ms` up to 1000 ms, `1.23 s` above it. The original
/// tests `>1e3`, so exactly 1000 ms still prints as milliseconds.
pub fn format_response_time(ms: u64) -> String {
    if ms == 0 {
        String::new()
    } else if ms > 1000 {
        format!("{:.2} s", ms as f64 / 1000.0)
    } else {
        format!("{ms} ms")
    }
}

/// A response is refused for display exactly when its declared or read size
/// is over 50 MiB. The original compares `responseSize > 0x3200000` with a
/// strict `>`, so a response of exactly 50 MiB is still shown.
pub fn response_is_oversize(declared: Option<u64>, read: u64) -> bool {
    declared.is_some_and(|n| n > RESPONSE_MAX_BYTES) || read > RESPONSE_MAX_BYTES
}

/// Byte size in the response body viewer's units (module 398340, `en` at
/// byte 25,843): `0B`, `512B`, `1.23KB`, `1.23MB`.
pub fn format_body_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2}MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.2}KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes}B")
    }
}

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
    pub follow_redirects: bool,
    pub ssl_validate: bool,
    pub send_no_cache: bool,
}

/// 通用设置 → 请求, as the original applies it to one send.
///
/// Sources: `GeneralOptions` in `92801.9aa60961.async.js` module 856294 @
/// byte 466,747 (`{followRedirects:!0,implicitCacheControl:!1}`); the SSL
/// getter `l` in module 899473 @ byte 466,408 (`LocalCertificate.
/// EnabledSSLValidate`, false when missing); the timeout input in
/// `9995.26ac0519.async.js` @ byte 32,456 (min 0, max 0x7606924) and its
/// tips @ byte 32,022 (“0 为不限制超时时间，默认 300000 毫秒”).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestSettings {
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    pub ssl_validate: bool,
    pub send_no_cache: bool,
}

impl Default for RequestSettings {
    fn default() -> Self {
        Self {
            timeout_ms: crate::model::DEFAULT_REQUEST_TIMEOUT_MS,
            follow_redirects: true,
            ssl_validate: false,
            send_no_cache: false,
        }
    }
}

impl RequestSettings {
    /// The settings saved with a workspace.
    pub fn from_workspace(ws: &crate::model::Workspace) -> Self {
        Self {
            timeout_ms: ws.request_timeout_ms,
            follow_redirects: ws.follow_redirects,
            ssl_validate: ws.ssl_validate,
            send_no_cache: ws.send_no_cache,
        }
    }
}

/// The timeout one send uses: the interface's own value when it has one,
/// otherwise 通用设置, and the smaller of the two when both are set. This is
/// the runner's `timeout: _.min([timeout.request, timeout.global])`
/// (`dist/offline/main/runner.js` @ byte 1,986,580); `0` means no limit.
pub fn effective_timeout(api_ms: u64, settings_ms: u64) -> u64 {
    match (api_ms, settings_ms) {
        (0, global) => global,
        (api, 0) => api,
        (api, global) => api.min(global),
    }
}

impl PreparedRequest {
    /// Apply 通用设置 to a prepared request. The timeout is combined with the
    /// interface's own value, and the redirect/TLS/cache choices are carried
    /// to the client and the header map.
    pub fn with_settings(mut self, settings: &RequestSettings) -> Self {
        self.timeout_ms = effective_timeout(self.timeout_ms, settings.timeout_ms);
        self.follow_redirects = settings.follow_redirects;
        self.ssl_validate = settings.ssl_validate;
        self.send_no_cache = settings.send_no_cache;
        self
    }
}

/// The client for 通用设置's redirect and TLS choices. Clients are shared per
/// combination because building one is expensive and its policy is fixed.
pub fn client_with(follow_redirects: bool, ssl_validate: bool) -> &'static Client {
    static CLIENTS: OnceLock<
        std::sync::Mutex<std::collections::HashMap<(bool, bool), &'static Client>>,
    > = OnceLock::new();
    let cache = CLIENTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut clients = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(client) = clients.get(&(follow_redirects, ssl_validate)) {
        return client;
    }
    let redirect = if follow_redirects {
        reqwest::redirect::Policy::limited(10)
    } else {
        reqwest::redirect::Policy::none()
    };
    let client: &'static Client = Box::leak(Box::new(
        Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .redirect(redirect)
            // The original's strictSSL defaults to false.
            .danger_accept_invalid_certs(!ssl_validate)
            .gzip(true)
            .build()
            .expect("build HTTP client"),
    ));
    clients.insert((follow_redirects, ssl_validate), client);
    client
}

/// The client for everything that must always verify TLS and follow
/// redirects (the update check and download).
pub fn client() -> &'static Client {
    client_with(true, true)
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
    /// Describe a prepared request for the 请求 tab and 请求历史: the final
    /// address after variables and global query parameters, every header that
    /// will be sent, the parameters split into path and query, and the body as
    /// readable text.
    pub fn from_prepared(
        api: &ApiDef,
        env: Option<&Environment>,
        globals: &[GlobalParam],
        req: &PreparedRequest,
    ) -> Self {
        let mut sent = Self::from_api(api, env, globals);
        sent.method = req.method.clone();
        sent.url = req.url.clone();
        sent.headers = req.headers.clone();
        sent.body = prepared_body_text(&req.body);
        // The final address is the source of truth for query parameters: it
        // already contains the interface's rows, 全局参数, the API-key query
        // and anything the path placeholder resolved to.
        sent.params.retain(|param| param.location == "path");
        sent.params.extend(query_params_from_url(&req.url));
        sent
    }

    /// Best-effort snapshot from the interface definition alone. Used when
    /// preparing the request failed before a `PreparedRequest` existed: the
    /// history row still lists the parameters and headers the person meant to
    /// send, which is what makes the failure understandable.
    pub fn from_api(api: &ApiDef, env: Option<&Environment>, globals: &[GlobalParam]) -> Self {
        let url = resolve_request_url(api.url.trim(), env);
        let mut params = path_params(api, env);
        let from_url = query_params_from_url(&url);
        if from_url.is_empty() {
            params.extend(query_params_from_rows(api, env, globals));
        } else {
            params.extend(from_url);
        }
        Self {
            method: api.method.to_ascii_uppercase(),
            url,
            headers: intended_headers(api, env, globals),
            body: body_text_for(api, env),
            params,
            cookies: resolved_rows(&api.cookies, env),
            body_mode: api.body_mode.label().to_string(),
            env: env.map(|env| env.name.clone()).unwrap_or_default(),
            base_url: api.url.clone(),
        }
    }
}

fn prepared_body_text(body: &RequestBody) -> String {
    match body {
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
    }
}

/// Enabled rows with their variables resolved, in declaration order.
fn resolved_rows(rows: &[KvRow], env: Option<&Environment>) -> Vec<(String, String)> {
    rows.iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
        .map(|row| {
            (
                row.key.trim().to_string(),
                resolve_vars(row.value.trim(), env),
            )
        })
        .collect()
}

/// `{name}` placeholders that the interface fills from its 参数 table.
fn path_params(api: &ApiDef, env: Option<&Environment>) -> Vec<SentParam> {
    api.params
        .iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
        .filter(|row| api.url.contains(&format!("{{{}}}", row.key.trim())))
        .map(|row| SentParam {
            name: row.key.trim().to_string(),
            value: resolve_vars(row.value.trim(), env),
            location: "path".to_string(),
        })
        .collect()
}

/// Query parameters decoded from the final address, preserving their order.
fn query_params_from_url(url: &str) -> Vec<SentParam> {
    if let Ok(parsed) = url::Url::parse(url) {
        return parsed
            .query_pairs()
            .map(|(name, value)| SentParam {
                name: name.to_string(),
                value: value.to_string(),
                location: "query".to_string(),
            })
            .collect();
    }
    // A relative path that failed preparation still has a readable query.
    match url.split_once('?') {
        Some((_, query)) => url::form_urlencoded::parse(query.as_bytes())
            .map(|(name, value)| SentParam {
                name: name.to_string(),
                value: value.to_string(),
                location: "query".to_string(),
            })
            .collect(),
        None => Vec::new(),
    }
}

/// Query parameters as defined on the interface plus the project's Query
/// 全局参数, for an address that could not be parsed (usually a relative path
/// that failed preparation).
fn query_params_from_rows(
    api: &ApiDef,
    env: Option<&Environment>,
    globals: &[GlobalParam],
) -> Vec<SentParam> {
    let mut out: Vec<SentParam> = api
        .params
        .iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
        .filter(|row| !api.url.contains(&format!("{{{}}}", row.key.trim())))
        .map(|row| SentParam {
            name: row.key.trim().to_string(),
            value: resolve_vars(row.value.trim(), env),
            location: "query".to_string(),
        })
        .collect();
    for global in effective_global_params(api, globals) {
        if global.enabled && global.location.eq_ignore_ascii_case("Query") {
            out.push(SentParam {
                name: global.key.trim().to_string(),
                value: resolve_vars(global.value.trim(), env),
                location: "query".to_string(),
            });
        }
    }
    if api.auth.kind == AuthKind::ApiKey && api.auth.add_to == AuthAddTo::Query {
        out.push(SentParam {
            name: resolve_vars(&api.auth.key, env),
            value: resolve_vars(&api.auth.value, env),
            location: "query".to_string(),
        });
    }
    out
}

/// The headers the interface intends to send, including Cookies, auth and
/// 全局参数. Prepare failures often come from this list (an invalid name or
/// value), so the history page shows it beside the error.
fn intended_headers(
    api: &ApiDef,
    env: Option<&Environment>,
    globals: &[GlobalParam],
) -> Vec<(String, String)> {
    let mut headers = resolved_rows(&api.headers, env);
    let cookies = resolved_rows(&api.cookies, env);
    if !cookies.is_empty() {
        append_cookie_header(
            &mut headers,
            &cookies
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join("; "),
        );
    }
    let mut auth_header: Option<(String, String)> = None;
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
        AuthKind::ApiKey if api.auth.add_to == AuthAddTo::Header => {
            let key = resolve_vars(&api.auth.key, env);
            if !key.is_empty() {
                auth_header = Some((key, resolve_vars(&api.auth.value, env)));
            }
        }
        AuthKind::ApiKey => {}
    }
    if let Some((key, value)) = auth_header {
        headers.retain(|(name, _)| !name.eq_ignore_ascii_case(&key));
        headers.push((key, value));
    }
    // Header and Cookie 全局参数 are merged into this list. The scratch URL
    // only exists because the same helper also merges Query rows, which the
    // address snapshot already captures.
    let mut scratch_url = resolve_request_url(api.url.trim(), env);
    apply_global_params(
        &mut scratch_url,
        &mut headers,
        &effective_global_params(api, globals),
        env,
    );
    headers
}

fn body_text_for(api: &ApiDef, env: Option<&Environment>) -> String {
    match api.body_mode {
        BodyMode::None => String::new(),
        BodyMode::FormUrlEncoded | BodyMode::Multipart if !api.body_rows.is_empty() => api
            .body_rows
            .iter()
            .filter(|row| row.enabled && !row.key.trim().is_empty())
            .map(|row| {
                if row.kind == "file" {
                    format!("{} = 文件 {}", row.key.trim(), row.value)
                } else {
                    format!(
                        "{} = {}",
                        row.key.trim(),
                        resolve_vars(&row_wire_value(row), env)
                    )
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => resolve_vars(&api.body, env),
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
    let literal_path =
        raw.starts_with("{{") || raw.starts_with("http://") || raw.starts_with("https://");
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

/// The canonical name of a 全局参数 location. Imported or hand-edited rows
/// may carry a different case; everything else is ignored.
fn canonical_global_location(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "header" | "headers" | "请求头" => "Header",
        "cookie" | "cookies" => "Cookie",
        "query" | "queries" | "param" | "params" | "参数" => "Query",
        "body" | "请求体" => "Body",
        _ => "",
    }
}

/// Resolve the project's 全局参数 for one interface. This mirrors the
/// original's `mergeCommonParameters` (app.asar
/// node_modules/@tarslib/base/lib/utils/merge-common-parameters.cjs): names
/// are deduplicated per location with the first non-empty one winning, and an
/// interface-level override may change only its enable flag, only its value,
/// or both. Everything not overridden keeps following the project row, which
/// is why editing 全局参数 later reaches every interface.
pub fn effective_global_params(api: &ApiDef, globals: &[GlobalParam]) -> Vec<GlobalParam> {
    let mut out: Vec<GlobalParam> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    for global in globals {
        let name = global.key.trim();
        if name.is_empty() {
            continue;
        }
        let location = canonical_global_location(&global.location);
        if location.is_empty() {
            continue;
        }
        let identity = (location.to_string(), name.to_string());
        if seen.contains(&identity) {
            continue;
        }
        seen.push(identity);
        let mut row = global.clone();
        row.key = name.to_string();
        row.location = location.to_string();
        if let Some(over) = api
            .common_params
            .iter()
            .find(|over| over.name == name && over.location.eq_ignore_ascii_case(location))
        {
            if let Some(value) = &over.value {
                row.value = value.clone();
            }
            if let Some(enable) = over.enable {
                row.enabled = enable;
            }
        }
        out.push(row);
    }
    out
}

/// Build a request with the project's global parameters attached: shared
/// headers, Cookies, query flags and form body fields. Interface-level values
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

    let globals = effective_global_params(api, global_params);
    apply_global_params(&mut url, &mut headers, &globals, env);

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
    // The original merges Body 全局参数 into `bodyParameterDefinitions`, which
    // only the form-data and x-www-form-urlencoded branches write into the
    // request (HttpRequestBuilder.cjs case FormData @ 0x90e4 / @ 0x94a8 and
    // XWwwFormUrlencoded @ 0xba4b / @ 0xbc74). A raw/JSON body keeps its own
    // text, which is why the original ships the tip
    // `commonParameter.body.beginnerTips` (locale.zh-CN @ 0x4E458):
    // “Body 类型的全局参数仅对 form-data 和 x-www-form-urlencoded 形式请求有效”.
    if matches!(
        api.body_mode,
        BodyMode::FormUrlEncoded | BodyMode::Multipart
    ) {
        merge_global_form_body_params(&mut body, &globals, env);
    }

    Ok(PreparedRequest {
        method: api.method.to_ascii_uppercase(),
        url,
        headers,
        body,
        timeout_ms: api.timeout_ms,
        follow_redirects: true,
        ssl_validate: true,
        send_no_cache: false,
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

/// Whether the URL's query string already carries `key`, comparing decoded
/// names so `%E4%B8%AD` and `中` are the same key.
fn url_has_query_key(url: &str, key: &str) -> bool {
    let Some((_, query)) = url.split_once('?') else {
        return false;
    };
    let query = query.split('#').next().unwrap_or(query);
    url::form_urlencoded::parse(query.as_bytes()).any(|(name, _)| name == key)
}

/// Whether an already assembled Cookie header contains `name`.
fn cookie_name_in_headers(headers: &[(String, String)], name: &str) -> bool {
    headers
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case("cookie"))
        .flat_map(|(_, value)| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .any(|(cookie_name, _)| cookie_name.trim() == name)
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
                if !url_has_query_key(url, key) {
                    push_query(url, key, &value);
                }
            }
            "cookie" => {
                // A cookie the interface already sets wins; appending a
                // second value for the same name makes servers pick one at
                // random, which looks like the global parameter was ignored.
                if !value.is_empty()
                    && !cookie_name_in_headers(headers, key)
                    && !cookies.iter().any(|cookie| {
                        cookie
                            .split_once('=')
                            .map(|(name, _)| name == key)
                            .unwrap_or(false)
                    })
                {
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

/// Append 全局参数 Body rows to a form-data or x-www-form-urlencoded body.
/// The interface's own field with the same name wins, matching the original's
/// `mergeToParamDefinitions` (HttpRequestBuilder.cjs @ 0x73FB). Only form-data
/// and x-www-form-urlencoded bodies use these rows.
fn merge_global_form_body_params(
    body: &mut RequestBody,
    params: &[GlobalParam],
    env: Option<&Environment>,
) {
    let body_params: Vec<&GlobalParam> = params
        .iter()
        .filter(|param| {
            param.enabled
                && param.location.eq_ignore_ascii_case("body")
                && !param.key.trim().is_empty()
        })
        .collect();
    if body_params.is_empty() {
        return;
    }
    match body {
        RequestBody::Multipart(rows) => {
            for param in body_params {
                let key = param.key.trim();
                if rows.iter().any(|row| row.key.trim() == key) {
                    continue;
                }
                let value = resolve_vars(param.value.trim(), env);
                rows.push(KvRow::new(key, &value, &param.desc));
            }
        }
        RequestBody::Raw(bytes) => {
            let Ok(text) = std::str::from_utf8(bytes) else {
                return;
            };
            let mut pairs: Vec<(String, String)> = url::form_urlencoded::parse(text.as_bytes())
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            let mut changed = false;
            for param in body_params {
                let key = param.key.trim();
                if pairs.iter().any(|(name, _)| name == key) {
                    continue;
                }
                pairs.push((key.to_string(), resolve_vars(param.value.trim(), env)));
                changed = true;
            }
            if changed {
                let encoded = pairs
                    .iter()
                    .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
                    .collect::<Vec<_>>()
                    .join("&");
                *body = RequestBody::Raw(encoded.into_bytes());
            }
        }
        RequestBody::None => {
            // A form endpoint with no fields of its own still sends the
            // global Body rows; otherwise a project-level trace field would
            // silently disappear on an empty form.
            let encoded = body_params
                .iter()
                .map(|param| {
                    format!(
                        "{}={}",
                        encode(param.key.trim()),
                        encode(&resolve_vars(param.value.trim(), env))
                    )
                })
                .collect::<Vec<_>>()
                .join("&");
            if !encoded.is_empty() {
                *body = RequestBody::Raw(encoded.into_bytes());
            }
        }
    }
}

/// Send one prepared request and keep the failure's detail: the phase it
/// failed in, the root cause from the error chain, and what to check. The
/// history page stores all of it, which is what the person asked for after
/// seeing only the address on a failed record.
pub fn send_prepared_detailed(req: &PreparedRequest) -> Result<ResponseData, RequestError> {
    let started = Instant::now();
    let method = Method::from_bytes(req.method.as_bytes()).map_err(|_| {
        classify_prepare(
            format!("不支持的请求方法：{}", req.method),
            "准备请求",
            started,
        )
    })?;

    let mut builder: RequestBuilder =
        client_with(req.follow_redirects, req.ssl_validate).request(method, &req.url);
    // 0 为不限制超时时间 (the original's tips string); reqwest has no
    // “no timeout” duration, so the call is simply left unset.
    if req.timeout_ms > 0 {
        builder = builder.timeout(Duration::from_millis(req.timeout_ms));
    }

    let mut header_map = HeaderMap::new();
    for (k, v) in &req.headers {
        let name = HeaderName::from_bytes(k.as_bytes()).map_err(|_| {
            classify_prepare(
                format!("请求头名称不合法：{k}（只能包含字母、数字和 - _ . 等符号）"),
                "准备请求",
                started,
            )
        })?;
        // Write the value as UTF-8 bytes instead of `HeaderValue::from_str`,
        // which rejects everything above ASCII. A global header such as
        // `platform-user: 张三` used to be dropped here without any message,
        // so the request looked like it never carried the global parameters.
        let value = HeaderValue::from_bytes(v.as_bytes()).map_err(|_| {
            classify_prepare(
                format!("请求头 {k} 的值包含不能发送的字符：{v}"),
                "准备请求",
                started,
            )
        })?;
        header_map.append(name, value);
    }
    // 发送无缓存头: the original's system header is `Cache-Control: no-cache`
    // (runner.js @ byte 19,796,431), and a header the person typed wins.
    if req.send_no_cache && !header_map.contains_key(reqwest::header::CACHE_CONTROL) {
        header_map.insert(
            reqwest::header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        );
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
                        classify_prepare(
                            format!("无法读取文件 {}：{error}", path.to_string_lossy()),
                            "准备请求",
                            started,
                        )
                    })?;
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "file".to_string());
                    let part = reqwest::blocking::multipart::Part::bytes(bytes)
                        .file_name(name)
                        .mime_str("application/octet-stream")
                        .map_err(|error| {
                            classify_prepare(
                                format!("无法准备文件上传：{error}"),
                                "准备请求",
                                started,
                            )
                        })?;
                    form = form.part(row.key.clone(), part);
                } else {
                    form = form.text(row.key.clone(), row_wire_value(row));
                }
            }
            builder.multipart(form)
        }
    };

    let resp = builder
        .send()
        .map_err(|e| send_failure(&e, req.timeout_ms, started))?;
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

    let declared_size = resp
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok());
    // The original shows the body up to 50 MiB and refuses anything larger.
    // A declared size over the limit is enough to decide; otherwise read at
    // most one byte past the limit so a chunked response is still detected.
    let mut body_bytes = Vec::new();
    if declared_size.is_none_or(|n| n <= RESPONSE_MAX_BYTES) {
        resp.take(RESPONSE_MAX_BYTES + 1).read_to_end(&mut body_bytes).map_err(|e| RequestError {
            kind: "读取响应失败".to_string(),
            code: String::new(),
            message: e.to_string(),
            detail: format!("读取响应失败：{e}"),
            hint: "响应已经开始返回，但读取中途断开。检查网络稳定性、服务端是否提前关闭连接，或调大超时时间后重试。"
                .to_string(),
            phase: "读取响应".to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
        })?;
    }
    let read_size = body_bytes.len() as u64;
    let oversize = response_is_oversize(declared_size, read_size);
    let size = if oversize {
        declared_size.unwrap_or(read_size)
    } else {
        read_size
    };
    let body = if oversize {
        String::new()
    } else {
        String::from_utf8_lossy(&body_bytes).to_string()
    };

    Ok(ResponseData {
        status: status.as_u16(),
        status_text,
        headers,
        body,
        time_ms: elapsed,
        size,
        content_type,
        url: req.url.clone(),
        oversize,
    })
}

/// The older entry point, kept for callers that only need a sentence.
pub fn send_prepared(req: &PreparedRequest) -> Result<ResponseData, String> {
    send_prepared_detailed(req).map_err(|failure| failure.headline())
}

/// Turn a message into a structured failure at 准备请求.
pub fn prepare_failure(message: String) -> RequestError {
    classify_prepare(message, "准备请求", Instant::now())
}

/// Turn a message that has no `reqwest::Error` behind it (a detached task
/// that could not finish, for instance) into a structured failure.
pub fn failure_from_text(message: String) -> RequestError {
    classify_prepare(message, "发送请求", Instant::now())
}

fn classify_prepare(message: String, phase: &str, started: Instant) -> RequestError {
    let mut failure = RequestError::classify(message, phase);
    failure.elapsed_ms = started.elapsed().as_millis() as u64;
    failure
}

/// Classify a send failure by its root cause, not only by
/// `reqwest::Error::is_connect()`. Connection refused, DNS, TLS and an
/// unreachable network are all "connect" errors to reqwest, yet they need
/// very different advice.
fn send_failure(e: &reqwest::Error, timeout_ms: u64, started: Instant) -> RequestError {
    let causes = error_causes(e);
    let detail = causes.join("\n");
    let root = causes.last().cloned().unwrap_or_else(|| e.to_string());
    let hay = causes.join(" ").to_lowercase();
    let elapsed_ms = started.elapsed().as_millis() as u64;

    let (kind, message, hint): (&str, String, &str) = if e.is_timeout() || hay.contains("timed out")
    {
        (
            "请求超时",
            if timeout_ms == 0 {
                // 通用设置未填超时时间时，唯一会超时的是 10 秒的建连上限。
                "在 10 秒内没有建立连接（请求未设置超时时间）".to_string()
            } else {
                format!("在 {timeout_ms} ms 内没有收到响应")
            },
            "服务可能较慢或网络不通。确认地址可访问后，可以在「设置 → 通用 → 请求超时时间」调整超时再试。",
        )
    } else if hay.contains("connection refused") || hay.contains("os error 61") {
        (
            "连接被拒绝",
            root,
            "目标地址和端口没有服务在监听。确认服务已经启动，并检查地址、端口和当前环境的前置 URL。",
        )
    } else if hay.contains("dns")
        || hay.contains("lookup address")
        || hay.contains("nodename nor servname")
        || hay.contains("name or service not known")
        || hay.contains("no such host")
    {
        (
            "域名解析失败",
            root,
            "域名没有解析到地址。检查域名拼写、网络和 DNS 设置，或先用 IP 地址试一次。",
        )
    } else if hay.contains("certificate")
        || hay.contains("tls")
        || hay.contains("handshake")
        || hay.contains("ssl")
    {
        (
            "TLS 握手失败",
            root,
            "证书校验或 TLS 握手没有通过。确认服务端证书有效、域名与证书一致；自签证书需要把根证书加入系统信任。",
        )
    } else if hay.contains("network is unreachable") || hay.contains("no route to host") {
        (
            "网络不可达",
            root,
            "当前网络到目标地址没有路由。检查代理、VPN 和网络环境后重试。",
        )
    } else if hay.contains("connection reset") || hay.contains("broken pipe") {
        (
            "连接被重置",
            root,
            "连接被对端中断。可能是服务端提前关闭连接、代理超时或网络抖动；稍后重试并查看服务端日志。",
        )
    } else if e.is_redirect() {
        (
            "重定向失败",
            root,
            "重定向次数过多或目标地址无效。检查服务端返回的 Location，或把地址改成最终地址。",
        )
    } else if e.is_body() {
        (
            "请求体发送失败",
            root,
            "请求体在发送过程中被中断。检查网络、文件上传大小和服务端的请求体限制。",
        )
    } else if e.is_decode() {
        (
            "响应解码失败",
            root,
            "服务端返回的内容无法按声明的编码读取。检查响应头里的 Content-Encoding 和服务端压缩设置。",
        )
    } else if e.is_connect() {
        (
            "连接失败",
            root,
            "无法建立连接。确认地址、端口、代理和网络都正确，并检查服务是否在运行。",
        )
    } else if e.is_request() {
        (
            "请求无法发送",
            root,
            "请求在发出前被拒绝。检查地址格式、请求头和请求体是否符合 HTTP 要求。",
        )
    } else {
        (
            "请求失败",
            root,
            "检查地址、网络和服务端状态；下面的原始错误给出了具体原因。",
        )
    };

    RequestError {
        kind: kind.to_string(),
        code: RequestError::code_for_kind(kind).to_string(),
        message,
        detail,
        hint: hint.to_string(),
        phase: "发送请求".to_string(),
        elapsed_ms,
    }
}

/// Every message in the error's `source()` chain, outermost first and without
/// repeats. reqwest's Display often ends with the URL; the innermost cause is
/// what actually explains a failure.
fn error_causes(error: &(dyn std::error::Error + 'static)) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(cause) = current {
        let text = cause.to_string();
        if !text.trim().is_empty() && !out.iter().any(|line| line == &text) {
            out.push(text);
        }
        current = cause.source();
    }
    out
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

    #[test]
    fn response_bar_sizes_match_the_original() {
        // Module 48791 in 56760.806e386f.async.js: "0" / "512 B" / "1.23 K" / "1.23 M".
        assert_eq!(format_response_size(0), "0");
        assert_eq!(format_response_size(1), "1 B");
        assert_eq!(format_response_size(512), "512 B");
        assert_eq!(format_response_size(1023), "1023 B");
        assert_eq!(format_response_size(1024), "1.00 K");
        assert_eq!(format_response_size(1536), "1.50 K");
        assert_eq!(format_response_size(1024 * 1024 - 1), "1024.00 K");
        assert_eq!(format_response_size(1024 * 1024), "1.00 M");
        assert_eq!(format_response_size(3 * 1024 * 1024 / 2), "1.50 M");
    }

    #[test]
    fn response_bar_times_match_the_original() {
        // Module 48791: blank when unknown, "N ms" up to 1000, "X.XX s" above.
        assert_eq!(format_response_time(0), "");
        assert_eq!(format_response_time(1), "1 ms");
        assert_eq!(format_response_time(999), "999 ms");
        assert_eq!(format_response_time(1000), "1000 ms");
        assert_eq!(format_response_time(1001), "1.00 s");
        assert_eq!(format_response_time(2345), "2.35 s");
    }

    #[test]
    fn body_size_uses_the_viewer_units() {
        // Module 398340 `en`: "512B" / "1.23KB" / "1.23MB", no space.
        assert_eq!(format_body_size(0), "0B");
        assert_eq!(format_body_size(512), "512B");
        assert_eq!(format_body_size(1536), "1.50KB");
        assert_eq!(format_body_size(3 * 1024 * 1024 / 2), "1.50MB");
    }

    #[test]
    fn responses_over_50_mib_are_refused() {
        // v = 0x3200000 = 52,428,800 = 50 MiB; the comparison is strict.
        assert_eq!(RESPONSE_MAX_BYTES, 52_428_800);
        assert!(!response_is_oversize(None, RESPONSE_MAX_BYTES));
        assert!(response_is_oversize(None, RESPONSE_MAX_BYTES + 1));
        assert!(!response_is_oversize(Some(RESPONSE_MAX_BYTES), 0));
        assert!(response_is_oversize(Some(RESPONSE_MAX_BYTES + 1), 0));
    }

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
        // Body 全局参数 only ride form-data / x-www-form-urlencoded requests
        // in the original, so this JSON body keeps just its own field.
        assert!(!text.contains("trace"), "{text}");
        assert!(text.contains("\"name\":\"Ada\""), "{text}");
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
        let sent = SentRequest::from_prepared(&api, Some(&env), &params, &req);
        assert_eq!(sent.method, "GET");
        assert!(sent.url.contains("/users?source=rustapi"), "{}", sent.url);
        assert!(
            sent.params
                .iter()
                .any(|p| p.name == "source" && p.value == "rustapi" && p.location == "query"),
            "{:?}",
            sent.params
        );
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
            follow_redirects: true,
            ssl_validate: true,
            send_no_cache: false,
        };
        let error = send_prepared(&req).expect_err("a header name with Chinese is invalid");
        assert!(error.contains("请求头名称不合法"), "{error}");
    }

    #[test]
    fn a_detailed_failure_names_the_phase_and_the_cause() {
        let req = PreparedRequest {
            method: "GET".to_string(),
            url: "http://127.0.0.1:1/ping".to_string(),
            headers: vec![("坏名字".to_string(), "value".to_string())],
            body: RequestBody::None,
            timeout_ms: 1_000,
            follow_redirects: true,
            ssl_validate: true,
            send_no_cache: false,
        };
        let failure =
            send_prepared_detailed(&req).expect_err("a header name with Chinese is invalid");
        assert_eq!(failure.kind, "请求头不合法");
        assert_eq!(failure.phase, "准备请求");
        assert!(failure.hint.contains("请求头"), "{}", failure.hint);
        assert!(failure.headline().contains("请求头名称不合法"));
    }

    #[test]
    fn prepare_failures_are_classified_with_a_hint() {
        let missing = prepare_failure("请求地址为空".to_string());
        assert_eq!(missing.kind, "缺少请求地址");
        assert!(!missing.hint.is_empty());
        let bad = prepare_failure("地址需要以 http:// 或 https:// 开头：/x".to_string());
        assert_eq!(bad.kind, "地址格式错误");
        assert!(bad.hint.contains("前置 URL"), "{}", bad.hint);
    }

    #[test]
    fn error_causes_reach_the_root_cause() {
        #[derive(Debug)]
        struct Outer(std::io::Error);
        impl std::fmt::Display for Outer {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "error sending request")
            }
        }
        impl std::error::Error for Outer {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&self.0)
            }
        }

        let inner = std::io::Error::new(
            std::io::ErrorKind::Other,
            "Connection refused (os error 61)",
        );
        let causes = error_causes(&Outer(inner));
        assert_eq!(
            causes,
            vec![
                "error sending request".to_string(),
                "Connection refused (os error 61)".to_string()
            ]
        );
    }

    #[test]
    fn sent_request_lists_path_and_query_parameters() {
        let env = Environment {
            vars: vec![KvRow::new("baseUrl", "https://api.test", "")],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "路径参数");
        api.url = "{{baseUrl}}/users/{id}".to_string();
        api.params = vec![KvRow::new("id", "42", ""), KvRow::new("limit", "10", "")];
        let req = prepare_with(&api, Some(&env), &[]).unwrap();
        let sent = SentRequest::from_prepared(&api, Some(&env), &[], &req);
        let path = sent
            .params
            .iter()
            .find(|p| p.name == "id")
            .expect("path parameter");
        assert_eq!(path.value, "42");
        assert_eq!(path.location, "path");
        let query = sent
            .params
            .iter()
            .find(|p| p.name == "limit")
            .expect("query parameter");
        assert_eq!(query.value, "10");
        assert_eq!(query.location, "query");
        assert_eq!(sent.base_url, "{{baseUrl}}/users/{id}");
    }

    #[test]
    fn a_failed_relative_address_still_lists_its_query() {
        // Preparing this address fails (no scheme), so the history snapshot
        // comes from the definition; its query must still be readable.
        let mut api = ApiDef::empty(1, 1, "relative");
        api.url = "/users?x=1".to_string();
        let sent = SentRequest::from_api(&api, None, &[]);
        assert_eq!(sent.url, "/users?x=1");
        assert_eq!(sent.base_url, "/users?x=1");
        assert!(
            sent.params
                .iter()
                .any(|param| param.name == "x" && param.value == "1"),
            "{:?}",
            sent.params
        );
        assert_eq!(sent.method, "GET");
    }

    #[test]
    fn a_refused_connection_is_named_with_a_hint() {
        let req = PreparedRequest {
            method: "GET".to_string(),
            url: "http://127.0.0.1:1/ping".to_string(),
            headers: Vec::new(),
            body: RequestBody::None,
            timeout_ms: 2_000,
            follow_redirects: true,
            ssl_validate: true,
            send_no_cache: false,
        };
        let failure = send_prepared_detailed(&req).expect_err("nothing listens on port 1");
        assert_eq!(failure.kind, "连接被拒绝", "{:?}", failure);
        assert_eq!(failure.phase, "发送请求");
        assert!(!failure.detail.is_empty());
        assert!(failure.hint.contains("服务"), "{}", failure.hint);
        assert!(failure.headline().contains("连接被拒绝"));
        // A refused localhost connection can finish inside one millisecond, so
        // the recorded time may legitimately be 0 on a fast Linux runner.
        assert!(failure.elapsed_ms <= 2_000);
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
    fn effective_globals_dedupe_by_name_and_keep_the_first_value() {
        let api = ApiDef::empty(1, 1, "dedupe");
        let globals = vec![
            GlobalParam::new("header", "X-A", "first", ""),
            GlobalParam::new("Header", "X-A", "second", ""),
            GlobalParam::new("Header", "  ", "ignored", ""),
            GlobalParam::new("query", "q", "1", ""),
            GlobalParam::new("Body", "trace", "t", ""),
        ];
        let effective = effective_global_params(&api, &globals);
        assert_eq!(effective.len(), 3, "{effective:?}");
        assert_eq!(effective[0].key, "X-A");
        assert_eq!(effective[0].value, "first");
        assert_eq!(effective[1].location, "Query");
        assert_eq!(effective[2].location, "Body");
    }

    #[test]
    fn interface_overrides_change_only_the_global_row_they_name() {
        let env = Environment {
            vars: vec![KvRow::new("baseUrl", "https://api.test", "")],
            ..env()
        };
        let mut api = ApiDef::empty(1, 1, "overrides");
        api.url = "{{baseUrl}}/users".to_string();
        // The interface replaces the project token and turns the disabled
        // project toggle back on, while leaving the project Cookie untouched.
        api.set_common_override("Header", "X-Token", Some("interface-token".into()), None);
        api.set_common_override("Header", "X-Optional", None, Some(true));
        api.set_common_override("Query", "source", None, Some(false));
        let mut optional = GlobalParam::new("Header", "X-Optional", "project-optional", "");
        optional.enabled = false;
        let globals = vec![
            GlobalParam::new("Header", "X-Token", "project-token", ""),
            optional,
            GlobalParam::new("Query", "source", "project-source", ""),
            GlobalParam::new("Cookie", "session", "project-session", ""),
        ];
        let req = prepare_with(&api, Some(&env), &globals).unwrap();
        let header = |name: &str| {
            req.headers
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(header("X-Token"), Some("interface-token"));
        assert_eq!(header("X-Optional"), Some("project-optional"));
        assert!(!req.url.contains("source="), "{}", req.url);
        let cookie = header("Cookie").unwrap_or_default();
        assert!(cookie.contains("session=project-session"), "{cookie}");
    }

    #[test]
    fn interface_cookie_wins_over_a_global_cookie_with_the_same_name() {
        let env = Environment {
            id: 0,
            name: "test".to_string(),
            vars: Vec::new(),
        };
        let mut api = ApiDef::empty(1, 1, "cookie clash");
        api.url = "https://api.test/ping".to_string();
        api.headers = vec![KvRow::new("Cookie", "session=interface", "")];
        let globals = vec![
            GlobalParam::new("Cookie", "session", "global", ""),
            GlobalParam::new("Cookie", "theme", "dark", ""),
        ];
        let req = prepare_with(&api, Some(&env), &globals).unwrap();
        let cookie = req
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("cookie"))
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        assert_eq!(cookie, "session=interface; theme=dark");
    }

    #[test]
    fn query_global_is_not_duplicated_by_a_similar_interface_key() {
        let env = Environment {
            id: 0,
            name: "test".to_string(),
            vars: Vec::new(),
        };
        let mut api = ApiDef::empty(1, 1, "query");
        api.url = "https://api.test/ping?userid=7".to_string();
        api.params = vec![KvRow::new("id", "7", "")];
        let globals = vec![GlobalParam::new("Query", "id", "global", "")];
        let req = prepare_with(&api, Some(&env), &globals).unwrap();
        // `userid` is a different parameter, so `id` must still be appended.
        assert!(
            req.url.contains("id=global") || req.url.contains("id=7"),
            "{}",
            req.url
        );
        assert_eq!(req.url.matches("id=").count(), 2, "{}", req.url);
    }

    #[test]
    fn body_global_does_not_touch_a_json_body() {
        // The original merges Body 全局参数 only into form-data and
        // x-www-form-urlencoded bodies (HttpRequestBuilder.cjs FormData @
        // 0x90e4/0x94a8, XWwwFormUrlencoded @ 0xba4b/0xbc74); a raw/JSON body
        // is sent exactly as the interface wrote it. The locale tip is
        // `commonParameter.body.beginnerTips` @ 0x4E458.
        let env = Environment {
            id: 0,
            name: "test".to_string(),
            vars: Vec::new(),
        };
        let mut api = ApiDef::empty(1, 1, "body");
        api.url = "https://api.test/ping".to_string();
        api.body_mode = BodyMode::Json;
        api.body = "{\"trace\":\"interface\",\"name\":\"Ada\"}".to_string();
        api.set_common_override("Body", "trace", Some("override".into()), None);
        let globals = vec![
            GlobalParam::new("Body", "trace", "global", ""),
            GlobalParam::new("Body", "tenant", "acme", ""),
        ];
        let req = prepare_with(&api, Some(&env), &globals).unwrap();
        let RequestBody::Raw(bytes) = &req.body else {
            panic!("expected JSON");
        };
        let text = String::from_utf8_lossy(bytes);
        assert_eq!(text, api.body);
        assert!(!text.contains("tenant"), "{text}");
        assert!(!text.contains("override"), "{text}");
    }

    #[test]
    fn global_body_param_fills_an_urlencoded_form_field() {
        let env = Environment {
            id: 0,
            name: "test".to_string(),
            vars: Vec::new(),
        };
        let mut api = ApiDef::empty(1, 1, "form");
        api.url = "https://api.test/ping".to_string();
        api.body_mode = BodyMode::FormUrlEncoded;
        api.body_rows = vec![KvRow::new("name", "Ada", "")];
        let globals = vec![
            GlobalParam::new("Body", "name", "ignored", ""),
            GlobalParam::new("Body", "tenant", "acme", ""),
        ];
        let req = prepare_with(&api, Some(&env), &globals).unwrap();
        let RequestBody::Raw(bytes) = &req.body else {
            panic!("expected an urlencoded body");
        };
        let text = String::from_utf8_lossy(bytes);
        assert!(text.contains("name=Ada"), "{text}");
        assert!(text.contains("tenant=acme"), "{text}");
        assert_eq!(text.matches("name=").count(), 1, "{text}");
    }

    #[test]
    fn global_body_param_fills_a_multipart_field() {
        let env = Environment {
            id: 0,
            name: "test".to_string(),
            vars: Vec::new(),
        };
        let mut api = ApiDef::empty(1, 1, "multipart");
        api.url = "https://api.test/upload".to_string();
        api.body_mode = BodyMode::Multipart;
        api.body_rows = vec![KvRow::new("file", "/tmp/a.bin", "")];
        let globals = vec![
            GlobalParam::new("Body", "file", "ignored", ""),
            GlobalParam::new("Body", "trace", "t-1", ""),
        ];
        let req = prepare_with(&api, Some(&env), &globals).unwrap();
        let RequestBody::Multipart(rows) = &req.body else {
            panic!("expected multipart rows");
        };
        assert!(rows
            .iter()
            .any(|row| row.key == "file" && row.value == "/tmp/a.bin"));
        assert!(rows
            .iter()
            .any(|row| row.key == "trace" && row.value == "t-1"));
        assert_eq!(rows.iter().filter(|row| row.key == "file").count(), 1);
    }

    #[test]
    fn global_body_param_creates_an_empty_urlencoded_body() {
        let env = Environment {
            id: 0,
            name: "test".to_string(),
            vars: Vec::new(),
        };
        let mut api = ApiDef::empty(1, 1, "empty form");
        api.url = "https://api.test/ping".to_string();
        api.body_mode = BodyMode::FormUrlEncoded;
        let globals = vec![GlobalParam::new("Body", "tenant", "acme", "")];
        let req = prepare_with(&api, Some(&env), &globals).unwrap();
        let RequestBody::Raw(bytes) = &req.body else {
            panic!("expected the global field to create a body");
        };
        assert_eq!(String::from_utf8_lossy(bytes), "tenant=acme");
    }

    #[test]
    fn timeout_is_the_smaller_of_the_interface_and_the_setting() {
        // runner.js @ 1,986,580: timeout = _.min([request, global]); 0 means
        // no limit, so the other side wins instead of collapsing to 0.
        assert_eq!(effective_timeout(0, 300_000), 300_000);
        assert_eq!(effective_timeout(30_000, 300_000), 30_000);
        assert_eq!(effective_timeout(90_000, 300_000), 90_000);
        assert_eq!(effective_timeout(0, 0), 0);
        assert_eq!(effective_timeout(1_000, 0), 1_000);
    }

    #[test]
    fn general_settings_reach_a_prepared_request() {
        let mut api = ApiDef::empty(1, 1, "settings");
        api.url = "https://example.test/users".to_string();
        api.timeout_ms = 0;
        let settings = RequestSettings {
            timeout_ms: 300_000,
            follow_redirects: false,
            ssl_validate: true,
            send_no_cache: true,
        };
        let req = prepare(&api, None).unwrap().with_settings(&settings);
        assert_eq!(req.timeout_ms, 300_000);
        assert!(!req.follow_redirects);
        assert!(req.ssl_validate);
        assert!(req.send_no_cache);

        api.timeout_ms = 5_000;
        let req = prepare(&api, None).unwrap().with_settings(&settings);
        assert_eq!(req.timeout_ms, 5_000);
    }

    #[test]
    fn a_client_is_shared_per_redirect_and_tls_choice() {
        // Building a client is expensive; the same choice must return the
        // same client, and each combination must be buildable.
        let plain = client_with(true, false);
        assert!(std::ptr::eq(plain, client_with(true, false)));
        let strict = client_with(false, true);
        assert!(!std::ptr::eq(plain, strict));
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
