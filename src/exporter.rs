//! Export the workspace as an OpenAPI 3 document (copied to the clipboard from the UI).

use serde_json::{json, Map, Value};

use crate::mock::api_path;
use crate::model::{AuthKind, BodyMode, Workspace};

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

        let mut op = json!({
            "summary": api.name,
            "description": api.description,
            "tags": [folder],
            "parameters": parameters,
            "responses": {
                "200": {"description": "OK"}
            }
        });

        if api.body_mode == BodyMode::Json && !api.body.trim().is_empty() {
            if let Ok(example) = serde_json::from_str::<Value>(&api.body) {
                op["requestBody"] = json!({
                    "content": {
                        "application/json": {
                            "schema": {"type": "object"},
                            "example": example
                        }
                    }
                });
            }
        }
        let example = if !api.mock_body.trim().is_empty() {
            serde_json::from_str::<Value>(&api.mock_body).ok()
        } else {
            api.last_response
                .as_ref()
                .and_then(|r| serde_json::from_str::<Value>(&r.body).ok())
        };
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

/// A single environment as a portable JSON document for 导出环境.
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
