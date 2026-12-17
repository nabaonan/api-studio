//! A live measurement of the Mock rules recorded in `MECHANICS.md` §2.6:
//! the address actually opens, a path template becomes `1`, the API's own
//! query survives, `apifoxResponseId` selects a documented status, and the
//! selected status keeps its response header.

use apifox_studio::mock::{self, MockServer};
use apifox_studio::model::{ResponseDefinition, ResponseHeader};

#[test]
fn live_mock_serves_the_documented_url_rules() {
    assert_eq!(mock::DEFAULT_PORT, 4523, "the original's local Mock port");

    let mut ws = apifox_studio::seed::demo_workspace();
    let api_id = {
        let api = ws
            .apis
            .iter_mut()
            .find(|a| a.mock_enabled)
            .expect("the demo has a Mock-enabled interface");
        api.url = "{{baseUrl}}/v1/users/{id}?verbose=true".to_string();
        api.responses = vec![
            ResponseDefinition::new(200, "OK"),
            ResponseDefinition::new(423, "Locked"),
        ];
        api.responses[1].description = "Locked (SESSION_BUSY)".to_string();
        api.responses[1]
            .headers
            .push(ResponseHeader::new("Retry-After", "1"));
        api.id
    };
    let api = ws.apis.iter().find(|a| a.id == api_id).unwrap().clone();
    let module_id = ws.api_mock_id(&api);

    let routes = mock::routes_from_workspace(&ws);
    let server = MockServer::start(0, routes).expect("start the local Mock server");
    let port = server.port;

    let default_url = mock::mock_url_for_status(port, &api, &module_id, None, 200, 0);
    assert_eq!(
        default_url,
        format!("http://127.0.0.1:{port}/m1/{module_id}/v1/users/1?verbose=true")
    );
    let selected_url = mock::mock_url_for_status(port, &api, &module_id, None, 423, 1);
    assert_eq!(
        selected_url,
        format!(
            "http://127.0.0.1:{port}/m1/{module_id}/v1/users/1?verbose=true&apifoxResponseId=423"
        )
    );

    let response = reqwest::blocking::get(&default_url).expect("open the default Mock address");
    assert_eq!(response.status().as_u16(), 200);

    let response = reqwest::blocking::get(&selected_url).expect("open the 423 Mock address");
    assert_eq!(response.status().as_u16(), 423);
    assert_eq!(
        response
            .headers()
            .get("Retry-After")
            .and_then(|v| v.to_str().ok()),
        Some("1")
    );
}
