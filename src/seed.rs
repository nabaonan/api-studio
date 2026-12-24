//! A small, realistic demo workspace shown on first launch (and in screenshots).

use serde_json::json;

use crate::model::{
    evaluate, now_label, ApiCase, ApiDef, ApiKind, AssertKind, Assertion, Auth, AuthKind, BodyMode,
    CheckResult, ComponentDef, DataModel, Environment, Folder, GlobalParam, HistoryEntry, KvRow,
    ModelField, RequestError, ResponseData, ResponseDefinition, ResponseHeader, RunReport,
    RunStatus, SentParam, SentRequest, StepResult, TestSuite, Workspace,
};

fn resp(status: u16, text: &str, body: serde_json::Value, time_ms: u64) -> ResponseData {
    let body = serde_json::to_string_pretty(&body).unwrap_or_default();
    ResponseData {
        status,
        status_text: text.to_string(),
        headers: vec![
            (
                "Content-Type".to_string(),
                "application/json; charset=utf-8".to_string(),
            ),
            ("Cache-Control".to_string(), "max-age=43200".to_string()),
            ("Server".to_string(), "cloudflare".to_string()),
            ("X-RateLimit-Remaining".to_string(), "999".to_string()),
        ],
        size: body.len() as u64,
        body,
        time_ms,
        content_type: "application/json; charset=utf-8".to_string(),
        url: String::new(),
        oversize: false,
    }
}

/// One documented status for the demo project, with its example body and any
/// response headers. Used so the status tabs have something real to show.
fn documented(
    status: u16,
    name: &str,
    body: &str,
    headers: &[(&str, &str, &str)],
) -> ResponseDefinition {
    let mut response = ResponseDefinition::seeded(status, name, body);
    for (header, example, description) in headers {
        let mut row = ResponseHeader::new(header, example);
        row.description = description.to_string();
        response.headers.push(row);
    }
    response
}

fn step(ws: &Workspace, api_id: u64, response: ResponseData, extra: &[Assertion]) -> StepResult {
    let api = ws.api(api_id).expect("seed api");
    let mut checks: Vec<CheckResult> = api.tests.iter().map(|a| evaluate(a, &response)).collect();
    for a in extra {
        checks.push(evaluate(a, &response));
    }
    StepResult {
        api_id,
        name: api.name.clone(),
        method: api.method.clone(),
        url: response.url.clone(),
        status: Some(response.status),
        time_ms: response.time_ms,
        size: response.size,
        error: None,
        checks,
        response: Some(response),
    }
}

/// A first-launch workspace with no teams, projects or interfaces. A saved
/// workspace is never replaced by this: once the person deletes everything,
/// the empty workspace stays empty.
pub fn blank_workspace() -> Workspace {
    Workspace {
        version: 8,
        name: String::new(),
        project_id: String::new(),
        teams: Vec::new(),
        projects: Vec::new(),
        active_team: 0,
        active_project: 0,
        modules: Vec::new(),
        folders: Vec::new(),
        data_models: Vec::new(),
        components: Vec::new(),
        apis: Vec::new(),
        environments: Vec::new(),
        global_vars: Vec::new(),
        global_params: Vec::new(),
        active_env: None,
        suites: Vec::new(),
        runs: Vec::new(),
        history: Vec::new(),
        next_id: 1,
        ui_sidebar_width: 276.0,
        ui_response_height: 0.0,
        ui_theme_mode: "system".to_string(),
        ui_theme_accent: "blue".to_string(),
        ui_theme_style: "default".to_string(),
        ui_font_scale: 1.0,
        request_timeout_ms: 0,
        ssl_validate: false,
        follow_redirects: true,
        send_no_cache: false,
    }
}

pub fn demo_workspace() -> Workspace {
    let mut ws = blank_workspace();
    ws.version = 3;
    ws.name = "示例项目".to_string();

    let (user_module, _) = ws.add_module("用户服务");
    let (content_module, _) = ws.add_module("内容与订单");
    let (import_module, _) = ws.add_module("导入示例");
    // Keep the first module open and the rest folded, like a freshly opened
    // workspace: the three part headers (接口 / 数据模型 / 组件库) stay visible.
    for module in [content_module, import_module] {
        if let Some(entry) = ws.module_mut(module) {
            entry.expanded = false;
        }
    }
    if let Some(entry) = ws.module_mut(user_module) {
        entry.show_apis = true;
        entry.show_models = false;
        entry.show_components = false;
    }

    let users_folder = ws.alloc_id();
    ws.folders.push(Folder {
        id: users_folder,
        name: "用户中心".to_string(),
        expanded: true,
        description: "账号、资料与权限".to_string(),
        parent: None,
        module: user_module,
    });
    // A nested directory makes the module > directory > interface hierarchy
    // visible straight away.
    let account_folder = ws.alloc_id();
    ws.folders.push(Folder {
        id: account_folder,
        name: "账号管理".to_string(),
        expanded: true,
        description: "资料修改与注销".to_string(),
        parent: Some(users_folder),
        module: user_module,
    });
    let content_folder = ws.alloc_id();
    ws.folders.push(Folder {
        id: content_folder,
        name: "内容服务".to_string(),
        expanded: true,
        description: "文章与评论".to_string(),
        parent: None,
        module: content_module,
    });
    let order_folder = ws.alloc_id();
    ws.folders.push(Folder {
        id: order_folder,
        name: "订单服务".to_string(),
        expanded: false,
        description: "交易与支付".to_string(),
        parent: None,
        module: content_module,
    });
    let import_folder = ws.alloc_id();
    ws.folders.push(Folder {
        id: import_folder,
        name: "导入的接口".to_string(),
        expanded: false,
        description: "从 OpenAPI、Postman 或 cURL 导入".to_string(),
        parent: None,
        module: import_module,
    });

    // -- data models and component library ---------------------------------
    let model_id = ws.alloc_id();
    ws.data_models.push(DataModel {
        id: model_id,
        module: user_module,
        name: "User".to_string(),
        description: "用户资料，来自 /users 列表与详情。".to_string(),
        expanded: true,
        fields: vec![
            ModelField::new("id", "integer"),
            ModelField::new("name", "string"),
            ModelField::new("username", "string"),
            ModelField::new("email", "string"),
            ModelField::new("phone", "string"),
        ],
    });
    let model_id = ws.alloc_id();
    ws.data_models.push(DataModel {
        id: model_id,
        module: user_module,
        name: "ApiResponse".to_string(),
        description: "统一响应包装，HTTP 状态恒为 200。".to_string(),
        expanded: true,
        fields: vec![
            {
                let mut f = ModelField::new("code", "integer");
                f.required = true;
                f.description = "0 表示成功".to_string();
                f.example = "0".to_string();
                f
            },
            ModelField::new("message", "string"),
            ModelField::new("data", "object"),
        ],
    });
    let model_id = ws.alloc_id();
    ws.data_models.push(DataModel {
        id: model_id,
        module: content_module,
        name: "Article".to_string(),
        description: "内容服务里的文章结构。".to_string(),
        expanded: false,
        fields: vec![
            ModelField::new("id", "integer"),
            ModelField::new("title", "string"),
            ModelField::new("body", "string"),
            ModelField::new("published", "boolean"),
        ],
    });
    let component_id = ws.alloc_id();
    ws.components.push(ComponentDef {
        id: component_id,
        module: user_module,
        name: "统一响应包装".to_string(),
        group: "响应组件".to_string(),
        description: "把任意数据包成 code / message / data。".to_string(),
        body: "{\n  \"code\": 0,\n  \"message\": \"success\",\n  \"data\": {{data}}\n}".to_string(),
    });
    let component_id = ws.alloc_id();
    ws.components.push(ComponentDef {
        id: component_id,
        module: user_module,
        name: "Bearer 鉴权".to_string(),
        group: "鉴权组件".to_string(),
        description: "Authorization: Bearer {{token}}".to_string(),
        body: "Authorization: Bearer {{token}}".to_string(),
    });
    let component_id = ws.alloc_id();
    ws.components.push(ComponentDef {
        id: component_id,
        module: user_module,
        name: "成功响应模板".to_string(),
        group: "默认模板".to_string(),
        description: "200 成功响应的默认结构。".to_string(),
        body: "{\n  \"code\": 0,\n  \"message\": \"success\",\n  \"data\": null\n}".to_string(),
    });
    let component_id = ws.alloc_id();
    ws.components.push(ComponentDef {
        id: component_id,
        module: content_module,
        name: "分页响应".to_string(),
        group: "响应组件".to_string(),
        description: "列表接口的 data / page / pageSize / total 结构。".to_string(),
        body: "{\n  \"data\": [],\n  \"page\": 1,\n  \"pageSize\": 20,\n  \"total\": 0\n}"
            .to_string(),
    });

    // -- environments -------------------------------------------------------
    let dev = ws.alloc_id();
    ws.environments.push(Environment {
        id: dev,
        name: "开发环境".to_string(),
        vars: vec![
            KvRow::new(
                "baseUrl",
                "https://jsonplaceholder.typicode.com",
                "接口根地址",
            ),
            KvRow::new("token", "demo-token-8f2c", "示例访问令牌"),
            KvRow::new("userId", "1", "默认用户"),
        ],
    });
    let staging = ws.alloc_id();
    ws.environments.push(Environment {
        id: staging,
        name: "预发布环境".to_string(),
        vars: vec![
            KvRow::new("baseUrl", "https://staging.api.example.com", "预发布根地址"),
            KvRow::new("token", "staging-token", ""),
            KvRow::new("userId", "42", ""),
        ],
    });
    let local = ws.alloc_id();
    ws.environments.push(Environment {
        id: local,
        name: "本地环境".to_string(),
        vars: vec![
            KvRow::new("baseUrl", "http://localhost:8080", ""),
            KvRow::new("token", "local", ""),
            KvRow::new("userId", "1", ""),
        ],
    });
    ws.active_env = Some(dev);

    // -- global variables and parameters ------------------------------------
    // Shared by every environment. A request can say {{apikey}} and the
    // debugger reads it here when the environment does not override it.
    ws.global_vars = vec![
        KvRow::new("apikey", "demo-global-key", "项目内共享的访问密钥"),
        KvRow::new("tenant", "acme", "租户标识"),
        KvRow::new("traceId", "{{$timestamp}}", "引用内置动态值"),
    ];
    ws.global_params = vec![
        GlobalParam::new(
            "Header",
            "X-Client",
            "RustAPI-Studio",
            "客户端标识，随每个请求发送",
        ),
        GlobalParam::new("Query", "source", "rustapi", "调试时附带的来源参数"),
        GlobalParam::new("Cookie", "session", "{{apikey}}", "Cookie 里引用全局变量"),
    ];

    // -- users --------------------------------------------------------------
    let list_id = ws.alloc_id();
    let mut list = ApiDef::empty(list_id, users_folder, "获取用户列表");
    list.method = "GET".to_string();
    list.url = "{{baseUrl}}/users".to_string();
    list.description = "分页返回用户，支持按名称筛选。".to_string();
    list.params = vec![
        KvRow::new("_limit", "10", "每页数量"),
        KvRow::new("q", "", "按名称搜索"),
    ];
    list.headers = vec![
        KvRow::new("Accept", "application/json", "期望的响应格式"),
        KvRow::empty(),
    ];
    list.tests = vec![
        Assertion::new(AssertKind::StatusEquals, "", "200"),
        Assertion::new(AssertKind::ResponseTimeLt, "", "3000"),
        Assertion::new(AssertKind::JsonPathEquals, "$[0].id", "1"),
        Assertion::new(AssertKind::BodyContains, "email", ""),
    ];
    let users_response = resp(
        200,
        "OK",
        json!([
            {
                "id": 1,
                "name": "Leanne Graham",
                "username": "Bret",
                "email": "Sincere@april.biz",
                "address": {"city": "Gwenborough", "zipcode": "92998-3874"},
                "phone": "1-770-736-8031 x56442",
                "website": "hildegard.org"
            },
            {
                "id": 2,
                "name": "Ervin Howell",
                "username": "Antonette",
                "email": "Shanna@melissa.tv",
                "address": {"city": "Wisokyburgh", "zipcode": "90566-7771"},
                "phone": "010-692-6593 x09125",
                "website": "anastasia.net"
            },
            {
                "id": 3,
                "name": "Clementine Bauch",
                "username": "Samantha",
                "email": "Nathan@yesenia.net",
                "address": {"city": "McKenziehaven", "zipcode": "59590-4157"},
                "phone": "1-463-123-4447",
                "website": "ramiro.info"
            }
        ]),
        128,
    );
    list.last_response = Some(users_response.clone());
    list.response_example = serde_json::to_string_pretty(&json!([
        {"id": 1, "name": "Leanne Graham", "username": "Bret", "email": "Sincere@april.biz"},
        {"id": 2, "name": "Ervin Howell", "username": "Antonette", "email": "Shanna@melissa.tv"}
    ]))
    .unwrap_or_default();
    list.responses = vec![
        documented(
            200,
            "成功",
            &list.response_example,
            &[("X-Total-Count", "3", "符合条件的用户总数")],
        ),
        documented(
            401,
            "未授权",
            "{\n  \"error\": \"Unauthorized\"\n}",
            &[("WWW-Authenticate", "Bearer", "需要 Bearer Token")],
        ),
    ];
    list.selected_response = 0;
    let case_id = ws.alloc_id();
    let mut default_case = ApiCase::new(case_id, "默认分页", &list);
    default_case.group = "正向".to_string();
    default_case.params = vec![KvRow::new("_limit", "10", "每页数量")];
    default_case.last_response = Some(users_response.clone());
    default_case.last_passed = Some(true);
    default_case.last_checked = "上次运行 128 ms".to_string();
    let case_id = ws.alloc_id();
    let mut empty_case = ApiCase::new(case_id, "搜索不到用户", &list);
    empty_case.group = "负向".to_string();
    empty_case.params = vec![
        KvRow::new("_limit", "10", "每页数量"),
        KvRow::new("q", "no-such-user", "按名称搜索"),
    ];
    empty_case.last_passed = Some(false);
    empty_case.last_checked = "上次运行未通过".to_string();
    list.cases = vec![default_case, empty_case];
    let list_response = users_response;
    ws.apis.push(list);

    let detail_id = ws.alloc_id();
    let mut detail = ApiDef::empty(detail_id, users_folder, "获取用户详情");
    detail.url = "{{baseUrl}}/users/{id}".to_string();
    detail.description = "根据用户 ID 返回完整资料。\n\n- **id**：用户主键\n- **name**：显示名称\n\n```json\n{ \"id\": 1, \"name\": \"Ada\" }\n```\n\n> 文档模式会渲染这段 Markdown，编辑模式显示源码。".to_string();
    detail.params = vec![KvRow::new("id", "{{userId}}", "路径参数")];
    detail.headers = vec![KvRow::new("Accept", "application/json", "")];
    detail.tests = vec![
        Assertion::new(AssertKind::StatusEquals, "", "200"),
        Assertion::new(AssertKind::JsonPathEquals, "$.id", "1"),
    ];
    let detail_response = resp(
        200,
        "OK",
        json!({
            "id": 1,
            "name": "Leanne Graham",
            "username": "Bret",
            "email": "Sincere@april.biz",
            "address": {"street": "Kulas Light", "city": "Gwenborough"},
            "company": {"name": "Romaguera-Crona", "catchPhrase": "Multi-layered client-server neural-net"}
        }),
        84,
    );
    detail.last_response = Some(detail_response.clone());
    detail.response_example = serde_json::to_string_pretty(&json!({
        "id": 1,
        "name": "Leanne Graham",
        "username": "Bret",
        "email": "Sincere@april.biz",
        "address": {"street": "Kulas Light", "city": "Gwenborough"},
        "company": {"name": "Romaguera-Crona"}
    }))
    .unwrap_or_default();
    detail.responses = vec![
        documented(
            200,
            "成功",
            &detail.response_example,
            &[("X-Request-Id", "req_7f31", "请求追踪号")],
        ),
        documented(
            401,
            "未授权",
            "{\n  \"error\": \"Unauthorized\"\n}",
            &[("WWW-Authenticate", "Bearer", "需要 Bearer Token")],
        ),
        documented(
            404,
            "用户不存在",
            "{\n  \"error\": \"User not found\",\n  \"id\": 1\n}",
            &[],
        ),
    ];
    detail.selected_response = 0;
    let case_id = ws.alloc_id();
    let mut normal_case = ApiCase::new(case_id, "读取 1 号用户", &detail);
    normal_case.params = vec![KvRow::new("id", "1", "路径参数")];
    normal_case.last_response = Some(detail_response.clone());
    normal_case.last_passed = Some(true);
    normal_case.last_checked = "上次运行 84 ms".to_string();
    detail.cases = vec![normal_case];
    ws.apis.push(detail);

    let create_id = ws.alloc_id();
    let mut create = ApiDef::empty(create_id, users_folder, "创建用户");
    create.method = "POST".to_string();
    create.url = "{{baseUrl}}/users".to_string();
    create.description = "创建新用户并返回生成的 ID。".to_string();
    create.headers = vec![
        KvRow::new("Accept", "application/json", ""),
        KvRow::new("Content-Type", "application/json", ""),
    ];
    create.body_mode = BodyMode::Json;
    create.body = serde_json::to_string_pretty(&json!({
        "name": "Ada Lovelace",
        "email": "ada@example.com",
        "role": "admin"
    }))
    .unwrap();
    create.tests = vec![
        Assertion::new(AssertKind::StatusEquals, "", "201"),
        Assertion::new(AssertKind::JsonPathEquals, "$.name", "Ada Lovelace"),
    ];
    let create_response = resp(
        201,
        "Created",
        json!({"id": 11, "name": "Ada Lovelace", "email": "ada@example.com", "role": "admin"}),
        96,
    );
    create.last_response = Some(create_response.clone());
    create.response_example = serde_json::to_string_pretty(&json!({
        "id": 11,
        "name": "Ada Lovelace",
        "email": "ada@example.com",
        "role": "admin"
    }))
    .unwrap_or_default();
    create.responses = vec![
        documented(201, "创建成功", &create.response_example, &[]),
        documented(
            400,
            "参数校验失败",
            "{\n  \"error\": \"validation_failed\",\n  \"fields\": [\"email\"]\n}",
            &[],
        ),
        documented(
            401,
            "未授权",
            "{\n  \"error\": \"Unauthorized\"\n}",
            &[("WWW-Authenticate", "Bearer", "需要 Bearer Token")],
        ),
    ];
    create.selected_response = 0;
    let case_id = ws.alloc_id();
    let mut create_case = ApiCase::new(case_id, "正常创建", &create);
    create_case.last_response = Some(create_response.clone());
    create_case.last_passed = Some(true);
    create_case.last_checked = "上次运行 96 ms".to_string();
    create.cases = vec![create_case];
    ws.apis.push(create);

    let update_id = ws.alloc_id();
    let mut update = ApiDef::empty(update_id, account_folder, "更新用户");
    update.method = "PUT".to_string();
    update.url = "{{baseUrl}}/users/{id}".to_string();
    update.params = vec![KvRow::new("id", "2", "路径参数")];
    update.body_mode = BodyMode::Json;
    update.body = serde_json::to_string_pretty(&json!({
        "name": "Ervin Howell",
        "email": "ervin@example.com",
        "role": "editor"
    }))
    .unwrap();
    update.tests = vec![Assertion::new(AssertKind::StatusEquals, "", "200")];
    ws.apis.push(update);

    let delete_id = ws.alloc_id();
    let mut delete = ApiDef::empty(delete_id, account_folder, "删除用户");
    delete.method = "DELETE".to_string();
    delete.url = "{{baseUrl}}/users/{id}".to_string();
    delete.params = vec![KvRow::new("id", "3", "路径参数")];
    delete.tests = vec![Assertion::new(AssertKind::StatusEquals, "", "200")];
    ws.apis.push(delete);

    // -- content ------------------------------------------------------------
    let posts_id = ws.alloc_id();
    let mut posts = ApiDef::empty(posts_id, content_folder, "获取文章列表");
    posts.url = "{{baseUrl}}/posts".to_string();
    posts.params = vec![KvRow::new("_limit", "6", "")];
    posts.headers = vec![KvRow::new("Accept", "application/json", "")];
    posts.tests = vec![
        Assertion::new(AssertKind::StatusEquals, "", "200"),
        Assertion::new(AssertKind::BodyContains, "title", ""),
    ];
    let posts_response = resp(
        200,
        "OK",
        json!([
            {"userId": 1, "id": 1, "title": "sunt aut facere repellat provident", "body": "quia et suscipit"},
            {"userId": 1, "id": 2, "title": "qui est esse", "body": "est rerum tempore vitae"},
            {"userId": 1, "id": 3, "title": "ea molestias quasi exercitationem", "body": "et iusto sed quo iure"}
        ]),
        112,
    );
    posts.last_response = Some(posts_response.clone());
    posts.response_example = serde_json::to_string_pretty(&json!([
        {"userId": 1, "id": 1, "title": "sunt aut facere repellat provident"},
        {"userId": 1, "id": 2, "title": "qui est esse"}
    ]))
    .unwrap_or_default();
    ws.apis.push(posts);

    // -- orders -------------------------------------------------------------
    let order_id = ws.alloc_id();
    let mut order = ApiDef::empty(order_id, order_folder, "创建订单");
    order.method = "POST".to_string();
    order.url = "{{baseUrl}}/orders".to_string();
    order.description = "使用 Bearer Token 创建一笔订单。".to_string();
    order.auth = Auth {
        kind: AuthKind::Bearer,
        token: "{{token}}".to_string(),
        ..Default::default()
    };
    order.body_mode = BodyMode::Json;
    order.body = serde_json::to_string_pretty(&json!({
        "userId": "{{userId}}",
        "items": [{"sku": "RUST-001", "qty": 2}]
    }))
    .unwrap();
    order.tests = vec![
        Assertion::new(AssertKind::StatusEquals, "", "201"),
        Assertion::new(AssertKind::JsonPathEquals, "$.status", "created"),
    ];
    let order_response = resp(
        201,
        "Created",
        json!({"id": "ord_8842", "status": "created", "amount": 198.00, "currency": "CNY"}),
        143,
    );
    order.last_response = Some(order_response.clone());
    order.response_example = serde_json::to_string_pretty(&json!({
        "id": "ord_8842",
        "status": "created",
        "amount": 198.00,
        "currency": "CNY"
    }))
    .unwrap_or_default();
    ws.apis.push(order);

    // -- WebSocket example --------------------------------------------------
    let ws_id = ws.alloc_id();
    let mut socket = ApiDef::empty(ws_id, content_folder, "实时消息推送");
    socket.kind = ApiKind::WebSocket;
    socket.method = "GET".to_string();
    socket.url = "ws://localhost:8080/ws".to_string();
    socket.description = "订阅服务端推送的实时消息；先连接，再发送或接收文本消息。".to_string();
    socket.tests.clear();
    socket.mock_enabled = false;
    socket.response_example =
        serde_json::to_string_pretty(&json!({"event": "connected", "data": "hello"}))
            .unwrap_or_default();
    ws.apis.push(socket);

    // -- Mock examples ------------------------------------------------------
    if let Some(api) = ws.apis.iter_mut().find(|a| a.id == list_id) {
        api.mock_enabled = true;
        api.mock_status = 200;
        api.mock_delay_ms = 120;
        api.mock_body = serde_json::to_string_pretty(&json!([
            {"id": 1, "name": "Leanne Graham", "username": "Bret"},
            {"id": 2, "name": "Ervin Howell", "username": "Antonette"}
        ]))
        .unwrap_or_default();
    }
    if let Some(api) = ws.apis.iter_mut().find(|a| a.id == detail_id) {
        api.mock_enabled = true;
        api.mock_status = 200;
        api.mock_delay_ms = 80;
        api.mock_body = serde_json::to_string_pretty(&json!({
            "id": 1,
            "name": "Leanne Graham",
            "username": "Bret",
            "email": "Sincere@april.biz"
        }))
        .unwrap_or_default();
    }

    // -- suites -------------------------------------------------------------
    let smoke = ws.alloc_id();
    ws.suites.push(TestSuite {
        id: smoke,
        name: "用户接口冒烟测试".to_string(),
        description: "覆盖用户读取与创建的主链路，每次发布前运行。".to_string(),
        api_ids: vec![list_id, detail_id, create_id],
        assertions: vec![Assertion::new(AssertKind::ResponseTimeLt, "", "3000")],
        stop_on_failure: false,
        last_run_id: None,
    });
    let regression = ws.alloc_id();
    ws.suites.push(TestSuite {
        id: regression,
        name: "内容与订单回归".to_string(),
        description: "文章列表与订单创建，校验返回结构和状态码。".to_string(),
        api_ids: vec![posts_id, order_id],
        assertions: vec![],
        stop_on_failure: false,
        last_run_id: None,
    });

    // -- a completed run for the smoke suite --------------------------------
    let run_id = ws.alloc_id();
    let extra = vec![Assertion::new(AssertKind::ResponseTimeLt, "", "3000")];
    let steps = vec![
        step(&ws, list_id, list_response, &extra),
        step(&ws, detail_id, detail_response, &extra),
        step(&ws, create_id, create_response, &extra),
    ];
    let duration = steps.iter().map(|s| s.time_ms).sum::<u64>() + 18;
    let run = RunReport {
        id: run_id,
        suite_id: smoke,
        suite_name: "用户接口冒烟测试".to_string(),
        started_at: now_label(),
        duration_ms: duration,
        status: RunStatus::Passed,
        steps,
    };
    ws.suites[0].last_run_id = Some(run_id);
    ws.runs.push(run);

    let failed_run_id = ws.alloc_id();
    let failure_response = ResponseData {
        status: 500,
        status_text: "Internal Server Error".to_string(),
        headers: vec![("Content-Type".to_string(), "application/json".to_string())],
        body: "{\n  \"error\": \"order service unavailable\",\n  \"requestId\": \"req_7f31\"\n}"
            .to_string(),
        time_ms: 2310,
        size: 74,
        content_type: "application/json".to_string(),
        url: String::new(),
        oversize: false,
    };
    let posts_step = step(&ws, posts_id, posts_response, &[]);
    let mut order_step = step(&ws, order_id, failure_response, &[]);
    order_step.status = Some(500);
    order_step.checks = vec![
        CheckResult {
            label: "状态码等于 201".to_string(),
            passed: false,
            expected: "201".to_string(),
            actual: "500".to_string(),
        },
        CheckResult {
            label: "JSON $.status 等于 created".to_string(),
            passed: false,
            expected: "created".to_string(),
            actual: "<未找到>".to_string(),
        },
    ];
    let failed_run = RunReport {
        id: failed_run_id,
        suite_id: regression,
        suite_name: "内容与订单回归".to_string(),
        started_at: "12-11 22:14:08".to_string(),
        duration_ms: 2418,
        status: RunStatus::Failed,
        steps: vec![posts_step, order_step],
    };
    ws.suites[1].last_run_id = Some(failed_run_id);
    ws.runs.push(failed_run);

    // -- history ------------------------------------------------------------
    let history_env = ws.request_environment();
    let history_globals = ws.global_params.clone();
    for (i, (api_id, method, status, ms, size)) in [
        (list_id, "GET", 200, 128, 1034),
        (detail_id, "GET", 200, 84, 402),
        (posts_id, "GET", 200, 112, 618),
        (create_id, "POST", 201, 96, 118),
    ]
    .iter()
    .enumerate()
    {
        let history_id = ws.alloc_id();
        let api = ws.api(*api_id).unwrap();
        let sent = SentRequest::from_api(api, history_env.as_ref(), &history_globals);
        let response = api.last_response.clone();
        ws.history.push(HistoryEntry {
            id: history_id,
            api_id: *api_id,
            name: api.name.clone(),
            method: method.to_string(),
            url: sent.url.clone(),
            status: Some(*status),
            time_ms: *ms,
            size: *size,
            at: format!("12-11 2{}:{:02}:{:02}", 1 + i, 36 - i * 4, 12 + i * 7),
            error: None,
            response,
            sent: Some(sent),
            error_detail: None,
        });
    }
    // One failed record on top: 请求历史 must explain *why* a send failed and
    // list the parameters that went with it, not only the address. This is
    // the same shape a real failed send writes.
    let failed_sent = SentRequest {
        method: "POST".to_string(),
        url: "http://127.0.0.1:8647/api/orders?channel=web&sign=9f2c41".to_string(),
        headers: vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("X-Request-Id".to_string(), "req_7f31a9".to_string()),
        ],
        body: "{\n  \"sku\": \"A-1024\",\n  \"quantity\": 2\n}".to_string(),
        params: vec![
            SentParam {
                name: "channel".to_string(),
                value: "web".to_string(),
                location: "query".to_string(),
            },
            SentParam {
                name: "sign".to_string(),
                value: "9f2c41".to_string(),
                location: "query".to_string(),
            },
        ],
        cookies: vec![("session".to_string(), "abc123".to_string())],
        body_mode: "JSON".to_string(),
        env: history_env
            .as_ref()
            .map(|env| env.name.clone())
            .unwrap_or_default(),
        base_url: "http://127.0.0.1:8647/api/orders".to_string(),
    };
    let failed_history_id = ws.alloc_id();
    ws.history.insert(
        0,
        HistoryEntry {
            id: failed_history_id,
            api_id: create_id,
            name: "创建订单".to_string(),
            method: "POST".to_string(),
            url: failed_sent.url.clone(),
            status: None,
            time_ms: 14,
            size: 0,
            at: "12-11 22:06:41".to_string(),
            error: Some("连接被拒绝：tcp connect error: Connection refused (os error 61)".to_string()),
            response: None,
            sent: Some(failed_sent),
            error_detail: Some(RequestError {
                kind: "连接被拒绝".to_string(),
                code: "ECONNREFUSED".to_string(),
                message: "tcp connect error: Connection refused (os error 61)".to_string(),
                detail: "error sending request for url (http://127.0.0.1:8647/api/orders?channel=web&sign=9f2c41)\n\
                         error trying to connect: tcp connect error: Connection refused (os error 61)\n\
                         tcp connect error: Connection refused (os error 61)\n\
                         Connection refused (os error 61)"
                    .to_string(),
                hint: "目标地址和端口没有服务在监听。确认服务已经启动，并检查地址、端口和当前环境的前置 URL。"
                    .to_string(),
                phase: "发送请求".to_string(),
                elapsed_ms: 14,
            }),
        },
    );

    // Every demo interface is Mock-addressable; ones without a saved body
    // return generated sample data.
    for api in &mut ws.apis {
        api.mock_enabled = true;
    }

    // Give the team/project layer something to show: the seeded project
    // plus two more projects and a second team. They stay inactive, so the
    // first screen is still the complete example project.
    ws.migrate();
    let design_team = ws.active_team;
    ws.create_project(design_team, "开放平台", "面向合作伙伴的开放接口与授权。");
    ws.create_project(design_team, "移动端 BFF", "App 首页与账号相关的聚合接口。");
    let growth_team = ws.create_team("增长团队", "活动、会员与数据看板。");
    ws.create_project(growth_team, "会员中心", "积分、等级与权益。");
    ws
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_roundtrips_through_json() {
        let ws = demo_workspace();
        let text = serde_json::to_string(&ws).unwrap();
        let back: Workspace = serde_json::from_str(&text).unwrap();
        assert_eq!(back.apis.len(), ws.apis.len());
        assert_eq!(back.suites.len(), ws.suites.len());
        assert_eq!(back.environments.len(), ws.environments.len());
    }

    #[test]
    fn demo_is_consistent() {
        let ws = demo_workspace();
        assert!(ws.apis.len() >= 7);
        assert!(ws.suites.len() == 2);
        for api in &ws.apis {
            assert!(ws.folder(api.folder).is_some(), "folder must exist");
            assert!(!api.tests.is_empty() || api.kind == ApiKind::WebSocket);
        }
        assert!(ws.runs.iter().any(|r| r.status == RunStatus::Failed));
    }
}
