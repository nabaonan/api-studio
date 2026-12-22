//! Workspace data model: APIs, folders, environments, suites and run reports.

use serde::{Deserialize, Serialize};

pub type Id = u64;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct KvRow {
    pub enabled: bool,
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub desc: String,
    /// The row's parameter type. The original lets every body row choose
    /// string / integer / boolean / number / file / array / object or a
    /// referenced model; older rows and query rows default to string.
    #[serde(default = "default_kv_kind")]
    pub kind: String,
    /// Whether the parameter definition marks this row as required. This is
    /// separate from `enabled`, which controls whether it is sent.
    #[serde(default)]
    pub required: bool,
    /// The elements of an `array` row or the fields of an `object` row. Each
    /// child has its own type, so an object value can be a file, an array or
    /// another object, matching the original's nested editor.
    #[serde(default)]
    pub children: Vec<KvRow>,
}

fn default_kv_kind() -> String {
    "string".to_string()
}

impl KvRow {
    pub fn new(key: &str, value: &str, desc: &str) -> Self {
        Self {
            enabled: true,
            key: key.to_string(),
            value: value.to_string(),
            desc: desc.to_string(),
            kind: default_kv_kind(),
            required: false,
            children: Vec::new(),
        }
    }
    pub fn empty() -> Self {
        Self {
            enabled: true,
            key: String::new(),
            value: String::new(),
            desc: String::new(),
            kind: default_kv_kind(),
            required: false,
            children: Vec::new(),
        }
    }
    /// A row the person has not filled in yet. These are editor placeholders,
    /// not parameters: they must never be counted or shown next to a real row
    /// as if they were another parameter.
    pub fn is_blank(&self) -> bool {
        self.key.trim().is_empty()
            && self.value.trim().is_empty()
            && self.desc.trim().is_empty()
            && self.children.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyMode {
    None,
    Json,
    Xml,
    Text,
    Binary,
    GraphQL,
    Msgpack,
    FormUrlEncoded,
    Multipart,
}

impl BodyMode {
    pub fn label(self) -> &'static str {
        match self {
            BodyMode::None => "none",
            BodyMode::Json => "JSON",
            BodyMode::Xml => "XML",
            BodyMode::Text => "Text",
            BodyMode::Binary => "Binary",
            BodyMode::GraphQL => "GraphQL",
            BodyMode::Msgpack => "msgpack",
            BodyMode::FormUrlEncoded => "x-www-form-urlencoded",
            BodyMode::Multipart => "form-data",
        }
    }
    /// Whether the mode is edited as a key/value table instead of a raw
    /// text area.
    pub fn is_form(self) -> bool {
        matches!(self, BodyMode::FormUrlEncoded | BodyMode::Multipart)
    }
    pub fn content_type(self) -> &'static str {
        match self {
            BodyMode::None => "",
            BodyMode::Json | BodyMode::GraphQL => "application/json",
            BodyMode::Xml => "application/xml",
            BodyMode::Text => "text/plain; charset=utf-8",
            BodyMode::Binary => "application/octet-stream",
            BodyMode::Msgpack => "application/msgpack",
            BodyMode::FormUrlEncoded => "application/x-www-form-urlencoded",
            BodyMode::Multipart => "multipart/form-data",
        }
    }
    /// The order the original shows them in: none, form-data,
    /// x-www-form-urlencoded, JSON, XML, Text, Binary, GraphQL, msgpack.
    pub fn all() -> [BodyMode; 9] {
        [
            BodyMode::None,
            BodyMode::Multipart,
            BodyMode::FormUrlEncoded,
            BodyMode::Json,
            BodyMode::Xml,
            BodyMode::Text,
            BodyMode::Binary,
            BodyMode::GraphQL,
            BodyMode::Msgpack,
        ]
    }
}

/// The types a body or query parameter can have, in the original's order.
pub const PARAM_TYPES: [&str; 8] = [
    "string",
    "integer",
    "boolean",
    "number",
    "file",
    "array",
    "object",
    "引用模型",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthKind {
    None,
    Bearer,
    Basic,
    ApiKey,
}

impl AuthKind {
    pub fn label(self) -> &'static str {
        match self {
            AuthKind::None => "无认证",
            AuthKind::Bearer => "Bearer Token",
            AuthKind::Basic => "Basic Auth",
            AuthKind::ApiKey => "API Key",
        }
    }
    pub fn all() -> [AuthKind; 4] {
        [
            AuthKind::None,
            AuthKind::Bearer,
            AuthKind::Basic,
            AuthKind::ApiKey,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthAddTo {
    Header,
    Query,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Auth {
    pub kind: AuthKind,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "default_auth_add_to")]
    pub add_to: AuthAddTo,
}

fn default_auth_add_to() -> AuthAddTo {
    AuthAddTo::Header
}

impl Default for Auth {
    fn default() -> Self {
        Self {
            kind: AuthKind::None,
            token: String::new(),
            username: String::new(),
            password: String::new(),
            key: String::new(),
            value: String::new(),
            add_to: AuthAddTo::Header,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssertKind {
    StatusEquals,
    JsonPathEquals,
    BodyContains,
    ResponseTimeLt,
    HeaderEquals,
}

impl AssertKind {
    pub fn label(self) -> &'static str {
        match self {
            AssertKind::StatusEquals => "状态码等于",
            AssertKind::JsonPathEquals => "JSON 路径等于",
            AssertKind::BodyContains => "响应体包含",
            AssertKind::ResponseTimeLt => "响应时间小于 (ms)",
            AssertKind::HeaderEquals => "响应头等于",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            AssertKind::StatusEquals => "200",
            AssertKind::JsonPathEquals => "$.data.id",
            AssertKind::BodyContains => "success",
            AssertKind::ResponseTimeLt => "1000",
            AssertKind::HeaderEquals => "content-type: application/json",
        }
    }
    pub fn all() -> [AssertKind; 5] {
        [
            AssertKind::StatusEquals,
            AssertKind::JsonPathEquals,
            AssertKind::BodyContains,
            AssertKind::ResponseTimeLt,
            AssertKind::HeaderEquals,
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Assertion {
    pub enabled: bool,
    pub kind: AssertKind,
    pub target: String,
    pub expected: String,
}

impl Assertion {
    pub fn new(kind: AssertKind, target: &str, expected: &str) -> Self {
        Self {
            enabled: true,
            kind,
            target: target.to_string(),
            expected: expected.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ResponseData {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub time_ms: u64,
    pub size: u64,
    pub content_type: String,
    #[serde(default)]
    pub url: String,
}

impl ResponseData {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    pub fn is_json(&self) -> bool {
        self.content_type.to_ascii_lowercase().contains("json")
            || serde_json::from_str::<serde_json::Value>(&self.body).is_ok()
    }
}

/// A saved example of an interface: its own parameters, headers and body,
/// run against the interface's assertions. Apifox keeps these beside the
/// interface as "测试用例".
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApiCase {
    pub id: Id,
    pub name: String,
    /// The case's group on the 测试用例 tab: 正向 / 负向 / 边界值 / 安全性 / 其他.
    #[serde(default = "default_case_group")]
    pub group: String,
    /// Empty: use the interface's address.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub params: Vec<KvRow>,
    #[serde(default)]
    pub headers: Vec<KvRow>,
    /// The body type, mirroring 编辑 mode: none, form-data,
    /// x-www-form-urlencoded, JSON, XML, Text, Binary, GraphQL or msgpack.
    #[serde(default = "default_body_mode")]
    pub body_mode: BodyMode,
    #[serde(default)]
    pub body: String,
    /// Key/value rows for a form-data or x-www-form-urlencoded case body.
    #[serde(default)]
    pub body_rows: Vec<KvRow>,
    /// Cookie rows, sent as one `Cookie` header when the case runs.
    #[serde(default)]
    pub cookies: Vec<KvRow>,
    /// The case's own auth; new cases inherit the interface's auth.
    #[serde(default)]
    pub auth: Auth,
    /// Empty: use the interface's assertions.
    #[serde(default)]
    pub assertions: Vec<Assertion>,
    #[serde(default)]
    pub last_response: Option<ResponseData>,
    #[serde(default)]
    pub last_passed: Option<bool>,
    #[serde(default)]
    pub last_checked: String,
}

impl ApiCase {
    /// A first case that inherits the interface as it is now.
    pub fn new(id: Id, name: &str, api: &ApiDef) -> Self {
        Self {
            id,
            name: name.to_string(),
            group: default_case_group(),
            url: String::new(),
            params: api.params.clone(),
            headers: api.headers.clone(),
            body_mode: api.body_mode,
            body: if api.body_mode.is_form() {
                api.body.clone()
            } else {
                crate::mock::format_json(&api.body)
            },
            body_rows: api.body_rows.clone(),
            cookies: api.cookies.clone(),
            auth: api.auth.clone(),
            assertions: Vec::new(),
            last_response: None,
            last_passed: None,
            last_checked: String::new(),
        }
    }
}

/// The groups an interface's test cases can be filed under, in the order the
/// 测试用例 tab shows them. "全部" is the unfiltered view, not a group a case
/// can be saved into.
pub const CASE_GROUPS: [&str; 5] = ["正向", "负向", "边界值", "安全性", "其他"];

pub fn default_case_group() -> String {
    CASE_GROUPS[0].to_string()
}

/// What kind of interface a tree item is. HTTP is the default; WebSocket
/// interfaces share the same tree, editing and docs, but have their own
/// connect/send panel instead of a one-shot request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ApiKind {
    #[default]
    Http,
    WebSocket,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WsMessage {
    /// "sent", "received", "system" or "error".
    pub kind: String,
    pub text: String,
    pub at: String,
}

/// One field of a response body's structure, recursively nested for objects
/// and arrays ("返回响应 → Body" in the original).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResponseField {
    pub name: String,
    #[serde(default = "default_field_type")]
    pub kind: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub example: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub children: Vec<ResponseField>,
}

impl ResponseField {
    pub fn new(name: &str, kind: &str) -> Self {
        Self {
            name: name.to_string(),
            kind: kind.to_string(),
            required: false,
            example: String::new(),
            description: String::new(),
            children: Vec::new(),
        }
    }
}

/// One named sample body under a response ("示例数据"), so a response can
/// keep several examples: success, empty list, an error case, and so on.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResponseExample {
    pub name: String,
    #[serde(default)]
    pub body: String,
    /// The optional note under the example, shown in the docs page.
    #[serde(default)]
    pub description: String,
    /// The key OpenAPI uses for this example when the interface is exported.
    #[serde(default)]
    pub oas_key: String,
    /// The example's OpenAPI extension object as JSON text. The original
    /// spreads it into the example object (`...oasExtensions`), so its keys
    /// sit beside `summary`/`value` on export
    /// (local-server-impl.js convertResponses @ 55,987).
    #[serde(default)]
    pub oas_extensions: String,
}

impl ResponseExample {
    pub fn new(name: &str, body: &str) -> Self {
        Self {
            name: name.to_string(),
            body: body.to_string(),
            description: String::new(),
            oas_key: String::new(),
            oas_extensions: String::new(),
        }
    }
}

/// One declared response header of a status, e.g. `Retry-After: 1`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResponseHeader {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_field_type")]
    pub kind: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub example: String,
    #[serde(default)]
    pub description: String,
}

impl ResponseHeader {
    pub fn new(name: &str, example: &str) -> Self {
        Self {
            name: name.to_string(),
            kind: "string".to_string(),
            required: false,
            example: example.to_string(),
            description: String::new(),
        }
    }

    pub fn empty() -> Self {
        Self::new("", "")
    }
}

/// A response definition: status code, content type, declared headers, the
/// body's field structure and any number of saved example bodies.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResponseDefinition {
    #[serde(default = "default_mock_status")]
    pub status: u16,
    #[serde(default)]
    pub name: String,
    /// The status's explanation from the imported document, e.g.
    /// "Locked (SESSION_BUSY)". Kept apart from the short tab label.
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_content_type")]
    pub content_type: String,
    #[serde(default)]
    pub headers: Vec<ResponseHeader>,
    #[serde(default)]
    pub fields: Vec<ResponseField>,
    #[serde(default)]
    pub examples: Vec<ResponseExample>,
    #[serde(default)]
    pub selected_example: usize,
}

fn default_content_type() -> String {
    "application/json".to_string()
}

impl ResponseDefinition {
    pub fn new(status: u16, name: &str) -> Self {
        Self {
            status,
            name: name.to_string(),
            description: String::new(),
            content_type: default_content_type(),
            headers: Vec::new(),
            fields: Vec::new(),
            examples: Vec::new(),
            selected_example: 0,
        }
    }

    /// A first example, made from whatever response sample the interface
    /// already holds, so opening the response editor never starts empty.
    pub fn seeded(status: u16, name: &str, body: &str) -> Self {
        let mut response = Self::new(status, name);
        if !body.trim().is_empty() {
            let body = crate::mock::format_json(body);
            response.fields = fields_from_json(&body);
            response
                .examples
                .push(ResponseExample::new("成功示例", &body));
        }
        response
    }

    pub fn selected_body(&self) -> &str {
        self.examples
            .get(self.selected_example)
            .map(|e| e.body.as_str())
            .or_else(|| self.examples.first().map(|e| e.body.as_str()))
            .unwrap_or("")
    }

    /// The original example dialog rejects a key another example of the same
    /// response already uses: the oasKey validator at
    /// `2527.4ac45ab4.async.js` byte 16,308 fails with `Duplicate OAS key`.
    /// `skip` is the example being edited, so its own key is not a clash.
    pub fn oas_key_taken(&self, skip: Option<usize>, key: &str) -> bool {
        let key = key.trim();
        !key.is_empty()
            && self
                .examples
                .iter()
                .enumerate()
                .any(|(index, example)| Some(index) != skip && example.oas_key.trim() == key)
    }
}

/// Best-effort field list for a JSON sample: top-level object keys with the
/// matching type and example value. It is only a starting point the person
/// can edit further.
pub fn fields_from_json(body: &str) -> Vec<ResponseField> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return Vec::new();
    };
    fields_from_value(&value, 0)
}

fn fields_from_value(value: &serde_json::Value, depth: usize) -> Vec<ResponseField> {
    let object = match value {
        serde_json::Value::Object(map) => map,
        serde_json::Value::Array(items) => {
            // A list's structure is driven by its first item, so the editor
            // can still describe the fields each item carries.
            return items
                .first()
                .map(|first| fields_from_value(first, depth))
                .unwrap_or_default();
        }
        _ => return Vec::new(),
    };
    if depth > 4 {
        return Vec::new();
    }
    object
        .iter()
        .map(|(name, value)| {
            let kind = match value {
                serde_json::Value::Object(_) => "object",
                serde_json::Value::Array(_) => "array",
                serde_json::Value::Bool(_) => "boolean",
                serde_json::Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
                serde_json::Value::Number(_) => "number",
                serde_json::Value::Null => "string",
                serde_json::Value::String(_) => "string",
            };
            let example = match value {
                serde_json::Value::String(text) => text.clone(),
                serde_json::Value::Null => String::new(),
                other => other.to_string(),
            };
            ResponseField {
                name: name.clone(),
                kind: kind.to_string(),
                required: false,
                example,
                description: String::new(),
                children: if depth < 4 {
                    fields_from_value(value, depth + 1)
                } else {
                    Vec::new()
                },
            }
        })
        .collect()
}

/// A snapshot of one outgoing request, ready to display in the 请求 tab.
/// Kept in memory only, and rebuilt for every send.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SentRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// The body as text, or a short description for form / file bodies.
    pub body: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApiDef {
    pub id: Id,
    pub name: String,
    pub folder: Id,
    /// The request that was last sent, kept so the 请求 tab can show exactly
    /// which method, address and headers (including 全局参数) went out. It is
    /// not saved: it describes one send, not the interface definition.
    #[serde(skip)]
    pub last_sent: Option<SentRequest>,
    #[serde(default)]
    pub kind: ApiKind,
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub params: Vec<KvRow>,
    #[serde(default)]
    pub headers: Vec<KvRow>,
    /// Cookie rows, packed into one `Cookie` header when the interface is
    /// sent, the same way Apifox's Cookie tab works.
    #[serde(default)]
    pub cookies: Vec<KvRow>,
    /// This interface's overrides for the project's 全局参数. Only a changed
    /// name/value or enable flag is stored; the rest still uses the project
    /// default, so editing the project row updates every interface that did
    /// not override it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub common_params: Vec<CommonParamOverride>,
    #[serde(default = "default_body_mode")]
    pub body_mode: BodyMode,
    #[serde(default)]
    pub body: String,
    /// The key/value rows of a form-data or x-www-form-urlencoded body,
    /// each with its own type.
    #[serde(default)]
    pub body_rows: Vec<KvRow>,
    /// Named bodies imported from an OpenAPI media type's `examples` map,
    /// shown as the “示例” tabs above the body editor. The selected entry is
    /// the one the editor shows and a send uses; older interfaces have none.
    #[serde(default)]
    pub body_examples: Vec<ResponseExample>,
    /// Which request-body example the editor has open. Persisted so reopening
    /// the page keeps the selected sample.
    #[serde(default)]
    pub selected_body_example: usize,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub tests: Vec<Assertion>,
    /// Kept beside the interface, like Apifox's "测试用例" tab.
    #[serde(default)]
    pub cases: Vec<ApiCase>,
    /// What the docs preview shows under "返回响应".
    #[serde(default)]
    pub response_example: String,
    /// The editable response definitions: status, structure and examples.
    /// Empty for older interfaces; the docs view then falls back to
    /// `response_example`.
    #[serde(default)]
    pub responses: Vec<ResponseDefinition>,
    /// Which status the docs preview has open. Persisted with the interface
    /// so reopening the page shows the status the person was reading.
    #[serde(default)]
    pub selected_response: usize,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub mock_enabled: bool,
    #[serde(default = "default_mock_status")]
    pub mock_status: u16,
    #[serde(default)]
    pub mock_body: String,
    #[serde(default)]
    pub mock_delay_ms: u64,
    /// Named, conditional Mock responses configured on the Mock tab.
    #[serde(default)]
    pub mock_expectations: Vec<MockExpectation>,
    #[serde(default)]
    pub last_response: Option<ResponseData>,
    /// The last send's failure, shown in the response pane.
    #[serde(default)]
    pub last_error: Option<String>,
    /// A short transcript kept beside a WebSocket interface.
    #[serde(default)]
    pub ws_messages: Vec<WsMessage>,
}

fn default_body_mode() -> BodyMode {
    BodyMode::None
}
fn default_timeout() -> u64 {
    30_000
}
fn default_mock_status() -> u16 {
    200
}

impl ApiDef {
    /// Switch the open request-body example, first saving whatever is in the
    /// editor into the example that was open. The original keeps one value
    /// per examples-map entry, so switching tabs must not drop an edit.
    pub fn select_body_example(&mut self, index: usize) {
        if self.body_examples.is_empty() {
            return;
        }
        let index = index.min(self.body_examples.len() - 1);
        if let Some(current) = self.body_examples.get_mut(self.selected_body_example) {
            current.body = self.body.clone();
        }
        if let Some(next) = self.body_examples.get(index) {
            self.body = next.body.clone();
        }
        self.selected_body_example = index;
    }

    /// Replace the request body and keep the open example in step, so the
    /// “示例” tab that is highlighted always shows what the editor holds.
    pub fn set_body_text(&mut self, body: &str) {
        self.body = body.to_string();
        if let Some(example) = self.body_examples.get_mut(self.selected_body_example) {
            example.body = self.body.clone();
        }
    }

    /// The interface's saved override for one project 全局参数, if any.
    pub fn common_override(&self, location: &str, name: &str) -> Option<&CommonParamOverride> {
        self.common_params
            .iter()
            .find(|row| row.location.eq_ignore_ascii_case(location) && row.name == name)
    }

    /// Write one field of an interface-level 全局参数 override. Only the
    /// fields that differ from the project row are kept; clearing both drops
    /// the row so the interface follows the project again.
    pub fn set_common_override(
        &mut self,
        location: &str,
        name: &str,
        value: Option<String>,
        enable: Option<bool>,
    ) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(row) = self
            .common_params
            .iter_mut()
            .find(|row| row.location.eq_ignore_ascii_case(location) && row.name == name)
        {
            if let Some(value) = value {
                row.value = Some(value);
            }
            if let Some(enable) = enable {
                row.enable = Some(enable);
            }
            if row.is_empty() {
                self.common_params.retain(|row| {
                    !(row.location.eq_ignore_ascii_case(location) && row.name == name)
                });
            }
            return;
        }
        if value.is_none() && enable.is_none() {
            return;
        }
        self.common_params.push(CommonParamOverride {
            location: location.to_string(),
            name: name.to_string(),
            value,
            enable,
        });
    }

    /// Forget the interface's override so it follows the project row again.
    pub fn clear_common_override(&mut self, location: &str, name: &str) {
        self.common_params
            .retain(|row| !(row.location.eq_ignore_ascii_case(location) && row.name == name));
    }

    pub fn empty(id: Id, folder: Id, name: &str) -> Self {
        Self {
            id,
            name: name.to_string(),
            folder,
            kind: ApiKind::Http,
            method: "GET".to_string(),
            url: "{{baseUrl}}/".to_string(),
            description: String::new(),
            // Parameters start empty; the “添加参数” row creates the first
            // input. Seeding a blank row here made imports and the add button
            // stack a second empty input beside the only real parameter.
            params: Vec::new(),
            headers: vec![KvRow::empty()],
            cookies: vec![KvRow::empty()],
            common_params: Vec::new(),
            body_mode: BodyMode::None,
            body: String::new(),
            body_rows: Vec::new(),
            body_examples: Vec::new(),
            selected_body_example: 0,
            auth: Auth::default(),
            tests: vec![Assertion::new(AssertKind::StatusEquals, "", "200")],
            cases: Vec::new(),
            response_example: String::new(),
            responses: Vec::new(),
            selected_response: 0,
            timeout_ms: 30_000,
            mock_enabled: true,
            mock_status: 200,
            mock_body: String::new(),
            mock_delay_ms: 0,
            mock_expectations: Vec::new(),
            last_response: None,
            last_sent: None,
            last_error: None,
            ws_messages: Vec::new(),
        }
    }
}

/// A module is the top level of the interface tree, above directories and
/// interfaces. Every module owns a hidden root directory so an interface can
/// live directly in the module.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Module {
    pub id: Id,
    pub name: String,
    /// A stable, unique identifier used in this module's Mock addresses
    /// (`/m1/<module-id>/…`). Every module gets its own, so two modules never
    /// share an address prefix.
    #[serde(default)]
    pub mock_id: String,
    pub expanded: bool,
    #[serde(default)]
    pub description: String,
    pub root_folder: Id,
    /// Whether the module's three sections are open. All default open so the
    /// interfaces / data models / component library split is visible.
    #[serde(default = "default_true")]
    pub show_apis: bool,
    #[serde(default)]
    pub show_models: bool,
    #[serde(default)]
    pub show_components: bool,
}

/// One condition of a Mock expectation, e.g. `Query.limit 等于 10`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MockCondition {
    /// Query / Header / Path / Body.
    #[serde(default = "default_condition_location")]
    pub location: String,
    #[serde(default)]
    pub key: String,
    /// 等于 / 不等于 / 包含 / 存在.
    #[serde(default = "default_comparator")]
    pub comparator: String,
    #[serde(default)]
    pub value: String,
}

fn default_condition_location() -> String {
    "Query".to_string()
}

fn default_comparator() -> String {
    "等于".to_string()
}

impl MockCondition {
    pub fn empty() -> Self {
        Self {
            location: default_condition_location(),
            key: String::new(),
            comparator: default_comparator(),
            value: String::new(),
        }
    }

    pub fn summary(&self) -> String {
        if self.key.trim().is_empty() {
            return "未设置条件".to_string();
        }
        if self.comparator == "存在" || self.comparator == "不存在" {
            format!("{} {} {}", self.location, self.key, self.comparator)
        } else {
            format!(
                "{} {} {} {}",
                self.location, self.key, self.comparator, self.value
            )
        }
    }
}

/// A named Mock response whose conditions decide when it is returned.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MockExpectation {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub conditions: Vec<MockCondition>,
    #[serde(default = "default_mock_status")]
    pub status: u16,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub headers: Vec<KvRow>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl MockExpectation {
    pub fn empty(id: Id) -> Self {
        Self {
            id,
            name: String::new(),
            conditions: vec![MockCondition::empty()],
            status: 200,
            body: String::new(),
            headers: Vec::new(),
            enabled: true,
        }
    }

    pub fn condition_summary(&self) -> String {
        if self.conditions.is_empty() {
            return "无条件".to_string();
        }
        self.conditions
            .iter()
            .map(|c| c.summary())
            .collect::<Vec<_>>()
            .join(" 且 ")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Folder {
    pub id: Id,
    pub name: String,
    pub expanded: bool,
    #[serde(default)]
    pub description: String,
    /// Parent directory; `None` means directly inside the module.
    #[serde(default)]
    pub parent: Option<Id>,
    /// The module this directory belongs to.
    #[serde(default)]
    pub module: Id,
}

/// One row of a data model's schema table ("字段", "类型", "必填", "说明",
/// "示例"), matching the columns the original shows for `BsResponse`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelField {
    pub name: String,
    #[serde(default = "default_field_type")]
    pub kind: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub example: String,
}

fn default_field_type() -> String {
    "string".to_string()
}

impl ModelField {
    pub fn new(name: &str, kind: &str) -> Self {
        Self {
            name: name.to_string(),
            kind: kind.to_string(),
            required: false,
            description: String::new(),
            example: String::new(),
        }
    }
}

/// A reusable JSON structure owned by a module ("数据模型").
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DataModel {
    pub id: Id,
    pub module: Id,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub fields: Vec<ModelField>,
    #[serde(default = "default_true")]
    pub expanded: bool,
}

/// A reusable response / auth / template component owned by a module
/// ("组件库"). `group` is one of 响应组件, 鉴权组件 or 默认模板.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComponentDef {
    pub id: Id,
    pub module: Id,
    pub name: String,
    #[serde(default = "default_component_group")]
    pub group: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub body: String,
}

fn default_component_group() -> String {
    "响应组件".to_string()
}

fn default_true() -> bool {
    true
}

pub const COMPONENT_GROUPS: [&str; 3] = ["响应组件", "鉴权组件", "默认模板"];

/// A project-wide request parameter. Unlike a variable, a global parameter is
/// appended to every request (or every Mock): a shared header, a Cookie, a
/// query flag or a body field.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GlobalParam {
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub key: String,
    #[serde(default = "default_kv_kind")]
    pub kind: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub desc: String,
}

impl GlobalParam {
    pub fn new(location: &str, key: &str, value: &str, desc: &str) -> Self {
        Self {
            location: location.to_string(),
            key: key.to_string(),
            kind: default_kv_kind(),
            value: value.to_string(),
            enabled: true,
            desc: desc.to_string(),
        }
    }
    pub fn empty(location: &str) -> Self {
        Self {
            location: location.to_string(),
            key: String::new(),
            kind: default_kv_kind(),
            value: String::new(),
            enabled: true,
            desc: String::new(),
        }
    }
}

/// The places a global parameter can be attached to, matching the tabs the
/// original shows in 全局参数.
pub const GLOBAL_PARAM_KINDS: [&str; 4] = ["Header", "Cookie", "Query", "Body"];

/// One interface's saved difference from a project 全局参数. The original
/// stores a `commonParameters` list beside each interface and keeps only the
/// fields that differ from the project row (`686593` module, save helper):
/// a value only when it is not the project default, an enable flag only when
/// the person flipped it. Missing fields fall back to the project row, which
/// is what makes a later project edit reach every interface.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CommonParamOverride {
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub enable: Option<bool>,
}

impl CommonParamOverride {
    pub fn is_empty(&self) -> bool {
        self.value.is_none() && self.enable.is_none()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Environment {
    pub id: Id,
    pub name: String,
    pub vars: Vec<KvRow>,
}

impl Environment {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.vars
            .iter()
            .find(|r| r.enabled && r.key == key)
            .map(|r| r.value.as_str())
    }

    /// The environment's 前置 URL: the base every interface path is appended
    /// to. It is deliberately a variable row so older workspaces keep theirs.
    pub fn base_url(&self) -> &str {
        self.vars
            .iter()
            .find(|r| r.enabled && is_base_url_key(&r.key))
            .map(|r| r.value.trim())
            .unwrap_or("")
    }

    pub fn set_base_url(&mut self, value: &str) {
        if let Some(row) = self.vars.iter_mut().find(|r| is_base_url_key(&r.key)) {
            row.value = value.to_string();
            row.enabled = true;
            if row.desc.trim().is_empty() {
                row.desc = "前置 URL".to_string();
            }
        } else {
            self.vars
                .insert(0, KvRow::new("baseUrl", value, "前置 URL"));
        }
    }

    /// The 前置 URL row and the ordinary variables, so the environment page
    /// can show the base in its own field and everything else in the table.
    pub fn prefix_row(&self) -> Option<usize> {
        self.vars.iter().position(|r| is_base_url_key(&r.key))
    }
}

/// Whether a namespace variable is the 前置 URL. `baseUrl` is what Apifox
/// writes; the other spellings keep older hand-made workspaces working.
pub fn is_base_url_key(key: &str) -> bool {
    let key = key.trim().to_lowercase().replace(['_', '-', ' '], "");
    matches!(
        key.as_str(),
        "baseurl" | "prefixurl" | "serverurl" | "前置url" | "前置地址"
    )
}

/// The warning the original shows under a 前置 URL field.
///
/// Decompiled from `tz` in `dist/renderer/11113.d597642f.async.js` at byte
/// 46,883: a value ending in `/` gets the slash tip, and a host ending in
/// `.your-api-server.com` (the product's placeholder) gets the "use your own
/// server" tip. The texts are the original's locale strings
/// (`preFixFormat.error.endWidthSlash` @ 178,442 and
/// `preFixFormat.error.baseUrl` @ 178,565 in
/// `dist/renderer/locale.zh-CN.afbdd220bc0b489d.js`). The rebuild's own
/// placeholder host (`api.example.com`) is warned about too.
pub fn base_url_warning(value: &str) -> Option<&'static str> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.ends_with('/') {
        return Some("建议前置 URL 不要斜杠（/）结尾；建议接口路径以斜杠（/）起始");
    }
    let host = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
        .and_then(|rest| rest.split('/').next());
    if let Some(host) = host {
        if host.ends_with(".your-api-server.com") || host == "api.example.com" {
            return Some("请更换为您自己的服务器地址");
        }
    }
    None
}

/// An interface's URL split into the environment prefix (shown read-only)
/// and the path the person edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlParts {
    pub prefix: String,
    pub path: String,
    /// True when the stored URL is relative and therefore uses the prefix.
    pub uses_prefix: bool,
}

pub fn split_prefixed_url(url: &str, prefix: &str) -> UrlParts {
    let url = url.trim();
    let prefix = prefix.trim().trim_end_matches('/');
    let variable = url
        .strip_prefix("{{baseUrl}}")
        .or_else(|| url.strip_prefix("{{ baseUrl }}"))
        .or_else(|| url.strip_prefix("{{baseurl}}"))
        .or_else(|| url.strip_prefix("{{ baseURL }}"));
    if let Some(rest) = variable {
        return UrlParts {
            prefix: prefix.to_string(),
            path: normalize_path(rest),
            uses_prefix: true,
        };
    }
    if !prefix.is_empty() {
        if url == prefix || url == format!("{prefix}/") {
            return UrlParts {
                prefix: prefix.to_string(),
                path: "/".to_string(),
                uses_prefix: true,
            };
        }
        if let Some(rest) = url.strip_prefix(prefix) {
            if rest.starts_with('/') {
                return UrlParts {
                    prefix: prefix.to_string(),
                    path: rest.to_string(),
                    uses_prefix: true,
                };
            }
        }
    }
    if looks_absolute(url) {
        return UrlParts {
            prefix: String::new(),
            path: url.to_string(),
            uses_prefix: false,
        };
    }
    UrlParts {
        prefix: prefix.to_string(),
        path: normalize_path(url),
        uses_prefix: true,
    }
}

/// Store an edited path back in the interface: relative paths keep the
/// environment prefix, a pasted absolute URL stays absolute.
pub fn join_prefixed_url(path: &str, uses_prefix: bool, had_base_variable: bool) -> String {
    let path = path.trim();
    if looks_absolute(path) {
        return path.to_string();
    }
    if !uses_prefix && !had_base_variable {
        return path.to_string();
    }
    if path.is_empty() {
        return "{{baseUrl}}".to_string();
    }
    format!("{{{{baseUrl}}}}{}", normalize_path(path))
}

fn normalize_path(path: &str) -> String {
    let path = path.trim();
    if path.is_empty() {
        String::new()
    } else if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    }
}

fn looks_absolute(url: &str) -> bool {
    url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("ws://")
        || url.starts_with("wss://")
}

/// Split `http://host:8648/v1/jobs` into (`http://host:8648`, `/v1/jobs`).
fn absolute_origin(url: &str) -> Option<(&str, &str)> {
    let scheme = url.find("://")?;
    let after = scheme + 3;
    let end = url[after..]
        .find('/')
        .map(|index| after + index)
        .unwrap_or(url.len());
    Some((&url[..end], &url[end..]))
}

/// The full address the interface sends to, for docs and cards.
pub fn resolve_prefixed_url(url: &str, prefix: &str) -> String {
    let parts = split_prefixed_url(url, prefix);
    if parts.uses_prefix && !parts.prefix.is_empty() {
        format!("{}{}", parts.prefix, parts.path)
    } else {
        parts.path
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TestSuite {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub api_ids: Vec<Id>,
    #[serde(default)]
    pub assertions: Vec<Assertion>,
    #[serde(default)]
    pub stop_on_failure: bool,
    #[serde(default)]
    pub last_run_id: Option<Id>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckResult {
    pub label: String,
    pub passed: bool,
    pub expected: String,
    pub actual: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StepResult {
    pub api_id: Id,
    pub name: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub time_ms: u64,
    pub size: u64,
    pub error: Option<String>,
    pub checks: Vec<CheckResult>,
    pub response: Option<ResponseData>,
}

impl StepResult {
    pub fn passed(&self) -> bool {
        self.error.is_none() && self.checks.iter().all(|c| c.passed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunStatus {
    Running,
    Passed,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunReport {
    pub id: Id,
    pub suite_id: Id,
    pub suite_name: String,
    pub started_at: String,
    pub duration_ms: u64,
    pub status: RunStatus,
    pub steps: Vec<StepResult>,
}

impl RunReport {
    pub fn passed_checks(&self) -> usize {
        self.steps
            .iter()
            .flat_map(|s| &s.checks)
            .filter(|c| c.passed)
            .count()
    }
    pub fn failed_checks(&self) -> usize {
        self.steps
            .iter()
            .flat_map(|s| &s.checks)
            .filter(|c| !c.passed)
            .count()
    }
    pub fn passed_steps(&self) -> usize {
        self.steps.iter().filter(|s| s.passed()).count()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: Id,
    pub api_id: Id,
    pub name: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub time_ms: u64,
    pub size: u64,
    pub at: String,
    pub error: Option<String>,
    pub response: Option<ResponseData>,
}

/// A team owns one or more API projects, mirroring the original's
/// 团队 → 项目 → 模块 hierarchy.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Team {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub created_at: String,
}

/// Everything that belongs to one project. It is kept as a snapshot beside
/// the active project so switching teams or projects never rebuilds the
/// interface tree, and every project keeps its own modules, interfaces,
/// environments, suites and history.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ProjectData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub modules: Vec<Module>,
    #[serde(default)]
    pub folders: Vec<Folder>,
    #[serde(default)]
    pub data_models: Vec<DataModel>,
    #[serde(default)]
    pub components: Vec<ComponentDef>,
    #[serde(default)]
    pub apis: Vec<ApiDef>,
    #[serde(default)]
    pub environments: Vec<Environment>,
    /// Project-wide variables shared by every environment.
    #[serde(default)]
    pub global_vars: Vec<KvRow>,
    /// Parameters attached to every request in the project.
    #[serde(default)]
    pub global_params: Vec<GlobalParam>,
    #[serde(default)]
    pub active_env: Option<Id>,
    #[serde(default)]
    pub suites: Vec<TestSuite>,
    #[serde(default)]
    pub runs: Vec<RunReport>,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
}

impl ProjectData {
    /// Take a copy of the active project's fields.
    pub fn capture(ws: &Workspace) -> Self {
        Self {
            name: ws.name.clone(),
            project_id: ws.project_id.clone(),
            modules: ws.modules.clone(),
            folders: ws.folders.clone(),
            data_models: ws.data_models.clone(),
            components: ws.components.clone(),
            apis: ws.apis.clone(),
            environments: ws.environments.clone(),
            global_vars: ws.global_vars.clone(),
            global_params: ws.global_params.clone(),
            active_env: ws.active_env,
            suites: ws.suites.clone(),
            runs: ws.runs.clone(),
            history: ws.history.clone(),
        }
    }

    /// Replace the active project's fields with this snapshot.
    pub fn apply_to(self, ws: &mut Workspace) {
        ws.name = self.name;
        ws.project_id = self.project_id;
        ws.modules = self.modules;
        ws.folders = self.folders;
        ws.data_models = self.data_models;
        ws.components = self.components;
        ws.apis = self.apis;
        ws.environments = self.environments;
        ws.global_vars = self.global_vars;
        ws.global_params = self.global_params;
        ws.active_env = self.active_env;
        ws.suites = self.suites;
        ws.runs = self.runs;
        ws.history = self.history;
    }

    pub fn api_count(&self) -> usize {
        self.apis.len()
    }
}

/// Remove later copies of the same interface within one module, matching on
/// name, verb and URL. Older imports created one row per import pass; this
/// keeps the first row (and therefore its open tab and id) and reports how
/// many copies were removed. It is idempotent, so it is safe on every load
/// and on both the active workspace and each project snapshot.
fn dedupe_exact_apis(apis: &mut Vec<ApiDef>, folders: &[Folder]) -> usize {
    let before = apis.len();
    let mut seen: Vec<(Id, ApiKind, String, String, String)> = Vec::new();
    apis.retain(|api| {
        let module = folders
            .iter()
            .find(|f| f.id == api.folder)
            .map(|f| f.module)
            .unwrap_or(0);
        let key = (
            module,
            api.kind,
            api.method.trim().to_ascii_uppercase(),
            api.url.trim().to_string(),
            api.name.clone(),
        );
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    before.saturating_sub(apis.len())
}

/// One project inside a team. `data` is only authoritative while the
/// project is not active; the active project's data lives in the workspace
/// itself and is copied back on save or when switching away.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: Id,
    pub team: Id,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub favorite: bool,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub data: ProjectData,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default = "default_version")]
    pub version: u32,
    pub name: String,
    /// The project's unique identifier. Apifox puts it in every Mock
    /// address as `/m1/<project-id>/…`; it is generated once per workspace
    /// and kept stable so saved Mock links keep working.
    #[serde(default)]
    pub project_id: String,
    /// The teams shown on the project home. Every lower-level record
    /// (modules, interfaces, environments…) belongs to the active project.
    #[serde(default)]
    pub teams: Vec<Team>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub active_team: Id,
    #[serde(default)]
    pub active_project: Id,
    /// Top-level modules, shown above directories in the tree.
    #[serde(default)]
    pub modules: Vec<Module>,
    pub folders: Vec<Folder>,
    /// Data models owned by modules, shown in each module's 数据模型 section.
    #[serde(default)]
    pub data_models: Vec<DataModel>,
    /// Reusable components owned by modules, shown in each module's 组件库.
    #[serde(default)]
    pub components: Vec<ComponentDef>,
    pub apis: Vec<ApiDef>,
    pub environments: Vec<Environment>,
    /// Project-wide variables (全局变量) shared by every environment.
    #[serde(default)]
    pub global_vars: Vec<KvRow>,
    /// Project-wide parameters (全局参数) attached to every request.
    #[serde(default)]
    pub global_params: Vec<GlobalParam>,
    pub active_env: Option<Id>,
    pub suites: Vec<TestSuite>,
    pub runs: Vec<RunReport>,
    pub history: Vec<HistoryEntry>,
    pub next_id: Id,
    /// Width of the directory tree pane, remembered across launches.
    #[serde(default = "default_sidebar_width")]
    pub ui_sidebar_width: f32,
    /// Height of the 调试 response panel, changed by dragging its top edge.
    #[serde(default = "default_response_height")]
    pub ui_response_height: f32,
    /// Appearance: "system", "light" or "dark".
    #[serde(default = "default_theme_mode")]
    pub ui_theme_mode: String,
    /// Accent colour id (see `theme::ACCENTS`).
    #[serde(default = "default_theme_accent")]
    pub ui_theme_accent: String,
    /// Overall style id (see `theme::STYLES`).
    #[serde(default = "default_theme_style")]
    pub ui_theme_style: String,
    /// Text size relative to the default.
    #[serde(default = "default_ui_font_scale")]
    pub ui_font_scale: f32,
}

fn default_theme_mode() -> String {
    "system".to_string()
}

fn default_theme_accent() -> String {
    "blue".to_string()
}

fn default_theme_style() -> String {
    "default".to_string()
}

fn default_ui_font_scale() -> f32 {
    1.0
}

fn default_version() -> u32 {
    1
}

fn default_sidebar_width() -> f32 {
    276.0
}

fn default_response_height() -> f32 {
    300.0
}

impl Workspace {
    /// Give the workspace a stable project identifier once, so Mock links
    /// carry `/m1/<project-id>/…` like the original.
    pub fn ensure_project_id(&mut self) {
        if !self.project_id.trim().is_empty() {
            return;
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1_700_000_000_000_000_000);
        self.project_id = format!(
            "{}-{}-{}",
            1_000_000 + (nanos / 1_000_000) % 9_000_000,
            1_000_000 + (nanos / 1_000) % 9_000_000,
            1_000_000 + nanos % 9_000_000,
        );
    }
    /// Make sure the workspace has a team. An older workspace that already
    /// holds modules or interfaces becomes a single project inside that team
    /// without moving anything. A genuinely empty workspace gets no default
    /// project or demo interface: the person creates the first project from
    /// the home page, and an empty project stays enterable.
    pub fn ensure_organization(&mut self) {
        if self.teams.is_empty() {
            let id = self.alloc_id();
            self.teams.push(Team {
                id,
                name: "我的团队".to_string(),
                description: "默认团队，可以在这里继续创建项目。".to_string(),
                created_at: now_label(),
            });
        }
        let has_data = !self.modules.is_empty()
            || !self.folders.is_empty()
            || !self.apis.is_empty()
            || !self.data_models.is_empty()
            || !self.components.is_empty();
        if self.projects.is_empty() && has_data {
            let team = if self.teams.iter().any(|t| t.id == self.active_team) {
                self.active_team
            } else {
                self.teams.first().map(|t| t.id).unwrap_or(0)
            };
            let id = self.alloc_id();
            let name = if self.name.trim().is_empty() {
                "我的项目".to_string()
            } else {
                self.name.clone()
            };
            let data = ProjectData::capture(self);
            self.projects.push(Project {
                id,
                team,
                name: name.clone(),
                description: "接口、数据模型与自动化测试。".to_string(),
                favorite: true,
                updated_at: now_label(),
                data,
            });
            self.active_project = id;
            self.active_team = team;
            self.name = name;
        } else if self.projects.is_empty() {
            self.active_project = 0;
            if !self.teams.iter().any(|t| t.id == self.active_team) {
                self.active_team = self.teams.first().map(|t| t.id).unwrap_or(0);
            }
        } else {
            if !self.projects.iter().any(|p| p.id == self.active_project) {
                self.active_project = self.projects[0].id;
            }
            if let Some(project) = self.projects.iter().find(|p| p.id == self.active_project) {
                if self.teams.iter().any(|t| t.id == project.team) {
                    self.active_team = project.team;
                }
            }
            if !self.teams.iter().any(|t| t.id == self.active_team) {
                self.active_team = self
                    .projects
                    .iter()
                    .find(|p| p.id == self.active_project)
                    .map(|p| p.team)
                    .or_else(|| self.teams.first().map(|t| t.id))
                    .unwrap_or(0);
            }
        }
        let first_team = self.teams.first().map(|t| t.id).unwrap_or(0);
        let team_ids: Vec<Id> = self.teams.iter().map(|t| t.id).collect();
        for project in &mut self.projects {
            if !team_ids.contains(&project.team) {
                project.team = first_team;
            }
        }
        if !self.projects.iter().any(|p| p.team == self.active_team) {
            if let Some(project) = self.projects.first() {
                self.active_team = project.team;
            }
        }
        if self.version < 7 {
            self.version = 7;
        }
    }

    pub fn team(&self, id: Id) -> Option<&Team> {
        self.teams.iter().find(|t| t.id == id)
    }

    pub fn team_mut(&mut self, id: Id) -> Option<&mut Team> {
        self.teams.iter_mut().find(|t| t.id == id)
    }

    pub fn project(&self, id: Id) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_mut(&mut self, id: Id) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    pub fn projects_in_team(&self, team: Id) -> Vec<&Project> {
        self.projects.iter().filter(|p| p.team == team).collect()
    }

    /// A new team with no projects yet.
    pub fn create_team(&mut self, name: &str, description: &str) -> Id {
        let id = self.alloc_id();
        self.teams.push(Team {
            id,
            name: name.trim().to_string(),
            description: description.trim().to_string(),
            created_at: now_label(),
        });
        id
    }

    /// Build a ready-to-use empty project: one module, one directory, a
    /// development environment and one starter interface.
    pub fn fresh_project_data(&mut self, name: &str) -> (ProjectData, Id) {
        let project_id = self.fresh_mock_id();
        let module_id = self.alloc_id();
        let root = self.alloc_id();
        let env_id = self.alloc_id();
        let api_id = self.alloc_id();
        let module_name = "默认模块";
        let module = Module {
            id: module_id,
            name: module_name.to_string(),
            mock_id: self.fresh_mock_id(),
            expanded: true,
            description: String::new(),
            root_folder: root,
            show_apis: true,
            show_models: false,
            show_components: false,
        };
        let folder = Folder {
            id: root,
            name: module_name.to_string(),
            expanded: true,
            description: String::new(),
            parent: None,
            module: module_id,
        };
        let mut api = ApiDef::empty(api_id, root, "新接口");
        api.responses.push(ResponseDefinition::seeded(
            200,
            "成功响应",
            "{\n  \"code\": 0,\n  \"message\": \"ok\"\n}",
        ));
        let data = ProjectData {
            name: name.trim().to_string(),
            project_id,
            modules: vec![module],
            folders: vec![folder],
            data_models: Vec::new(),
            components: Vec::new(),
            apis: vec![api],
            environments: vec![Environment {
                id: env_id,
                name: "开发环境".to_string(),
                vars: vec![KvRow::new("baseUrl", "http://localhost:3000", "接口根地址")],
            }],
            global_vars: Vec::new(),
            global_params: Vec::new(),
            active_env: Some(env_id),
            suites: Vec::new(),
            runs: Vec::new(),
            history: Vec::new(),
        };
        (data, api_id)
    }

    /// Create a project in a team and return its id plus the starter
    /// interface. The active project is left untouched.
    pub fn create_project(&mut self, team: Id, name: &str, description: &str) -> (Id, Id) {
        let name = if name.trim().is_empty() {
            "未命名项目"
        } else {
            name.trim()
        };
        let (data, api_id) = self.fresh_project_data(name);
        let id = self.alloc_id();
        self.projects.push(Project {
            id,
            team,
            name: name.to_string(),
            description: description.trim().to_string(),
            favorite: false,
            updated_at: now_label(),
            data,
        });
        (id, api_id)
    }

    /// Copy the active project's current fields into its project record so
    /// the home page and a later switch see the latest edits.
    pub fn capture_active_project(&mut self) {
        let data = ProjectData::capture(self);
        let name = self.name.clone();
        if let Some(project) = self
            .projects
            .iter_mut()
            .find(|p| p.id == self.active_project)
        {
            project.name = name;
            project.data = data;
            project.updated_at = now_label();
        }
    }

    /// Switch the active project. All project-scoped data is swapped at
    /// once, so modules, interfaces, environments, suites and history stay
    /// together. Returns false when the target does not exist.
    pub fn switch_project(&mut self, target: Id) -> bool {
        if target == self.active_project || !self.projects.iter().any(|p| p.id == target) {
            return false;
        }
        self.capture_active_project();
        let (team, data) = self
            .projects
            .iter()
            .find(|p| p.id == target)
            .map(|p| (p.team, p.data.clone()))
            .unwrap_or((self.active_team, ProjectData::default()));
        self.active_project = target;
        self.active_team = team;
        data.apply_to(self);
        if !self.environments.is_empty()
            && !self
                .environments
                .iter()
                .any(|e| Some(e.id) == self.active_env)
        {
            self.active_env = self.environments.first().map(|e| e.id);
        }
        self.ensure_project_id();
        true
    }

    /// Number of modules and interfaces in a project, using live data for
    /// the active one.
    pub fn project_counts(&self, project: &Project) -> (usize, usize) {
        if project.id == self.active_project {
            (self.modules.len(), self.apis.len())
        } else {
            (project.data.modules.len(), project.data.apis.len())
        }
    }

    /// A fresh Mock identifier in the reference's three-group shape.
    pub fn fresh_mock_id(&self) -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1_700_000_000_000_000_000);
        let number = |seed: u128, salt: u128| -> u64 {
            let mixed = seed
                .wrapping_mul(2_654_435_761)
                .wrapping_add(salt.wrapping_mul(40_503))
                ^ (seed >> 17);
            1_000_000 + (mixed % 9_000_000) as u64
        };
        let mut attempt = 0u128;
        loop {
            let id = format!(
                "{}-{}-{}",
                number(nanos.wrapping_add(attempt * 7919), 11),
                number(nanos.wrapping_add(attempt * 104729), 37),
                number(nanos.wrapping_add(attempt * 1299709), 71),
            );
            let taken = id == self.project_id
                || self.modules.iter().any(|m| m.mock_id == id)
                || self.projects.iter().any(|p| {
                    p.data.project_id == id || p.data.modules.iter().any(|m| m.mock_id == id)
                });
            if !taken {
                return id;
            }
            attempt += 1;
        }
    }

    /// Give every module a stable Mock identifier. Older workspaces have
    /// none; new modules get one in `add_module`.
    pub fn ensure_module_mock_ids(&mut self) {
        let mut taken: Vec<String> = self
            .modules
            .iter()
            .map(|m| m.mock_id.clone())
            .filter(|id| !id.trim().is_empty())
            .collect();
        for index in 0..self.modules.len() {
            if !self.modules[index].mock_id.trim().is_empty() {
                continue;
            }
            let id = loop {
                let candidate = self.fresh_mock_id();
                if !taken.contains(&candidate) {
                    break candidate;
                }
            };
            taken.push(id.clone());
            self.modules[index].mock_id = id;
        }
    }

    /// The module an interface belongs to, via its directory.
    pub fn module_of_api(&self, api: &ApiDef) -> Option<&Module> {
        let folder = self.folder(api.folder)?;
        self.module(folder.module)
    }

    pub fn api_mock_id(&self, api: &ApiDef) -> String {
        self.module_of_api(api)
            .map(|m| m.mock_id.clone())
            .unwrap_or_default()
    }

    pub fn alloc_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    pub fn api(&self, id: Id) -> Option<&ApiDef> {
        self.apis.iter().find(|a| a.id == id)
    }
    pub fn api_mut(&mut self, id: Id) -> Option<&mut ApiDef> {
        self.apis.iter_mut().find(|a| a.id == id)
    }
    pub fn folder(&self, id: Id) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }
    pub fn folder_mut(&mut self, id: Id) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|f| f.id == id)
    }
    pub fn module(&self, id: Id) -> Option<&Module> {
        self.modules.iter().find(|m| m.id == id)
    }
    pub fn module_mut(&mut self, id: Id) -> Option<&mut Module> {
        self.modules.iter_mut().find(|m| m.id == id)
    }
    pub fn data_model(&self, id: Id) -> Option<&DataModel> {
        self.data_models.iter().find(|m| m.id == id)
    }
    pub fn data_model_mut(&mut self, id: Id) -> Option<&mut DataModel> {
        self.data_models.iter_mut().find(|m| m.id == id)
    }
    pub fn component(&self, id: Id) -> Option<&ComponentDef> {
        self.components.iter().find(|c| c.id == id)
    }
    pub fn component_mut(&mut self, id: Id) -> Option<&mut ComponentDef> {
        self.components.iter_mut().find(|c| c.id == id)
    }
    pub fn module_models(&self, module: Id) -> Vec<&DataModel> {
        self.data_models
            .iter()
            .filter(|m| m.module == module)
            .collect()
    }
    pub fn module_components(&self, module: Id) -> Vec<&ComponentDef> {
        self.components
            .iter()
            .filter(|c| c.module == module)
            .collect()
    }
    /// Create a module with its hidden root directory and return both ids.
    /// The folder a new interface goes into when no directory is selected:
    /// the first module's root, or a new default module when the project has
    /// none. Never adds a second module to a project that already has one.
    pub fn root_for_new_api(&mut self) -> Id {
        if let Some(root) = self.modules.first().map(|m| m.root_folder) {
            if self.folders.iter().any(|f| f.id == root) {
                return root;
            }
        }
        self.add_module("默认模块").1
    }

    pub fn add_module(&mut self, name: &str) -> (Id, Id) {
        let id = self.alloc_id();
        let root = self.alloc_id();
        self.folders.push(Folder {
            id: root,
            name: name.to_string(),
            expanded: true,
            description: String::new(),
            parent: None,
            module: id,
        });
        let mock_id = self.fresh_mock_id();
        self.modules.push(Module {
            id,
            name: name.to_string(),
            mock_id,
            expanded: true,
            description: String::new(),
            root_folder: root,
            show_apis: true,
            show_models: false,
            show_components: false,
        });
        (id, root)
    }
    /// All directories below `folder`, including itself.
    pub fn folder_and_descendants(&self, folder: Id) -> Vec<Id> {
        let mut out = vec![folder];
        let mut index = 0;
        while index < out.len() {
            let parent = out[index];
            for child in self.folders.iter().filter(|f| f.parent == Some(parent)) {
                if !out.contains(&child.id) {
                    out.push(child.id);
                }
            }
            index += 1;
        }
        out
    }
    pub fn folder_contains_api(&self, folder: Id) -> usize {
        let ids = self.folder_and_descendants(folder);
        self.apis.iter().filter(|a| ids.contains(&a.folder)).count()
    }
    pub fn folder_child_count(&self, folder: Id) -> usize {
        self.folders
            .iter()
            .filter(|f| f.parent == Some(folder))
            .count()
    }
    pub fn module_api_count(&self, module: Id) -> usize {
        let ids: Vec<Id> = self
            .folders
            .iter()
            .filter(|f| f.module == module)
            .map(|f| f.id)
            .collect();
        self.apis.iter().filter(|a| ids.contains(&a.folder)).count()
    }
    pub fn module_folder_count(&self, module: Id) -> usize {
        let root = self.module(module).map(|m| m.root_folder);
        self.folders
            .iter()
            .filter(|f| f.module == module && Some(f.id) != root)
            .count()
    }
    pub fn api_module(&self, api: &ApiDef) -> Option<Id> {
        self.folder(api.folder).map(|f| f.module)
    }
    /// Directory display path, e.g. "用户中心 / 账号".
    pub fn folder_path(&self, folder: Id) -> String {
        let mut names = Vec::new();
        let mut current = self.folder(folder);
        let mut guard = 0;
        while let Some(f) = current {
            if f.parent.is_none() && self.module(f.module).map(|m| m.root_folder) == Some(f.id) {
                break;
            }
            names.push(f.name.clone());
            current = f.parent.and_then(|id| self.folder(id));
            guard += 1;
            if guard > 12 {
                break;
            }
        }
        names.reverse();
        names.join(" / ")
    }
    /// Workspace format 3 adds modules and nested directories. Existing
    /// workspaces get one module holding everything they already had.
    pub fn migrate(&mut self) {
        self.ensure_project_id();
        self.ensure_module_mock_ids();
        if self.modules.is_empty() {
            // A genuinely empty workspace stays empty: no default module is
            // invented before the person creates the first one.
            let has_data = !self.folders.is_empty()
                || !self.apis.is_empty()
                || !self.data_models.is_empty()
                || !self.components.is_empty();
            if !has_data {
                // Nothing to migrate.
            } else if !self.folders.is_empty() && self.folders.iter().all(|f| f.parent.is_none()) {
                let ids: Vec<Id> = self.folders.iter().map(|f| f.id).collect();
                for id in ids {
                    let name = self
                        .folder(id)
                        .map(|f| f.name.clone())
                        .unwrap_or_else(|| "默认模块".to_string());
                    let module = self.alloc_id();
                    self.modules.push(Module {
                        id: module,
                        name,
                        mock_id: String::new(),
                        expanded: true,
                        description: String::new(),
                        root_folder: id,
                        show_apis: true,
                        show_models: false,
                        show_components: false,
                    });
                    if let Some(folder) = self.folder_mut(id) {
                        folder.module = module;
                        folder.expanded = true;
                    }
                }
            } else {
                let (module, root) = self.add_module("默认模块");
                for folder in &mut self.folders {
                    if folder.id != root {
                        folder.module = module;
                        folder.parent = None;
                    }
                }
                for folder in &mut self.folders {
                    if folder.module == 0 {
                        folder.module = module;
                    }
                }
            }
        } else if self.folders.is_empty() {
            let root = self.modules[0].root_folder;
            let name = self.modules[0].name.clone();
            self.folders.push(Folder {
                id: root,
                name,
                expanded: true,
                description: String::new(),
                parent: None,
                module: self.modules[0].id,
            });
        } else {
            let first = self.modules[0].id;
            for folder in &mut self.folders {
                if folder.module == 0 || self.modules.iter().all(|m| m.id != folder.module) {
                    folder.module = first;
                }
            }
        }
        if self.version < 3 {
            self.version = 3;
        }
        // Format 4 adds data models and reusable components under modules.
        // A workspace from before that simply starts with empty sections.
        for model in &mut self.data_models {
            if self.modules.iter().all(|m| m.id != model.module) {
                model.module = self.modules.first().map(|m| m.id).unwrap_or(0);
            }
        }
        for component in &mut self.components {
            if self.modules.iter().all(|m| m.id != component.module) {
                component.module = self.modules.first().map(|m| m.id).unwrap_or(0);
            }
            if !COMPONENT_GROUPS.contains(&component.group.as_str()) {
                component.group = default_component_group();
            }
        }
        if self.version < 4 {
            self.version = 4;
        }
        // Format 5 adds editable response definitions. An interface that only
        // had an example body gets a 200 response with the fields and the
        // example derived from it, so the response tab opens ready to edit.
        for api in &mut self.apis {
            if !api.responses.is_empty() {
                continue;
            }
            let body = if !api.response_example.trim().is_empty() {
                api.response_example.clone()
            } else {
                api.last_response
                    .as_ref()
                    .map(|r| r.body.clone())
                    .unwrap_or_default()
            };
            if body.trim().is_empty() {
                continue;
            }
            let status = api.last_response.as_ref().map(|r| r.status).unwrap_or(200);
            api.responses
                .push(ResponseDefinition::seeded(status, "成功响应", &body));
        }
        if self.version < 5 {
            self.version = 5;
        }
        // Format 6 adds a per-module Mock id and conditional Mock
        // expectations.
        self.ensure_module_mock_ids();
        if self.version < 6 {
            self.version = 6;
        }
        // Format 7 adds the 团队 → 项目 layer above modules. Older data
        // becomes one project in one team.
        self.ensure_organization();
        // Format 8 merges interfaces that an earlier import saved twice:
        // within one module, the same name + method + URL can only be one
        // interface, so later copies are dropped.
        if self.version < 8 {
            self.dedupe_imported_apis();
            self.version = 8;
        }
        // Older OpenAPI imports kept the editor's empty placeholder row
        // beside the real ones, so an interface with one parameter showed a
        // second empty input. Placeholders carry no data; drop them from the
        // active project and every saved project snapshot.
        self.clear_blank_param_rows();
    }

    /// Remove unfilled parameter placeholder rows. A blank row only exists
    /// while the person is typing; saving it next to a real parameter made
    /// the table look like it had an extra parameter.
    pub fn clear_blank_param_rows(&mut self) {
        for api in &mut self.apis {
            api.params.retain(|row| !row.is_blank());
        }
        for project in &mut self.projects {
            for api in &mut project.data.apis {
                api.params.retain(|row| !row.is_blank());
            }
        }
    }

    /// Drop exact duplicate interfaces left by earlier imports. Two rows are
    /// the same interface when they sit in the same module with the same
    /// name, verb and URL; the first one (and its id/tabs) is kept.
    pub fn dedupe_imported_apis(&mut self) -> usize {
        let mut removed = dedupe_exact_apis(&mut self.apis, &self.folders);
        for project in &mut self.projects {
            removed += dedupe_exact_apis(&mut project.data.apis, &project.data.folders);
        }
        removed
    }
    pub fn suite(&self, id: Id) -> Option<&TestSuite> {
        self.suites.iter().find(|s| s.id == id)
    }
    pub fn suite_mut(&mut self, id: Id) -> Option<&mut TestSuite> {
        self.suites.iter_mut().find(|s| s.id == id)
    }
    pub fn run(&self, id: Id) -> Option<&RunReport> {
        self.runs.iter().find(|r| r.id == id)
    }
    pub fn env(&self, id: Id) -> Option<&Environment> {
        self.environments.iter().find(|e| e.id == id)
    }
    pub fn active_environment(&self) -> Option<&Environment> {
        self.active_env.and_then(|id| self.env(id)).or_else(|| {
            if self.environments.len() == 1 {
                self.environments.first()
            } else {
                None
            }
        })
    }

    /// A name that is free in this workspace. Used by 新建环境 and 复制环境 so
    /// two rows never look the same in the environment list.
    pub fn unique_environment_name(&self, base: &str) -> String {
        let base = base.trim();
        let base = if base.is_empty() { "新环境" } else { base };
        if !self.environments.iter().any(|e| e.name == base) {
            return base.to_string();
        }
        let mut index = 2;
        loop {
            let candidate = format!("{base} {index}");
            if !self.environments.iter().any(|e| e.name == candidate) {
                return candidate;
            }
            index += 1;
        }
    }

    /// Copy an environment (its 前置 URL and every variable) under a free
    /// name. Returns the new environment's id so the caller can select it.
    pub fn duplicate_environment(&mut self, id: Id) -> Option<Id> {
        let original = self.env(id)?.clone();
        let name = self.unique_environment_name(&format!("{} 副本", original.name));
        let new_id = self.alloc_id();
        self.environments.push(Environment {
            id: new_id,
            name,
            vars: original.vars,
        });
        Some(new_id)
    }

    /// Delete an environment. If it was the active one, the first remaining
    /// environment takes over so requests keep resolving variables.
    pub fn remove_environment(&mut self, id: Id) -> bool {
        let before = self.environments.len();
        self.environments.retain(|e| e.id != id);
        if self.environments.len() == before {
            return false;
        }
        if self.active_env == Some(id) {
            self.active_env = self.environments.first().map(|e| e.id);
        }
        true
    }
    /// Environment variables plus the project's global variables, ready for
    /// `{{variable}}` lookup. Environment values win when both define a name,
    /// and the result is built fresh for every request so editing a variable
    /// takes effect on the very next send.
    pub fn request_environment(&self) -> Option<Environment> {
        let active = self.active_environment();
        if active.is_none() && self.global_vars.is_empty() {
            return None;
        }
        // Even with no environment selected, project-wide variables still
        // resolve: that is what makes {{apikey}} work everywhere.
        let mut merged = active.cloned().unwrap_or(Environment {
            id: 0,
            name: "全局变量".to_string(),
            vars: Vec::new(),
        });
        for row in &self.global_vars {
            if row.key.trim().is_empty() {
                continue;
            }
            if !merged.vars.iter().any(|r| r.key == row.key) {
                merged.vars.push(row.clone());
            }
        }
        Some(merged)
    }
    /// The value of a global variable, if the project defines one.
    pub fn global_var(&self, key: &str) -> Option<&str> {
        self.global_vars
            .iter()
            .find(|r| r.enabled && r.key == key)
            .map(|r| r.value.as_str())
    }
    /// Older imports stored whole addresses (`http://host:8648/v1/jobs`)
    /// where the original keeps the environment 前置 URL and only the path.
    /// Bring those workspaces in line once, so switching environments really
    /// moves every interface: matching addresses become `{{baseUrl}}/...`,
    /// and a placeholder environment adopts the one origin most interfaces
    /// already share.
    pub fn adopt_common_prefix(&mut self) {
        let Some(env_id) = self
            .active_env
            .or_else(|| self.environments.first().map(|e| e.id))
        else {
            return;
        };
        let current = self
            .env(env_id)
            .map(|e| e.base_url().trim().trim_end_matches('/').to_string())
            .unwrap_or_default();

        if !current.is_empty() {
            for api in &mut self.apis {
                if api.kind == ApiKind::WebSocket || api.url.contains("{{") {
                    continue;
                }
                if let Some(rest) = api.url.strip_prefix(&current) {
                    if rest.is_empty() || rest.starts_with('/') {
                        let rest = if rest.is_empty() { "/" } else { rest };
                        api.url = format!("{{{{baseUrl}}}}{rest}");
                    }
                }
            }
        }

        let placeholder = current.is_empty()
            || current.contains("example.com")
            || current.contains("localhost:8080")
            || current.contains("127.0.0.1:8080");
        if !placeholder {
            return;
        }

        let mut origins: Vec<(String, usize)> = Vec::new();
        for api in &self.apis {
            if api.kind == ApiKind::WebSocket {
                continue;
            }
            let Some((origin, _)) = absolute_origin(&api.url) else {
                continue;
            };
            match origins.iter_mut().find(|(known, _)| *known == origin) {
                Some((_, count)) => *count += 1,
                None => origins.push((origin.to_string(), 1)),
            }
        }
        let Some((origin, count)) = origins.into_iter().max_by_key(|(_, count)| *count) else {
            return;
        };
        if count < 5 {
            return;
        }
        for api in &mut self.apis {
            if api.kind == ApiKind::WebSocket {
                continue;
            }
            let Some((candidate, rest)) = absolute_origin(&api.url) else {
                continue;
            };
            if candidate == origin {
                let rest = if rest.is_empty() { "/" } else { rest };
                api.url = format!("{{{{baseUrl}}}}{rest}");
            }
        }
        if let Some(env) = self.environments.iter_mut().find(|e| e.id == env_id) {
            env.set_base_url(&origin);
        }
    }

    pub fn api_count_in_folder(&self, folder: Id) -> usize {
        self.apis.iter().filter(|a| a.folder == folder).count()
    }
    pub fn add_history(&mut self, entry: HistoryEntry) {
        self.history.insert(0, entry);
        self.history.truncate(80);
    }
    pub fn push_run(&mut self, run: RunReport) {
        self.runs.insert(0, run);
        self.runs.truncate(40);
    }
}

pub fn now_label() -> String {
    chrono::Local::now().format("%m-%d %H:%M:%S").to_string()
}

// ---------------------------------------------------------------------------
// Assertions
// ---------------------------------------------------------------------------

pub fn evaluate(assertion: &Assertion, resp: &ResponseData) -> CheckResult {
    let expected = assertion.expected.clone();
    match assertion.kind {
        AssertKind::StatusEquals => {
            let actual = resp.status.to_string();
            CheckResult {
                label: format!("状态码等于 {}", expected),
                passed: actual == expected.trim(),
                expected,
                actual,
            }
        }
        AssertKind::BodyContains => {
            let needle = assertion.target.trim();
            let passed = !needle.is_empty() && resp.body.contains(needle);
            CheckResult {
                label: format!("响应体包含 \"{}\"", needle),
                passed,
                expected: format!("包含 {}", needle),
                actual: if passed {
                    "已包含".to_string()
                } else {
                    "未包含".to_string()
                },
            }
        }
        AssertKind::JsonPathEquals => {
            let got = serde_json::from_str::<serde_json::Value>(&resp.body)
                .ok()
                .and_then(|v| json_path(&v, &assertion.target).cloned());
            let actual = match got {
                Some(serde_json::Value::String(s)) => s,
                Some(v) => v.to_string(),
                None => "<未找到>".to_string(),
            };
            CheckResult {
                label: format!("JSON {} 等于 {}", assertion.target, expected),
                passed: actual == expected.trim(),
                expected,
                actual,
            }
        }
        AssertKind::ResponseTimeLt => {
            let limit = assertion.expected.trim().parse::<u64>().unwrap_or(0);
            CheckResult {
                label: format!("响应时间 < {} ms", limit),
                passed: limit > 0 && resp.time_ms < limit,
                expected: format!("< {} ms", limit),
                actual: format!("{} ms", resp.time_ms),
            }
        }
        AssertKind::HeaderEquals => {
            let mut parts = assertion.target.splitn(2, ':');
            let name = parts.next().unwrap_or("").trim();
            let want = parts.next().unwrap_or("").trim();
            let want = if want.is_empty() {
                assertion.expected.trim()
            } else {
                want
            };
            let actual = resp.header(name).unwrap_or("<缺失>").to_string();
            CheckResult {
                label: format!("响应头 {} 等于 {}", name, want),
                passed: actual.eq_ignore_ascii_case(want),
                expected: want.to_string(),
                actual,
            }
        }
    }
}

/// Very small JSON path helper: supports `$.a.b`, `a.b`, `items[0].id`, `[0].name`.
pub fn json_path<'a>(value: &'a serde_json::Value, path: &str) -> Option<&'a serde_json::Value> {
    let mut rest = path.trim();
    if rest == "$" || rest.is_empty() {
        return Some(value);
    }
    rest = rest.strip_prefix('$').unwrap_or(rest);
    rest = rest.strip_prefix('.').unwrap_or(rest);
    let mut current = value;
    for raw in rest.split('.') {
        if raw.is_empty() {
            continue;
        }
        let name_end = raw.find('[').unwrap_or(raw.len());
        let name = &raw[..name_end];
        if !name.is_empty() {
            current = current.get(name)?;
        }
        let mut idx_part = &raw[name_end..];
        while idx_part.starts_with('[') {
            let close = idx_part.find(']')?;
            let idx = idx_part[1..close].trim().parse::<usize>().ok()?;
            current = current.get(idx)?;
            idx_part = &idx_part[close + 1..];
        }
    }
    Some(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_interface_in_an_empty_project_gets_one_default_module() {
        let mut ws = crate::seed::blank_workspace();
        ws.migrate();
        assert!(ws.modules.is_empty());
        let root = ws.root_for_new_api();
        assert_eq!(ws.modules.len(), 1);
        assert!(ws.module(ws.modules[0].id).map(|m| m.root_folder) == Some(root));
        assert_eq!(ws.root_for_new_api(), root, "the existing module is reused");
        assert_eq!(ws.modules.len(), 1);
    }

    #[test]
    fn project_id_is_generated_once_and_stays_stable() {
        let mut ws = crate::seed::demo_workspace();
        ws.project_id = String::new();
        ws.ensure_project_id();
        let first = ws.project_id.clone();
        assert_eq!(
            first.split('-').count(),
            3,
            "three numeric groups like the original"
        );
        assert!(first.chars().all(|c| c.is_ascii_digit() || c == '-'));
        ws.ensure_project_id();
        assert_eq!(ws.project_id, first, "an existing id is never regenerated");
    }

    #[test]
    fn response_fields_derive_from_an_example_body() {
        let fields =
            fields_from_json(r#"{"id":1,"name":"Ada","tags":["a"],"meta":{"ok":true},"rate":1.5}"#);
        let by_name = |name: &str| fields.iter().find(|f| f.name == name).unwrap();
        assert_eq!(by_name("id").kind, "integer");
        assert_eq!(by_name("name").kind, "string");
        assert_eq!(by_name("name").example, "Ada");
        assert_eq!(by_name("tags").kind, "array");
        assert_eq!(by_name("meta").kind, "object");
        assert!(by_name("meta")
            .children
            .iter()
            .any(|f| f.name == "ok" && f.kind == "boolean"));
        assert_eq!(by_name("rate").kind, "number");

        let seeded = ResponseDefinition::seeded(201, "创建成功", r#"{"id":7}"#);
        assert_eq!(seeded.status, 201);
        assert_eq!(seeded.examples.len(), 1);
        assert_eq!(seeded.fields.len(), 1);
        assert_eq!(seeded.selected_body(), "{\n  \"id\": 7\n}");
    }

    #[test]
    fn json_path_reads_arrays() {
        let v: serde_json::Value =
            serde_json::from_str(r#"{"data":{"items":[{"id":7}]}}"#).unwrap();
        assert_eq!(
            json_path(&v, "$.data.items[0].id").unwrap(),
            &serde_json::json!(7)
        );
        assert!(json_path(&v, "$.data.missing").is_none());
    }

    #[test]
    fn flat_workspace_migrates_to_modules_and_nested_dirs() {
        let mut ws = Workspace {
            version: 2,
            name: "old".to_string(),
            project_id: String::new(),
            teams: Vec::new(),
            projects: Vec::new(),
            active_team: 0,
            active_project: 0,
            modules: Vec::new(),
            data_models: Vec::new(),
            components: Vec::new(),
            folders: vec![
                Folder {
                    id: 10,
                    name: "用户中心".to_string(),
                    expanded: true,
                    description: String::new(),
                    parent: None,
                    module: 0,
                },
                Folder {
                    id: 11,
                    name: "内容服务".to_string(),
                    expanded: true,
                    description: String::new(),
                    parent: None,
                    module: 0,
                },
            ],
            apis: vec![ApiDef::empty(20, 10, "用户列表")],
            environments: Vec::new(),
            global_vars: Vec::new(),
            global_params: Vec::new(),
            active_env: None,
            suites: Vec::new(),
            runs: Vec::new(),
            history: Vec::new(),
            next_id: 30,
            ui_sidebar_width: 276.0,
            ui_response_height: 300.0,
            ui_theme_mode: "system".to_string(),
            ui_theme_accent: "blue".to_string(),
            ui_theme_style: "default".to_string(),
            ui_font_scale: 1.0,
        };
        ws.migrate();
        assert_eq!(ws.modules.len(), 2);
        assert_eq!(ws.modules[0].name, "用户中心");
        assert_eq!(ws.folder(10).unwrap().module, ws.modules[0].id);
        assert_eq!(ws.api(20).unwrap().folder, 10);
        assert_eq!(ws.module_api_count(ws.modules[0].id), 1);

        // A new child directory stays under its parent.
        let child = ws.alloc_id();
        ws.folders.push(Folder {
            id: child,
            name: "账号管理".to_string(),
            expanded: true,
            description: String::new(),
            parent: Some(10),
            module: ws.modules[0].id,
        });
        assert_eq!(ws.folder_and_descendants(10), vec![10, child]);
        assert_eq!(ws.folder_path(child), "账号管理");
    }

    #[test]
    fn prefix_splits_and_rejoins_the_interface_url() {
        let parts = split_prefixed_url("{{baseUrl}}/v1/responses", "http://192.168.5.9/agentic");
        assert!(parts.uses_prefix);
        assert_eq!(parts.prefix, "http://192.168.5.9/agentic");
        assert_eq!(parts.path, "/v1/responses");

        // An imported absolute address that matches the environment prefix
        // is shown as prefix + path, and editing stores the relative path.
        let parts = split_prefixed_url(
            "http://192.168.5.9/agentic/v1/responses",
            "http://192.168.5.9/agentic",
        );
        assert!(parts.uses_prefix);
        assert_eq!(parts.path, "/v1/responses");
        assert_eq!(
            join_prefixed_url(&parts.path, parts.uses_prefix, false),
            "{{baseUrl}}/v1/responses"
        );

        // An address on another host is not silently rebased.
        let parts = split_prefixed_url("https://other.example/x", "http://192.168.5.9");
        assert!(!parts.uses_prefix);
        assert_eq!(parts.path, "https://other.example/x");
        assert_eq!(
            resolve_prefixed_url("{{baseUrl}}/users", "http://localhost:8648"),
            "http://localhost:8648/users"
        );
    }

    #[test]
    fn environment_owns_one_prefix_url() {
        let mut env = Environment {
            id: 1,
            name: "开发环境".to_string(),
            vars: vec![
                KvRow::new("token", "abc", ""),
                KvRow::new("baseUrl", "http://a.test", "接口根地址"),
            ],
        };
        assert_eq!(env.base_url(), "http://a.test");
        env.set_base_url("http://b.test");
        assert_eq!(env.base_url(), "http://b.test");
        assert_eq!(env.vars.len(), 2, "editing does not add a second base URL");
        assert!(!is_base_url_key("token"));
    }

    #[test]
    fn base_url_warning_follows_the_original_tz() {
        // "建议前置 URL 不要斜杠（/）结尾；建议接口路径以斜杠（/）起始"
        assert!(base_url_warning("https://api.test/")
            .unwrap()
            .contains("不要斜杠"));
        // The product placeholder host, and the rebuild's own placeholder.
        assert_eq!(
            base_url_warning("https://api.your-api-server.com"),
            Some("请更换为您自己的服务器地址")
        );
        assert_eq!(
            base_url_warning("https://api.example.com"),
            Some("请更换为您自己的服务器地址")
        );
        assert_eq!(base_url_warning("https://api.test"), None);
        assert_eq!(base_url_warning("   "), None);
    }

    #[test]
    fn old_absolute_imports_adopt_the_shared_origin() {
        let mut ws = Workspace {
            version: 3,
            name: "old".to_string(),
            project_id: String::new(),
            teams: Vec::new(),
            projects: Vec::new(),
            active_team: 0,
            active_project: 0,
            modules: Vec::new(),
            data_models: Vec::new(),
            components: Vec::new(),
            folders: Vec::new(),
            apis: (0..6)
                .map(|index| {
                    let mut api = ApiDef::empty(index + 1, 0, "接口");
                    api.url = format!("http://localhost:8648/v1/job{index}");
                    api
                })
                .collect(),
            environments: vec![Environment {
                id: 9,
                name: "环境 4".to_string(),
                vars: vec![KvRow::new("baseUrl", "https://api.example.com", "")],
            }],
            global_vars: Vec::new(),
            global_params: Vec::new(),
            active_env: Some(9),
            suites: Vec::new(),
            runs: Vec::new(),
            history: Vec::new(),
            next_id: 100,
            ui_sidebar_width: 276.0,
            ui_response_height: 300.0,
            ui_theme_mode: "system".to_string(),
            ui_theme_accent: "blue".to_string(),
            ui_theme_style: "default".to_string(),
            ui_font_scale: 1.0,
        };
        ws.adopt_common_prefix();
        assert_eq!(ws.env(9).unwrap().base_url(), "http://localhost:8648");
        assert_eq!(ws.api(1).unwrap().url, "{{baseUrl}}/v1/job0");
        assert_eq!(ws.api(6).unwrap().url, "{{baseUrl}}/v1/job5");
    }

    #[test]
    fn projects_keep_their_own_workspace_and_switch_cleanly() {
        let mut ws = crate::seed::demo_workspace();
        ws.migrate();
        assert!(ws.teams.len() >= 2, "demo has several teams");
        assert!(ws.projects.len() >= 4, "demo has several projects");
        let original = ws.active_project;
        let original_name = ws.name.clone();
        let original_apis = ws.apis.len();
        let team = ws.active_team;

        let (project, starter) = ws.create_project(team, "测试项目", "独立接口集");
        assert!(ws.switch_project(project));
        assert_eq!(ws.name, "测试项目");
        assert_eq!(ws.apis.len(), 1);
        assert_eq!(ws.apis[0].id, starter);
        // Edits stay in this project, and switching back restores the first
        // project's full workspace.
        ws.api_mut(starter).unwrap().name = "独立的登录接口".to_string();
        ws.capture_active_project();
        assert_eq!(
            ws.project(project).unwrap().data.apis[0].name,
            "独立的登录接口"
        );
        assert!(ws.switch_project(original));
        assert_eq!(ws.name, original_name);
        assert_eq!(ws.apis.len(), original_apis);
        assert_ne!(ws.apis[0].name, "独立的登录接口");

        // Teams, projects and each project's data round-trip through the
        // saved format the app writes.
        let text = serde_json::to_string(&ws).unwrap();
        let back: Workspace = serde_json::from_str(&text).unwrap();
        assert_eq!(back.teams.len(), ws.teams.len());
        assert_eq!(back.projects.len(), ws.projects.len());
        assert_eq!(back.active_project, ws.active_project);
    }

    #[test]
    fn every_module_gets_its_own_stable_mock_id() {
        let mut ws = crate::seed::demo_workspace();
        ws.migrate();
        let ids: Vec<String> = ws.modules.iter().map(|m| m.mock_id.clone()).collect();
        assert!(ids.len() >= 2);
        assert!(ids.iter().all(|id| !id.trim().is_empty()));
        for (index, id) in ids.iter().enumerate() {
            assert!(
                ids.iter().skip(index + 1).all(|other| other != id),
                "duplicate module mock id {id}"
            );
        }
        // The id survives a reload: migrating an already-tagged workspace
        // never regenerates it.
        let before = ids.clone();
        ws.migrate();
        let after: Vec<String> = ws.modules.iter().map(|m| m.mock_id.clone()).collect();
        assert_eq!(before, after);

        // Interfaces inherit their module's id, so two modules never share a
        // Mock address prefix even when their paths match.
        let mut per_module = std::collections::HashMap::new();
        for api in &ws.apis {
            per_module
                .entry(ws.api_mock_id(api))
                .or_insert_with(Vec::new)
                .push(api.id);
        }
        assert!(per_module.len() >= 2);
    }

    #[test]
    fn duplicate_environment_copies_vars_and_avoids_duplicate_names() {
        let mut ws = crate::seed::demo_workspace();
        let original = ws
            .active_environment()
            .cloned()
            .expect("seed has an environment");
        let copy = ws.duplicate_environment(original.id).expect("copy exists");
        let copied = ws.env(copy).expect("copied environment");
        assert_ne!(copied.id, original.id);
        assert_eq!(copied.vars.len(), original.vars.len());
        assert_eq!(copied.base_url(), original.base_url());
        assert!(copied.name.ends_with("副本"));
        assert!(copied.name != original.name);
        // A second copy gets its own free name instead of colliding.
        let second = ws.duplicate_environment(original.id).unwrap();
        assert_ne!(ws.env(second).unwrap().name, ws.env(copy).unwrap().name);
    }

    #[test]
    fn removing_the_active_environment_selects_another() {
        let mut ws = crate::seed::demo_workspace();
        let first = ws.environments.first().map(|e| e.id).unwrap();
        ws.active_env = Some(first);
        assert!(ws.remove_environment(first));
        assert_eq!(ws.active_env, ws.environments.first().map(|e| e.id));
        assert!(!ws.remove_environment(999_999));
    }

    #[test]
    fn global_parameters_keep_their_enabled_flag_across_saves() {
        let mut ws = crate::seed::demo_workspace();
        ws.global_params = vec![
            GlobalParam::new("Header", "x-project-id", "21229642152", "项目号"),
            GlobalParam::new("Header", "platform-user", "张三", ""),
        ];
        ws.global_params[1].enabled = false;
        let text = serde_json::to_string(&ws).unwrap();
        let restored: Workspace = serde_json::from_str(&text).unwrap();
        assert_eq!(restored.global_params.len(), 2);
        assert!(restored.global_params[0].enabled);
        assert!(!restored.global_params[1].enabled);
        assert_eq!(restored.global_params[1].value, "张三");
    }

    #[test]
    fn blank_parameter_placeholders_are_dropped() {
        let mut ws = crate::seed::demo_workspace();
        let id = ws.apis.first().map(|a| a.id).unwrap();
        ws.api_mut(id).unwrap().params = vec![KvRow::empty(), KvRow::new("id", "1", "路径参数")];
        assert!(ws.api(id).unwrap().params.iter().any(|row| row.is_blank()));
        ws.clear_blank_param_rows();
        let params = &ws.api(id).unwrap().params;
        assert!(!params.iter().any(|row| row.is_blank()));
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].key, "id");
    }

    #[test]
    fn switching_request_body_examples_keeps_each_edit() {
        let mut api = ApiDef::empty(1, 1, "rename");
        api.body_examples = vec![
            ResponseExample::new("重命名文件", "{\"from\":\"a\",\"to\":\"b\"}"),
            ResponseExample::new("重命名文件夹", "{\"from\":\"refs\",\"to\":\"docs\"}"),
        ];
        api.body = api.body_examples[0].body.clone();
        api.set_body_text("{\"from\":\"a\",\"to\":\"c\"}");
        assert_eq!(api.body_examples[0].body, "{\"from\":\"a\",\"to\":\"c\"}");
        api.select_body_example(1);
        assert_eq!(api.selected_body_example, 1);
        assert_eq!(api.body, api.body_examples[1].body);
        assert_eq!(
            api.body_examples[0].body, "{\"from\":\"a\",\"to\":\"c\"}",
            "the first example keeps the edit"
        );
        api.set_body_text("{\"from\":\"refs\",\"to\":\"archive\"}");
        assert_eq!(
            api.body_examples[1].body,
            "{\"from\":\"refs\",\"to\":\"archive\"}"
        );
        // Out-of-range selection clamps to the last existing example.
        api.select_body_example(99);
        assert_eq!(api.selected_body_example, 1);
    }

    #[test]
    fn switching_examples_without_any_is_a_no_op() {
        let mut api = ApiDef::empty(1, 1, "plain");
        api.set_body_text("{\"a\":1}");
        api.select_body_example(3);
        assert_eq!(api.body, "{\"a\":1}");
        assert!(api.body_examples.is_empty());
    }

    #[test]
    fn response_examples_from_older_saves_still_load() {
        // Workspaces written before the example dialog existed have neither
        // description nor OAS key; both must default to empty.
        let example: ResponseExample =
            serde_json::from_str(r#"{"name":"成功示例","body":"{}"}"#).unwrap();
        assert_eq!(example.description, "");
        assert_eq!(example.oas_key, "");
        let saved = serde_json::to_string(&example).unwrap();
        let restored: ResponseExample = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.name, "成功示例");
        assert_eq!(restored.body, "{}");
    }

    #[test]
    fn a_duplicate_oas_key_is_rejected_but_the_edited_example_keeps_its_own() {
        let mut response = ResponseDefinition::new(200, "成功");
        let mut first = ResponseExample::new("第一组", "{}");
        first.oas_key = "ok".to_string();
        response.examples.push(first);
        let mut second = ResponseExample::new("第二组", "{}");
        second.oas_key = "busy".to_string();
        response.examples.push(second);

        assert!(response.oas_key_taken(None, "ok"));
        assert!(response.oas_key_taken(None, "ok "));
        assert!(!response.oas_key_taken(Some(0), "ok"));
        assert!(response.oas_key_taken(Some(1), "ok"));
        assert!(response.oas_key_taken(None, "busy"));
        assert!(!response.oas_key_taken(Some(1), "busy"));
        assert!(!response.oas_key_taken(None, ""));
        assert!(!response.oas_key_taken(None, "  "));
    }

    #[test]
    fn assertion_status_matches() {
        let resp = ResponseData {
            status: 200,
            ..Default::default()
        };
        let a = Assertion::new(AssertKind::StatusEquals, "", "200");
        assert!(evaluate(&a, &resp).passed);
    }
}
