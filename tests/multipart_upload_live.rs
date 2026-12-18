//! A live check of the person's upload case: the supplied OpenAPI document's
//! `multipart/form-data` body must import as a form-data row of type file, and
//! after a file is chosen the prepared request must actually put its bytes in
//! a `file` part of a real multipart POST.

use std::sync::mpsc;

use apifox_studio::http;
use apifox_studio::importer;
use apifox_studio::model::BodyMode;

const UPLOAD_SPEC: &str = r##"{
  "openapi": "3.0.3",
  "info": { "title": "Files", "version": "1" },
  "paths": {
    "/third/v1/upload": {
      "post": {
        "tags": ["Files"],
        "summary": "[三方/ApiKey] Upload file(上传)",
        "parameters": [
          {
            "name": "userId",
            "in": "query",
            "required": true,
            "schema": { "type": "string", "example": "third-user-10001" }
          }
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
        "responses": {
          "200": {
            "description": "成功。data.files[].path 为沙箱相对路径。",
            "content": {
              "application/json": {
                "schema": { "type": "object" },
                "example": { "code": 0, "data": { "files": [] }, "message": "" }
              }
            }
          }
        }
      }
    }
  }
}"##;

#[test]
fn imported_upload_file_is_sent_as_multipart() {
    let outcome = importer::import_text(UPLOAD_SPEC).expect("import the upload document");
    let mut api = outcome.apis.into_iter().next().expect("one operation");
    assert_eq!(
        api.body_mode,
        BodyMode::Multipart,
        "the binary multipart body must not import as JSON"
    );
    assert_eq!(api.body_rows.len(), 1);
    assert_eq!(api.body_rows[0].key, "file");
    assert_eq!(api.body_rows[0].kind, "file");

    let path = std::env::temp_dir().join(format!("apifox-upload-{}.txt", std::process::id()));
    std::fs::write(&path, b"hello-upload").expect("write the file to upload");

    let server = tiny_http::Server::http("127.0.0.1:0").expect("start a local upload server");
    let port = server
        .server_addr()
        .to_ip()
        .expect("an IPv4 listener address")
        .port();
    let (tx, rx) = mpsc::channel::<(String, Vec<u8>)>();
    let server_thread = std::thread::spawn(move || {
        let mut request = server.recv().expect("one request");
        let content_type = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("Content-Type"))
            .map(|h| h.value.as_str().to_string())
            .unwrap_or_default();
        let mut body = Vec::new();
        request
            .as_reader()
            .read_to_end(&mut body)
            .expect("read the multipart body");
        let response = tiny_http::Response::from_string(r#"{"code":0,"data":{"files":[]}}"#);
        request.respond(response).expect("answer the upload");
        let _ = tx.send((content_type, body));
    });

    api.url = format!("http://127.0.0.1:{port}/third/v1/upload?userId=third-user-10001");
    api.body_rows[0].value = path.to_string_lossy().to_string();
    let prepared = http::prepare(&api, None).expect("prepare the multipart request");
    http::send_prepared(&prepared).expect("send the multipart request");

    let (content_type, body) = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
    server_thread.join().unwrap();
    let _ = std::fs::remove_file(&path);

    assert!(
        content_type
            .to_ascii_lowercase()
            .contains("multipart/form-data"),
        "{content_type}"
    );
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("name=\"file\""), "{body}");
    assert!(body.contains("filename=\"apifox-upload-"), "{body}");
    assert!(
        body.contains("hello-upload"),
        "the file bytes must be uploaded: {body}"
    );
}
