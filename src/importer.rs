//! Importing APIs from cURL, OpenAPI/Swagger and Postman collections.
//!
//! Everything is parsed locally with serde; no network access is involved.

use serde_json::{json, Map, Value};

use crate::model::{
    fields_from_json, is_base_url_key, ApiDef, AssertKind, Assertion, Auth, AuthAddTo, AuthKind,
    BodyMode, ComponentDef, DataModel, KvRow, ModelField, ResponseDefinition, ResponseExample,
    ResponseField, ResponseHeader,
};

/// A single environment exported by this app ("导出环境").
///
/// The document is deliberately small: a name and a list of variables. It is
/// not an API document, so it takes its own import path instead of becoming
/// an interface with an empty path.
#[derive(Clone, Debug, Default)]
pub struct ImportedEnvironment {
    pub name: String,
    pub vars: Vec<KvRow>,
}

#[derive(Clone, Debug, Default)]
pub struct ImportOutcome {
    pub source: String,
    pub folders: Vec<String>,
    /// APIs whose `folder` field is a temporary index into `folders`.
    pub apis: Vec<ApiDef>,
    /// Data models parsed from `components.schemas` (or Swagger
    /// `definitions`). They are created in the target module when the
    /// import is applied.
    pub models: Vec<DataModel>,
    /// Response and auth components parsed from `components.responses` and
    /// `components.securitySchemes`, shown under the module's 组件库.
    pub components: Vec<ComponentDef>,
    pub variables: Vec<(String, String)>,
    /// When the file was an environment export, the environment it carries.
    /// Such an import creates or updates an environment and no interfaces.
    pub environment: Option<ImportedEnvironment>,
    pub warnings: Vec<String>,
}

impl ImportOutcome {
    fn folder_index(&mut self, name: &str) -> u64 {
        let name = if name.trim().is_empty() {
            "导入的接口"
        } else {
            name.trim()
        };
        if let Some(i) = self.folders.iter().position(|f| f == name) {
            i as u64
        } else {
            self.folders.push(name.to_string());
            (self.folders.len() - 1) as u64
        }
    }
}

pub fn import_file(path: &str) -> Result<ImportOutcome, String> {
    let mut path = path.trim().trim_matches('"').to_string();
    if path.is_empty() {
        return Err("请输入文件路径".to_string());
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            path = std::path::Path::new(&home)
                .join(rest)
                .to_string_lossy()
                .to_string();
        }
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("无法读取文件：{e}"))?;
    import_text(&text)
}

pub fn import_text(text: &str) -> Result<ImportOutcome, String> {
    // Exported JSON often starts with a byte-order mark; serde would treat it
    // as part of the first key and reject an otherwise valid document.
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("内容为空".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("curl ") || lower.starts_with("$ curl ") {
        return import_curl(trimmed);
    }
    let value: Value = serde_json::from_str(trimmed)
        .or_else(|_| serde_yaml::from_str::<Value>(trimmed))
        .map_err(|e| format!("无法解析 JSON / YAML：{e}"))?;

    let format = value
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if format == "rustapi-environment" || format == "apifox-environment" {
        return import_environment(&value);
    }

    if value.get("openapi").is_some() || value.get("swagger").is_some() {
        import_openapi(&value)
    } else if value.get("info").is_some() && value.get("item").is_some() {
        import_postman(&value)
    } else if value.get("requests").is_some() {
        Err("暂不支持该导出格式，请使用 Postman Collection v2 或 OpenAPI 3".to_string())
    } else {
        Err(
            "无法识别格式：支持 cURL、OpenAPI/Swagger、Postman Collection，以及本应用导出的环境 JSON"
                .to_string(),
        )
    }
}

/// Read an environment export written by "导出环境". The shape is
/// `{format, version, name, variables:[{key,value,description,enabled}]}`;
/// older or hand-written files may leave `description`/`enabled` out, so both
/// are optional.
fn import_environment(value: &Value) -> Result<ImportOutcome, String> {
    let name = value
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("导入的环境")
        .to_string();
    let mut vars = Vec::new();
    if let Some(list) = value.get("variables").and_then(|v| v.as_array()) {
        for row in list {
            let key = row
                .get("key")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if key.is_empty() {
                continue;
            }
            let value_text = match row.get("value") {
                Some(Value::String(text)) => text.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            };
            let description = row
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let enabled = row.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            let mut variable = KvRow::new(&key, &value_text, &description);
            variable.enabled = enabled;
            vars.push(variable);
        }
    }
    if vars.is_empty() {
        return Err("这个环境文件里没有可导入的变量".to_string());
    }
    Ok(ImportOutcome {
        source: name.clone(),
        environment: Some(ImportedEnvironment { name, vars }),
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// cURL
// ---------------------------------------------------------------------------

fn tokenize_curl(input: &str) -> Vec<String> {
    let cleaned = input.replace("\\\r\n", " ").replace("\\\n", " ");
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = cleaned.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match quote {
            Some('\'') => {
                if c == '\'' {
                    quote = None;
                } else {
                    current.push(c);
                }
            }
            Some('"') => {
                if c == '"' {
                    quote = None;
                } else if c == '\\' {
                    if let Some(&next) = chars.peek() {
                        if next == '"' || next == '\\' || next == '$' || next == '`' {
                            current.push(chars.next().unwrap());
                        } else {
                            current.push(c);
                        }
                    }
                } else {
                    current.push(c);
                }
            }
            _ => {
                if c == '\'' || c == '"' {
                    quote = Some(c);
                } else if c.is_whitespace() {
                    if !current.is_empty() {
                        tokens.push(std::mem::take(&mut current));
                    }
                } else if c == '\\' {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                } else {
                    current.push(c);
                }
            }
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

pub fn import_curl(input: &str) -> Result<ImportOutcome, String> {
    let tokens = tokenize_curl(input);
    let mut method = String::new();
    let mut url = String::new();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut body = String::new();
    let mut forms: Vec<KvRow> = Vec::new();
    let mut user: Option<String> = None;
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i].as_str();
        let next = tokens.get(i + 1).cloned();
        match t {
            "curl" => {}
            "-X" | "--request" => {
                if let Some(v) = next {
                    method = v.to_ascii_uppercase();
                    i += 1;
                }
            }
            "-H" | "--header" => {
                if let Some(v) = next {
                    if let Some((k, val)) = v.split_once(':') {
                        headers.push((k.trim().to_string(), val.trim().to_string()));
                    }
                    i += 1;
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-ascii" => {
                if let Some(v) = next {
                    if !body.is_empty() {
                        body.push('&');
                    }
                    body.push_str(&v);
                    i += 1;
                }
            }
            "--data-urlencode" => {
                if let Some(v) = next {
                    if !body.is_empty() {
                        body.push('&');
                    }
                    body.push_str(&v);
                    i += 1;
                }
            }
            "-F" | "--form" => {
                if let Some(v) = next {
                    if let Some((k, val)) = v.split_once('=') {
                        forms.push(KvRow::new(k.trim(), val.trim(), ""));
                    }
                    i += 1;
                }
            }
            "-u" | "--user" => {
                if let Some(v) = next {
                    user = Some(v);
                    i += 1;
                }
            }
            "--url" => {
                if let Some(v) = next {
                    url = v;
                    i += 1;
                }
            }
            "-b" | "--cookie" => {
                if let Some(v) = next {
                    headers.push(("Cookie".to_string(), v));
                    i += 1;
                }
            }
            "-A" | "--user-agent" => {
                if let Some(v) = next {
                    headers.push(("User-Agent".to_string(), v));
                    i += 1;
                }
            }
            "--compressed" | "-k" | "--insecure" | "-s" | "--silent" | "-L" | "--location"
            | "-i" | "--include" | "-v" | "--verbose" => {}
            _ if t.starts_with('-') => {}
            _ => {
                if url.is_empty() {
                    url = t.to_string();
                }
            }
        }
        i += 1;
    }

    if url.is_empty() {
        return Err("没有在 cURL 中找到请求地址".to_string());
    }
    if method.is_empty() {
        method = if body.is_empty() && forms.is_empty() {
            "GET".to_string()
        } else {
            "POST".to_string()
        };
    }

    let mut outcome = ImportOutcome {
        source: "cURL 导入".to_string(),
        ..Default::default()
    };
    let folder = outcome.folder_index("导入的接口");
    let name = url
        .split('?')
        .next()
        .unwrap_or(&url)
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("cURL 请求")
        .to_string();
    let mut api = ApiDef::empty(0, folder, &name);
    api.method = method;
    api.url = url;
    api.headers = headers
        .into_iter()
        .map(|(k, v)| KvRow::new(&k, &v, ""))
        .collect();
    if api.headers.is_empty() {
        api.headers.push(KvRow::empty());
    }
    let content_type = api
        .headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case("content-type"))
        .map(|h| h.value.to_ascii_lowercase())
        .unwrap_or_default();
    if !forms.is_empty() {
        api.body_mode = BodyMode::Multipart;
        api.body_rows = forms.clone();
        api.body = forms
            .iter()
            .map(|f| format!("{}={}", f.key, f.value))
            .collect::<Vec<_>>()
            .join("\n");
    } else if !body.is_empty() {
        if content_type.contains("json") || serde_json::from_str::<Value>(&body).is_ok() {
            api.body_mode = BodyMode::Json;
            api.body = pretty_json(&body);
        } else if content_type.contains("x-www-form-urlencoded") {
            api.body_mode = BodyMode::FormUrlEncoded;
            api.body_rows = body
                .split('&')
                .filter(|pair| !pair.trim().is_empty())
                .map(|pair| {
                    let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                    KvRow::new(key.trim(), value.trim(), "")
                })
                .collect();
            api.body = api
                .body_rows
                .iter()
                .map(|row| format!("{}={}", row.key, row.value))
                .collect::<Vec<_>>()
                .join("\n");
        } else {
            api.body_mode = BodyMode::Text;
            api.body = body;
        }
    }
    if let Some(user) = user {
        if let Some((u, p)) = user.split_once(':') {
            api.auth = Auth {
                kind: AuthKind::Basic,
                username: u.to_string(),
                password: p.to_string(),
                ..Default::default()
            };
        }
    }
    api.tests = vec![Assertion::new(AssertKind::StatusEquals, "", "200")];
    outcome.apis.push(api);
    Ok(outcome)
}

// ---------------------------------------------------------------------------
// OpenAPI / Swagger
// ---------------------------------------------------------------------------

fn import_openapi(root: &Value) -> Result<ImportOutcome, String> {
    let title = root
        .pointer("/info/title")
        .and_then(|v| v.as_str())
        .unwrap_or("OpenAPI 导入")
        .to_string();
    let mut outcome = ImportOutcome {
        source: title,
        ..Default::default()
    };
    let base_url = openapi_base_url(root);
    let paths = root
        .get("paths")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "OpenAPI 文档里没有 paths".to_string())?;

    let mut count = 0usize;
    for (path, item) in paths {
        let Some(item_obj) = item.as_object() else {
            continue;
        };
        let path_params = item_obj
            .get("parameters")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        for method in ["get", "post", "put", "patch", "delete", "head", "options"] {
            let Some(op) = item_obj.get(method) else {
                continue;
            };
            if !op.is_object() {
                continue;
            }
            let tag = operation_folder(op);
            let folder = outcome.folder_index(&tag);
            // The original names an imported operation
            // `summary ?? "<METHOD> <path>"` (98772.7cf8225d.async.js,
            // byte 105,722: `name:e.summary??`${a.toUpperCase()} ${r}``;
            // `operationId` sits at byte 105,869 and is only stored).
            // `operationId` is stored beside the name, never used as the
            // name; the earlier rebuild invented that fallback.
            let name = match op.get("summary") {
                Some(Value::String(summary)) => summary.clone(),
                _ => format!("{} {}", method.to_ascii_uppercase(), path),
            };
            let mut api = ApiDef::empty(0, folder, &name);
            api.method = method.to_ascii_uppercase();
            // The original keeps the server in the environment's 前置 URL and
            // stores only the path on the interface, so switching environments
            // moves every imported interface with it.
            api.url = path.clone();
            if !base_url.is_empty()
                && !outcome
                    .variables
                    .iter()
                    .any(|(key, _)| is_base_url_key(key))
            {
                outcome
                    .variables
                    .push(("baseUrl".to_string(), base_url.clone()));
            }
            api.description = op
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let mut params = path_params.clone();
            if let Some(list) = op.get("parameters").and_then(|v| v.as_array()) {
                params.extend(list.iter().cloned());
            }
            let mut headers: Vec<KvRow> = Vec::new();
            let mut cookies: Vec<KvRow> = Vec::new();
            for p in &params {
                let p = resolve_ref(root, p);
                let Some(obj) = p.as_object() else { continue };
                let pname = obj.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if pname.is_empty() {
                    continue;
                }
                let location = obj.get("in").and_then(|v| v.as_str()).unwrap_or("");
                let desc = obj
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let required = obj
                    .get("required")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let example = obj
                    .get("example")
                    .or_else(|| obj.get("default"))
                    .map(value_to_string)
                    // OpenAPI lets a parameter carry an `examples` map instead
                    // of one `example`; the first entry is the value the
                    // original's getExampleValueAndSummary uses.
                    .or_else(|| first_named_example(root, p).map(|value| value_to_string(&value)))
                    .or_else(|| {
                        obj.get("schema")
                            .and_then(|s| s.get("example"))
                            .map(value_to_string)
                    })
                    .or_else(|| {
                        obj.get("schema")
                            .and_then(|s| s.get("default"))
                            .map(value_to_string)
                    })
                    .unwrap_or_else(|| placeholder_for_param(root, obj, pname));
                match location {
                    "header" => headers.push(KvRow::new(pname, &example, desc)),
                    "cookie" => cookies.push(KvRow::new(pname, &example, desc)),
                    "query" | "path" => {
                        let mut row = KvRow::new(pname, &example, desc);
                        row.enabled = required || !example.is_empty();
                        row.required = required;
                        api.params.push(row);
                    }
                    _ => {}
                }
            }
            if headers.is_empty() {
                headers.push(KvRow::empty());
            }
            api.headers = headers;
            api.cookies = cookies;

            apply_request_body(root, op, &mut api);

            // Every status in the document becomes its own response
            // definition, each with the document's description, headers,
            // body structure and example. The first 2xx one also feeds the
            // Mock body and the default tests.
            let responses = parse_responses(root, op);
            api.responses = responses.clone();
            if let Some(ok) = api
                .responses
                .iter()
                .find(|r| (200..300).contains(&r.status))
                .or_else(|| api.responses.first())
            {
                api.mock_status = ok.status;
                api.selected_response = api
                    .responses
                    .iter()
                    .position(|r| r.status == ok.status)
                    .unwrap_or(0);
                if let Some(example) = ok.examples.first() {
                    api.mock_body = example.body.clone();
                    api.response_example = example.body.clone();
                }
            }
            let ok_status = api
                .responses
                .iter()
                .find(|r| (200..300).contains(&r.status))
                .map(|r| r.status.to_string())
                .unwrap_or_else(|| "200".to_string());
            api.tests = vec![
                Assertion::new(AssertKind::StatusEquals, "", &ok_status),
                Assertion::new(AssertKind::ResponseTimeLt, "", "3000"),
            ];
            outcome.apis.push(api);
            count += 1;
        }
    }
    if count == 0 {
        return Err("没有找到可导入的接口".to_string());
    }
    parse_openapi_models(root, &mut outcome);
    parse_openapi_components(root, &mut outcome);
    let model_count = outcome.models.len();
    let component_count = outcome.components.len();
    outcome.warnings.push(format!("共导入 {count} 个接口"));
    if model_count > 0 {
        outcome.warnings.push(format!("{model_count} 个数据模型"));
    }
    if component_count > 0 {
        outcome.warnings.push(format!("{component_count} 个组件"));
    }
    Ok(outcome)
}

/// Read every schema under `components.schemas` (OpenAPI 3) or
/// `definitions` (Swagger 2) into a data model. Nested object properties are
/// flattened with dotted names so the existing field table can edit them.
fn parse_openapi_models(root: &Value, outcome: &mut ImportOutcome) {
    let schemas = root
        .pointer("/components/schemas")
        .and_then(|v| v.as_object())
        .or_else(|| root.get("definitions").and_then(|v| v.as_object()));
    let Some(schemas) = schemas else { return };
    for (name, schema) in schemas {
        let schema = resolve_ref(root, schema);
        let mut fields = Vec::new();
        collect_schema_fields(root, schema, "", &mut fields, 0, &mut Vec::new());
        let description = schema
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        outcome.models.push(DataModel {
            id: 0,
            module: 0,
            name: name.clone(),
            description,
            fields,
            expanded: true,
        });
    }
}

fn schema_kind(schema: &Value) -> String {
    match schema.get("type").and_then(|v| v.as_str()) {
        Some("integer") => "integer".to_string(),
        Some("number") => "number".to_string(),
        Some("boolean") => "boolean".to_string(),
        Some("array") => "array".to_string(),
        Some("object") => "object".to_string(),
        Some("string") => "string".to_string(),
        _ => {
            if schema.get("properties").is_some() {
                "object".to_string()
            } else if schema.get("items").is_some() {
                "array".to_string()
            } else {
                "string".to_string()
            }
        }
    }
}

fn collect_schema_fields(
    root: &Value,
    schema: &Value,
    prefix: &str,
    out: &mut Vec<ModelField>,
    depth: usize,
    seen: &mut Vec<String>,
) {
    if depth > 4 || out.len() >= 240 {
        return;
    }
    let schema = resolve_ref(root, schema);
    let Some(props) = schema.get("properties").and_then(|v| v.as_object()) else {
        return;
    };
    let required: Vec<String> = schema
        .get("required")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(|x| x.to_string()))
                .collect()
        })
        .unwrap_or_default();
    for (prop, prop_schema) in props {
        let resolved = resolve_ref(root, prop_schema);
        let name = if prefix.is_empty() {
            prop.clone()
        } else {
            format!("{prefix}.{prop}")
        };
        let mut kind = schema_kind(resolved);
        if prop_schema.get("$ref").is_some() && kind == "object" {
            kind = "object".to_string();
        }
        let description = resolved
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let example = resolved
            .get("example")
            .or_else(|| resolved.get("default"))
            .map(value_to_string)
            .unwrap_or_default();
        out.push(ModelField {
            name: name.clone(),
            kind,
            required: required.iter().any(|r| r == prop),
            description,
            example,
        });
        if depth < 4 {
            collect_schema_fields(root, resolved, &name, out, depth + 1, seen);
            if let Some(items) = resolved.get("items") {
                let items = resolve_ref(root, items);
                if items.get("properties").is_some() {
                    collect_schema_fields(root, items, &format!("{name}[]"), out, depth + 1, seen);
                }
            }
        }
    }
}

/// Read `components.responses` into 响应组件 and `securitySchemes` into
/// 鉴权组件, the two groups the original fills from a document.
fn parse_openapi_components(root: &Value, outcome: &mut ImportOutcome) {
    if let Some(responses) = root
        .pointer("/components/responses")
        .and_then(|v| v.as_object())
    {
        for (name, response) in responses {
            let response = resolve_ref(root, response);
            let description = response
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let schema = response
                .pointer("/content/application~1json/schema")
                .or_else(|| {
                    response
                        .get("content")
                        .and_then(|v| v.as_object())
                        .and_then(|content| content.values().next())
                        .and_then(|media| media.get("schema"))
                });
            let body = schema
                .and_then(|schema| {
                    let schema = resolve_ref(root, schema);
                    let mut seen = Vec::new();
                    let sample = sample_from_schema(root, schema, 0, &mut seen);
                    serde_json::to_string_pretty(&sample).ok()
                })
                .unwrap_or_default();
            outcome.components.push(ComponentDef {
                id: 0,
                module: 0,
                name: name.clone(),
                group: "响应组件".to_string(),
                description,
                body,
            });
        }
    }
    if let Some(security) = root
        .pointer("/components/securitySchemes")
        .and_then(|v| v.as_object())
    {
        for (name, scheme) in security {
            let scheme = resolve_ref(root, scheme);
            let body = serde_json::to_string_pretty(scheme).unwrap_or_default();
            outcome.components.push(ComponentDef {
                id: 0,
                module: 0,
                name: name.clone(),
                group: "鉴权组件".to_string(),
                description: scheme
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                body,
            });
        }
    }
}

/// The directory an operation belongs to. OpenAPI puts it in the first tag;
/// Apifox exports also keep it in an `x-apifox-*` extension on operations
/// that carry no tags.
fn operation_folder(op: &Value) -> String {
    if let Some(tag) = op
        .get("tags")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return tag.trim().to_string();
    }
    for key in ["x-apifox-folder", "x-apifox-folder-name", "x-folder"] {
        if let Some(folder) = op
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        {
            return folder.trim().to_string();
        }
    }
    "默认分组".to_string()
}

fn openapi_base_url(root: &Value) -> String {
    if let Some(servers) = root.get("servers").and_then(|v| v.as_array()) {
        if let Some(first) = servers.first() {
            if let Some(url) = first.get("url").and_then(|v| v.as_str()) {
                let mut url = url.trim_end_matches('/').to_string();
                if let Some(vars) = first.get("variables").and_then(|v| v.as_object()) {
                    for (k, v) in vars {
                        if let Some(default) = v.get("default").and_then(|d| d.as_str()) {
                            url = url.replace(&format!("{{{k}}}"), default);
                        }
                    }
                }
                if url.starts_with("http") {
                    return url;
                }
            }
        }
    }
    // Swagger 2
    let host = root.get("host").and_then(|v| v.as_str());
    let base_path = root.get("basePath").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(host) = host {
        let scheme = root
            .get("schemes")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .unwrap_or("https");
        return format!("{scheme}://{host}{base_path}")
            .trim_end_matches('/')
            .to_string();
    }
    String::new()
}

fn resolve_ref<'a>(root: &'a Value, value: &'a Value) -> &'a Value {
    if let Some(reference) = value.get("$ref").and_then(|v| v.as_str()) {
        let pointer = reference.strip_prefix("#/").unwrap_or(reference);
        let mut cur = root;
        for part in pointer.split('/') {
            match cur.get(part) {
                Some(next) => cur = next,
                None => return value,
            }
        }
        cur
    } else {
        value
    }
}

fn placeholder_for_param(root: &Value, param: &Map<String, Value>, name: &str) -> String {
    if let Some(schema) = param.get("schema") {
        let sample = sample_from_schema(root, schema, 0, &mut Vec::new());
        if !sample.is_null() {
            return value_to_string(&sample);
        }
    }
    match name {
        "id" | "petId" | "userId" | "orderId" => "1".to_string(),
        _ => "string".to_string(),
    }
}

/// Whether a media-type key (which may carry parameters such as
/// `; charset=utf-8` or `; boundary=…`) is the given type.
fn is_media_type(key: &str, wanted: &str) -> bool {
    key.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case(wanted)
}

fn is_form_media_type(key: &str) -> bool {
    is_media_type(key, "multipart/form-data")
        || is_media_type(key, "application/x-www-form-urlencoded")
}

/// Read one property's declared value: the first of `examples`, then
/// `example`, then `default`. The original's `schemaToBodyParameter`
/// (92801.9aa60961.async.js @ 51,497) checks them in that order (@ 52,339 /
/// 52,418 / 52,464) and leaves the value empty when none is declared.
fn schema_example_value(schema: &Value) -> Option<Value> {
    schema
        .get("examples")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .cloned()
        .or_else(|| schema.get("example").cloned())
        .or_else(|| schema.get("default").cloned())
}

/// Collect the object properties of a schema, resolving `$ref` and merging
/// `allOf` parts. Depth and reference guards keep a recursive schema finite.
fn collect_form_properties(
    root: &Value,
    schema: &Value,
    out: &mut Vec<(String, Value)>,
    depth: usize,
    seen: &mut Vec<String>,
) {
    if depth > 5 {
        return;
    }
    if let Some(reference) = schema.get("$ref").and_then(|v| v.as_str()) {
        if seen.iter().any(|r| r == reference) {
            return;
        }
        seen.push(reference.to_string());
        collect_form_properties(root, resolve_ref(root, schema), out, depth + 1, seen);
        seen.pop();
        return;
    }
    if let Some(parts) = schema.get("allOf").and_then(|v| v.as_array()) {
        for part in parts {
            collect_form_properties(root, part, out, depth + 1, seen);
        }
    }
    if let Some(props) = schema.get("properties").and_then(|v| v.as_object()) {
        for (name, prop) in props {
            out.push((name.clone(), prop.clone()));
        }
    }
}

fn collect_form_required(
    root: &Value,
    schema: &Value,
    out: &mut Vec<String>,
    depth: usize,
    seen: &mut Vec<String>,
) {
    if depth > 5 {
        return;
    }
    if let Some(reference) = schema.get("$ref").and_then(|v| v.as_str()) {
        if seen.iter().any(|r| r == reference) {
            return;
        }
        seen.push(reference.to_string());
        collect_form_required(root, resolve_ref(root, schema), out, depth + 1, seen);
        seen.pop();
        return;
    }
    if let Some(parts) = schema.get("allOf").and_then(|v| v.as_array()) {
        for part in parts {
            collect_form_required(root, part, out, depth + 1, seen);
        }
    }
    if let Some(list) = schema.get("required").and_then(|v| v.as_array()) {
        for name in list.iter().filter_map(|v| v.as_str()) {
            if !out.iter().any(|n| n == name) {
                out.push(name.to_string());
            }
        }
    }
}

/// The body-row type a schema maps to. The original
/// `schemaToBodyParameter` (92801.9aa60961.async.js @ 51,497) turns
/// `format: binary` into a file only for form-data (byte 52,123–52,159),
/// a referenced object into an object, and otherwise keeps the schema type.
fn form_row_kind(root: &Value, schema: &Value, form_data: bool) -> String {
    let resolved = resolve_ref(root, schema);
    let format = resolved.get("format").and_then(|v| v.as_str());
    let ty = resolved.get("type").and_then(|v| v.as_str());
    if form_data && (ty == Some("file") || format == Some("binary")) {
        return "file".to_string();
    }
    if ty == Some("object") || resolved.get("properties").is_some() {
        return "object".to_string();
    }
    schema_kind(resolved)
}

fn form_row_value(schema: &Value, kind: &str) -> String {
    if kind == "file" || kind == "object" || kind == "array" {
        return String::new();
    }
    schema_example_value(schema)
        .map(|v| value_to_string(&v))
        .unwrap_or_default()
}

/// The single sample element of an array property. Its own type decides how
/// the nested editor renders it (a file element gets a file picker).
fn form_array_element(
    root: &Value,
    items: &Value,
    form_data: bool,
    depth: usize,
    seen: &mut Vec<String>,
) -> KvRow {
    let kind = form_row_kind(root, items, form_data);
    let resolved = resolve_ref(root, items);
    let mut child = KvRow::empty();
    child.kind = kind.clone();
    child.required = false;
    if kind == "object" {
        child.children = form_rows_from_schema(root, resolved, form_data, depth + 1, seen);
    } else if kind == "array" {
        if let Some(next) = resolved.get("items") {
            child.children = vec![form_array_element(root, next, form_data, depth + 1, seen)];
        }
    } else {
        child.value = form_row_value(resolved, &kind);
    }
    child
}

fn build_form_row(
    root: &Value,
    name: &str,
    schema: &Value,
    required: bool,
    form_data: bool,
    depth: usize,
    seen: &mut Vec<String>,
) -> KvRow {
    let resolved = resolve_ref(root, schema);
    let kind = form_row_kind(root, resolved, form_data);
    let description = resolved
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let mut row = KvRow::new(name, "", description);
    row.kind = kind.clone();
    row.required = required;
    row.enabled = true;
    match kind.as_str() {
        "object" => {
            row.children = form_rows_from_schema(root, resolved, form_data, depth + 1, seen);
        }
        "array" => {
            if let Some(items) = resolved.get("items") {
                row.children = vec![form_array_element(root, items, form_data, depth + 1, seen)];
            }
        }
        _ => {
            row.value = form_row_value(resolved, &kind);
        }
    }
    row
}

fn form_rows_from_schema(
    root: &Value,
    schema: &Value,
    form_data: bool,
    depth: usize,
    seen: &mut Vec<String>,
) -> Vec<KvRow> {
    if depth > 5 || schema.is_null() {
        return Vec::new();
    }
    let mut properties = Vec::new();
    collect_form_properties(root, schema, &mut properties, depth, seen);
    let mut required = Vec::new();
    collect_form_required(root, schema, &mut required, depth, seen);
    properties
        .into_iter()
        .map(|(name, property)| {
            let is_required = required.iter().any(|n| n == &name);
            build_form_row(root, &name, &property, is_required, form_data, depth, seen)
        })
        .collect()
}

fn form_rows_from_media(root: &Value, media: &Value, form_data: bool) -> Vec<KvRow> {
    let Some(schema) = media.get("schema") else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    form_rows_from_schema(root, schema, form_data, 0, &mut seen)
}

fn form_rows_preview(rows: &[KvRow]) -> String {
    rows.iter()
        .map(|row| {
            if row.kind == "file" {
                format!("{}=<文件>", row.key)
            } else {
                format!("{}={}", row.key, row.value)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Choose the body representation the document declares. This follows the
/// original's `handleRequestBody` (92801.9aa60961.async.js @ 53,652):
/// `multipart/form-data` becomes a form-data body (branch @ 54,528) with its
/// schema properties as rows, `application/x-www-form-urlencoded` becomes an
/// x-www-form-urlencoded body (@ 54,813), and everything else keeps the JSON
/// / raw example path.
fn apply_request_body(root: &Value, op: &Value, api: &mut ApiDef) {
    if let Some(body) = op.get("requestBody") {
        let body = resolve_ref(root, body);
        if let Some(content) = body.get("content").and_then(|v| v.as_object()) {
            if let Some((_, media)) = content
                .iter()
                .find(|(key, _)| is_media_type(key, "multipart/form-data"))
            {
                api.body_mode = BodyMode::Multipart;
                api.body_rows = form_rows_from_media(root, media, true);
                api.body = form_rows_preview(&api.body_rows);
                return;
            }
            if let Some((_, media)) = content
                .iter()
                .find(|(key, _)| is_media_type(key, "application/x-www-form-urlencoded"))
            {
                api.body_mode = BodyMode::FormUrlEncoded;
                api.body_rows = form_rows_from_media(root, media, false);
                api.body = form_rows_preview(&api.body_rows);
                return;
            }
        }
    }

    // Swagger 2 declares form fields as ordinary parameters with
    // `in: formData`. The original converts a Swagger 2 document with
    // swagger2openapi before importing it (`77396.0094ec4c.async.js`, module
    // 203935, `convertObj` @ byte 28,073, called from 92801 @ 161,347 with
    // `warnOnly` + `patch`), and that converter decides the media type:
    // `application/x-www-form-urlencoded` by default (@ 9,177),
    // `multipart/form-data` when `consumes` names it (@ 9,229), and otherwise
    // multipart only when there is no `consumes` at all and the operation has
    // a `type: file` or `string`/`binary` parameter (@ 9,333 / 9,393).
    if let Some(params) = op.get("parameters").and_then(|v| v.as_array()) {
        let mut consumes: Vec<String> = Vec::new();
        for holder in [Some(op), Some(root)] {
            if let Some(list) = holder
                .and_then(|h| h.get("consumes"))
                .and_then(|v| v.as_array())
            {
                for item in list.iter().filter_map(|v| v.as_str()) {
                    consumes.push(item.to_ascii_lowercase());
                }
            }
        }
        let multipart_declared = consumes.iter().any(|c| c.contains("multipart/form-data"));
        let has_file_param = params.iter().any(|param| {
            let param = resolve_ref(root, param);
            if param.get("in").and_then(|v| v.as_str()) != Some("formData") {
                return false;
            }
            let ty = param.get("type").and_then(|v| v.as_str());
            let format = param.get("format").and_then(|v| v.as_str());
            ty == Some("file") || (ty == Some("string") && format == Some("binary"))
        });
        let urlencoded = !(multipart_declared || (consumes.is_empty() && has_file_param));
        let mut rows: Vec<KvRow> = Vec::new();
        for param in params {
            let param = resolve_ref(root, param);
            if param.get("in").and_then(|v| v.as_str()) != Some("formData") {
                continue;
            }
            let name = param.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let required = param
                .get("required")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut seen = Vec::new();
            rows.push(build_form_row(
                root,
                name,
                param,
                required,
                !urlencoded,
                0,
                &mut seen,
            ));
        }
        if !rows.is_empty() {
            api.body_mode = if urlencoded {
                BodyMode::FormUrlEncoded
            } else {
                BodyMode::Multipart
            };
            api.body_rows = rows;
            api.body = form_rows_preview(&api.body_rows);
            return;
        }
    }

    // A JSON/raw media type keeps every named example. The first one becomes
    // the body the editor opens and a send uses, so switching the “示例” tab
    // is all the person has to do (the original stores examples[0].value as
    // the case data at 92801 byte 55,670).
    if let Some((_, media)) = request_body_media(root, op) {
        collect_request_body_examples(root, media, &mut api.body_examples);
        if !api.body_examples.is_empty() {
            api.body_mode = BodyMode::Json;
            api.selected_body_example = 0;
            api.body = api.body_examples[0].body.clone();
            return;
        }
    }

    if let Some(body) = request_body_example(root, op) {
        api.body_mode = BodyMode::Json;
        api.body = body;
    }
}

/// The media type a request body declares, preferring JSON exactly like the
/// rest of the importer: `application/json`, then any `*json*`, then the
/// first non-form media type, then anything.
fn request_body_media<'a>(root: &'a Value, op: &'a Value) -> Option<(&'a str, &'a Value)> {
    let body = resolve_ref(root, op.get("requestBody")?);
    let content = body.get("content")?.as_object()?;
    let (key, media) = content
        .get_key_value("application/json")
        .or_else(|| {
            content
                .iter()
                .find(|(key, _)| key.as_str().contains("json"))
        })
        .or_else(|| content.iter().find(|(key, _)| !is_form_media_type(key)))
        .or_else(|| content.iter().next())?;
    Some((key.as_str(), media))
}

/// The first value of an `examples` map, with `$ref`s resolved. Used for
/// parameters that declare several examples instead of one.
fn first_named_example(root: &Value, obj: &Value) -> Option<Value> {
    let examples = obj.get("examples")?.as_object()?;
    let (_, example) = examples.iter().next()?;
    let example = resolve_ref(root, example);
    Some(
        example
            .get("value")
            .cloned()
            .unwrap_or_else(|| example.clone()),
    )
}

/// The named examples of a request-body media type. Unlike a response, two
/// entries with the same body are still two tabs: each OpenAPI key is a
/// separate example (handleOASExamples @ 55,500 pushes every entry).
fn collect_request_body_examples(root: &Value, media: &Value, out: &mut Vec<ResponseExample>) {
    if let Some(examples) = media.get("examples").and_then(|v| v.as_object()) {
        for (key, example) in examples {
            let example = resolve_ref(root, example);
            let value = example.get("value").unwrap_or(example);
            let name = example
                .get("summary")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|summary| !summary.is_empty())
                .unwrap_or(key);
            let name = utf16_prefix(name, 100);
            let description = example
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            // `handleOASExamples` cuts the map key too: `y = a.slice(0,100)`
            // is stored as `oasKey` (92801.9aa60961.async.js, byte 56,626).
            // Response examples keep the full key (`oasKey:n`), but a request
            // body example does not, so the two paths differ here.
            push_named_example(
                out,
                &name,
                &pretty_json(&value.to_string()),
                &utf16_prefix(key, 100),
                description,
                &example_extensions(example),
            );
        }
        return;
    }
    // A media type with only one `example` (no `examples` map) stays a plain
    // body: the original stores it as `example`, not as a one-entry examples
    // array, so there is no tab strip. request_body_example reads it.
}

/// Push one request-body example without de-duplicating equal bodies: the
/// OpenAPI map key, not the body, is what names the tab.
fn push_named_example(
    out: &mut Vec<ResponseExample>,
    name: &str,
    body: &str,
    oas_key: &str,
    description: &str,
    oas_extensions: &str,
) {
    let mut example = ResponseExample::new(name, body);
    example.oas_key = oas_key.trim().to_string();
    example.description = description.trim().to_string();
    example.oas_extensions = oas_extensions.trim().to_string();
    out.push(example);
}

fn request_body_example(root: &Value, op: &Value) -> Option<String> {
    if let Some(body) = op.get("requestBody") {
        let body = resolve_ref(root, body);
        let content = body.get("content")?.as_object()?;
        let media = content
            .get("application/json")
            .or_else(|| {
                content
                    .iter()
                    .find(|(k, _)| k.contains("json"))
                    .map(|(_, v)| v)
            })
            .or_else(|| {
                content
                    .iter()
                    .find(|(key, _)| !is_form_media_type(key))
                    .map(|(_, v)| v)
            })
            .or_else(|| content.values().next());
        let media = media?;
        if let Some((_, example)) = media
            .get("examples")
            .and_then(|v| v.as_object())
            .and_then(|examples| examples.iter().next())
        {
            let example = resolve_ref(root, example);
            let value = example.get("value").unwrap_or(example);
            return Some(pretty_json(&value.to_string()));
        }
        if let Some(example) = media.get("example") {
            return Some(pretty_json(&example.to_string()));
        }
        if let Some(schema) = media.get("schema") {
            let sample = sample_from_schema(root, schema, 0, &mut Vec::new());
            if !sample.is_null() {
                return Some(pretty_json(&sample.to_string()));
            }
        }
    }
    // Swagger 2 body parameter
    if let Some(params) = op.get("parameters").and_then(|v| v.as_array()) {
        for p in params {
            let p = resolve_ref(root, p);
            if p.get("in").and_then(|v| v.as_str()) == Some("body") {
                if let Some(schema) = p.get("schema") {
                    let sample = sample_from_schema(root, schema, 0, &mut Vec::new());
                    if !sample.is_null() {
                        return Some(pretty_json(&sample.to_string()));
                    }
                }
            }
        }
    }
    None
}

/// Turn every entry of an operation's `responses` map into a response
/// definition, ordered by status. Each one keeps the document's description,
/// declared headers, content type, body structure and example bodies, so the
/// docs page can show a tab per status with its own result.
fn parse_responses(root: &Value, op: &Value) -> Vec<ResponseDefinition> {
    let Some(map) = op.get("responses").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    // Apifox keeps extra statuses in `x-apifox-additional-responses`, an
    // array of response objects each carrying its own `statusCode`. The
    // original's `handleResponses` (module 364035, byte 60,087) skips exactly
    // this key in the normal walk and then processes its array entries through
    // the same `processSingleResponse`; the key itself is built as
    // `"x-" + app + "-additional-responses"` by `expendResponsesKey`
    // (byte 144,028). Without this, the array would look like one more
    // non-numeric key and become a bogus 200 response.
    const ADDITIONAL_RESPONSES_KEY: &str = "x-apifox-additional-responses";
    let mut ordered: Vec<(u16, &Value)> = map
        .iter()
        .filter(|(code, _)| code.as_str() != ADDITIONAL_RESPONSES_KEY)
        .map(|(code, response)| {
            // The original imports every other response key: `handleResponses`
            // walks `Object.keys(responses)` and `processSingleResponse`
            // (byte 56,898) stores `code: isNaN(Number(t)) ? 200 : Number(t)`
            // (byte 57,329). So `default` and a range key such as `2XX` become
            // a 200 response instead of being dropped; numeric keys keep their
            // value, and the rows are stably sorted by code afterwards.
            let status = code.parse::<u16>().unwrap_or(200);
            (status, resolve_ref(root, response))
        })
        .collect();
    if let Some(extra) = map
        .get(ADDITIONAL_RESPONSES_KEY)
        .and_then(|value| value.as_array())
    {
        for response in extra {
            if let Some(status) = response
                .get("statusCode")
                .and_then(|value| match value {
                    Value::Number(number) => number.as_u64(),
                    Value::String(text) => text.parse::<u64>().ok(),
                    _ => None,
                })
                .and_then(|status| u16::try_from(status).ok())
            {
                ordered.push((status, resolve_ref(root, response)));
            }
        }
    }
    ordered.sort_by_key(|(status, _)| *status);
    ordered
        .into_iter()
        .map(|(status, response)| response_definition(root, status, response))
        .collect()
}

fn response_definition(root: &Value, status: u16, response: &Value) -> ResponseDefinition {
    let description = response
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let mut definition = ResponseDefinition::new(status, &response_label(status, &description));
    definition.description = description;

    if let Some(headers) = response.get("headers").and_then(|v| v.as_object()) {
        for (name, header) in headers {
            let header = resolve_ref(root, header);
            let schema = header.get("schema").unwrap_or(&Value::Null);
            let mut row = ResponseHeader::new(name, "");
            row.description = header
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            row.required = header
                .get("required")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            row.kind = schema
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("string")
                .to_string();
            row.example = header
                .get("example")
                .or_else(|| schema.get("example"))
                .or_else(|| schema.get("default"))
                .map(value_to_string)
                .unwrap_or_default();
            definition.headers.push(row);
        }
    }

    if let Some(content) = response.get("content").and_then(|v| v.as_object()) {
        let picked = content
            .get("application/json")
            .map(|media| ("application/json".to_string(), media))
            .or_else(|| {
                content
                    .iter()
                    .find(|(kind, _)| kind.to_ascii_lowercase().contains("json"))
                    .map(|(kind, media)| (kind.clone(), media))
            })
            .or_else(|| {
                content
                    .iter()
                    .next()
                    .map(|(kind, media)| (kind.clone(), media))
            });
        if let Some((content_type, media)) = picked {
            definition.content_type = content_type;
            if let Some(schema) = media.get("schema") {
                definition.fields = response_fields_from_schema(root, schema, 0, &mut Vec::new());
            }
            collect_media_examples(root, media, &mut definition.examples);
            if definition.examples.is_empty() {
                if let Some(schema) = media.get("schema") {
                    let sample = sample_from_schema(root, schema, 0, &mut Vec::new());
                    if !sample.is_null() {
                        let body = pretty_json(&sample.to_string());
                        push_response_example(
                            &mut definition.examples,
                            "自动生成",
                            &body,
                            "",
                            "",
                            "",
                        );
                    }
                }
            }
        }
    }

    // A schema the document left empty can still be learned from its example.
    if definition.fields.is_empty() {
        if let Some(example) = definition.examples.first() {
            definition.fields = fields_from_json(&example.body);
        }
    }
    definition
}

/// Cut a string the way JavaScript's `substring(0, limit)` does: by UTF-16
/// code units, not Unicode scalar values. The original names an example with
/// `"".concat(summary || key).substring(0, 100)` (module 364035,
/// `processSingleResponse` at byte 56,910, expression at byte 57,557,
/// `substring` token at byte 57,573), so an
/// emoji outside the Basic Multilingual Plane counts as two units.
fn utf16_prefix(text: &str, limit: usize) -> String {
    let mut units = 0usize;
    let mut out = String::with_capacity(text.len().min(limit));
    for ch in text.chars() {
        let width = ch.len_utf16();
        if units + width > limit {
            break;
        }
        units += width;
        out.push(ch);
    }
    out
}

/// The examples a media type carries: a single `example`, named entries under
/// `examples`, then the schema's own example. Identical bodies are kept once.
fn collect_media_examples(root: &Value, media: &Value, out: &mut Vec<ResponseExample>) {
    if let Some(example) = media.get("example") {
        push_response_example(out, "示例", &pretty_json(&example.to_string()), "", "", "");
    }
    if let Some(examples) = media.get("examples").and_then(|v| v.as_object()) {
        for (key, example) in examples {
            let example = resolve_ref(root, example);
            // The original shows an example by its `summary`, falling back to
            // the map key and keeping at most 100 characters:
            // `"".concat(summary || key).substring(0, 100)`. The map key is
            // also kept as `oasKey` (processSingleResponse, 92801 at 57,618),
            // so editing and re-exporting writes it back unchanged.
            let value = example.get("value").unwrap_or(example);
            let name = example
                .get("summary")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|summary| !summary.is_empty())
                .unwrap_or(key);
            let name = utf16_prefix(name, 100);
            let description = example
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let extensions = example_extensions(example);
            push_response_example(
                out,
                &name,
                &pretty_json(&value.to_string()),
                key,
                description,
                &extensions,
            );
        }
    }
    if out.is_empty() {
        if let Some(schema) = media.get("schema") {
            if let Some(example) = schema.get("example") {
                push_response_example(out, "示例", &pretty_json(&example.to_string()), "", "", "");
            }
        }
    }
}

/// Collect the example's OpenAPI extensions. The original stores them as a
/// JSON text and spreads them into the exported example object; on import the
/// keys arrive beside `summary`/`value`, so every `x-` key is gathered back
/// into one object. An explicit `oasExtensions` text is accepted too.
fn example_extensions(example: &Value) -> String {
    if let Some(raw) = example.get("oasExtensions") {
        let text = raw
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| raw.to_string());
        if matches!(serde_json::from_str::<Value>(&text), Ok(Value::Object(_))) {
            return text;
        }
    }
    let Some(object) = example.as_object() else {
        return String::new();
    };
    let mut extensions = serde_json::Map::new();
    for (key, value) in object {
        if key.starts_with("x-") {
            extensions.insert(key.clone(), value.clone());
        }
    }
    if extensions.is_empty() {
        String::new()
    } else {
        Value::Object(extensions).to_string()
    }
}

fn push_response_example(
    out: &mut Vec<ResponseExample>,
    name: &str,
    body: &str,
    oas_key: &str,
    description: &str,
    oas_extensions: &str,
) {
    let body = body.trim();
    if body.is_empty() || body == "null" || body == "\"\"" {
        return;
    }
    if let Some(existing) = out.iter_mut().find(|existing| existing.body == body) {
        // The same body can be named twice; keep the first example but do not
        // throw away a key or note that only the later entry carried.
        if existing.oas_key.trim().is_empty() && !oas_key.trim().is_empty() {
            existing.oas_key = oas_key.trim().to_string();
        }
        if existing.description.trim().is_empty() && !description.trim().is_empty() {
            existing.description = description.trim().to_string();
        }
        if existing.oas_extensions.trim().is_empty() && !oas_extensions.trim().is_empty() {
            existing.oas_extensions = oas_extensions.trim().to_string();
        }
        return;
    }
    let mut example = ResponseExample::new(name, body);
    example.oas_key = oas_key.trim().to_string();
    example.description = description.trim().to_string();
    example.oas_extensions = oas_extensions.trim().to_string();
    out.push(example);
}

/// Build the nested response body structure from an OpenAPI schema, following
/// `$ref`, arrays and nested objects. Descriptions, required flags and
/// examples from the document are kept.
fn response_fields_from_schema(
    root: &Value,
    schema: &Value,
    depth: usize,
    seen: &mut Vec<String>,
) -> Vec<ResponseField> {
    if depth > 4 {
        return Vec::new();
    }
    let resolved = if let Some(reference) = schema.get("$ref").and_then(|v| v.as_str()) {
        if seen.iter().any(|item| item == reference) {
            return Vec::new();
        }
        seen.push(reference.to_string());
        let resolved = resolve_ref(root, schema);
        let fields = response_fields_from_schema(root, resolved, depth, seen);
        seen.pop();
        return fields;
    } else {
        schema
    };
    if resolved.get("type").and_then(|v| v.as_str()) == Some("array")
        || resolved.get("items").is_some()
    {
        if let Some(items) = resolved.get("items") {
            return response_fields_from_schema(root, items, depth, seen);
        }
    }
    let Some(properties) = resolved.get("properties").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    let required: Vec<String> = resolved
        .get("required")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut fields = Vec::new();
    for (name, property) in properties {
        let property = resolve_ref(root, property);
        let mut field = ResponseField::new(name, &schema_kind(property));
        field.required = required.iter().any(|item| item == name);
        field.description = property
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        field.example = property
            .get("example")
            .or_else(|| property.get("default"))
            .map(value_to_string)
            .unwrap_or_default();
        field.children = response_fields_from_schema(root, property, depth + 1, seen);
        fields.push(field);
    }
    fields
}

/// A short label for the editor's response name. The document's description
/// leads; a plain status phrase is used when it says nothing.
fn response_label(status: u16, description: &str) -> String {
    let first = description.lines().next().unwrap_or("").trim();
    if !first.is_empty() {
        let mut label: String = first.chars().take(36).collect();
        if first.chars().count() > 36 {
            label.push('…');
        }
        return label;
    }
    status_phrase(status).to_string()
}

fn status_phrase(status: u16) -> &'static str {
    match status {
        200 => "成功",
        201 => "已创建",
        202 => "已接受",
        204 => "无内容",
        301 => "永久重定向",
        304 => "未修改",
        400 => "请求错误",
        401 => "未授权",
        403 => "禁止访问",
        404 => "未找到",
        405 => "方法不允许",
        409 => "冲突",
        412 => "条件不满足",
        422 => "无法处理",
        423 => "已锁定",
        429 => "请求过多",
        500 => "服务器错误",
        502 => "网关错误",
        503 => "服务不可用",
        504 => "网关超时",
        _ => "响应",
    }
}

fn sample_from_schema(root: &Value, schema: &Value, depth: usize, seen: &mut Vec<String>) -> Value {
    if depth > 6 {
        return Value::Null;
    }
    if let Some(reference) = schema.get("$ref").and_then(|v| v.as_str()) {
        if seen.iter().any(|s| s == reference) {
            return Value::Null;
        }
        seen.push(reference.to_string());
        let resolved = resolve_ref(root, schema);
        let value = sample_from_schema(root, resolved, depth + 1, seen);
        seen.pop();
        return value;
    }
    if let Some(example) = schema.get("example") {
        return example.clone();
    }
    if let Some(default) = schema.get("default") {
        return default.clone();
    }
    if let Some(first) = schema
        .get("enum")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
    {
        return first.clone();
    }
    if let Some(all) = schema.get("allOf").and_then(|v| v.as_array()) {
        let mut obj = Map::new();
        for part in all {
            if let Value::Object(map) = sample_from_schema(root, part, depth + 1, seen) {
                obj.extend(map);
            }
        }
        return Value::Object(obj);
    }
    if let Some(any) = schema
        .get("oneOf")
        .or_else(|| schema.get("anyOf"))
        .and_then(|v| v.as_array())
    {
        if let Some(first) = any.first() {
            return sample_from_schema(root, first, depth + 1, seen);
        }
    }
    let ty = schema.get("type").and_then(|v| v.as_str()).unwrap_or(
        if schema.get("properties").is_some() {
            "object"
        } else {
            "string"
        },
    );
    match ty {
        "object" => {
            let mut map = Map::new();
            if let Some(props) = schema.get("properties").and_then(|v| v.as_object()) {
                for (k, v) in props {
                    map.insert(k.clone(), sample_from_schema(root, v, depth + 1, seen));
                }
            }
            Value::Object(map)
        }
        "array" => {
            let item = schema
                .get("items")
                .map(|v| sample_from_schema(root, v, depth + 1, seen))
                .unwrap_or(Value::Null);
            Value::Array(vec![item])
        }
        "integer" | "number" => json!(1),
        "boolean" => json!(true),
        "string" => {
            let format = schema.get("format").and_then(|v| v.as_str()).unwrap_or("");
            let s = match format {
                "date" => "2025-01-01",
                "date-time" => "2025-01-01T09:30:00Z",
                "email" => "user@example.com",
                "uuid" => "3fa85f64-5717-4562-b3fc-2c963f66afa6",
                "uri" | "url" => "https://example.com",
                "password" => "••••••••",
                "byte" => "c3RyaW5n",
                _ => "string",
            };
            json!(s)
        }
        _ => Value::Null,
    }
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn pretty_json(input: &str) -> String {
    serde_json::from_str::<Value>(input)
        .map(|v| serde_json::to_string_pretty(&v).unwrap_or_else(|_| input.to_string()))
        .unwrap_or_else(|_| input.to_string())
}

// ---------------------------------------------------------------------------
// Postman Collection v2
// ---------------------------------------------------------------------------

fn import_postman(root: &Value) -> Result<ImportOutcome, String> {
    let name = root
        .pointer("/info/name")
        .and_then(|v| v.as_str())
        .unwrap_or("Postman 导入")
        .to_string();
    let mut outcome = ImportOutcome {
        source: name.clone(),
        ..Default::default()
    };
    if let Some(vars) = root.get("variable").and_then(|v| v.as_array()) {
        for v in vars {
            let key = v.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let value = v.get("value").and_then(|v| v.as_str()).unwrap_or("");
            if !key.is_empty() {
                outcome.variables.push((key.to_string(), value.to_string()));
            }
        }
    }
    let root_folder = outcome.folder_index(&name);
    let items = root
        .get("item")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    walk_postman_items(&items, root_folder, &mut outcome);
    if outcome.apis.is_empty() {
        return Err("没有找到可导入的接口".to_string());
    }
    outcome
        .warnings
        .push(format!("共导入 {} 个接口", outcome.apis.len()));
    Ok(outcome)
}

fn walk_postman_items(items: &[Value], folder: u64, outcome: &mut ImportOutcome) {
    for item in items {
        if let Some(children) = item.get("item").and_then(|v| v.as_array()) {
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("分组");
            let child_folder = outcome.folder_index(name);
            walk_postman_items(children, child_folder, outcome);
        } else if let Some(request) = item.get("request") {
            if let Some(api) = postman_api(item, request, folder) {
                outcome.apis.push(api);
            }
        }
    }
}

fn postman_api(item: &Value, request: &Value, folder: u64) -> Option<ApiDef> {
    let name = item
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("未命名接口")
        .to_string();
    let method = request
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or("GET")
        .to_ascii_uppercase();
    let url_value = request.get("url")?;
    let (url, params) = postman_url(url_value);
    if url.is_empty() {
        return None;
    }
    let mut api = ApiDef::empty(0, folder, &name);
    api.method = method;
    api.url = url;
    api.description = request
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if let Some(headers) = request.get("header").and_then(|v| v.as_array()) {
        for h in headers {
            if h.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let key = h.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let value = h.get("value").and_then(|v| v.as_str()).unwrap_or("");
            if !key.is_empty() {
                api.headers.push(KvRow::new(key, value, ""));
            }
        }
    }
    if api.headers.is_empty() {
        api.headers.push(KvRow::empty());
    }

    if let Some(body) = request.get("body") {
        let mode = body.get("mode").and_then(|v| v.as_str()).unwrap_or("raw");
        match mode {
            "raw" => {
                if let Some(raw) = body.get("raw").and_then(|v| v.as_str()) {
                    api.body = raw.to_string();
                    let lang = body
                        .pointer("/options/raw/language")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    api.body_mode = if lang == "json" || serde_json::from_str::<Value>(raw).is_ok()
                    {
                        BodyMode::Json
                    } else {
                        BodyMode::Text
                    };
                    if api.body_mode == BodyMode::Json {
                        api.body = pretty_json(raw);
                    }
                }
            }
            "urlencoded" => {
                api.body_mode = BodyMode::FormUrlEncoded;
                if let Some(list) = body.get("urlencoded").and_then(|v| v.as_array()) {
                    for r in list
                        .iter()
                        .filter(|r| !r.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false))
                    {
                        api.body_rows.push(KvRow::new(
                            r.get("key").and_then(|v| v.as_str()).unwrap_or(""),
                            r.get("value").and_then(|v| v.as_str()).unwrap_or(""),
                            r.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                        ));
                    }
                    api.body = api
                        .body_rows
                        .iter()
                        .map(|row| format!("{}={}", row.key, row.value))
                        .collect::<Vec<_>>()
                        .join("\n");
                }
            }
            "formdata" => {
                api.body_mode = BodyMode::Multipart;
                if let Some(list) = body.get("formdata").and_then(|v| v.as_array()) {
                    for r in list
                        .iter()
                        .filter(|r| !r.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false))
                    {
                        let mut row = KvRow::new(
                            r.get("key").and_then(|v| v.as_str()).unwrap_or(""),
                            r.get("value").and_then(|v| v.as_str()).unwrap_or(""),
                            r.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                        );
                        if r.get("type").and_then(|v| v.as_str()) == Some("file") {
                            row.kind = "file".to_string();
                        }
                        api.body_rows.push(row);
                    }
                    api.body = api
                        .body_rows
                        .iter()
                        .map(|row| format!("{}={}", row.key, row.value))
                        .collect::<Vec<_>>()
                        .join("\n");
                }
            }
            _ => {}
        }
    }

    if let Some(auth) = request.get("auth") {
        let kind = auth
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("noauth");
        match kind {
            "bearer" => {
                let token = auth
                    .pointer("/bearer/0/value")
                    .and_then(|v| v.as_str())
                    .unwrap_or("{{token}}");
                api.auth = Auth {
                    kind: AuthKind::Bearer,
                    token: token.to_string(),
                    ..Default::default()
                };
            }
            "basic" => {
                let username = auth
                    .pointer("/basic/0/value")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let password = auth
                    .pointer("/basic/1/value")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                api.auth = Auth {
                    kind: AuthKind::Basic,
                    username: username.to_string(),
                    password: password.to_string(),
                    ..Default::default()
                };
            }
            "apikey" => {
                let key = auth
                    .pointer("/apikey/0/value")
                    .and_then(|v| v.as_str())
                    .unwrap_or("X-API-Key");
                let value = auth
                    .pointer("/apikey/1/value")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let add_to =
                    if auth.pointer("/apikey/2/value").and_then(|v| v.as_str()) == Some("query") {
                        AuthAddTo::Query
                    } else {
                        AuthAddTo::Header
                    };
                api.auth = Auth {
                    kind: AuthKind::ApiKey,
                    key: key.to_string(),
                    value: value.to_string(),
                    add_to,
                    ..Default::default()
                };
            }
            _ => {}
        }
    }
    api.params = params;
    api.tests = vec![
        Assertion::new(AssertKind::StatusEquals, "", "200"),
        Assertion::new(AssertKind::ResponseTimeLt, "", "3000"),
    ];
    // Postman example responses become the mock body.
    if let Some(responses) = item.get("response").and_then(|v| v.as_array()) {
        if let Some(first) = responses.first() {
            if let Some(body) = first.get("body").and_then(|v| v.as_str()) {
                api.mock_body = pretty_json(body);
                api.mock_status = first.get("code").and_then(|v| v.as_u64()).unwrap_or(200) as u16;
            }
        }
    }
    Some(api)
}

fn postman_url(url: &Value) -> (String, Vec<KvRow>) {
    if let Some(raw) = url.as_str() {
        return (raw.to_string(), Vec::new());
    }
    let raw = url
        .get("raw")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let host = match url.get("host") {
                Some(Value::Array(parts)) => parts
                    .iter()
                    .filter_map(|p| p.as_str())
                    .collect::<Vec<_>>()
                    .join("."),
                Some(Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            let path = match url.get("path") {
                Some(Value::Array(parts)) => parts
                    .iter()
                    .filter_map(|p| p.as_str())
                    .collect::<Vec<_>>()
                    .join("/"),
                Some(Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            let protocol = url
                .get("protocol")
                .and_then(|v| v.as_str())
                .unwrap_or("https");
            format!("{protocol}://{host}/{path}")
        });
    let mut params = Vec::new();
    if let Some(query) = url.get("query").and_then(|v| v.as_array()) {
        for q in query {
            if q.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let key = q.get("key").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() {
                continue;
            }
            params.push(KvRow::new(
                key,
                q.get("value").and_then(|v| v.as_str()).unwrap_or(""),
                q.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            ));
        }
    }
    (raw, params)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_curl() {
        let out = import_curl(
            "curl -X POST 'https://api.example.com/users' -H 'Content-Type: application/json' -d '{\"name\":\"Ada\"}'",
        )
        .unwrap();
        assert_eq!(out.apis.len(), 1);
        assert_eq!(out.apis[0].method, "POST");
        assert_eq!(out.apis[0].body_mode, BodyMode::Json);
    }

    #[test]
    fn imports_openapi() {
        let doc = r##"{
  "openapi": "3.0.0",
  "info": { "title": "T" },
  "servers": [{ "url": "https://api.test" }],
  "paths": {
    "/pets": {
      "get": {
        "summary": "List pets",
        "tags": ["pets"],
        "parameters": [{ "name": "limit", "in": "query", "schema": { "type": "integer", "default": 10 } }],
        "responses": {
          "200": {
            "description": "ok",
            "content": {
              "application/json": {
                "schema": { "type": "array", "items": { "$ref": "#/components/schemas/Pet" } }
              }
            }
          }
        }
      }
    }
  },
  "components": {
    "schemas": {
      "Pet": { "type": "object", "properties": { "id": { "type": "integer" }, "name": { "type": "string" } } }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        assert_eq!(out.apis.len(), 1);
        assert_eq!(out.apis[0].url, "/pets");
        assert!(out
            .variables
            .contains(&("baseUrl".to_string(), "https://api.test".to_string())));
        assert_eq!(out.apis[0].method, "GET");
    }

    #[test]
    fn imports_data_models_and_response_components() {
        let doc = r##"{
  "openapi": "3.0.0",
  "info": { "title": "Models" },
  "servers": [{ "url": "https://api.test" }],
  "paths": {
    "/users": {
      "get": {
        "summary": "List users",
        "responses": {
          "200": { "$ref": "#/components/responses/UserList" }
        }
      }
    }
  },
  "components": {
    "schemas": {
      "User": {
        "type": "object",
        "required": ["id"],
        "properties": {
          "id": { "type": "integer", "description": "主键" },
          "profile": {
            "type": "object",
            "properties": { "nickname": { "type": "string" } }
          }
        }
      }
    },
    "responses": {
      "UserList": {
        "description": "用户列表",
        "content": {
          "application/json": {
            "schema": {
              "type": "array",
              "items": { "$ref": "#/components/schemas/User" }
            }
          }
        }
      }
    },
    "securitySchemes": {
      "BearerAuth": { "type": "http", "scheme": "bearer" }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        assert_eq!(out.models.len(), 1, "one schema becomes one data model");
        let model = &out.models[0];
        assert_eq!(model.name, "User");
        assert!(model
            .fields
            .iter()
            .any(|f| f.name == "id" && f.kind == "integer"));
        assert!(model
            .fields
            .iter()
            .any(|f| f.name == "profile.nickname" && f.kind == "string"));
        assert_eq!(out.components.len(), 2);
        assert!(out
            .components
            .iter()
            .any(|c| c.name == "UserList" && c.group == "响应组件" && c.body.contains("nickname")));
        assert!(out
            .components
            .iter()
            .any(|c| c.name == "BearerAuth" && c.group == "鉴权组件"));
    }

    #[test]
    fn openapi_single_parameter_has_one_input_only() {
        let doc = r##"{
  "openapi": "3.0.0",
  "info": { "title": "One param" },
  "paths": {
    "/v1/responses/{id}": {
      "get": {
        "summary": "Get response",
        "parameters": [
          { "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }
        ],
        "responses": { "200": { "description": "ok" } }
      }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        assert_eq!(out.apis.len(), 1);
        let params = &out.apis[0].params;
        assert_eq!(
            params.len(),
            1,
            "one parameter must not keep a placeholder row"
        );
        assert_eq!(params[0].key, "id");
        assert!(!params[0].is_blank());
    }

    #[test]
    fn postman_formdata_rows_keep_their_types() {
        let doc = r#"{"info":{"name":"Upload","schema":"https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},"item":[{"name":"Upload","request":{"method":"POST","url":{"raw":"https://api.test/upload"},"body":{"mode":"formdata","formdata":[{"key":"name","value":"Ada","type":"text"},{"key":"avatar","type":"file","src":""}]}}}]}"#;
        let out = import_text(doc).unwrap();
        assert_eq!(out.apis.len(), 1);
        let api = &out.apis[0];
        assert_eq!(api.body_mode, BodyMode::Multipart);
        assert_eq!(api.body_rows.len(), 2);
        assert_eq!(api.body_rows[0].kind, "string");
        assert_eq!(api.body_rows[1].kind, "file");
    }

    #[test]
    fn openapi_default_and_range_status_keys_become_200() {
        let doc = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Default responses" },
  "paths": {
    "/v1/items": {
      "get": {
        "summary": "List",
        "responses": {
          "200": { "description": "Ok" },
          "2XX": { "description": "Any success" },
          "default": { "description": "Fallback" },
          "404": { "description": "Missing" }
        }
      }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        let api = &out.apis[0];
        // `default` and `2XX` are not dropped: the original imports every key
        // and stores a non-numeric one as code 200 (module 364035
        // `processSingleResponse` at byte 56,898 / expression at 57,329).
        let statuses: Vec<u16> = api.responses.iter().map(|r| r.status).collect();
        assert_eq!(statuses, vec![200, 200, 200, 404]);
        let labels: Vec<&str> = api
            .responses
            .iter()
            .map(|r| r.description.as_str())
            .collect();
        assert_eq!(labels, vec!["Ok", "Any success", "Fallback", "Missing"]);
        assert_eq!(api.selected_response, 0);
    }

    #[test]
    fn openapi_keeps_every_response_status() {
        let doc = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Statuses" },
  "paths": {
    "/v1/responses": {
      "post": {
        "summary": "Create",
        "responses": {
          "200": {
            "description": "Success",
            "content": {
              "application/json": {
                "schema": {
                  "type": "object",
                  "properties": {
                    "id": { "type": "string", "example": "resp_1" },
                    "status": { "type": "string", "example": "queued" }
                  }
                }
              }
            }
          },
          "400": {
            "description": "Bad Request。含传入变量校验失败",
            "content": {
              "application/json": {
                "example": { "error": { "type": "invalid", "message": "bad input" } }
              }
            }
          },
          "401": { "$ref": "#/components/responses/Unauthorized" },
          "423": {
            "description": "Locked (SESSION_BUSY)",
            "headers": {
              "Retry-After": {
                "description": "建议重试秒数",
                "required": true,
                "schema": { "type": "string", "example": "1" }
              }
            },
            "content": {
              "application/json": {
                "example": {
                  "error": {
                    "type": "session_busy_error",
                    "code": "SESSION_BUSY",
                    "message": "The session is processing another request."
                  }
                }
              }
            }
          }
        }
      }
    }
  },
  "components": {
    "responses": {
      "Unauthorized": {
        "description": "Unauthorized - Invalid or missing authentication token",
        "content": {
          "application/json": {
            "schema": {
              "type": "object",
              "properties": { "error": { "type": "string", "example": "Unauthorized" } }
            }
          }
        }
      }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        let api = &out.apis[0];
        let statuses: Vec<u16> = api.responses.iter().map(|r| r.status).collect();
        assert_eq!(statuses, vec![200, 400, 401, 423]);
        assert_eq!(api.selected_response, 0);

        let unauthorized = &api.responses[2];
        assert_eq!(
            unauthorized.description,
            "Unauthorized - Invalid or missing authentication token"
        );
        assert!(unauthorized
            .examples
            .iter()
            .any(|e| e.body.contains("Unauthorized")));

        let locked = &api.responses[3];
        assert_eq!(locked.headers.len(), 1);
        assert_eq!(locked.headers[0].name, "Retry-After");
        assert_eq!(locked.headers[0].example, "1");
        assert!(locked.headers[0].required);
        assert!(locked
            .examples
            .iter()
            .any(|e| e.body.contains("SESSION_BUSY")));
        assert!(locked.fields.iter().any(|f| f.name == "error"));
    }

    #[test]
    fn example_names_are_cut_by_utf16_code_units() {
        // One emoji is one scalar but two UTF-16 code units, so JS
        // `substring(0, 100)` keeps 50 of them, not 100.
        assert_eq!(utf16_prefix(&"😀".repeat(60), 100).chars().count(), 50);
        assert_eq!(utf16_prefix("abc", 2), "ab");
        assert_eq!(utf16_prefix("abc", 0), "");
    }

    #[test]
    fn openapi_operation_name_is_summary_else_method_and_path() {
        // 98772.7cf8225d.async.js byte 105,722:
        // `name: e.summary ?? `${method.toUpperCase()} ${path}``.
        // operationId is not a name fallback.
        let doc = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Names" },
  "paths": {
    "/pets": {
      "get": {
        "operationId": "listPets",
        "responses": { "200": { "description": "ok" } }
      }
    },
    "/users": {
      "post": {
        "summary": "Create user",
        "responses": { "200": { "description": "ok" } }
      }
    },
    "/empty": {
      "delete": {
        "summary": "",
        "responses": { "200": { "description": "ok" } }
      }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        let names: Vec<&str> = out.apis.iter().map(|api| api.name.as_str()).collect();
        assert_eq!(names, vec!["GET /pets", "Create user", ""]);
    }

    #[test]
    fn openapi_example_names_use_summary() {
        let long_summary = "A".repeat(120);
        let doc = format!(
            r##"{{
  "openapi": "3.0.3",
  "info": {{ "title": "Examples" }},
  "paths": {{
    "/pets": {{
      "get": {{
        "summary": "List pets",
        "responses": {{
          "200": {{
            "description": "ok",
            "content": {{
              "application/json": {{
                "schema": {{ "type": "array", "items": {{ "type": "object" }} }},
                "examples": {{
                  "cat": {{ "summary": "Cute cat", "value": [{{ "name": "mimi" }}] }},
                  "dog": {{ "value": [{{ "name": "wang" }}] }},
                  "long": {{ "summary": "{long_summary}", "value": [{{ "name": "long" }}] }}
                }}
              }}
            }}
          }}
        }}
      }}
    }}
  }}
}}"##
        );
        let out = import_text(&doc).unwrap();
        let examples = &out.apis[0].responses[0].examples;
        assert_eq!(examples.len(), 3);
        assert_eq!(examples[0].name, "Cute cat");
        assert_eq!(examples[1].name, "dog", "no summary falls back to the key");
        assert_eq!(examples[2].name.len(), 100, "names are cut at 100 chars");
        assert_eq!(examples[2].name, "A".repeat(100));
        // The examples map key is the OAS key the dialog shows and the
        // exporter writes back (processSingleResponse @ 57,618).
        assert_eq!(examples[0].oas_key, "cat");
        assert_eq!(examples[1].oas_key, "dog");
        assert_eq!(examples[2].oas_key, "long");
    }

    #[test]
    fn openapi_example_descriptions_and_keys_are_kept() {
        let doc = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Examples" },
  "paths": {
    "/responses": {
      "post": {
        "responses": {
          "200": {
            "description": "ok",
            "content": {
              "application/json": {
                "examples": {
                  "c05a": {
                    "summary": "续聊",
                    "description": "继续上一次的对话",
                    "value": { "id": "resp_1", "status": "completed" }
                  }
                }
              }
            }
          }
        }
      }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        let example = &out.apis[0].responses[0].examples[0];
        assert_eq!(example.name, "续聊");
        assert_eq!(example.oas_key, "c05a");
        assert_eq!(example.description, "继续上一次的对话");
        assert!(example.body.contains("\"resp_1\""));
    }

    #[test]
    fn imports_postman() {
        let doc = r#"{"info":{"name":"Demo","schema":"https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},"item":[{"name":"Health","request":{"method":"GET","url":{"raw":"https://api.test/health"}}}]}"#;
        let out = import_text(doc).unwrap();
        assert_eq!(out.apis.len(), 1);
    }
}

#[cfg(test)]
mod gateway_tests {
    use super::*;

    /// The person's own gateway document: every operation keeps all of its
    /// status codes, not just the first 2xx one.
    #[test]
    fn gateway_document_keeps_every_status() {
        let doc = include_str!("../testdata/openapi-gateway-v1-chat.json");
        let out = import_text(doc).unwrap();
        assert_eq!(out.apis.len(), 24);

        let create = out
            .apis
            .iter()
            .find(|api| api.url.ends_with("/v1/responses") && api.method == "POST")
            .expect("POST /v1/responses");
        let statuses: Vec<u16> = create.responses.iter().map(|r| r.status).collect();
        assert_eq!(statuses, vec![200, 202, 400, 401, 409, 423]);
        assert_eq!(create.selected_response, 0);

        let locked = create.responses.iter().find(|r| r.status == 423).unwrap();
        assert_eq!(locked.description, "Locked (SESSION_BUSY)");

        let bad_request = create.responses.iter().find(|r| r.status == 400).unwrap();
        assert!(bad_request
            .description
            .contains("input_variables_validation_failed"));
        assert!(bad_request.fields.iter().any(|field| field.name == "error"));

        // Every operation lists 401, and its imported body is not empty.
        for api in &out.apis {
            let unauthorized = api
                .responses
                .iter()
                .find(|r| r.status == 401)
                .unwrap_or_else(|| panic!("{} has no 401", api.name));
            assert!(
                unauthorized
                    .examples
                    .iter()
                    .any(|example| example.body.contains("Unauthorized")),
                "{} 401 lost its body",
                api.name
            );
        }
    }

    #[test]
    fn default_and_range_status_keys_become_200_responses() {
        let doc = serde_json::json!({
            "openapi": "3.0.3",
            "info": {"title": "t", "version": "1"},
            "paths": {
                "/x": {
                    "get": {
                        "responses": {
                            "200": {"description": "ok"},
                            "default": {"description": "fallback"},
                            "2XX": {"description": "range"}
                        }
                    }
                }
            }
        });
        let out = import_text(&doc.to_string()).unwrap();
        let statuses: Vec<u16> = out.apis[0].responses.iter().map(|r| r.status).collect();
        // The original imports every status key and stores a non-numeric one
        // as 200 (`processSingleResponse` @ 56,898, expression @ 57,329).
        assert_eq!(statuses, vec![200, 200, 200]);
        let labels: Vec<&str> = out.apis[0]
            .responses
            .iter()
            .map(|r| r.description.as_str())
            .collect();
        assert_eq!(labels, vec!["ok", "fallback", "range"]);
    }

    #[test]
    fn apifox_additional_responses_are_imported_not_mistaken_for_200() {
        let doc = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Additional responses" },
  "paths": {
    "/v1/session": {
      "post": {
        "summary": "Lock",
        "responses": {
          "200": { "description": "Ok" },
          "x-apifox-additional-responses": [
            { "statusCode": 423, "description": "Locked (SESSION_BUSY)" },
            { "statusCode": "202", "description": "Accepted" }
          ]
        }
      }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        let api = &out.apis[0];
        // `handleResponses` @ 60,087 skips exactly this key in the normal walk
        // and then feeds each array entry (with its own `statusCode`) through
        // the same response parser; it is not an extra 200 response.
        let statuses: Vec<u16> = api.responses.iter().map(|r| r.status).collect();
        assert_eq!(statuses, vec![200, 202, 423]);
        let labels: Vec<&str> = api
            .responses
            .iter()
            .map(|r| r.description.as_str())
            .collect();
        assert_eq!(labels, vec!["Ok", "Accepted", "Locked (SESSION_BUSY)"]);
    }

    #[test]
    fn openapi_request_body_keeps_every_named_example() {
        let doc = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Rename" },
  "paths": {
    "/api/hermes/skills/{category}/{skill}/files/rename": {
      "post": {
        "summary": "Rename file or folder in draft(草稿内重命名)",
        "parameters": [
          { "$ref": "#/components/parameters/SkillCategory" },
          { "name": "source", "in": "query", "examples": { "s1": { "value": "draft" }, "s2": { "value": "published" } } }
        ],
        "requestBody": {
          "required": true,
          "content": {
            "application/json": {
              "schema": {
                "type": "object",
                "required": ["from", "to"],
                "properties": {
                  "from": { "type": "string", "example": "scripts/a.py" },
                  "to": { "type": "string", "example": "scripts/b.py" }
                }
              },
              "examples": {
                "22_rename_file": {
                  "summary": "重命名文件",
                  "value": { "from": "refs/notes.md", "to": "refs/notes-renamed.md" }
                },
                "23_rename_dir": {
                  "summary": "重命名文件夹",
                  "value": { "from": "refs", "to": "docs" }
                },
                "24_rename_skill_md_400": {
                  "summary": "禁止重命名 SKILL.md",
                  "value": { "from": "SKILL.md", "to": "SKILL.bak.md" }
                }
              }
            }
          }
        },
        "responses": {
          "200": {
            "description": "Renamed",
            "content": {
              "application/json": {
                "schema": { "type": "object" },
                "examples": {
                  "22_rename_file": {
                    "summary": "重命名文件成功",
                    "value": { "success": true, "path": "refs/notes-renamed.md", "from": "refs/notes.md" }
                  },
                  "23_rename_dir": {
                    "summary": "重命名文件夹成功",
                    "value": { "success": true, "path": "docs", "from": "refs" }
                  }
                }
              }
            }
          },
          "400": {
            "description": "Invalid path / protected SKILL.md",
            "content": {
              "application/json": {
                "schema": { "type": "object" },
                "examples": {
                  "24_rename_skill_md_400": {
                    "summary": "protected_skill_md",
                    "value": { "error": "Cannot rename SKILL.md", "code": "protected_skill_md" }
                  }
                }
              }
            }
          }
        }
      }
    }
  },
  "components": {
    "parameters": {
      "SkillCategory": { "name": "category", "in": "path", "required": true, "schema": { "type": "string" } }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_mode, BodyMode::Json);
        // Every examples-map entry becomes a tab, in document order, named by
        // summary and keeping the key (handleOASExamples @ 55,500).
        let names: Vec<&str> = api
            .body_examples
            .iter()
            .map(|example| example.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["重命名文件", "重命名文件夹", "禁止重命名 SKILL.md"]
        );
        let keys: Vec<&str> = api
            .body_examples
            .iter()
            .map(|example| example.oas_key.as_str())
            .collect();
        assert_eq!(
            keys,
            vec!["22_rename_file", "23_rename_dir", "24_rename_skill_md_400"]
        );
        assert_eq!(api.selected_body_example, 0);
        assert_eq!(api.body, api.body_examples[0].body);
        assert!(api.body.contains("\"refs/notes.md\""));
        assert!(api.body.contains("\"refs/notes-renamed.md\""));
        // Parameter-level `examples` also feed the 示例 value column.
        let source = api.params.iter().find(|row| row.key == "source").unwrap();
        assert_eq!(source.value, "draft");
        // The response examples still come from their own maps.
        assert_eq!(api.responses[0].examples.len(), 2);
        assert_eq!(api.responses[0].examples[0].name, "重命名文件成功");
        assert_eq!(api.responses[1].status, 400);
        assert_eq!(api.responses[1].examples.len(), 1);
        assert_eq!(api.responses[1].examples[0].name, "protected_skill_md");
    }

    #[test]
    fn request_body_examples_with_the_same_value_keep_both_tabs() {
        let doc = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Same body" },
  "paths": {
    "/same": {
      "post": {
        "requestBody": {
          "content": {
            "application/json": {
              "examples": {
                "a": { "summary": "A", "value": { "x": 1 } },
                "b": { "summary": "B", "value": { "x": 1 } }
              }
            }
          }
        },
        "responses": { "200": { "description": "ok" } }
      }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_examples.len(), 2);
        assert_eq!(api.body_examples[0].oas_key, "a");
        assert_eq!(api.body_examples[1].oas_key, "b");
    }

    #[test]
    fn request_body_example_oas_key_is_cut_at_100_utf16_units() {
        // `handleOASExamples` stores `oasKey` as the map key sliced to 100
        // UTF-16 units (`y = a.slice(0,100)` @ byte 56,626); a response
        // example instead keeps the full key (`oasKey:n` @ 57,618).
        let long_key = "k".repeat(120);
        let doc = format!(
            r##"{{
  "openapi": "3.0.3",
  "info": {{ "title": "Long key" }},
  "paths": {{
    "/long": {{
      "post": {{
        "requestBody": {{
          "content": {{
            "application/json": {{
              "examples": {{
                "{long_key}": {{ "summary": "Long", "value": {{ "x": 1 }} }}
              }}
            }}
          }}
        }},
        "responses": {{
          "200": {{
            "description": "ok",
            "content": {{
              "application/json": {{
                "schema": {{ "type": "object" }},
                "examples": {{
                  "{long_key}": {{ "summary": "Long", "value": {{ "ok": true }} }}
                }}
              }}
            }}
          }}
        }}
      }}
    }}
  }}
}}"##
        );
        let out = import_text(&doc).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_examples.len(), 1);
        assert_eq!(api.body_examples[0].oas_key, "k".repeat(100));
        // The response-example path keeps the full key.
        assert_eq!(api.responses[0].examples[0].oas_key, "k".repeat(120));
    }

    #[test]
    fn openapi_multipart_binary_becomes_a_file_form_row() {
        let doc = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Files" },
  "paths": {
    "/third/v1/upload": {
      "post": {
        "tags": ["Files"],
        "summary": "[三方/ApiKey] Upload file(上传)",
        "parameters": [
          { "name": "userId", "in": "query", "required": true, "schema": { "type": "string" } }
        ],
        "requestBody": {
          "required": true,
          "content": {
            "multipart/form-data": {
              "schema": {
                "type": "object",
                "properties": {
                  "file": {
                    "type": "string",
                    "format": "binary",
                    "description": "上传文件字段（可多 part）。"
                  }
                }
              }
            }
          }
        },
        "responses": { "200": { "description": "成功" } }
      }
    }
  }
}"##;
        let out = import_text(doc).unwrap();
        let api = &out.apis[0];
        // `handleRequestBody` @ 53,652 sends multipart/form-data down
        // `schemaToBodyParameter` (@ 51,497), where `format: binary` is the
        // file type (@ 52,123–52,159); the row keeps the property's
        // description and required flag (@ 52,847).
        assert_eq!(api.body_mode, BodyMode::Multipart);
        assert_eq!(api.body_rows.len(), 1, "{:?}", api.body_rows);
        assert_eq!(api.body_rows[0].key, "file");
        assert_eq!(api.body_rows[0].kind, "file");
        assert!(api.body_rows[0].value.is_empty());
        assert_eq!(api.body_rows[0].desc, "上传文件字段（可多 part）。");
        assert!(api.body_rows[0].enabled);
    }

    #[test]
    fn openapi_multipart_mixes_text_and_file_rows() {
        let doc = serde_json::json!({
            "openapi": "3.0.3",
            "info": {"title": "Upload", "version": "1"},
            "paths": {
                "/upload": {
                    "post": {
                        "requestBody": {
                            "content": {
                                "multipart/form-data; boundary=xyz": {
                                    "schema": {
                                        "type": "object",
                                        "required": ["file"],
                                        "properties": {
                                            "name": {"type": "string", "example": "second", "examples": ["first"], "description": "姓名"},
                                            "file": {"type": "string", "format": "binary"},
                                            "meta": {
                                                "type": "object",
                                                "properties": {"note": {"type": "string", "example": "hi"}}
                                            }
                                        }
                                    }
                                }
                            }
                        },
                        "responses": {"200": {"description": "ok"}}
                    }
                }
            }
        });
        let out = import_text(&doc.to_string()).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_mode, BodyMode::Multipart);
        assert_eq!(api.body_rows.len(), 3);
        assert_eq!(api.body_rows[0].key, "name");
        assert_eq!(api.body_rows[0].value, "first");
        let file = &api.body_rows[1];
        assert_eq!(file.key, "file");
        assert_eq!(file.kind, "file");
        assert!(file.required);
        let meta = &api.body_rows[2];
        assert_eq!(meta.kind, "object");
        assert_eq!(meta.children.len(), 1);
        assert_eq!(meta.children[0].key, "note");
        assert_eq!(meta.children[0].value, "hi");
    }

    #[test]
    fn openapi_urlencoded_body_becomes_form_rows() {
        let doc = serde_json::json!({
            "openapi": "3.0.3",
            "info": {"title": "Form", "version": "1"},
            "paths": {
                "/login": {
                    "post": {
                        "requestBody": {
                            "content": {
                                "application/x-www-form-urlencoded": {
                                    "schema": {
                                        "type": "object",
                                        "properties": {
                                            "user": {"type": "string", "example": "ada"},
                                            "avatar": {"type": "string", "format": "binary"},
                                            "remember": {"type": "boolean", "default": true}
                                        }
                                    }
                                }
                            }
                        },
                        "responses": {"200": {"description": "ok"}}
                    }
                }
            }
        });
        let out = import_text(&doc.to_string()).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_mode, BodyMode::FormUrlEncoded);
        assert_eq!(api.body_rows.len(), 3);
        assert_eq!(api.body_rows[0].value, "ada");
        // `format: binary` is a file only under form-data; urlencoded keeps
        // the schema's string type (the original passes an empty media type).
        assert_eq!(api.body_rows[1].kind, "string");
        assert_eq!(api.body_rows[2].kind, "boolean");
        assert_eq!(api.body_rows[2].value, "true");
    }

    #[test]
    fn swagger2_formdata_file_parameter_becomes_a_file_row() {
        let doc = serde_json::json!({
            "swagger": "2.0",
            "info": {"title": "Upload", "version": "1"},
            "consumes": ["multipart/form-data"],
            "paths": {
                "/upload": {
                    "post": {
                        "parameters": [
                            {"name": "note", "in": "formData", "type": "string", "description": "备注"},
                            {"name": "file", "in": "formData", "type": "file", "required": true, "description": "文件"}
                        ],
                        "responses": {"200": {"description": "ok"}}
                    }
                }
            }
        });
        let out = import_text(&doc.to_string()).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_mode, BodyMode::Multipart);
        assert_eq!(api.body_rows.len(), 2);
        assert_eq!(api.body_rows[0].key, "note");
        assert_eq!(api.body_rows[0].kind, "string");
        assert_eq!(api.body_rows[1].key, "file");
        assert_eq!(api.body_rows[1].kind, "file");
        assert!(api.body_rows[1].required);
    }

    #[test]
    fn swagger2_formdata_without_consumes_and_without_file_is_urlencoded() {
        // swagger2openapi starts at application/x-www-form-urlencoded (@ 9,177)
        // and only picks multipart for a file parameter when `consumes` is
        // absent (@ 9,333 / 9,393).
        let doc = serde_json::json!({
            "swagger": "2.0",
            "info": {"title": "Login", "version": "1"},
            "paths": {
                "/login": {
                    "post": {
                        "parameters": [
                            {"name": "user", "in": "formData", "type": "string"},
                            {"name": "remember", "in": "formData", "type": "boolean"}
                        ],
                        "responses": {"200": {"description": "ok"}}
                    }
                }
            }
        });
        let out = import_text(&doc.to_string()).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_mode, BodyMode::FormUrlEncoded);
        assert_eq!(api.body_rows.len(), 2);
        assert_eq!(api.body_rows[0].key, "user");
        assert_eq!(api.body_rows[1].kind, "boolean");
    }

    #[test]
    fn swagger2_formdata_without_consumes_but_with_file_is_multipart() {
        let doc = serde_json::json!({
            "swagger": "2.0",
            "info": {"title": "Upload", "version": "1"},
            "paths": {
                "/upload": {
                    "post": {
                        "parameters": [
                            {"name": "note", "in": "formData", "type": "string"},
                            {"name": "file", "in": "formData", "type": "file", "required": true}
                        ],
                        "responses": {"200": {"description": "ok"}}
                    }
                }
            }
        });
        let out = import_text(&doc.to_string()).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_mode, BodyMode::Multipart);
        assert_eq!(api.body_rows[1].kind, "file");
    }

    #[test]
    fn swagger2_formdata_with_non_multipart_consumes_stays_urlencoded() {
        // A non-empty `consumes` keeps the urlencoded default even with a
        // file parameter; the converter turns the file into string/binary, so
        // the urlencoded importer renders it as a text row (92801 only marks
        // File under `form-data`).
        let doc = serde_json::json!({
            "swagger": "2.0",
            "info": {"title": "Upload", "version": "1"},
            "consumes": ["application/json"],
            "paths": {
                "/upload": {
                    "post": {
                        "parameters": [
                            {"name": "file", "in": "formData", "type": "file"},
                            {"name": "note", "in": "formData", "type": "string"}
                        ],
                        "responses": {"200": {"description": "ok"}}
                    }
                }
            }
        });
        let out = import_text(&doc.to_string()).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_mode, BodyMode::FormUrlEncoded);
        assert_eq!(api.body_rows[0].kind, "string");
    }
}
