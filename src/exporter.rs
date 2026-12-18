//! Export the workspace as an OpenAPI 3 document (copied to the clipboard from the UI).

use serde_json::{json, Map, Value};

use crate::mock::api_path;
use crate::model::{AuthKind, BodyMode, ResponseExample, ResponseField, Workspace};

pub fn to_openapi(ws: &Workspace) -> Value {
    let base = ws
        .active_environment()
        .and_then(|e| e.get("baseUrl"))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("http://localhost:8080")
        .trim_end_matches('/')
        .to_string();

    let mut paths = Map::new();
    let mut uses_bearer = false;
    for api in &ws.apis {
        let path = api_path(&api.url);
        let folder = ws
            .folder(api.folder)
            .map(|f| f.name.clone())
            .unwrap_or_else(|| "默认分组".to_string());
        let mut parameters: Vec<Value> = Vec::new();

        // Path parameters are the `{name}` slots in the URL.
        for part in path.split('/') {
            if let Some(name) = part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
                if !name.is_empty() {
                    parameters.push(json!({
                        "name": name,
                        "in": "path",
                        "required": true,
                        "schema": {"type": "string"},
                        "description": "路径参数"
                    }));
                }
            }
        }
        for row in api.params.iter().filter(|r| r.enabled && !r.key.is_empty()) {
            if api.url.contains(&format!("{{{}}}", row.key)) {
                continue;
            }
            parameters.push(json!({
                "name": row.key,
                "in": "query",
                "required": false,
                "schema": {"type": "string"},
                "example": row.value,
                "description": row.desc
            }));
        }
        for row in api
            .headers
            .iter()
            .filter(|r| r.enabled && !r.key.is_empty())
        {
            parameters.push(json!({
                "name": row.key,
                "in": "header",
                "required": false,
                "schema": {"type": "string"},
                "example": row.value
            }));
        }
        for row in api
            .cookies
            .iter()
            .filter(|r| r.enabled && !r.key.is_empty())
        {
            parameters.push(json!({
                "name": row.key,
                "in": "cookie",
                "required": false,
                "schema": {"type": "string"},
                "example": row.value,
                "description": row.desc
            }));
        }

        // Every defined status is exported with its description, headers,
        // body structure and selected example, so an import → export round
        // trip keeps the status definitions the person edited.
        let mut responses = Map::new();
        for response in &api.responses {
            let description = if !response.description.trim().is_empty() {
                response.description.clone()
            } else if !response.name.trim().is_empty() {
                response.name.clone()
            } else {
                "响应".to_string()
            };
            let mut item = json!({ "description": description });
            if !response.headers.is_empty() {
                let mut headers = Map::new();
                for header in &response.headers {
                    if header.name.trim().is_empty() {
                        continue;
                    }
                    headers.insert(
                        header.name.clone(),
                        json!({
                            "description": header.description,
                            "required": header.required,
                            "schema": {"type": if header.kind.trim().is_empty() { "string" } else { header.kind.as_str() }},
                            "example": header.example
                        }),
                    );
                }
                item["headers"] = Value::Object(headers);
            }
            if !response.fields.is_empty() || !response.examples.is_empty() {
                let mut media = Map::new();
                if !response.fields.is_empty() {
                    media.insert("schema".to_string(), fields_to_schema(&response.fields));
                }
                if !response.examples.is_empty() {
                    // An example's OAS key is the key OpenAPI uses for it:
                    // "该值将在导入和导出 OpenAPI 文件时用作对应的字段名。"
                    // (locale `responseExample.oasKey.tips`; the import side
                    // stores the `examples` map key at 92801 byte 57,618).
                    // Only a lone keyless example keeps the old `example`
                    // shorthand, so earlier documents keep their shape.
                    let named = response
                        .examples
                        .iter()
                        .any(|example| !example.oas_key.trim().is_empty());
                    if named || response.examples.len() > 1 {
                        let mut examples = Map::new();
                        for (index, example) in response.examples.iter().enumerate() {
                            let value = serde_json::from_str::<Value>(&example.body)
                                .unwrap_or_else(|_| Value::String(example.body.clone()));
                            // The original spreads the example's OAS extension
                            // object first, then writes summary/description/
                            // value over it, so an extension can never replace
                            // those fields (local-server-impl.js at 56,618).
                            let mut item = example_extensions(example);
                            if !example.name.trim().is_empty() {
                                item.insert("summary".to_string(), json!(example.name.trim()));
                            }
                            if !example.description.trim().is_empty() {
                                item.insert(
                                    "description".to_string(),
                                    json!(example.description.trim()),
                                );
                            }
                            item.insert("value".to_string(), value);
                            let key = example_key(example, index, &examples);
                            examples.insert(key, Value::Object(item));
                        }
                        media.insert("examples".to_string(), Value::Object(examples));
                    } else if let Some(example) = response.examples.first() {
                        let value = serde_json::from_str::<Value>(&example.body)
                            .unwrap_or_else(|_| Value::String(example.body.clone()));
                        media.insert("example".to_string(), value);
                    }
                }
                if !media.is_empty() {
                    let mut content = Map::new();
                    content.insert(response.content_type.clone(), Value::Object(media));
                    item["content"] = Value::Object(content);
                }
            }
            responses.insert(response.status.to_string(), item);
        }
        if responses.is_empty() {
            responses.insert("200".to_string(), json!({ "description": "OK" }));
        }

        let mut op = json!({
            "summary": api.name,
            "description": api.description,
            "tags": [folder],
            "parameters": parameters,
            "responses": responses
        });

        if api.body_mode == BodyMode::Json
            && (!api.body.trim().is_empty() || !api.body_examples.is_empty())
        {
            let body_value = serde_json::from_str::<Value>(&api.body).ok();
            let mut media = Map::new();
            media.insert("schema".to_string(), json!({"type": "object"}));
            if !api.body_examples.is_empty() {
                // The examples map is what the original writes back for a
                // request body (`handleOASExamples` in reverse): the OAS key
                // names the entry, and summary / description / value sit
                // beside it. A tab the person typed in keeps its own value.
                let mut examples = Map::new();
                for (index, example) in api.body_examples.iter().enumerate() {
                    let value = if example.body.trim().is_empty() {
                        match body_value.clone() {
                            Some(value) => value,
                            None => Value::String(example.body.clone()),
                        }
                    } else {
                        serde_json::from_str::<Value>(&example.body)
                            .unwrap_or_else(|_| Value::String(example.body.clone()))
                    };
                    let mut item = example_extensions(example);
                    if !example.name.trim().is_empty() {
                        item.insert("summary".to_string(), json!(example.name.trim()));
                    }
                    if !example.description.trim().is_empty() {
                        item.insert("description".to_string(), json!(example.description.trim()));
                    }
                    item.insert("value".to_string(), value);
                    let key = example_key(example, index, &examples);
                    examples.insert(key, Value::Object(item));
                }
                media.insert("examples".to_string(), Value::Object(examples));
            } else if let Some(example) = body_value {
                media.insert("example".to_string(), example);
            }
            op["requestBody"] = json!({
                "content": {
                    "application/json": Value::Object(media)
                }
            });
        }
        let example = if !api.mock_body.trim().is_empty() {
            serde_json::from_str::<Value>(&api.mock_body).ok()
        } else {
            api.last_response
                .as_ref()
                .and_then(|r| serde_json::from_str::<Value>(&r.body).ok())
        };
        // Older interfaces have no response definitions, only an example;
        // keep exporting that as their 200 body.
        if api.responses.is_empty() {
            if let Some(example) = example {
                op["responses"]["200"] = json!({
                    "description": "OK",
                    "content": {
                        "application/json": {
                            "schema": {"type": "object"},
                            "example": example
                        }
                    }
                });
            }
        }
        if api.auth.kind == AuthKind::Bearer {
            op["security"] = json!([{"bearerAuth": []}]);
            uses_bearer = true;
        }

        let method = api.method.to_ascii_lowercase();
        let entry = paths
            .entry(path)
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(map) = entry {
            map.insert(method, op);
        }
    }

    let mut root = json!({
        "openapi": "3.0.3",
        "info": {
            "title": ws.name,
            "description": "导出为 OpenAPI 3，可直接导入其他接口工具。",
            "version": "1.0.0"
        },
        "servers": [{"url": base}],
        "paths": paths
    });
    if uses_bearer {
        root["components"] = json!({
            "securitySchemes": {
                "bearerAuth": {"type": "http", "scheme": "bearer"}
            }
        });
    }
    root
}

/// Turn the editor's nested field tree back into an OpenAPI schema.
fn fields_to_schema(fields: &[ResponseField]) -> Value {
    let mut properties = Map::new();
    let mut required: Vec<Value> = Vec::new();
    for field in fields {
        let mut schema = if field.kind == "array" {
            if field.children.is_empty() {
                json!({ "type": "array", "items": { "type": "string" } })
            } else {
                json!({
                    "type": "array",
                    "items": fields_to_schema(&field.children)
                })
            }
        } else if field.kind == "object" && !field.children.is_empty() {
            fields_to_schema(&field.children)
        } else {
            json!({ "type": if field.kind.trim().is_empty() { "string" } else { field.kind.as_str() } })
        };
        if !field.description.trim().is_empty() {
            schema["description"] = json!(field.description);
        }
        if !field.example.trim().is_empty() {
            schema["example"] = serde_json::from_str::<Value>(&field.example)
                .unwrap_or_else(|_| json!(field.example));
        }
        if field.required {
            required.push(json!(field.name));
        }
        properties.insert(field.name.clone(), schema);
    }
    let mut object = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        object["required"] = Value::Array(required);
    }
    object
}

/// Parse an example's stored OAS extension text into the object the original
/// spreads into the exported example. A missing or malformed value contributes
/// nothing (the original also swallows a JSON parse failure with `tW`).
fn example_extensions(example: &ResponseExample) -> Map<String, Value> {
    let raw = example.oas_extensions.trim();
    if raw.is_empty() {
        return Map::new();
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// The OpenAPI `examples` map key for one example. The stored OAS key wins;
/// a keyless example falls back to its display name, then to `example-N`
/// (the last fallback in the original's `buildResponseComponent`,
/// local-server-impl.js at 55,356).
/// Keys stay unique inside the response without renaming what the person set.
fn example_key(example: &ResponseExample, index: usize, taken: &Map<String, Value>) -> String {
    let mut base = example.oas_key.trim().to_string();
    if base.is_empty() {
        base = example.name.trim().to_string();
    }
    if base.is_empty() {
        base = format!("example-{}", index + 1);
    }
    let mut key = base.clone();
    let mut suffix = 2;
    while taken.contains_key(&key) {
        key = format!("{base}-{suffix}");
        suffix += 1;
    }
    key
}

/// A single environment as a portable JSON document for 导出环境。
///
/// The shape is intentionally small and readable: the name plus every
/// variable (including the 前置 URL row) with its value, description and
/// enabled flag. Copying it to the clipboard is enough to move a whole
/// environment to another project or machine.
pub fn environment_json(env: &crate::model::Environment) -> Value {
    let variables: Vec<Value> = env
        .vars
        .iter()
        .map(|row| {
            json!({
                "key": row.key,
                "value": row.value,
                "description": row.desc,
                "enabled": row.enabled
            })
        })
        .collect();
    json!({
        "format": "rustapi-environment",
        "version": 1,
        "name": env.name,
        "variables": variables
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed;

    #[test]
    fn every_response_status_survives_an_export_and_reimport() {
        let ws = seed::demo_workspace();
        let document = to_openapi(&ws);
        let text = serde_json::to_string(&document).unwrap();
        let out = crate::importer::import_text(&text).unwrap();
        let detail = out
            .apis
            .iter()
            .find(|api| api.method == "GET" && api.url.ends_with("/users/{id}"))
            .expect("detail interface");
        let statuses: Vec<u16> = detail.responses.iter().map(|r| r.status).collect();
        assert!(statuses.contains(&200), "statuses: {statuses:?}");
        assert!(statuses.contains(&401), "statuses: {statuses:?}");
        assert!(statuses.contains(&404), "statuses: {statuses:?}");
        let unauthorized = detail
            .responses
            .iter()
            .find(|response| response.status == 401)
            .unwrap();
        assert_eq!(unauthorized.headers.len(), 1);
        assert_eq!(unauthorized.headers[0].name, "WWW-Authenticate");
        assert!(unauthorized
            .examples
            .iter()
            .any(|example| example.body.contains("Unauthorized")));
    }

    #[test]
    fn example_keys_are_written_to_the_openapi_examples_map_and_reimport() {
        let mut ws = seed::demo_workspace();
        let api = ws
            .apis
            .iter_mut()
            .find(|api| api.method == "GET" && api.url.ends_with("/users/{id}"))
            .expect("detail interface");
        let response = api
            .responses
            .iter_mut()
            .find(|response| response.status == 200)
            .expect("200 response");
        let mut first = ResponseExample::new("续聊", r#"{"ok": true}"#);
        first.oas_key = "c05a".to_string();
        first.description = "继续上一次的对话".to_string();
        first.oas_extensions = r#"{"x-code":"A"}"#.to_string();
        let second = ResponseExample::new("空列表", r#"{"items": []}"#);
        response.examples = vec![first, second];
        response.selected_example = 0;

        let document = to_openapi(&ws);
        let examples = &document["paths"]["/users/{id}"]["get"]["responses"]["200"]["content"]
            ["application/json"]["examples"];
        assert_eq!(examples["c05a"]["summary"], "续聊");
        assert_eq!(examples["c05a"]["description"], "继续上一次的对话");
        assert_eq!(examples["c05a"]["value"]["ok"], true);
        assert_eq!(examples["c05a"]["x-code"], "A");
        assert_eq!(examples["空列表"]["summary"], "空列表");

        let text = serde_json::to_string(&document).unwrap();
        let out = crate::importer::import_text(&text).unwrap();
        let detail = out
            .apis
            .iter()
            .find(|api| api.method == "GET" && api.url.ends_with("/users/{id}"))
            .expect("reimported detail interface");
        let response = detail
            .responses
            .iter()
            .find(|response| response.status == 200)
            .expect("reimported 200 response");
        let example = response
            .examples
            .iter()
            .find(|example| example.oas_key == "c05a")
            .expect("the c05a key survives a round trip");
        assert_eq!(example.name, "续聊");
        assert_eq!(example.description, "继续上一次的对话");
        assert_eq!(example.oas_extensions, r#"{"x-code":"A"}"#);
    }

    #[test]
    fn request_body_examples_are_written_to_the_media_examples_map() {
        let mut ws = seed::demo_workspace();
        let api = ws.apis.first_mut().expect("seed has an interface");
        api.method = "POST".to_string();
        api.url = "/api/hermes/skills/{category}/{skill}/files/rename".to_string();
        api.body_mode = BodyMode::Json;
        let mut first = ResponseExample::new(
            "重命名文件",
            r#"{"from":"refs/notes.md","to":"refs/notes-renamed.md"}"#,
        );
        first.oas_key = "22_rename_file".to_string();
        let mut second = ResponseExample::new("重命名文件夹", r#"{"from":"refs","to":"docs"}"#);
        second.oas_key = "23_rename_dir".to_string();
        api.body = first.body.clone();
        api.body_examples = vec![first, second];
        api.selected_body_example = 0;

        let document = to_openapi(&ws);
        let media = &document["paths"]["/api/hermes/skills/{category}/{skill}/files/rename"]
            ["post"]["requestBody"]["content"]["application/json"];
        assert_eq!(media["examples"]["22_rename_file"]["summary"], "重命名文件");
        assert_eq!(
            media["examples"]["22_rename_file"]["value"]["to"],
            "refs/notes-renamed.md"
        );
        assert_eq!(
            media["examples"]["23_rename_dir"]["summary"],
            "重命名文件夹"
        );
        assert!(media.get("example").is_none(), "named examples use the map");

        let text = serde_json::to_string(&document).unwrap();
        let out = crate::importer::import_text(&text).unwrap();
        let api = &out.apis[0];
        assert_eq!(api.body_examples.len(), 2);
        assert_eq!(api.body_examples[0].name, "重命名文件");
        assert_eq!(api.body_examples[0].oas_key, "22_rename_file");
        assert_eq!(api.body_examples[1].oas_key, "23_rename_dir");
        assert_eq!(api.body, api.body_examples[0].body);
    }

    #[test]
    fn an_unnamed_example_falls_back_to_the_original_example_n_key() {
        let example = ResponseExample::new("", "{}");
        let key = example_key(&example, 0, &Map::new());
        assert_eq!(key, "example-1");
    }

    #[test]
    fn exports_environment_with_every_variable() {
        let ws = seed::demo_workspace();
        let env = ws.active_environment().expect("seed has an environment");
        let doc = environment_json(env);
        assert_eq!(doc["format"], "rustapi-environment");
        assert_eq!(doc["name"], env.name);
        let vars = doc["variables"].as_array().unwrap();
        assert_eq!(vars.len(), env.vars.len());
        assert!(vars.iter().any(|row| row["key"] == "baseUrl"));
        assert!(vars
            .iter()
            .all(|row| row.get("enabled").is_some() && row.get("description").is_some()));
    }

    #[test]
    fn exports_seeded_paths() {
        let ws = seed::demo_workspace();
        let doc = to_openapi(&ws);
        let paths = doc.get("paths").unwrap().as_object().unwrap();
        assert!(paths.contains_key("/users"));
        assert!(paths.contains_key("/users/{id}"));
        assert!(paths["/users"].get("get").is_some());
    }
}
