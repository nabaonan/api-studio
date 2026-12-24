//! The application: a native API workspace built with Native Shell.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use nsh_base::{button, editor, resize_handle, theme, tooltip, HandleEdge, ResizeHandleState};
use nsh_core::element::input;
use nsh_core::prelude::*;

use crate::mock;
use crate::model::*;
use crate::seed;
use crate::theme::{self, ThemePrefs};
use crate::ui::{self, icons};
use crate::ws::{WsSession, WsStatus};

// ---------------------------------------------------------------------------
// Navigation and UI state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabId {
    Welcome,
    /// The project workspace itself, used when a project has no interface to
    /// select. It keeps the module tree and the "new interface" actions
    /// reachable instead of falling back to the team home.
    Project,
    Api(Id),
    DataModel(Id),
    Component(Id),
    Suite(Id),
    History,
    Mock,
    Env,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rail {
    Apis,
    Tests,
    History,
    Mock,
    Env,
}

/// Which tree row a right-click menu belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TreeMenuTarget {
    Module(Id),
    Folder(Id),
    Api(Id),
    DataModel(Id),
    Component(Id),
    /// The "other interface types" replacement menu for a folder.
    OtherTypes(Id),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditorTab {
    Params,
    Body,
    Headers,
    Cookies,
    Auth,
    Tests,
    Response,
}

/// The request parts of a saved test case, in the order the case drawer shows
/// them: Params / Body / Headers / Cookies / Auth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaseTab {
    Params,
    Body,
    Headers,
    Cookies,
    Auth,
}

/// Where a type drop-down writes: a request parameter/body row or a response
/// structure field. The path walks nested array elements / object fields.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowArea {
    Params,
    Body,
    Cookies,
}

#[derive(Clone, Debug, PartialEq)]
pub enum KindMenu {
    Row {
        api: Id,
        area: RowArea,
        path: Vec<usize>,
        x: f32,
        y: f32,
    },
    Response {
        api: Id,
        response: usize,
        path: Vec<usize>,
        x: f32,
        y: f32,
    },
}

/// The five views every interface has in Apifox, shown on its own page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ApiMode {
    Docs,
    Edit,
    Run,
    Messages,
    Cases,
    Mock,
}

impl ApiMode {
    pub fn label(self) -> &'static str {
        match self {
            ApiMode::Docs => "文档",
            ApiMode::Edit => "编辑",
            ApiMode::Run => "调试",
            ApiMode::Messages => "消息",
            ApiMode::Cases => "测试用例",
            ApiMode::Mock => "Mock",
        }
    }

    pub fn icon(self) -> nsh_icon::Icon {
        match self {
            ApiMode::Docs => icons::File,
            ApiMode::Edit => icons::Sliders,
            ApiMode::Run => icons::Play,
            ApiMode::Messages => icons::Send,
            ApiMode::Cases => icons::Check,
            ApiMode::Mock => icons::Database,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResponseTab {
    Body,
    Headers,
    /// The request that was actually sent: method, address and every header,
    /// so 全局参数 are visible instead of only promised.
    Request,
    Tests,
}

/// The sections of one request history record. 请求历史 used to show only the
/// address and the response body, so a failed send and its parameters were
/// invisible; these tabs give the request the same detail as the 调试 page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HistoryTab {
    Params,
    Headers,
    Body,
    Response,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Dialog {
    None,
    Import,
    Environments,
    RenameEnv {
        id: Id,
        back: bool,
    },
    DeleteEnv {
        id: Id,
        back: bool,
    },
    NewApi(Id),
    NewFolder {
        module: Id,
        parent: Option<Id>,
    },
    NewModule,
    NewTeam,
    NewProject(Id),
    EditProject(Id),
    DeleteProject(Id),
    EditTeam(Id),
    DeleteTeam(Id),
    NewModel(Id),
    NewComponent(Id),
    RenameModule(Id),
    DeleteModule(Id),
    DeleteModel(Id),
    DeleteComponent(Id),
    RenameFolder(Id),
    RenameApi(Id),
    MoveApi(Id),
    DeleteApi(Id),
    DeleteFolder(Id),
    DeleteSuite(Id),
    NewSuite,
    Code(Id),
    /// The 添加/修改示例 dialog of a response: which interface, which
    /// declared status, and which example (None creates a new one).
    ResponseExample {
        api: Id,
        response: usize,
        example: Option<usize>,
    },
    /// The confirmation shown before removing one example (the original's
    /// trash button is a Popconfirm, `75562.4355bffa.async.js` at 63,900).
    DeleteExample {
        api: Id,
        response: usize,
        example: usize,
    },
    Settings,
    About,
}

/// Which pane the 设置 window shows: the appearance controls, the general
/// workspace facts, or the about text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsTab {
    Appearance,
    General,
    About,
}

/// The form values of the 添加/修改示例 dialog. Kept on the context so a
/// redraw (auto-generate, showing the description) never drops what the
/// person has typed.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ExampleDraft {
    pub name: String,
    pub body: String,
    pub description: String,
    pub oas_key: String,
    pub oas_extensions: String,
    pub show_description: bool,
    pub show_extensions: bool,
}

/// Which pane the 环境管理 dialog shows on the left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnvTab {
    GlobalVars,
    GlobalParams,
    Environment,
}

/// The edit field a variable is being inserted into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VarField {
    Param(usize),
    Header(usize),
    Cookie(usize),
    Body,
    /// Fields of a saved 测试用例, so a case can reference variables too.
    CaseUrl(Id),
    CaseParam(Id, usize),
    CaseHeader(Id, usize),
    CaseCookie(Id, usize),
    CaseBody(Id),
    CaseBodyRow(Id, usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VarPick {
    pub api: Id,
    pub field: VarField,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// One parsed interface waiting in the import preview. `folder` indexes the
/// preview's flat folder list until it is applied to the workspace.
#[derive(Clone)]
pub struct ImportCandidate {
    pub api: ApiDef,
    pub folder: u64,
    pub selected: bool,
}

/// The state of the "导入预览 & 配置" step: parsed interfaces, which ones
/// are ticked, and where they should go.
#[derive(Clone)]
pub struct ImportPreview {
    pub source_name: String,
    pub source_title: String,
    pub candidates: Vec<ImportCandidate>,
    pub folder_names: Vec<String>,
    /// Parsed data models and components travel with the import and are
    /// created in the same target module.
    pub models: Vec<DataModel>,
    pub components: Vec<ComponentDef>,
    pub variables: Vec<(String, String)>,
    /// When the file is an environment export, the environment to create or
    /// update. The preview then shows variables instead of interfaces.
    pub environment: Option<crate::importer::ImportedEnvironment>,
    pub warnings: Vec<String>,
    pub search: String,
    pub create_new_module: bool,
    pub new_module_name: String,
    pub target_module: Id,
    pub target_folder: Option<Id>,
}

impl ImportPreview {
    pub fn selected_count(&self) -> usize {
        self.candidates.iter().filter(|c| c.selected).count()
    }
    pub fn all_selected(&self) -> bool {
        !self.candidates.is_empty() && self.candidates.iter().all(|c| c.selected)
    }
    pub fn toggle_all(&mut self) {
        let select = !self.all_selected();
        for candidate in &mut self.candidates {
            candidate.selected = select;
        }
    }
    pub fn folder_selected(&self, folder: u64) -> (usize, usize) {
        let rows: Vec<&ImportCandidate> = self
            .candidates
            .iter()
            .filter(|c| c.folder == folder)
            .collect();
        (rows.iter().filter(|c| c.selected).count(), rows.len())
    }
    /// Flip one row's tick. The import preview's checkbox rows call this, so
    /// the same code is testable without a window.
    pub fn toggle_candidate(&mut self, index: usize) {
        if let Some(candidate) = self.candidates.get_mut(index) {
            candidate.selected = !candidate.selected;
        }
    }
    pub fn toggle_folder(&mut self, folder: u64) {
        let select = {
            let (chosen, total) = self.folder_selected(folder);
            chosen < total
        };
        for candidate in &mut self.candidates {
            if candidate.folder == folder {
                candidate.selected = select;
            }
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub at: u64,
}

/// One request that has started but has not reported back. Several may run
/// at once: pressing 发送 again no longer has to wait for the previous one.
#[derive(Clone, Copy)]
pub struct InFlight {
    pub token: u64,
    pub api: Id,
    pub started: Instant,
    /// A request can be abandoned by its task; past this point the UI stops
    /// waiting for it and lets the person send again.
    pub limit: Duration,
}

pub struct State {
    pub ws: Workspace,
    pub tabs: Vec<TabId>,
    /// Tabs the person pinned: close-others and close-all keep them.
    pub pinned_tabs: Vec<TabId>,
    pub active: TabId,
    pub rail: Rail,
    pub editor_tab: EditorTab,
    pub api_mode: ApiMode,
    pub selected_case: Option<Id>,
    /// The category filter on the 测试用例 tab: 全部 or one of CASE_GROUPS.
    pub case_group: String,
    /// The left pane of the 环境管理 dialog.
    pub env_tab: EnvTab,
    /// The location tab selected in 全局参数: Header / Cookie / Query / Body.
    pub global_param_kind: String,
    pub response_tab: ResponseTab,
    pub search: String,
    pub dialog: Dialog,
    pub import_text: String,
    pub import_file: String,
    pub import_status: Option<(String, bool)>,
    /// A system file panel is already open. It is only a short double-click
    /// guard: a panel that never answers must not stop later import attempts.
    pub picking_file: bool,
    /// When the current panel request started, for the short guard above.
    pub picking_since: Option<Instant>,
    pub inflight: Vec<InFlight>,
    pub request_seq: u64,
    /// The newest request per interface. An older response still arriving
    /// must not overwrite the one that replaced it.
    pub latest_request: HashMap<Id, u64>,
    pub running: Option<Id>,
    pub mock: Option<mock::MockServer>,
    pub mock_port: String,
    pub mock_manual_stop: bool,
    pub env_selected: Option<Id>,
    /// The team selected on the project home. It can differ from the team of
    /// the active project while browsing.
    pub browse_team: Id,
    pub dirty: bool,
    pub last_saved: String,
    pub selected_history: Option<Id>,
    /// The open section of the selected history record.
    pub history_tab: HistoryTab,
    pub selected_suite: Option<Id>,
    pub sidebar_open: bool,
    pub screenshot_mode: bool,
    pub import_module: Id,
    pub import_folder: Option<Id>,
    /// Which import format the tabs at the top of the dialog show.
    pub import_kind: String,
    /// The parsed file and its selections while the import preview is open.
    pub import_preview: Option<ImportPreview>,
    /// The group selected in the "new component" dialog.
    pub dialog_group: String,
    /// Live WebSocket connections, one per interface, kept out of the saved
    /// workspace because a socket cannot be serialized.
    pub ws_sessions: Vec<WsSession>,
    /// The text being typed into the WebSocket composer.
    pub ws_draft: String,
    /// The update download running in the background, if any. Not saved: a
    /// fresh launch starts with no transfer.
    pub update_job: Option<crate::update::Download>,
}

fn workspace_path() -> Option<std::path::PathBuf> {
    // A development convenience: point the app at a copy of a workspace to
    // check migrations without touching the real one.
    if let Some(path) = std::env::var_os("RUSTAPI_WORKSPACE") {
        return Some(std::path::PathBuf::from(path));
    }
    data_dir().map(|dir| dir.join("workspace.json"))
}

/// Show a project that is already open without throwing away the person's
/// tabs. The tab that was active may be the home page (the person pressed the
/// project card there), so make sure an interface is selected. Returns the
/// interface to open, if the project has one.
fn resume_active_project(
    ws: &Workspace,
    tabs: &mut Vec<TabId>,
    active: &mut TabId,
    api_mode: &mut ApiMode,
) -> Option<Id> {
    let Some(first) = ws.apis.first().map(|a| a.id) else {
        // An empty project is still a project: enter its workspace so the
        // person can create the first interface instead of being sent back
        // to the team home.
        if !tabs.contains(&TabId::Project) {
            tabs.push(TabId::Project);
        }
        *active = TabId::Project;
        *api_mode = ApiMode::Docs;
        return None;
    };
    // Keep the interface already on screen when it still belongs to this
    // project; otherwise open the project's first interface.
    let showing = match *active {
        TabId::Api(id) if ws.api(id).is_some() => Some(id),
        _ => None,
    };
    let target = showing.unwrap_or(first);
    if !tabs.contains(&TabId::Api(target)) {
        tabs.push(TabId::Api(target));
    }
    if showing.is_none() {
        *active = TabId::Api(target);
    }
    let websocket = ws
        .api(target)
        .map(|a| a.kind == ApiKind::WebSocket)
        .unwrap_or(false);
    *api_mode = if websocket {
        ApiMode::Messages
    } else if showing.is_some() {
        *api_mode
    } else {
        ApiMode::Docs
    };
    Some(target)
}

impl State {
    pub fn load() -> Self {
        let screenshot_mode =
            std::env::args().any(|arg| arg == "--screenshot" || arg.starts_with("--screenshot="));
        let path = workspace_path();
        let forced_workspace = std::env::var_os("RUSTAPI_WORKSPACE").is_some();
        let mut ws = if screenshot_mode && !forced_workspace {
            seed::demo_workspace()
        } else {
            path.as_ref()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|text| serde_json::from_str::<Workspace>(&text).ok())
                // A first launch starts empty; a saved workspace is never
                // replaced just because it has no interfaces left.
                .unwrap_or_else(seed::blank_workspace)
        };
        // Workspace format 2 makes every interface Mock-addressable by default,
        // matching the person's expectation that the Mock link just works.
        if ws.version < 2 {
            for api in &mut ws.apis {
                api.mock_enabled = true;
            }
            ws.version = 2;
        }
        let first = ws.apis.first().map(|a| a.id);
        // A project that is already open (even with no interfaces left) opens
        // its workspace; only a workspace with no active project lands on the
        // team home.
        let active = first.map(TabId::Api).unwrap_or(if ws.active_project != 0 {
            TabId::Project
        } else {
            TabId::Welcome
        });
        let mut tabs = Vec::new();
        if active == TabId::Project {
            tabs.push(TabId::Project);
        }
        for api in ws.apis.iter().take(3) {
            tabs.push(TabId::Api(api.id));
        }
        let env_selected = ws
            .active_env
            .or_else(|| ws.environments.first().map(|e| e.id));
        let suite = ws.suites.first().map(|s| s.id);
        let mut state = Self {
            ws,
            tabs,
            pinned_tabs: Vec::new(),
            active,
            rail: Rail::Apis,
            editor_tab: EditorTab::Params,
            api_mode: ApiMode::Docs,
            selected_case: None,
            case_group: "全部".to_string(),
            env_tab: EnvTab::GlobalVars,
            global_param_kind: "Header".to_string(),
            response_tab: ResponseTab::Body,
            search: String::new(),
            dialog: Dialog::None,
            import_text: String::new(),
            import_file: String::new(),
            import_status: None,
            picking_file: false,
            picking_since: None,
            inflight: Vec::new(),
            request_seq: 0,
            latest_request: HashMap::new(),
            running: None,
            mock: None,
            mock_port: std::env::var("RUSTAPI_MOCK_PORT")
                .unwrap_or_else(|_| mock::DEFAULT_PORT.to_string()),
            mock_manual_stop: false,
            env_selected,
            browse_team: 0,
            dirty: false,
            last_saved: String::new(),
            selected_history: None,
            history_tab: HistoryTab::Params,
            selected_suite: suite,
            sidebar_open: false,
            screenshot_mode,
            import_module: 0,
            import_folder: None,
            import_kind: "OpenAPI/Swagger".to_string(),
            import_preview: None,
            dialog_group: "响应组件".to_string(),
            ws_sessions: Vec::new(),
            ws_draft: String::new(),
            update_job: None,
        };
        state.migrate();
        state.browse_team = state.ws.active_team;
        state.ws.adopt_common_prefix();
        state.apply_preview();
        state.start_mock();
        state
    }

    /// Start the local Mock service if it is not running. The preferred port
    /// is used when free; otherwise any free port keeps the feature working.
    pub fn start_mock(&mut self) {
        if self.mock.is_some() || self.mock_manual_stop {
            return;
        }
        let routes = mock::routes_from_workspace(&self.ws);
        let preferred = self
            .mock_port
            .trim()
            .parse::<u16>()
            .unwrap_or(mock::DEFAULT_PORT);
        match mock::MockServer::start_with_fallback(preferred, routes) {
            Ok(server) => {
                self.mock_port = server.port.to_string();
                self.mock = Some(server);
            }
            Err(_) => {
                // Leave it stopped; the periodic sync in the shell retries.
            }
        }
    }

    /// Push edited Mock bodies, status codes and routes to the running server.
    pub fn sync_mock(&mut self) {
        let routes = mock::routes_from_workspace(&self.ws);
        if let Some(server) = &self.mock {
            server.update_routes(routes);
        }
    }

    /// The address of an interface's mock endpoint.
    pub fn mock_url(&self, api: &ApiDef) -> String {
        let port = self
            .mock_port
            .trim()
            .parse::<u16>()
            .unwrap_or(mock::DEFAULT_PORT);
        let conflict = mock::path_conflict(&self.ws.apis, api).then_some(api.id);
        mock::mock_url_with_conflict(port, api, &self.ws.api_mock_id(api), conflict)
    }

    pub fn ws_session(&self, api_id: Id) -> Option<&WsSession> {
        self.ws_sessions.iter().find(|s| s.api_id == api_id)
    }

    pub fn ws_session_mut(&mut self, api_id: Id) -> Option<&mut WsSession> {
        self.ws_sessions.iter_mut().find(|s| s.api_id == api_id)
    }

    /// Drain every live WebSocket. Returns true if any of them changed.
    pub fn poll_ws(&mut self) -> bool {
        let mut changed = false;
        for session in &mut self.ws_sessions {
            if session.poll() {
                changed = true;
            }
        }
        changed
    }

    /// Bring an older workspace up to the module/directory format and make
    /// sure the import dialog has a sensible destination.
    pub fn migrate(&mut self) {
        self.ws.migrate();
        if self.import_module == 0 {
            self.import_module = self.ws.modules.first().map(|m| m.id).unwrap_or(0);
        }
    }

    /// Build the import preview for a parsed document and remember it.
    fn set_import_preview(
        &mut self,
        outcome: crate::importer::ImportOutcome,
        file_name: String,
        destination: Option<(Id, Option<Id>)>,
    ) {
        self.import_preview = Some(build_import_preview(
            &mut self.ws,
            outcome,
            file_name,
            destination,
        ));
        self.import_status = None;
        self.dialog = Dialog::Import;
    }

    /// A development-only way to open a screen for a screenshot:
    /// `RUSTAPI_PREVIEW=import|env|code|mock|suite|history|welcome|envswitched`.
    fn apply_preview(&mut self) {
        let Ok(preview) = std::env::var("RUSTAPI_PREVIEW") else {
            return;
        };
        match preview.as_str() {
            "welcome" => {
                self.active = TabId::Welcome;
            }
            "import" => {
                self.dialog = Dialog::Import;
            }
            "importpreview" => {
                if let Ok(path) = std::env::var("RUSTAPI_IMPORT_FILE") {
                    let file_name = std::path::Path::new(&path)
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.clone());
                    match crate::importer::import_file(&path) {
                        Ok(outcome) => {
                            self.set_import_preview(outcome, file_name, None);
                        }
                        Err(error) => {
                            self.import_status = Some((error, false));
                            self.dialog = Dialog::Import;
                        }
                    }
                } else {
                    self.dialog = Dialog::Import;
                }
            }
            "modelpage" => {
                if let Some(id) = self.ws.data_models.first().map(|m| m.id) {
                    self.active = TabId::DataModel(id);
                    self.tabs = vec![TabId::DataModel(id)];
                }
            }
            "componentpage" => {
                if let Some(id) = self.ws.components.first().map(|c| c.id) {
                    self.active = TabId::Component(id);
                    self.tabs = vec![TabId::Component(id)];
                }
            }
            "env" => {
                self.dialog = Dialog::Environments;
                self.env_tab = EnvTab::Environment;
            }
            "envctx" => {
                self.dialog = Dialog::Environments;
                self.env_tab = EnvTab::Environment;
            }
            "envrename" => {
                if let Some(id) = self.ws.environments.first().map(|e| e.id) {
                    self.env_selected = Some(id);
                    self.dialog = Dialog::RenameEnv { id, back: false };
                }
            }
            "envglobals" => {
                self.dialog = Dialog::Environments;
                self.env_tab = EnvTab::GlobalVars;
            }
            "envparams" => {
                self.dialog = Dialog::Environments;
                self.env_tab = EnvTab::GlobalParams;
            }
            "varpick" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Edit;
                }
            }
            "params" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Edit;
                    self.editor_tab = EditorTab::Params;
                }
            }
            "code" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.dialog = Dialog::Code(id);
                }
            }
            "body" => {
                if let Some(api) = self.ws.apis.iter().find(|a| a.body_mode != BodyMode::None) {
                    let id = api.id;
                    if let Some(api) = self.ws.api_mut(id) {
                        api.body_mode = BodyMode::Multipart;
                        api.body_rows = vec![
                            KvRow::new("name", "Ada", "姓名"),
                            KvRow::new("avatar", "", "头像文件"),
                        ];
                        if let Some(row) = api.body_rows.get_mut(1) {
                            row.kind = "file".to_string();
                        }
                    }
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.editor_tab = EditorTab::Body;
                    self.api_mode = ApiMode::Edit;
                }
            }
            "cookies" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    if let Some(api) = self.ws.api_mut(id) {
                        if api.cookies.iter().all(|row| row.key.trim().is_empty()) {
                            api.cookies = vec![
                                KvRow::new("session", "abc123", "登录会话"),
                                KvRow::new("theme", "dark", "界面偏好"),
                            ];
                        }
                    }
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.editor_tab = EditorTab::Cookies;
                    self.api_mode = ApiMode::Edit;
                }
            }
            "componentsfolded" | "componentsopen" => {
                // A screenshot state for the 组件库 tree: fold the other
                // sections so the groups fit, and (for `componentsfolded`)
                // leave the groups themselves folded.
                let with_components = self
                    .ws
                    .modules
                    .iter()
                    .find(|m| self.ws.components.iter().any(|c| c.module == m.id))
                    .map(|m| m.id);
                if let Some(open) = with_components {
                    for module in &mut self.ws.modules {
                        module.expanded = module.id == open;
                        module.show_apis = false;
                        module.show_models = false;
                        module.show_components = module.id == open;
                    }
                }
            }
            "jsonbody" => {
                if let Some(api) = self
                    .ws
                    .apis
                    .iter()
                    .find(|a| a.body_mode == BodyMode::Json)
                    .or_else(|| self.ws.apis.first())
                {
                    let id = api.id;
                    if let Some(api) = self.ws.api_mut(id) {
                        api.body_mode = BodyMode::Json;
                        if api.body.trim().is_empty() {
                            api.body = "{\n  \"input\": \"只回复OK两个字，不要调用任何工具\",\n  \"session_id\": \"sess.demoQ01abc\",\n  \"model\": \"demo-1lm\",\n  \"stream\": false,\n  \"reasoning_effort\": \"none\",\n  \"title\": \"demo-chat\"\n}".to_string();
                        }
                    }
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.editor_tab = EditorTab::Body;
                    self.api_mode = ApiMode::Edit;
                }
            }
            "bodyexamples" => {
                // Screenshot state: the request-body 示例 tabs of the
                // rename endpoint, with all three OpenAPI examples.
                if let Some(api) = self
                    .ws
                    .apis
                    .iter()
                    .find(|a| a.body_mode == BodyMode::Json)
                    .or_else(|| self.ws.apis.first())
                {
                    let id = api.id;
                    if let Some(api) = self.ws.api_mut(id) {
                        api.name = "Rename file or folder in draft".to_string();
                        api.body_mode = BodyMode::Json;
                        api.body_examples = vec![
                            {
                                let mut example = ResponseExample::new(
                                    "重命名文件",
                                    "{\n  \"from\": \"refs/notes.md\",\n  \"to\": \"refs/notes-renamed.md\"\n}",
                                );
                                example.oas_key = "22_rename_file".to_string();
                                example
                            },
                            {
                                let mut example = ResponseExample::new(
                                    "重命名文件夹",
                                    "{\n  \"from\": \"refs\",\n  \"to\": \"docs\"\n}",
                                );
                                example.oas_key = "23_rename_dir".to_string();
                                example
                            },
                            {
                                let mut example = ResponseExample::new(
                                    "禁止重命名 SKILL.md",
                                    "{\n  \"from\": \"SKILL.md\",\n  \"to\": \"SKILL.bak.md\"\n}",
                                );
                                example.oas_key = "24_rename_skill_md_400".to_string();
                                example
                            },
                        ];
                        api.selected_body_example = 0;
                        api.body = api.body_examples[0].body.clone();
                    }
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.editor_tab = EditorTab::Body;
                    self.api_mode = ApiMode::Edit;
                }
            }
            "bodytypes" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    if let Some(api) = self.ws.api_mut(id) {
                        api.body_mode = BodyMode::Multipart;
                        let mut array = KvRow::new("tags", "", "标签数组");
                        array.kind = "array".to_string();
                        array.children =
                            vec![KvRow::new("", "alpha", ""), KvRow::new("", "beta", "")];
                        let mut object = KvRow::new("meta", "", "扩展字段");
                        object.kind = "object".to_string();
                        let mut file_field = KvRow::new("attachment", "", "附件");
                        file_field.kind = "file".to_string();
                        object.children = vec![KvRow::new("note", "hello", "备注"), file_field];
                        api.body_rows = vec![array, object];
                    }
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.editor_tab = EditorTab::Body;
                    self.api_mode = ApiMode::Edit;
                }
            }
            "tests" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.editor_tab = EditorTab::Tests;
                    self.api_mode = ApiMode::Run;
                }
            }
            "doc" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Docs;
                }
            }
            "doc401" => {
                // Screenshot state: the first interface's 401 status open.
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Docs;
                    if let Some(api) = self.ws.api_mut(id) {
                        api.selected_response = api
                            .responses
                            .iter()
                            .position(|response| response.status == 401)
                            .unwrap_or(0);
                    }
                }
            }
            "edit" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Edit;
                }
            }
            "run" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Run;
                }
            }
            "responseresize" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Run;
                }
                // Screenshot the divider mid-drag, taller than the default.
                self.ws.ui_response_height = 420.0;
            }
            "response" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Edit;
                    self.editor_tab = EditorTab::Response;
                }
            }
            "assertmenu" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Run;
                    self.editor_tab = EditorTab::Tests;
                }
            }
            "cases" | "casedrawer" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Cases;
                    self.selected_case =
                        self.ws.api(id).and_then(|a| a.cases.first()).map(|c| c.id);
                }
            }
            "apimock" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Mock;
                }
            }
            "expectsaved" => {
                if let Some(id) = self.ws.apis.first().map(|a| a.id) {
                    let expectation_id = self.ws.alloc_id();
                    if let Some(api) = self.ws.api_mut(id) {
                        api.mock_expectations.push(MockExpectation {
                            id: expectation_id,
                            name: "limit 等于 10".to_string(),
                            conditions: vec![MockCondition {
                                location: "Query".to_string(),
                                key: "limit".to_string(),
                                comparator: "等于".to_string(),
                                value: "10".to_string(),
                            }],
                            status: 202,
                            body: "{\"page\":1,\"tier\":\"ten\"}".to_string(),
                            headers: vec![KvRow::new("X-Expectation", "limit-10", "")],
                            enabled: true,
                        });
                    }
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Mock;
                }
            }
            "settings" | "settingsgeneral" | "settingsabout" => {
                self.dialog = Dialog::Settings;
            }
            "newmodule" => {
                self.dialog = Dialog::NewModule;
            }
            "newfolder" => {
                let module = self.ws.modules.first().map(|m| m.id).unwrap_or(0);
                let parent = self
                    .ws
                    .folders
                    .iter()
                    .find(|f| f.parent.is_some())
                    .map(|f| f.id)
                    .or_else(|| self.ws.folders.first().map(|f| f.id));
                self.dialog = Dialog::NewFolder { module, parent };
            }
            "ws" => {
                if let Some(api) = self.ws.apis.iter().find(|a| a.kind == ApiKind::WebSocket) {
                    let id = api.id;
                    self.active = TabId::Api(id);
                    self.tabs = vec![TabId::Api(id)];
                    self.api_mode = ApiMode::Messages;
                }
            }
            "envpage" => {
                self.active = TabId::Env;
                self.rail = Rail::Env;
                self.env_selected = self.ws.environments.first().map(|e| e.id);
            }
            "mock" => {
                self.active = TabId::Mock;
                self.rail = Rail::Mock;
            }
            "suite" => {
                if let Some(id) = self.ws.suites.first().map(|s| s.id) {
                    self.active = TabId::Suite(id);
                    self.tabs = vec![TabId::Suite(id)];
                    self.rail = Rail::Tests;
                    self.selected_suite = Some(id);
                }
            }
            "history" => {
                self.active = TabId::History;
                self.rail = Rail::History;
                self.selected_history = self.ws.history.first().map(|h| h.id);
                // A failed record opens on 错误详情, a successful one on Body
                // when it sent one (the original's tab rule), else 请求参数.
                self.history_tab = match self.ws.history.first() {
                    Some(entry) => history_initial_tab(entry),
                    None => HistoryTab::Params,
                };
                // A development hook, like RUSTAPI_PREVIEW: open one history
                // section so screenshots can check each tab.
                if let Ok(tab) = std::env::var("RUSTAPI_HISTORY_TAB") {
                    self.history_tab = match tab.as_str() {
                        "headers" => HistoryTab::Headers,
                        "body" => HistoryTab::Body,
                        "response" => HistoryTab::Response,
                        _ => HistoryTab::Params,
                    };
                }
                // RUSTAPI_HISTORY_INDEX picks another record for screenshots.
                if let Some(index) = std::env::var("RUSTAPI_HISTORY_INDEX")
                    .ok()
                    .and_then(|value| value.parse::<usize>().ok())
                {
                    if let Some(entry) = self.ws.history.get(index) {
                        self.selected_history = Some(entry.id);
                        if std::env::var("RUSTAPI_HISTORY_TAB").is_err() {
                            self.history_tab = history_initial_tab(entry);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub fn save(&mut self) {
        if self.screenshot_mode {
            self.dirty = false;
            return;
        }
        let Some(path) = workspace_path() else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        self.ws.capture_active_project();
        if let Ok(json) = serde_json::to_string_pretty(&self.ws) {
            if std::fs::write(&path, json).is_ok() {
                self.dirty = false;
                self.last_saved = now_label();
            }
        }
    }

    pub fn touch(&mut self) {
        self.dirty = true;
    }

    /// Switch to a project and reset the transient workspace UI (open tabs,
    /// selected suite, environment) to that project's own state. Returns the
    /// interface to open, if the project has one.
    pub fn activate_project(&mut self, id: Id) -> Option<Id> {
        if id == self.ws.active_project {
            // The person is coming back to the project they were already in
            // (usually by pressing its card on the home page). Nothing needs
            // switching, but the home tab must give way to an interface:
            // otherwise the card looks like it ignores the press.
            self.browse_team = self.ws.active_team;
            self.rail = Rail::Apis;
            let first = resume_active_project(
                &self.ws,
                &mut self.tabs,
                &mut self.active,
                &mut self.api_mode,
            );
            self.dirty = true;
            return first;
        }
        if !self.ws.switch_project(id) {
            return None;
        }
        self.browse_team = self.ws.active_team;
        self.tabs.clear();
        self.pinned_tabs.clear();
        self.env_selected = self.ws.active_environment().map(|e| e.id);
        self.selected_suite = self.ws.suites.first().map(|x| x.id);
        self.selected_history = self.ws.history.first().map(|h| h.id);
        self.selected_case = None;
        self.import_module = self.ws.modules.first().map(|m| m.id).unwrap_or(0);
        self.import_folder = None;
        self.import_preview = None;
        self.import_status = None;
        self.ws_sessions.clear();
        self.rail = Rail::Apis;
        self.editor_tab = EditorTab::Params;
        self.response_tab = ResponseTab::Body;
        let first = self.ws.apis.first().map(|a| a.id);
        if let Some(api) = first {
            self.tabs.push(TabId::Api(api));
            self.active = TabId::Api(api);
            self.api_mode = if self
                .ws
                .api(api)
                .map(|a| a.kind == ApiKind::WebSocket)
                .unwrap_or(false)
            {
                ApiMode::Messages
            } else {
                ApiMode::Docs
            };
        } else {
            // Keep the project open even with no interfaces: its tree and
            // "new interface" entry stay usable.
            if !self.tabs.contains(&TabId::Project) {
                self.tabs.push(TabId::Project);
            }
            self.active = TabId::Project;
            self.api_mode = ApiMode::Docs;
        }
        self.dirty = true;
        first
    }

    /// Open the team/project home, optionally selecting a team.
    pub fn show_home(&mut self, team: Option<Id>) {
        if let Some(team) = team {
            if self.ws.teams.iter().any(|t| t.id == team) {
                self.browse_team = team;
            }
        }
        if !self.ws.teams.iter().any(|t| t.id == self.browse_team) {
            self.browse_team = self.ws.active_team;
        }
        self.active = TabId::Welcome;
        self.rail = Rail::Apis;
        self.tabs.retain(|t| *t != TabId::Welcome);
        self.tabs.insert(0, TabId::Welcome);
    }

    /// Start a request and return its token. The request's own timeout plus a
    /// grace period is how long the UI waits before clearing a task that was
    /// cancelled before it could report back.
    pub fn begin_request(&mut self, api: Id, timeout_ms: u64) -> u64 {
        self.request_seq = self.request_seq.wrapping_add(1);
        let token = self.request_seq;
        self.latest_request.insert(api, token);
        self.inflight.push(InFlight {
            token,
            api,
            started: Instant::now(),
            limit: Duration::from_millis(timeout_ms.max(1_000) + 8_000),
        });
        token
    }

    /// A task reports back: stop waiting, and say whether it is still the
    /// newest request for that interface.
    pub fn end_request(&mut self, token: u64) -> bool {
        let api = self
            .inflight
            .iter()
            .find(|request| request.token == token)
            .map(|request| request.api);
        self.inflight.retain(|request| request.token != token);
        api.map(|api| self.latest_request.get(&api).copied() == Some(token))
            .unwrap_or(false)
    }

    /// Clear requests whose task never reported (cancelled, or stuck in the
    /// platform's task pool). Returns whether anything changed.
    pub fn expire_requests(&mut self) -> bool {
        let now = Instant::now();
        let mut expired = Vec::new();
        self.inflight.retain(|request| {
            let alive = now.duration_since(request.started) <= request.limit;
            if !alive {
                expired.push(request.api);
            }
            alive
        });
        for api in &expired {
            if let Some(interface) = self.ws.api_mut(*api) {
                interface.last_error = Some("请求超时，已结束等待，可以重新发送".to_string());
            }
        }
        if !expired.is_empty() {
            self.touch();
        }
        !expired.is_empty()
    }

    pub fn is_sending(&self, api: Id) -> bool {
        self.inflight.iter().any(|request| request.api == api)
    }

    /// Close every tab except `keep` and the pinned ones.
    pub fn close_other_tabs(&mut self, keep: TabId) {
        self.tabs
            .retain(|tab| *tab == keep || self.pinned_tabs.contains(tab));
        if !self.tabs.contains(&keep) {
            self.tabs.push(keep);
        }
        self.active = keep;
    }

    /// Close every tab that is not pinned.
    pub fn close_all_tabs(&mut self) {
        self.tabs.retain(|tab| self.pinned_tabs.contains(tab));
        self.active = self.tabs.first().copied().unwrap_or(TabId::Welcome);
    }

    /// Pin or unpin a tab. Returns whether it is pinned now.
    pub fn toggle_pin_tab(&mut self, tab: TabId) -> bool {
        if let Some(index) = self.pinned_tabs.iter().position(|t| *t == tab) {
            self.pinned_tabs.remove(index);
            false
        } else {
            self.pinned_tabs.push(tab);
            true
        }
    }
}

// ---------------------------------------------------------------------------
// Context shared by the screens
// ---------------------------------------------------------------------------

/// The editable form behind the 新建期望 / 编辑期望 drawer.
#[derive(Clone, PartialEq)]
pub struct ExpectDraft {
    pub api: Id,
    pub editing: Option<Id>,
    pub name: String,
    pub conditions: Vec<MockCondition>,
    /// 0 = Body, 1 = Headers, 2 = 更多设置.
    pub tab: u8,
    pub status: String,
    pub body: String,
    pub headers: Vec<KvRow>,
    pub enabled: bool,
}

impl ExpectDraft {
    fn new(api: Id, condition: MockCondition) -> Self {
        Self {
            api,
            editing: None,
            name: String::new(),
            conditions: vec![condition],
            tab: 0,
            status: "200".to_string(),
            body: String::new(),
            headers: Vec::new(),
            enabled: true,
        }
    }

    fn from_expectation(api: Id, expectation: &MockExpectation) -> Self {
        Self {
            api,
            editing: Some(expectation.id),
            name: expectation.name.clone(),
            conditions: if expectation.conditions.is_empty() {
                vec![MockCondition::empty()]
            } else {
                expectation.conditions.clone()
            },
            tab: 0,
            status: expectation.status.to_string(),
            body: expectation.body.clone(),
            headers: if expectation.headers.is_empty() {
                vec![KvRow::new("Content-Type", "application/json", "")]
            } else {
                expectation.headers.clone()
            },
            enabled: expectation.enabled,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Ctx {
    pub state: Stored<State>,
    pub rev: Signal<u64>,
    /// Bumped only by the import preview's tick boxes. The preview's tree and
    /// its 已选 count follow this instead of `rev`, so ticking a row does not
    /// rebuild (and scroll back to the top of) a long interface list.
    pub import_rev: Signal<u64>,
    pub active: Signal<TabId>,
    pub rail: Signal<Rail>,
    pub editor_tab: Signal<EditorTab>,
    pub api_mode: Signal<ApiMode>,
    pub selected_case: Signal<Option<Id>>,
    pub var_pick: Signal<Option<VarPick>>,
    pub response_tab: Signal<ResponseTab>,
    pub method_open: Signal<bool>,
    pub env_open: Signal<bool>,
    pub assert_open: Signal<Option<usize>>,
    pub add_open: Signal<bool>,
    pub add_anchor: ElementRef,
    /// Destination chosen when the Add menu was opened from a module or a
    /// directory. `None` derives it from the active interface.
    pub add_target: Signal<Option<(Id, Option<Id>)>>,
    pub tree_menu: Signal<Option<(TreeMenuTarget, f32, f32)>>,
    pub tab_menu: Signal<Option<(TabId, f32, f32)>>,
    /// The environment row whose right-click menu is open, and where.
    pub env_menu: Signal<Option<(Id, f32, f32)>>,
    /// Whether the project switcher is open.
    pub project_menu: Signal<bool>,
    /// True when the switcher was opened from the sidebar project header
    /// rather than the 项目 tab button.
    pub project_menu_sidebar: Signal<bool>,
    /// The 项目 tab button the switcher drops down from.
    pub project_anchor: ElementRef,
    /// The project name at the top of the sidebar, the other entry point.
    pub sidebar_project_anchor: ElementRef,
    /// The body row whose type menu is open: interface, row, page position.
    pub body_kind_menu: Signal<Option<KindMenu>>,
    pub search: Signal<String>,
    /// The directory tree pane's width, changed by dragging its right edge.
    pub sidebar_w: Signal<f32>,
    /// The width when the current resize drag started.
    pub sidebar_drag_from: Signal<f32>,
    /// Whether the directory pane's edge is being dragged, to show its width.
    pub sidebar_dragging: Signal<bool>,
    /// Height of the 调试 response panel, changed by dragging its top edge.
    pub response_h: Signal<f32>,
    /// The height when the current response-panel resize drag started.
    pub response_drag_from: Signal<f32>,
    /// Whether the response panel's top edge is being dragged.
    pub response_dragging: Signal<bool>,
    /// Whether the pointer is over (or dragging) the response divider, so
    /// the whole line can light up and the edge is easy to find.
    pub response_hover: Signal<bool>,
    /// When the last click-sized drag on the response divider ended, so a
    /// quick second click can restore the default height. Milliseconds.
    pub response_last_click: Signal<u64>,
    /// Component groups folded in the directory tree, keyed `module:group`.
    /// The group headers draw a chevron, so clicking one must fold its
    /// components the way clicking 组件库 folds the whole section.
    pub component_groups_closed: Signal<Vec<String>>,
    pub dialog: Signal<Dialog>,
    pub toast: Signal<Option<Toast>>,
    pub drawer: Signal<bool>,
    /// The read-only environment prefix dropdown on the 调试 address bar.
    pub env_prefix_open: Signal<bool>,
    /// The 新建期望 / 编辑期望 drawer's live form data.
    pub expect_drawer: Signal<Option<ExpectDraft>>,
    /// The 示例数据 drop-down in the expectation drawer.
    pub expect_example_open: Signal<bool>,
    /// Whether the drawer is open. Kept apart from the draft so typing in a
    /// field never remounts the drawer and steals the caret.
    pub expect_open: Signal<bool>,
    /// Bumped only when the drawer's shape changes (open/close, add/remove
    /// a condition or header, switch tabs).
    pub expect_rev: Signal<u64>,
    /// The interface and case shown in the right-side 新建/编辑用例 drawer.
    pub case_drawer: Signal<Option<(Id, Id)>>,
    /// Kept apart from the pair so closing and reopening never shows a stale
    /// case for a frame.
    pub case_open: Signal<bool>,
    /// The case drawer's selected request part.
    pub case_tab: Signal<CaseTab>,
    /// Which language the 生成代码 window lists last, and which snippet
    /// variant of it is shown. Stored on the context so switching a tab does
    /// not reset when the window redraws.
    pub code_lang: Signal<usize>,
    pub code_tab: Signal<usize>,
    /// A pane opened from the 设置 window's navigation, drawn as its own
    /// layer above 设置. Closing it must return to the window, not dismiss
    /// the window as well.
    pub settings_popup: Signal<Option<SettingsTab>>,
    /// Appearance choices shared by the whole app: mode, accent, style and
    /// text size.
    pub theme_prefs: Signal<ThemePrefs>,
    /// Whether the response editor's Headers table is unfolded.
    pub response_headers_open: Signal<bool>,
    /// The live 添加/修改示例 form; see [`ExampleDraft`].
    pub example_draft: Signal<Option<ExampleDraft>>,
    /// The About page's update state: idle, checking, a newer release, the
    /// live download progress, or an error.
    pub update_view: Signal<crate::update::UpdateView>,
}

impl Ctx {
    pub fn bump(&self) {
        self.rev.update(|v| *v = v.wrapping_add(1));
    }

    /// Remember an appearance choice and let the effect repaint the app.
    pub fn set_theme(&self, prefs: ThemePrefs) {
        let prefs = prefs.normalized();
        self.theme_prefs.set(prefs.clone());
        theme::publish(&prefs);
        set_color_scheme(prefs.appearance());
        set_tokens(theme::tokens_for(&prefs));
        self.state.with(|s| {
            prefs.write_to(&mut s.ws);
            s.touch();
        });
        self.save();
        self.bump();
    }

    pub fn toast(&self, text: impl Into<String>, kind: ToastKind) {
        let toast = Toast {
            text: text.into(),
            kind,
            at: unix_ms(),
        };
        self.toast.set(Some(toast));
        let signal = self.toast;
        set_timeout(Duration::from_millis(3200), move || signal.set(None));
    }

    pub fn save(&self) {
        self.state.with(|s| s.save());
    }

    /// Open the team/project home, optionally switching the selected team.
    pub fn open_home(&self, team: Option<Id>) {
        self.state.with(|s| s.show_home(team));
        self.rail.set(Rail::Apis);
        self.drawer.set(false);
        self.open_tab(TabId::Welcome);
    }

    /// Jump into a project from the home page or the project switcher.
    pub fn open_project(&self, id: Id) {
        self.drawer.set(false);
        let _api = self.state.with(|s| s.activate_project(id));
        let (mode, rail, active, entered) = self
            .state
            .with(|s| (s.api_mode, s.rail, s.active, s.ws.active_project == id));
        self.rail.set(rail);
        self.editor_tab.set(EditorTab::Params);
        self.response_tab.set(ResponseTab::Body);
        // Whether or not the project has an interface, entering it must leave
        // the team home. With no interfaces the active page is the project
        // workspace (`TabId::Project`), ready for a first interface.
        self.active
            .set(if entered { active } else { TabId::Welcome });
        self.api_mode.set(mode);
        self.bump();
    }

    /// Create a project and open it, so the workspace is ready to edit.
    pub fn create_and_open_project(&self, team: Id, name: &str, description: &str) {
        let id = self
            .state
            .with(|s| s.ws.create_project(team, name, description).0);
        self.state.with(|s| s.browse_team = team);
        self.open_project(id);
        self.save();
        self.toast("项目已创建", ToastKind::Success);
    }

    pub fn open_tab(&self, tab: TabId) {
        self.state.with(|s| {
            if !s.tabs.contains(&tab) {
                s.tabs.push(tab);
            }
            s.active = tab;
            s.dirty = true;
        });
        self.active.set(tab);
        self.bump();
    }

    pub fn close_tab(&self, tab: TabId) {
        self.state.with(|s| {
            if let Some(index) = s.tabs.iter().position(|t| *t == tab) {
                s.tabs.remove(index);
                if s.active == tab {
                    s.active = s
                        .tabs
                        .get(index.saturating_sub(1))
                        .copied()
                        .or_else(|| s.tabs.first().copied())
                        .unwrap_or(TabId::Welcome);
                }
            }
        });
        let active = self.state.with(|s| s.active);
        self.active.set(active);
        self.bump();
    }

    /// Close every tab except `keep` and the pinned ones.
    pub fn close_other_tabs(&self, keep: TabId) {
        self.state.with(|s| s.close_other_tabs(keep));
        self.active.set(keep);
        self.bump();
    }

    /// Close every tab that is not pinned.
    pub fn close_all_tabs(&self) {
        let active = self.state.with(|s| {
            s.close_all_tabs();
            s.active
        });
        self.active.set(active);
        self.bump();
    }

    /// Pin or unpin a tab. Pinned tabs never close with "close others" or
    /// "close all", and lose their close button.
    pub fn toggle_pin_tab(&self, tab: TabId) {
        self.state.with(|s| {
            s.toggle_pin_tab(tab);
        });
        self.bump();
    }

    pub fn open_api(&self, id: Id) {
        let socket = self.state.with(|s| {
            s.ws.api(id)
                .map(|a| a.kind == ApiKind::WebSocket)
                .unwrap_or(false)
        });
        let mode = if socket {
            ApiMode::Messages
        } else {
            ApiMode::Docs
        };
        self.state.with(|s| {
            s.rail = Rail::Apis;
            s.editor_tab = EditorTab::Params;
            s.sidebar_open = false;
            s.api_mode = mode;
        });
        self.rail.set(Rail::Apis);
        self.editor_tab.set(EditorTab::Params);
        self.api_mode.set(mode);
        self.open_tab(TabId::Api(id));
    }

    pub fn active_api(&self) -> Option<Id> {
        match self.active.get() {
            TabId::Api(id) => Some(id),
            _ => None,
        }
    }

    pub fn active_env(&self) -> Option<crate::model::Environment> {
        // Environment variables plus project-wide variables, so a preview or
        // a WebSocket URL sees the same values a real send does.
        self.state.with(|s| s.ws.request_environment())
    }
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Root
// ---------------------------------------------------------------------------

#[component]
pub fn App() -> impl IntoElement {
    // The app declares its own window: NSH's standalone host stays hidden.
    // `RUSTAPI_SIZE=390x844` previews the phone layout (used for checks).
    let (width, height) = std::env::var("RUSTAPI_SIZE")
        .ok()
        .and_then(|value| {
            let (w, h) = value.split_once('x')?;
            Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?))
        })
        .filter(|(w, h)| *w >= 320.0 && *h >= 480.0)
        .unwrap_or((1507.0, 987.0));
    // A screenshot must be reproducible: it uses the default size rather
    // than whatever bounds the person last dragged the window to. The
    // reference screens are 3014 x 1974 at 2x, which is 1507 x 987 points.
    let screenshot = std::env::args_os().any(|arg| {
        let arg = arg.to_string_lossy();
        arg == "--screenshot" || arg.starts_with("--screenshot=")
    });
    nsh_core::element::desktop::window()
        .id("main")
        .title("RustAPI Studio")
        .default_size(size(px(width), px(height)))
        .restore_bounds(std::env::var("RUSTAPI_SIZE").is_err() && !screenshot)
        .content(workspace_shell)
}

#[component]
fn WorkspaceShell() -> impl IntoElement {
    let state = stored(State::load());
    let rev = signal(0_u64);
    let import_rev = signal(0_u64);
    let preview = std::env::var("RUSTAPI_PREVIEW").unwrap_or_default();
    // Screenshot-only previews of the response editor and its example dialog.
    let response_preview =
        preview == "responseedit" || preview == "responseexample" || preview == "responsedocs";
    // `responsecollapsed` is a development-only preview of the folded
    // response, so the 40 px strip can be checked in a screenshot without
    // depending on the saved tab.
    let fold_preview = preview == "responsecollapsed";
    let preview_api = if response_preview || fold_preview {
        state.with(|s| {
            s.ws.apis
                .iter()
                .find(|a| !a.responses.is_empty())
                .or_else(|| s.ws.apis.first())
                .map(|a| a.id)
        })
    } else {
        None
    };
    let active = signal(if let Some(api) = preview_api {
        TabId::Api(api)
    } else if preview == "envpage" || preview == "envrowmenu" || preview == "envrename" {
        TabId::Env
    } else if preview == "home" || preview == "projects" {
        TabId::Welcome
    } else {
        state.with(|s| s.active)
    });
    let rail_sig = signal(if response_preview || fold_preview {
        Rail::Apis
    } else if preview == "envpage" || preview == "envrowmenu" || preview == "envrename" {
        Rail::Env
    } else {
        state.with(|s| s.rail)
    });
    let editor_tab = signal(if response_preview {
        EditorTab::Response
    } else if fold_preview {
        EditorTab::Params
    } else if preview == "globals" {
        EditorTab::Headers
    } else if preview == "globalscookies" {
        EditorTab::Cookies
    } else if preview == "globalsparams" {
        EditorTab::Params
    } else {
        state.with(|s| s.editor_tab)
    });
    let api_mode = signal(if preview == "responsedocs" {
        ApiMode::Docs
    } else if response_preview {
        ApiMode::Edit
    } else if fold_preview {
        ApiMode::Run
    } else if preview == "runmode" {
        ApiMode::Run
    } else if preview == "expectdrawer" || preview == "expectsaved" {
        ApiMode::Mock
    } else if preview == "prefixmenu" {
        ApiMode::Run
    } else if preview == "varpick"
        || preview == "params"
        || preview == "globals"
        || preview == "globalscookies"
        || preview == "globalsparams"
    {
        ApiMode::Edit
    } else {
        state.with(|s| s.api_mode)
    });
    let selected_case = signal(state.with(|s| s.selected_case));
    let response_tab = signal(ResponseTab::Body);
    let method_open = signal(preview == "methodmenu");
    let env_open = signal(preview == "envmenu");
    let assert_open = signal(if preview == "assertmenu" {
        Some(0_usize)
    } else {
        None
    });
    let add_open = signal(preview == "addmenu");
    let add_anchor = element_ref();
    let project_menu_open = signal(preview == "projectmenu" || preview == "projectmenusidebar");
    let project_menu_sidebar = signal(preview == "projectmenusidebar");
    let project_anchor = element_ref();
    let sidebar_project_anchor = element_ref();
    let add_target = signal(None::<(Id, Option<Id>)>);
    let tab_menu = signal(if preview == "tabmenu" {
        state.with(|s| {
            s.tabs
                .get(1)
                .or_else(|| s.tabs.first())
                .map(|tab| (*tab, 700.0, 60.0))
        })
    } else {
        None
    });
    let body_kind_menu = signal(None::<KindMenu>);
    let env_menu = signal(if preview == "envrowmenu" {
        state.with(|s| {
            s.ws.environments
                .get(1)
                .or_else(|| s.ws.environments.first())
                .map(|e| (e.id, 430.0, 470.0))
        })
    } else if preview == "envctx" {
        state.with(|s| {
            s.ws.environments
                .get(1)
                .or_else(|| s.ws.environments.first())
                .map(|e| (e.id, 560.0, 430.0))
        })
    } else {
        None
    });
    let tree_menu = signal(if preview == "modulemenu" {
        state.with(|s| {
            s.ws.modules
                .first()
                .map(|m| (TreeMenuTarget::Module(m.id), 520.0, 520.0))
        })
    } else if preview == "foldermenu" {
        state.with(|s| {
            s.ws.folders
                .first()
                .map(|f| (TreeMenuTarget::Folder(f.id), 520.0, 560.0))
        })
    } else if preview == "apimenu" {
        state.with(|s| {
            s.ws.apis
                .first()
                .map(|a| (TreeMenuTarget::Api(a.id), 500.0, 640.0))
        })
    } else {
        None
    });
    let search = signal(String::new());
    let sidebar_w = signal(if preview == "resize" {
        396.0
    } else {
        state.with(|s| s.ws.ui_sidebar_width.clamp(208.0, 560.0))
    });
    let sidebar_drag_from = signal(276.0_f32);
    let sidebar_dragging = signal(preview == "resize");
    let response_h = signal(if preview == "responsecollapsed" {
        RESPONSE_COLLAPSED_H
    } else {
        state.with(|s| s.ws.ui_response_height)
    });
    let response_drag_from = signal(300.0_f32);
    // `responseresize` is a development-only preview of the divider while
    // it is held, so its grip and readout can be checked in a screenshot.
    let response_dragging = signal(preview == "responseresize");
    let response_hover = signal(preview == "responseresize");
    let response_last_click = signal(0_u64);
    let component_groups_closed = signal(if preview == "componentsfolded" {
        state.with(|s| {
            s.ws.modules
                .iter()
                .flat_map(|m| {
                    crate::model::COMPONENT_GROUPS
                        .iter()
                        .map(move |g| format!("{}:{}", m.id, g))
                })
                .collect()
        })
    } else {
        Vec::new()
    });
    let dialog = signal(if preview == "responseexample" {
        preview_api
            .map(|api| {
                let (response, example) = state.with(|s| {
                    s.ws.api(api)
                        .map(|a| {
                            let response = a
                                .responses
                                .iter()
                                .position(|r| !r.examples.is_empty())
                                .unwrap_or(0);
                            let example = a.responses.get(response).and_then(|r| {
                                if r.examples.is_empty() {
                                    None
                                } else {
                                    Some(0)
                                }
                            });
                            (response, example)
                        })
                        .unwrap_or((0, None))
                });
                Dialog::ResponseExample {
                    api,
                    response,
                    example,
                }
            })
            .unwrap_or(Dialog::None)
    } else {
        state.with(|s| s.dialog.clone())
    });
    let settings_popup = signal(match preview.as_str() {
        "settingsgeneral" => Some(SettingsTab::General),
        "settingsabout" => Some(SettingsTab::About),
        _ => None,
    });
    let theme_prefs = signal(ThemePrefs::startup());
    let response_headers_open = signal(false);
    let example_draft = signal(None::<ExampleDraft>);
    let update_view = signal(crate::update::UpdateView::new());
    let var_pick = signal(None::<VarPick>);
    if preview == "varpick" {
        let api = state.with(|s| s.ws.apis.first().map(|a| a.id).unwrap_or(0));
        var_pick.set(Some(VarPick {
            api,
            field: VarField::Param(0),
        }));
    }
    let toast = signal(None::<Toast>);
    let drawer_open = signal(preview == "drawer");
    let env_prefix_open = signal(preview == "prefixmenu");
    let expect_drawer = signal(None::<ExpectDraft>);
    let expect_example_open = signal(preview == "expectsamples");
    let expect_open = signal(preview == "expectdrawer" || preview == "expectsamples");
    let expect_rev = signal(0_u64);
    let case_preview = preview == "casedrawer"
        || preview == "casevar"
        || preview == "casebody"
        || preview == "caseparams";
    let case_drawer = signal(if case_preview {
        state.with(|s| {
            s.ws.apis
                .iter()
                .find(|a| !a.cases.is_empty())
                .map(|a| (a.id, a.cases[0].id))
        })
    } else {
        None
    });
    let case_open = signal(case_preview && case_drawer.get_untracked().is_some());
    let case_tab = signal(if preview == "casebody" {
        CaseTab::Body
    } else {
        CaseTab::Params
    });
    if preview == "casebody" {
        if let Some((api_id, case_id)) = case_drawer.get_untracked() {
            state.with(|s| {
                let api_url =
                    s.ws.api(api_id)
                        .map(|api| api.url.clone())
                        .unwrap_or_default();
                if let Some(case) =
                    s.ws.api_mut(api_id)
                        .and_then(|api| api.cases.iter_mut().find(|case| case.id == case_id))
                {
                    case.body_mode = BodyMode::Multipart;
                    case.body_rows = vec![
                        KvRow::new("username", "", "用户名"),
                        KvRow::new("avatar", "", "头像文件"),
                    ];
                    if let Some(row) = case.body_rows.get_mut(1) {
                        row.kind = "file".to_string();
                    }
                    if case.url.trim().is_empty() {
                        case.url = api_url;
                    }
                }
            });
        }
    }
    if preview == "casevar" {
        if let Some((api_id, case_id)) = case_drawer.get_untracked() {
            var_pick.set(Some(VarPick {
                api: api_id,
                field: VarField::CaseUrl(case_id),
            }));
        }
    }
    let code_lang = signal(
        std::env::var("RUSTAPI_CODE_LANG")
            .ok()
            .and_then(|name| {
                crate::codegen::LANGUAGES
                    .iter()
                    .position(|language| language.name.eq_ignore_ascii_case(&name))
            })
            .unwrap_or_else(crate::codegen::default_language),
    );
    let code_tab = signal(0_usize);
    if preview == "expectdrawer" || preview == "expectsamples" {
        let api = state.with(|s| s.ws.apis.first().map(|a| a.id).unwrap_or(0));
        let mut draft = ExpectDraft::new(api, MockCondition::empty());
        draft.name = "limit 等于 10".to_string();
        draft.conditions[0].key = "limit".to_string();
        draft.conditions[0].value = "10".to_string();
        draft.body = "{\n  \"id\": 1,\n  \"name\": \"Leanne Graham\"\n}".to_string();
        expect_drawer.set(Some(draft));
    }

    let ctx = Ctx {
        state,
        rev,
        import_rev,
        active,
        rail: rail_sig,
        editor_tab,
        api_mode,
        selected_case,
        var_pick,
        response_tab,
        method_open,
        env_open,
        assert_open,
        add_open,
        add_anchor,
        add_target,
        tree_menu,
        tab_menu,
        env_menu,
        project_menu: project_menu_open,
        project_menu_sidebar,
        project_anchor,
        sidebar_project_anchor,
        body_kind_menu,
        search,
        sidebar_w,
        sidebar_drag_from,
        sidebar_dragging,
        response_h,
        response_drag_from,
        response_dragging,
        response_hover,
        response_last_click,
        component_groups_closed,
        dialog,
        toast,
        drawer: drawer_open,
        env_prefix_open,
        expect_drawer,
        expect_example_open,
        expect_open,
        expect_rev,
        case_drawer,
        case_open,
        case_tab,
        code_lang,
        code_tab,
        settings_popup,
        theme_prefs,
        response_headers_open,
        example_draft,
        update_view,
    };

    // Copy the background download's progress into the About page. The
    // blocking download thread only writes counters; the UI reads them here
    // a few times a second, so redrawing never blocks on the network.
    let update_ctx = ctx;
    set_interval(Duration::from_millis(120), move || {
        let snapshot = update_ctx.state.with(|s| {
            s.update_job
                .as_ref()
                .map(|job| (job.snapshot(), job.speed()))
        });
        let Some((snapshot, speed)) = snapshot else {
            return;
        };
        let mut next = update_ctx.update_view.get_untracked();
        let mut finished = false;
        match &snapshot.state {
            crate::update::DownloadState::Pending | crate::update::DownloadState::Running => {
                next.phase = crate::update::Phase::Downloading;
                next.received = snapshot.received;
                next.total = snapshot.total;
                next.speed = speed;
            }
            crate::update::DownloadState::Done(path) => {
                next.phase = crate::update::Phase::Downloaded;
                next.received = snapshot.received;
                next.total = snapshot.total;
                next.speed = 0;
                next.path = path.display().to_string();
                finished = true;
            }
            crate::update::DownloadState::Failed(error) => {
                next.phase = crate::update::Phase::Failed;
                next.error = error.clone();
                next.speed = 0;
                finished = true;
            }
            crate::update::DownloadState::Cancelled => {
                next.phase = crate::update::Phase::Available;
                next.received = 0;
                next.total = 0;
                next.speed = 0;
                next.error = "已取消更新".to_string();
                finished = true;
            }
        }
        if next != update_ctx.update_view.get_untracked() {
            update_ctx.update_view.set(next);
            if update_ctx.dialog.get_untracked() == Dialog::Settings {
                update_ctx.bump();
            }
        }
        if finished {
            update_ctx.state.with(|s| s.update_job = None);
        }
    });

    // Screenshot-only update states, so every panel can be checked without
    // reaching GitHub. Never used unless the variable is set.
    if let Ok(name) = std::env::var("RUSTAPI_UPDATE_PREVIEW") {
        if let Some(state) = update_preview(&name) {
            ctx.update_view.set(state);
        }
    }
    // The original checks on launch and then once an hour with
    // `explicit: false` (`autoUpdateDuration: 1` in its updater payload, and
    // the log shows a check at 21:07:47 and again at 22:07:47). Keep that
    // rhythm, but never in a preview or screenshot run. `RUSTAPI_UPDATE_AUTOCHECK=0`
    // turns it off; `=1` keeps the old immediate development check.
    let auto_check = std::env::var("RUSTAPI_UPDATE_AUTOCHECK").unwrap_or_default();
    let screenshot =
        std::env::args().any(|arg| arg == "--screenshot" || arg.starts_with("--screenshot="));
    if auto_check == "1" {
        let check_ctx = ctx;
        set_timeout(Duration::from_millis(350), move || {
            start_update_check(check_ctx)
        });
    } else if auto_check != "0" && preview.is_empty() && !screenshot {
        let check_ctx = ctx;
        set_timeout(Duration::from_secs(3), move || {
            start_update_check(check_ctx)
        });
        let hourly = ctx;
        set_interval(Duration::from_secs(60 * 60), move || {
            if matches!(
                hourly.update_view.get_untracked().phase,
                crate::update::Phase::Downloading | crate::update::Phase::Downloaded
            ) {
                return;
            }
            start_update_check(hourly);
        });
    }

    // A screenshot-only preview of a top-bar environment *switch*: start on
    // one environment, then choose the next one a moment later. A static
    // label used to keep the old name here; the preview makes that
    // regression visible in a picture.
    if preview == "envswitched" {
        static SWITCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SWITCHED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let switch_ctx = ctx;
            set_timeout(Duration::from_millis(900), move || {
                switch_ctx.state.with(|s| {
                    if let Some(next) =
                        s.ws.environments
                            .iter()
                            .map(|e| e.id)
                            .find(|id| Some(*id) != s.ws.active_env)
                    {
                        s.ws.active_env = Some(next);
                        s.env_selected = Some(next);
                    }
                });
                switch_ctx.bump();
            });
        }
    }

    // Start the local Mock service before the first frame, so its address is
    // ready straight away and the 2 s upkeep below never has to rebuild the
    // page (a rebuild would replace the input the person is typing in).
    ctx.state.with(|s| {
        if s.mock.is_none() {
            s.start_mock();
        }
    });
    // Keep its routes in step with edits; retry a port that was busy, quietly.
    let mock_ctx = ctx;
    set_interval(Duration::from_secs(2), move || {
        mock_ctx.state.with(|s| {
            if s.mock.is_none() {
                s.start_mock();
            } else {
                s.sync_mock();
            }
        });
    });

    // Never wait forever for a request task that stopped reporting: after
    // its timeout the interface can send again.
    let watchdog_ctx = ctx;
    set_interval(Duration::from_secs(1), move || {
        if watchdog_ctx.state.with(|s| s.expire_requests()) {
            watchdog_ctx.bump();
        }
    });

    // Keep freshly received WebSocket text and errors visible.
    let socket_ctx = ctx;
    set_interval(Duration::from_millis(180), move || {
        let changed = socket_ctx.state.with(|s| s.poll_ws());
        if changed {
            socket_ctx.bump();
        }
    });

    // Autosave edits a few seconds after they happen.
    let save_ctx = ctx;
    set_interval(Duration::from_secs(5), move || {
        let dirty = save_ctx.state.with(|s| s.dirty);
        if dirty {
            // Saving must not rebuild the page: a rev bump replaces the
            // focused input and the person's typing stops mid-word. The
            // workspace file is what matters; the page updates on the next
            // real interaction.
            save_ctx.save();
        }
    });

    let wide = move || window().width.0 >= 900.0;

    view()
        .flex_1()
        .w_full()
        .h_full()
        .flex_row()
        .bg(ui::page())
        .text_color(ui::ink())
        .font_family(
            theme()
                .font_sans
                .clone()
                .unwrap_or_else(|| SharedString::from("system-ui")),
        )
        .child(
            dynamic(move || {
                if !wide() || ctx.active.get() == TabId::Welcome {
                    Vec::new()
                } else {
                    vec![rail(ctx).into_element(), sidebar(ctx).into_element()]
                }
            })
            .into_element(),
        )
        .child(main_area(ctx, wide))
        .child(
            when(move || !wide() && drawer_open.get(), move || drawer(ctx))
                .otherwise(move || Vec::<AnyElement>::new()),
        )
        .child(toast_host(ctx))
        .child(
            when(
                move || ctx.tab_menu.get().is_some(),
                move || {
                    let menu = ctx.tab_menu.get();
                    match menu {
                        Some((tab, x, y)) => {
                            vec![tab_menu_scrim(ctx), tab_context_menu(ctx, tab, x, y)]
                        }
                        None => Vec::new(),
                    }
                },
            )
            .otherwise(move || Vec::<AnyElement>::new()),
        )
        .child(
            when(
                move || ctx.body_kind_menu.get().is_some(),
                move || {
                    let menu = ctx.body_kind_menu.get();
                    match menu {
                        Some(menu) => vec![body_kind_scrim(ctx), kind_popup(ctx, menu)],
                        None => Vec::new(),
                    }
                },
            )
            .otherwise(move || Vec::<AnyElement>::new()),
        )
        // The project switcher is rendered at the root so the same menu can
        // drop down from the tab strip or from the sidebar project header.
        .child(
            when(
                move || ctx.project_menu.get(),
                move || {
                    let mut out = vec![dropdown_scrim(ctx.project_menu)];
                    if ctx.project_menu_sidebar.get() {
                        out.push(project_menu(ctx, &ctx.sidebar_project_anchor));
                    } else {
                        out.push(project_menu(ctx, &ctx.project_anchor));
                    }
                    out
                },
            )
            .otherwise(move || Vec::<AnyElement>::new()),
        )
        .child(expectation_drawer_host(ctx))
        .child(case_drawer_host(ctx))
        .child(dialog_host(ctx))
        .child(env_menu_host(ctx))
}

// ---------------------------------------------------------------------------
// Left rail
// ---------------------------------------------------------------------------

fn rail_item(
    ctx: Ctx,
    name: nsh_icon::Icon,
    label: &'static str,
    target: Rail,
) -> impl IntoElement {
    let current = ctx.rail.get();
    let selected = current == target;
    view()
        .w(px(ui::font(92.0).max(80.0)))
        .h(px(36.0))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .px(px(9.0))
        .rounded(px(ui::round(7.0)))
        .bg(if selected {
            ui::primary().opacity(0.12)
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|s| s.bg(ui::tok("muted")))
        .active(|s| s.opacity(0.7))
        .on_press(move || {
            ctx.rail.set(target);
            ctx.state.with(|s| s.rail = target);
            match target {
                Rail::History => {
                    if let Some(first) = ctx.state.with(|s| s.ws.history.first().map(|h| h.id)) {
                        ctx.state.with(|s| s.selected_history = Some(first));
                    }
                    ctx.open_tab(TabId::History);
                }
                Rail::Tests => {
                    if let Some(first) = ctx.state.with(|s| s.ws.suites.first().map(|x| x.id)) {
                        ctx.state.with(|s| s.selected_suite = Some(first));
                        ctx.open_tab(TabId::Suite(first));
                    }
                }
                Rail::Mock => ctx.open_tab(TabId::Mock),
                Rail::Env => ctx.open_tab(TabId::Env),
                Rail::Apis => {
                    if ctx.active.get() == TabId::Welcome {
                        if let Some(first) = ctx.state.with(|s| s.ws.apis.first().map(|a| a.id)) {
                            ctx.open_api(first);
                        }
                    }
                }
            }
            ctx.bump();
        })
        .child(ui::icon(
            name,
            16.0,
            if selected { ui::primary() } else { ui::muted() },
        ))
        .child(
            text(label)
                .text_size(px(ui::font(11.0)))
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if selected { ui::primary() } else { ui::muted() }),
        )
}

fn rail(ctx: Ctx) -> impl IntoElement {
    view()
        .w(px(104.0))
        .h_full()
        .flex_shrink_0()
        .items_center()
        .py(px(10.0))
        .gap(px(3.0))
        .bg(ui::tok("sidebar"))
        .border_r(px(1.0))
        .border_r_color(ui::line())
        .child(
            view()
                .w(px(32.0))
                .h(px(32.0))
                .items_center()
                .justify_center()
                .rounded(px(ui::round(9.0)))
                .bg(ui::primary())
                .mb(px(10.0))
                .hover(|s| s.opacity(0.9))
                .on_press(move || ctx.open_home(None))
                .child(ui::icon(icons::Zap, 17.0, ui::tok("primary-foreground"))),
        )
        .child(rail_item(ctx, icons::Layers, "接口管理", Rail::Apis))
        .child(rail_item(ctx, icons::Play, "自动化测试", Rail::Tests))
        .child(rail_item(ctx, icons::History, "请求历史", Rail::History))
        .child(rail_item(ctx, icons::Database, "Mock", Rail::Mock))
        .child(rail_item(ctx, icons::Globe, "环境", Rail::Env))
        .child(view().flex_1())
        .child(ui::icon_button(icons::Sliders, "设置", move || {
            ctx.settings_popup.set(None);
            ctx.dialog.set(Dialog::Settings);
            ctx.bump();
        }))
}

// ---------------------------------------------------------------------------
// Sidebar
// ---------------------------------------------------------------------------

fn team_initial(name: &str) -> String {
    name.chars()
        .find(|c| !c.is_whitespace())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "团".to_string())
}

fn sidebar(ctx: Ctx) -> impl IntoElement {
    view()
        .w(move || {
            let wide = window().width.0 >= 900.0;
            px(if wide { ctx.sidebar_w.get() } else { 276.0 })
        })
        .h_full()
        .flex_shrink_0()
        .flex_col()
        .bg(ui::card())
        .border_r(px(1.0))
        .border_r_color(ui::line())
        .child(
            view()
                .h(px(56.0))
                .px(px(10.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_col()
                        .gap(px(1.0))
                        .px(px(4.0))
                        .py(px(3.0))
                        .rounded(px(ui::round(7.0)))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .element_ref(&ctx.sidebar_project_anchor)
                        .on_press(move || {
                            // The project name and chevron open the switcher;
                            // the team home is reached from its menu instead of
                            // replacing the page the person is reading.
                            ctx.project_menu_sidebar.set(true);
                            ctx.project_menu.update(|v| *v = !*v);
                            ctx.method_open.set(false);
                            ctx.env_open.set(false);
                            ctx.bump();
                        })
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(5.0))
                                .child(
                                    view()
                                        .w(px(15.0))
                                        .h(px(15.0))
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(ui::round(4.0)))
                                        .bg(ui::primary().opacity(0.12))
                                        .child(
                                            text(move || {
                                                ctx.rev.get();
                                                ctx.state.with(|s| {
                                                    s.ws.team(s.ws.active_team)
                                                        .map(|t| team_initial(&t.name))
                                                        .unwrap_or_else(|| "团".to_string())
                                                })
                                            })
                                            .text_size(px(ui::font(8.5)))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(ui::primary()),
                                        ),
                                )
                                .child(
                                    text(move || {
                                        ctx.rev.get();
                                        ctx.state.with(|s| {
                                            s.ws.team(s.ws.active_team)
                                                .map(|t| t.name.clone())
                                                .unwrap_or_else(|| "我的团队".to_string())
                                        })
                                    })
                                    .text_size(px(ui::font(10.0)))
                                    .text_color(ui::muted()),
                                )
                                .child(view().flex_1())
                                .child(
                                    text(move || {
                                        ctx.rev.get();
                                        let (apis, modules) = ctx
                                            .state
                                            .with(|s| (s.ws.apis.len(), s.ws.modules.len()));
                                        format!("{modules} 模块 · {apis} 接口")
                                    })
                                    .text_size(px(ui::font(9.0)))
                                    .text_color(ui::muted()),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(3.0))
                                .child(
                                    text(move || {
                                        ctx.rev.get();
                                        ctx.state.with(|s| s.ws.name.clone())
                                    })
                                    .number_of_lines(1)
                                    .text_size(px(ui::font(13.5)))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(ui::ink()),
                                )
                                .child(ui::icon(icons::ChevronDown, 11.0, ui::muted())),
                        ),
                )
                .child(ui::icon_button(icons::Import, "导入接口", move || {
                    open_import_prompt(ctx, None);
                }))
                .child(ui::icon_button(
                    icons::Plus,
                    "添加接口或目录",
                    move || {
                        ctx.rail.set(Rail::Apis);
                        ctx.state.with(|s| s.rail = Rail::Apis);
                        ctx.add_open.update(|v| *v = !*v);
                        ctx.tree_menu.set(None);
                        ctx.bump();
                    },
                )),
        )
        .child(
            view().px(px(10.0)).py(px(8.0)).child(
                view()
                    .h(px(30.0))
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .rounded(px(ui::round(7.0)))
                    .bg(ui::tok("muted"))
                    .child(ui::icon(icons::Search, 13.0, ui::muted()))
                    .child(
                        input()
                            .flex_1()
                            .text_size(px(ui::font(12.5)))
                            .text_color(ui::ink())
                            .placeholder("搜索接口或场景…")
                            .placeholder_color(ui::muted().light)
                            .value(move || ctx.search.get())
                            .on_change(move |text: &str| ctx.search.set(text.to_string())),
                    ),
            ),
        )
        .child(
            scroll()
                .flex_1()
                .px(px(8.0))
                .pb(px(10.0))
                .child(dynamic(move || {
                    ctx.rev.get();
                    let rail = ctx.rail.get();
                    match rail {
                        Rail::Apis => tree(ctx),
                        Rail::Tests => suite_list(ctx),
                        Rail::History => history_list(ctx),
                        Rail::Mock => mock_sidebar(ctx),
                        Rail::Env => env_sidebar(ctx),
                    }
                })),
        )
        .child(
            view()
                .p(px(10.0))
                .border_t(px(1.0))
                .border_t_color(ui::line())
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .child(ui::dot(ui::tok("success")))
                        .child(
                            text(move || {
                                ctx.rev.get();
                                ctx.state.with(|s| {
                                    s.ws.active_environment()
                                        .map(|e| e.name.clone())
                                        .unwrap_or_else(|| "未选择环境".to_string())
                                })
                            })
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::muted()),
                        )
                        .child(view().flex_1())
                        .child(ui::icon_button(icons::Globe, "环境管理", move || {
                            ctx.dialog.set(Dialog::Environments);
                            ctx.bump();
                        })),
                ),
        )
        .when(window().width.0 >= 900.0, |v| v.child(sidebar_resizer(ctx)))
        .child(when(
            move || ctx.sidebar_dragging.get(),
            move || sidebar_width_badge(ctx),
        ))
}

/// A small readout that follows the edge while the tree pane is being
/// resized, so the person can see how wide it is becoming.
fn sidebar_width_badge(ctx: Ctx) -> impl IntoElement {
    view()
        .absolute()
        .top(px(62.0))
        .right(px(12.0))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(ui::round(6.0)))
        .bg(ui::primary())
        .pointer_events(PointerEvents::None)
        .child(
            text(move || format!("目录宽度 {} px", ctx.sidebar_w.get().round() as i32))
                .text_size(px(ui::font(10.0)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::tok("primary-foreground")),
        )
}

/// The band on the directory pane's right edge. Dragging it changes the
/// pane's width between a compact 208 px and a roomy 560 px; the persisted
/// value lives in the app signal, so it stays put while the app is open.
fn sidebar_resizer(ctx: Ctx) -> impl IntoElement {
    resize_handle()
        .edge(HandleEdge::Trailing)
        .accessibility_label(move || {
            Some(SharedString::from(format!(
                "调整目录宽度，当前 {} 像素",
                ctx.sidebar_w.get().round() as i32
            )))
        })
        .on_drag_start(move || {
            ctx.sidebar_drag_from.set(ctx.sidebar_w.get_untracked());
            ctx.sidebar_dragging.set(true);
        })
        .on_drag_move(move |by: &Points| {
            let width = (ctx.sidebar_drag_from.get() + by.0).clamp(208.0, 560.0);
            ctx.sidebar_w.set(width);
        })
        .on_drag_end(move |_: &Points| {
            ctx.sidebar_dragging.set(false);
            let width = ctx.sidebar_w.get_untracked();
            ctx.state.with(|s| {
                s.ws.ui_sidebar_width = width;
                s.dirty = true;
            });
            ctx.save();
        })
        .child(view().w(px(1.0)).h_full().bg(ui::line()))
}

fn tree(ctx: Ctx) -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = Vec::new();
    let search = ctx.search.get().to_ascii_lowercase();
    let (modules, folders, apis) = ctx.state.with(|s| {
        (
            s.ws.modules.clone(),
            s.ws.folders.clone(),
            s.ws.apis.clone(),
        )
    });
    let active = ctx.active.get();

    out.push(
        view()
            .h(px(32.0))
            .px(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(ui::caption("接口"))
            .child(
                text(move || {
                    ctx.rev.get();
                    let count = ctx.state.with(|s| s.ws.modules.len());
                    format!("· {count} 个模块")
                })
                .text_size(px(ui::font(10.0)))
                .text_color(ui::muted()),
            )
            .child(view().flex_1())
            .child(ui::icon_button(icons::Import, "导入接口", move || {
                open_import_prompt(ctx, None);
            }))
            .child(
                view()
                    .element_ref(&ctx.add_anchor)
                    .h(px(25.0))
                    .px(px(7.0))
                    .flex_row()
                    .items_center()
                    .gap(px(3.0))
                    .rounded(px(ui::round(6.0)))
                    .border(px(1.0))
                    .border_color(ui::line())
                    .bg(ui::card())
                    .hover(|s| s.bg(ui::tok("muted")))
                    .on_press(move || {
                        ctx.add_target.set(None);
                        ctx.add_open.update(|v| *v = !*v);
                        ctx.tree_menu.set(None);
                        ctx.bump();
                    })
                    .child(ui::icon(icons::Plus, 12.0, ui::primary()))
                    .child(
                        text("添加")
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::primary()),
                    ),
            )
            .into_element(),
    );

    for module in &modules {
        let mid = module.id;
        let root = module.root_folder;
        let module_named = !search.is_empty() && module.name.to_ascii_lowercase().contains(&search);
        let model_hit = ctx.state.with(|s| {
            s.ws.module_models(mid)
                .iter()
                .any(|m| model_matches(m, &search))
        });
        let component_hit = ctx.state.with(|s| {
            s.ws.module_components(mid)
                .iter()
                .any(|c| component_matches(c, &search))
        });
        let module_matches = search.is_empty()
            || module_named
            || model_hit
            || component_hit
            || apis
                .iter()
                .any(|a| a.folder == root && api_matches(a, &search))
            || folders.iter().any(|f| {
                f.module == mid && f.id != root && folder_has_match(&folders, &apis, f.id, &search)
            });
        if !module_matches {
            continue;
        }
        // A matching module name reveals everything inside it.
        let child_search = if module_named { "" } else { search.as_str() };
        let expanded = module.expanded || !search.is_empty();
        let count = apis
            .iter()
            .filter(|a| s_folder_module(&folders, a.folder) == Some(mid))
            .count();
        out.push(
            view()
                .h(px(30.0))
                .px(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .rounded(px(ui::round(6.0)))
                .hover(|s| s.bg(ui::tok("muted")))
                .on_context_menu(move |event: &ContextMenuEvent| {
                    ctx.tree_menu.set(Some((
                        TreeMenuTarget::Module(mid),
                        event.page_position.x.0,
                        event.page_position.y.0,
                    )));
                    ctx.add_open.set(false);
                    ctx.bump();
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(m) = s.ws.modules.iter_mut().find(|m| m.id == mid) {
                            m.expanded = !m.expanded;
                        }
                        s.touch();
                    });
                    ctx.bump();
                })
                .child(ui::icon(
                    if expanded {
                        icons::ChevronDown
                    } else {
                        icons::ChevronRight
                    },
                    12.0,
                    ui::muted(),
                ))
                .child(ui::icon(icons::Layers, 14.0, ui::primary()))
                .child(
                    text(module.name.clone())
                        .text_size(px(ui::font(12.5)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui::ink()),
                )
                .child(view().flex_1())
                .child(
                    text(count.to_string())
                        .text_size(px(ui::font(10.0)))
                        .text_color(ui::muted()),
                )
                .into_element(),
        );
        if expanded {
            // Every module is split into the same three parts as the
            // original: interfaces, data models and the component library.
            let api_count = apis
                .iter()
                .filter(|a| s_folder_module(&folders, a.folder) == Some(mid))
                .count();
            out.push(tree_section_row(
                ctx,
                icons::File,
                "接口",
                api_count,
                module.show_apis,
                mid,
                TreeSection::Apis,
                root,
            ));
            if module.show_apis {
                let direct: Vec<&ApiDef> = apis
                    .iter()
                    .filter(|a| a.folder == root && api_matches(a, child_search))
                    .collect();
                for api in direct {
                    out.push(tree_api_row(ctx, api, 34.0, active));
                }
                tree_folder_rows(
                    &mut out,
                    ctx,
                    &folders,
                    &apis,
                    mid,
                    root,
                    Some(root),
                    34.0,
                    child_search,
                    active,
                );
            }

            let models: Vec<DataModel> = ctx
                .state
                .with(|s| s.ws.module_models(mid).into_iter().cloned().collect());
            let model_count = models.len();
            out.push(tree_section_row(
                ctx,
                icons::Database,
                "数据模型",
                model_count,
                module.show_models,
                mid,
                TreeSection::Models,
                root,
            ));
            if module.show_models {
                for model in &models {
                    if !model_matches(model, child_search) {
                        continue;
                    }
                    out.push(tree_model_row(ctx, model, 36.0));
                }
            }

            let components: Vec<ComponentDef> = ctx
                .state
                .with(|s| s.ws.module_components(mid).into_iter().cloned().collect());
            let component_count = components.len();
            out.push(tree_section_row(
                ctx,
                icons::Layers,
                "组件库",
                component_count,
                module.show_components,
                mid,
                TreeSection::Components,
                root,
            ));
            if module.show_components {
                if component_count == 0 {
                    out.push(
                        view()
                            .h(px(26.0))
                            .pl(px(36.0))
                            .pr(px(8.0))
                            .flex_row()
                            .items_center()
                            .child(ui::hint("暂无组件"))
                            .into_element(),
                    );
                }
                for group in COMPONENT_GROUPS {
                    let rows: Vec<&ComponentDef> = components
                        .iter()
                        .filter(|c| c.group == group && component_matches(c, child_search))
                        .collect();
                    if rows.is_empty() {
                        continue;
                    }
                    // A search opens every group so its matches are visible;
                    // otherwise the person's fold is kept.
                    let key = format!("{mid}:{group}");
                    let folded = child_search.is_empty()
                        && ctx
                            .component_groups_closed
                            .get()
                            .iter()
                            .any(|closed| closed == &key);
                    out.push(tree_component_group_row(
                        ctx,
                        mid,
                        group,
                        rows.len(),
                        36.0,
                        !folded,
                    ));
                    if !folded {
                        for component in rows {
                            out.push(tree_component_row(ctx, component, 52.0));
                        }
                    }
                }
            }
        }
        out.push(view().h(px(6.0)).into_element());
    }

    let known: Vec<Id> = folders.iter().map(|f| f.id).collect();
    let orphans: Vec<&ApiDef> = apis
        .iter()
        .filter(|a| !known.contains(&a.folder) && api_matches(a, &search))
        .collect();
    if !orphans.is_empty() {
        out.push(
            view()
                .h(px(28.0))
                .px(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(ui::icon(icons::Folder, 14.0, ui::muted()))
                .child(
                    text("未分组")
                        .flex_1()
                        .text_size(px(ui::font(12.5)))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(ui::ink()),
                )
                .child(
                    text(orphans.len().to_string())
                        .text_size(px(ui::font(10.5)))
                        .text_color(ui::muted()),
                )
                .into_element(),
        );
        for api in orphans {
            out.push(tree_api_row(ctx, api, 20.0, active));
        }
    }

    if modules.is_empty() {
        out.push(empty_state("还没有模块", "点“新建模块”开始整理接口").into_element());
    } else if apis.is_empty() {
        out.push(empty_state("还没有接口", "从 cURL、OpenAPI 或 Postman 导入").into_element());
    }
    out.push(
        view()
            .h(px(30.0))
            .px(px(6.0))
            .mt(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .rounded(px(ui::round(6.0)))
            .border(px(1.0))
            .border_color(ui::line().opacity(0.0))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.add_target.set(None);
                ctx.dialog.set(Dialog::NewModule);
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::muted()))
            .child(
                text("新建模块")
                    .text_size(px(ui::font(11.5)))
                    .text_color(ui::muted()),
            )
            .into_element(),
    );

    if ctx.add_open.get() || ctx.tree_menu.get().is_some() {
        out.push(tree_menu_scrim(ctx));
    }
    if ctx.add_open.get() {
        out.push(add_menu(ctx));
    }
    if let Some((target, x, y)) = ctx.tree_menu.get() {
        out.push(tree_context_menu(ctx, target, x, y));
    }
    out
}

fn api_matches(api: &ApiDef, search: &str) -> bool {
    search.is_empty()
        || api.name.to_ascii_lowercase().contains(search)
        || api.url.to_ascii_lowercase().contains(search)
}

fn s_folder_module(folders: &[Folder], folder: Id) -> Option<Id> {
    folders.iter().find(|f| f.id == folder).map(|f| f.module)
}

fn folder_has_match(folders: &[Folder], apis: &[ApiDef], folder: Id, search: &str) -> bool {
    if search.is_empty() {
        return true;
    }
    apis.iter()
        .any(|a| a.folder == folder && api_matches(a, search))
        || folders
            .iter()
            .filter(|f| f.parent == Some(folder))
            .any(|f| folder_has_match(folders, apis, f.id, search))
}

fn count_apis_under(folders: &[Folder], apis: &[ApiDef], folder: Id) -> usize {
    let mut ids = vec![folder];
    let mut index = 0;
    while index < ids.len() {
        let parent = ids[index];
        for child in folders.iter().filter(|f| f.parent == Some(parent)) {
            if !ids.contains(&child.id) {
                ids.push(child.id);
            }
        }
        index += 1;
    }
    apis.iter().filter(|a| ids.contains(&a.folder)).count()
}

#[derive(Clone, Copy)]
enum TreeSection {
    Apis,
    Models,
    Components,
}

/// The 接口 / 数据模型 / 组件库 header under a module. Pressing the row
/// folds the section; the small "+" creates the matching thing.
#[allow(clippy::too_many_arguments)]
fn tree_section_row(
    ctx: Ctx,
    icon: nsh_icon::Icon,
    label: &'static str,
    count: usize,
    open: bool,
    module: Id,
    section: TreeSection,
    root: Id,
) -> AnyElement {
    view()
        .h(px(28.0))
        .w_full()
        .pl(px(16.0))
        .pr(px(6.0))
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .rounded(px(ui::round(6.0)))
        .hover(|s| s.bg(ui::tok("muted")))
        .label(if open {
            "收起这一部分"
        } else {
            "展开这一部分"
        })
        .on_press(move || {
            ctx.state.with(|s| {
                if let Some(m) = s.ws.module_mut(module) {
                    match section {
                        TreeSection::Apis => m.show_apis = !m.show_apis,
                        TreeSection::Models => m.show_models = !m.show_models,
                        TreeSection::Components => m.show_components = !m.show_components,
                    }
                }
                s.touch();
            });
            ctx.bump();
        })
        .child(ui::icon(
            if open {
                icons::ChevronDown
            } else {
                icons::ChevronRight
            },
            11.0,
            ui::muted(),
        ))
        .child(ui::icon(icon, 12.0, ui::tok("primary")))
        .child(
            text(label)
                .text_size(px(ui::font(11.5)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::muted()),
        )
        .child(
            text(count.to_string())
                .text_size(px(ui::font(10.0)))
                .text_color(ui::muted()),
        )
        .child(view().flex_1())
        .child(
            view()
                .w(px(20.0))
                .h(px(20.0))
                .items_center()
                .justify_center()
                .rounded(px(ui::round(4.0)))
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    match section {
                        TreeSection::Apis => {
                            ctx.dialog.set(Dialog::NewApi(root));
                        }
                        TreeSection::Models => {
                            ctx.dialog.set(Dialog::NewModel(module));
                        }
                        TreeSection::Components => {
                            ctx.dialog.set(Dialog::NewComponent(module));
                        }
                    }
                    ctx.bump();
                })
                .child(ui::icon(icons::Plus, 11.0, ui::muted())),
        )
        .into_element()
}

fn model_matches(model: &DataModel, search: &str) -> bool {
    search.is_empty()
        || model.name.to_ascii_lowercase().contains(search)
        || model.description.to_ascii_lowercase().contains(search)
}

fn component_matches(component: &ComponentDef, search: &str) -> bool {
    search.is_empty()
        || component.name.to_ascii_lowercase().contains(search)
        || component.group.to_ascii_lowercase().contains(search)
}

fn tree_model_row(ctx: Ctx, model: &DataModel, depth: f32) -> AnyElement {
    let id = model.id;
    let selected = ctx.active.get() == TabId::DataModel(id);
    view()
        .h(px(28.0))
        .pl(px(depth))
        .pr(px(6.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .rounded(px(ui::round(6.0)))
        .bg(if selected {
            ui::primary().opacity(0.10)
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|s| s.bg(ui::tok("muted")))
        .on_context_menu(move |event: &ContextMenuEvent| {
            ctx.tree_menu.set(Some((
                TreeMenuTarget::DataModel(id),
                event.page_position.x.0,
                event.page_position.y.0,
            )));
            ctx.add_open.set(false);
            ctx.bump();
        })
        .on_press(move || ctx.open_tab(TabId::DataModel(id)))
        .child(ui::icon(icons::Database, 12.0, ui::tok("primary")))
        .child(
            text(model.name.clone())
                .flex_1()
                .text_size(px(ui::font(12.0)))
                .number_of_lines(1)
                .text_color(if selected { ui::primary() } else { ui::ink() }),
        )
        .child(
            text(format!("{} 字段", model.fields.len()))
                .text_size(px(ui::font(9.5)))
                .text_color(ui::muted()),
        )
        .into_element()
}

/// A group inside 组件库 (`响应组件`, `鉴权组件`…). Pressing the row folds
/// the group: its chevron turns to point right and its components hide, the
/// same way the section header above it folds the whole library.
fn tree_component_group_row(
    ctx: Ctx,
    module: Id,
    group: &'static str,
    count: usize,
    depth: f32,
    open: bool,
) -> AnyElement {
    let key = format!("{module}:{group}");
    view()
        .h(px(25.0))
        .w_full()
        .pl(px(depth))
        .pr(px(6.0))
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .rounded(px(ui::round(5.0)))
        .hover(|s| s.bg(ui::tok("muted")))
        .label(if open {
            "收起组件分组"
        } else {
            "展开组件分组"
        })
        .on_press(move || {
            ctx.component_groups_closed.update(|list| {
                if let Some(index) = list.iter().position(|closed| closed == &key) {
                    list.remove(index);
                } else {
                    list.push(key.clone());
                }
            });
            ctx.bump();
        })
        .child(ui::icon(
            if open {
                icons::ChevronDown
            } else {
                icons::ChevronRight
            },
            10.0,
            ui::muted(),
        ))
        .child(
            text(group.to_string())
                .text_size(px(ui::font(11.0)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ui::ink()),
        )
        .child(
            text(format!("（{count}）"))
                .text_size(px(ui::font(10.0)))
                .text_color(ui::muted()),
        )
        .into_element()
}

fn tree_component_row(ctx: Ctx, component: &ComponentDef, depth: f32) -> AnyElement {
    let id = component.id;
    let selected = ctx.active.get() == TabId::Component(id);
    view()
        .h(px(27.0))
        .pl(px(depth))
        .pr(px(6.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .rounded(px(ui::round(6.0)))
        .bg(if selected {
            ui::primary().opacity(0.10)
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|s| s.bg(ui::tok("muted")))
        .on_context_menu(move |event: &ContextMenuEvent| {
            ctx.tree_menu.set(Some((
                TreeMenuTarget::Component(id),
                event.page_position.x.0,
                event.page_position.y.0,
            )));
            ctx.add_open.set(false);
            ctx.bump();
        })
        .on_press(move || ctx.open_tab(TabId::Component(id)))
        .child(ui::icon(icons::Layers, 12.0, ui::tok("primary")))
        .child(
            text(component.name.clone())
                .flex_1()
                .text_size(px(ui::font(11.5)))
                .number_of_lines(1)
                .text_color(if selected { ui::primary() } else { ui::ink() }),
        )
        .into_element()
}

/// The left directory shows shortened method names (at most four characters)
/// in a fixed-width column, so interface names line up no matter the method.
/// The interface detail page keeps using the full method name.
fn tree_method_label(method: &str) -> View {
    let label = short_method(method);
    view()
        .w(px(ui::font(10.5) * 2.95))
        .flex_shrink_0()
        .items_start()
        .child(
            text(label)
                .number_of_lines(1)
                .text_size(px(ui::font(10.5)))
                .font_weight(FontWeight::BOLD)
                .text_color(method_color(method)),
        )
}

fn short_method(method: &str) -> String {
    let upper = method.trim().to_ascii_uppercase();
    match upper.as_str() {
        "DELETE" => "DEL".to_string(),
        "PATCH" => "PAT".to_string(),
        "OPTIONS" => "OPT".to_string(),
        "WEBSOCKET" => "WS".to_string(),
        other => other.chars().take(4).collect(),
    }
}

fn tree_api_row(ctx: Ctx, api: &ApiDef, depth: f32, active: TabId) -> AnyElement {
    let id = api.id;
    let selected = active == TabId::Api(id);
    let method = if api.kind == ApiKind::WebSocket {
        "WS".to_string()
    } else {
        api.method.clone()
    };
    let name = api.name.clone();
    view()
        .h(px(30.0))
        .pl(px(depth))
        .pr(px(6.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .rounded(px(ui::round(6.0)))
        .bg(if selected {
            ui::primary().opacity(0.10)
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|s| s.bg(ui::tok("muted")))
        .on_context_menu(move |event: &ContextMenuEvent| {
            ctx.tree_menu.set(Some((
                TreeMenuTarget::Api(id),
                event.page_position.x.0,
                event.page_position.y.0,
            )));
            ctx.add_open.set(false);
            ctx.bump();
        })
        .on_press(move || ctx.open_api(id))
        .child(tree_method_label(&method))
        .child(
            text(name)
                .flex_1()
                .text_size(px(ui::font(12.5)))
                .number_of_lines(1)
                .text_color(if selected { ui::primary() } else { ui::ink() }),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn tree_folder_rows(
    out: &mut Vec<AnyElement>,
    ctx: Ctx,
    folders: &[Folder],
    apis: &[ApiDef],
    module: Id,
    root: Id,
    parent: Option<Id>,
    depth: f32,
    search: &str,
    active: TabId,
) {
    // The first call walks the module's hidden root directory. Folders from
    // older workspaces may still have no parent, so they count as root
    // children too instead of vanishing from the tree.
    let at_root = parent == Some(root);
    for folder in folders.iter().filter(|f| {
        f.module == module
            && f.id != root
            && (f.parent == parent || (at_root && f.parent.is_none()))
    }) {
        let direct: Vec<&ApiDef> = apis
            .iter()
            .filter(|a| a.folder == folder.id && api_matches(a, search))
            .collect();
        let child_match = folders
            .iter()
            .filter(|f| f.parent == Some(folder.id))
            .any(|f| folder_has_match(folders, apis, f.id, search));
        if !search.is_empty() && direct.is_empty() && !child_match {
            continue;
        }
        let fid = folder.id;
        let expanded = folder.expanded || !search.is_empty();
        let count = count_apis_under(folders, apis, fid);
        out.push(
            view()
                .h(px(29.0))
                .pl(px(depth))
                .pr(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .rounded(px(ui::round(6.0)))
                .hover(|s| s.bg(ui::tok("muted")))
                .on_context_menu(move |event: &ContextMenuEvent| {
                    ctx.tree_menu.set(Some((
                        TreeMenuTarget::Folder(fid),
                        event.page_position.x.0,
                        event.page_position.y.0,
                    )));
                    ctx.add_open.set(false);
                    ctx.bump();
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(f) = s.ws.folders.iter_mut().find(|f| f.id == fid) {
                            f.expanded = !f.expanded;
                        }
                        s.touch();
                    });
                    ctx.bump();
                })
                .child(ui::icon(
                    if expanded {
                        icons::ChevronDown
                    } else {
                        icons::ChevronRight
                    },
                    11.0,
                    ui::muted(),
                ))
                .child(ui::icon(icons::Folder, 13.0, ui::tok("primary")))
                .child(
                    text(format!("{}（{}）", folder.name, count))
                        .flex_1()
                        .text_size(px(ui::font(12.0)))
                        .font_weight(FontWeight::MEDIUM)
                        .number_of_lines(1)
                        .text_color(ui::ink()),
                )
                .into_element(),
        );
        if expanded {
            for api in direct {
                out.push(tree_api_row(ctx, api, depth + 16.0, active));
            }
            tree_folder_rows(
                out,
                ctx,
                folders,
                apis,
                module,
                root,
                Some(fid),
                depth + 16.0,
                search,
                active,
            );
        }
    }
}

/// Where "+ 添加" and the folder/module Add entries create things.
fn resolved_add_target(ctx: Ctx) -> (Id, Option<Id>) {
    if let Some(target) = ctx.add_target.get() {
        return target;
    }
    ctx.state.with(|s| {
        if let TabId::Api(id) = ctx.active.get() {
            if let Some(api) = s.ws.api(id) {
                if let Some(folder) = s.ws.folder(api.folder) {
                    return (folder.module, Some(folder.id));
                }
            }
        }
        let module = s.ws.modules.first().map(|m| m.id).unwrap_or(0);
        (module, None)
    })
}

fn module_root_folder(ctx: Ctx, module: Id) -> Id {
    ctx.state
        .with(|s| s.ws.module(module).map(|m| m.root_folder).unwrap_or(0))
}

/// A transparent layer that closes the tree menus when pressed.
fn tree_menu_scrim(ctx: Ctx) -> AnyElement {
    overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .on_press(move || {
            ctx.add_open.set(false);
            ctx.tree_menu.set(None);
            ctx.bump();
        })
        .into_element()
}

fn menu_section(title: &'static str) -> View {
    view().px(px(8.0)).py(px(4.0)).child(
        text(title)
            .text_size(px(ui::font(10.0)))
            .font_weight(FontWeight::MEDIUM)
            .text_color(ui::muted()),
    )
}

fn tree_menu_row(
    icon: nsh_icon::Icon,
    label: impl Into<SharedString>,
    danger: bool,
    on_press: impl Fn() + 'static,
) -> View {
    view()
        .h(px(30.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .rounded(px(ui::round(5.0)))
        .hover(|s| s.bg(ui::tok("muted")))
        .on_press(on_press)
        .child(ui::icon(
            icon,
            13.0,
            if danger {
                ui::tok("destructive")
            } else {
                ui::muted()
            },
        ))
        .child(
            text(label.into())
                .flex_1()
                .text_size(px(ui::font(12.0)))
                .text_color(if danger {
                    ui::tok("destructive")
                } else {
                    ui::ink()
                }),
        )
}

/// The menu behind the tree's "+ 添加" button (and a folder's "添加其他类型").
fn add_menu(ctx: Ctx) -> AnyElement {
    let (module, chosen) = resolved_add_target(ctx);
    let root = module_root_folder(ctx, module);
    let parent = chosen.filter(|id| *id != root);
    let folder = parent.unwrap_or(root);
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    card = card
        .child(menu_section("新建"))
        .child(tree_menu_row(
            icons::File,
            "HTTP 接口",
            false,
            move || {
                close_tree_menus(ctx);
                ctx.dialog.set(Dialog::NewApi(folder));
                ctx.bump();
            },
        ))
        .child(tree_menu_row(
            icons::Zap,
            "快捷请求",
            false,
            move || {
                close_tree_menus(ctx);
                quick_new_api(ctx, folder, "快捷请求", "GET", ApiMode::Run);
            },
        ))
        .child(ui::divider())
        .child(menu_section("更多类型"))
        .child(tree_menu_row(icons::Globe, "WebSocket", false, move || {
            close_tree_menus(ctx);
            quick_new_ws(ctx, folder);
        }))
        .child(tree_menu_row(icons::Globe, "Socket.IO", false, move || {
            close_tree_menus(ctx);
            ctx.toast("此版本暂不支持 Socket.IO 接口", ToastKind::Info);
        }))
        .child(tree_menu_row(icons::Terminal, "MCP", false, move || {
            close_tree_menus(ctx);
            ctx.toast("此版本暂不支持 MCP 接口", ToastKind::Info);
        }))
        .child(tree_menu_row(icons::Code, "GraphQL", false, move || {
            close_tree_menus(ctx);
            ctx.toast("此版本暂不支持 GraphQL 接口", ToastKind::Info);
        }))
        .child(ui::divider())
        .child(tree_menu_row(
            icons::File,
            "添加 Markdown",
            false,
            move || {
                close_tree_menus(ctx);
                quick_new_markdown(ctx, folder);
            },
        ))
        .child(tree_menu_row(
            icons::Folder,
            "接口目录",
            false,
            move || {
                close_tree_menus(ctx);
                ctx.dialog.set(Dialog::NewFolder { module, parent });
                ctx.bump();
            },
        ))
        .child(tree_menu_row(icons::Layers, "模块", false, move || {
            close_tree_menus(ctx);
            ctx.dialog.set(Dialog::NewModule);
            ctx.bump();
        }))
        .child(tree_menu_row(
            icons::Database,
            "数据模型",
            false,
            move || {
                close_tree_menus(ctx);
                ctx.dialog.set(Dialog::NewModel(module));
                ctx.bump();
            },
        ))
        .child(tree_menu_row(icons::Layers, "组件", false, move || {
            close_tree_menus(ctx);
            ctx.dialog.set(Dialog::NewComponent(module));
            ctx.bump();
        }))
        .child(ui::divider())
        .child(tree_menu_row(
            icons::Import,
            "导入接口",
            false,
            move || {
                close_tree_menus(ctx);
                let destination = ctx.add_target.get();
                open_import_prompt(ctx, destination);
            },
        ))
        .child(tree_menu_row(
            icons::Terminal,
            "粘贴 cURL / 文本",
            false,
            move || {
                close_tree_menus(ctx);
                ctx.state.with(|s| {
                    s.import_module = module;
                    s.import_folder = parent;
                    s.import_kind = "粘贴文本".to_string();
                    s.import_preview = None;
                    s.import_status = None;
                    s.dialog = Dialog::Import;
                });
                ctx.dialog.set(Dialog::Import);
                ctx.bump();
            },
        ));
    dropdown_panel(&ctx.add_anchor, Align::End, 238.0, card)
}

/// Right-click menu for a folder or an interface.
fn tree_context_menu(ctx: Ctx, target: TreeMenuTarget, x: f32, y: f32) -> AnyElement {
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    match target {
        TreeMenuTarget::Module(id) => {
            let mid = id;
            let root = module_root_folder(ctx, mid);
            card = card
                .child(tree_menu_row(
                    icons::Plus,
                    "添加 HTTP 接口",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::NewApi(root));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(
                    icons::Globe,
                    "添加 WebSocket",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        quick_new_ws(ctx, root);
                    },
                ))
                .child(tree_menu_row(
                    icons::Folder,
                    "添加目录",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::NewFolder {
                            module: mid,
                            parent: None,
                        });
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(
                    icons::Database,
                    "新建数据模型",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::NewModel(mid));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(
                    icons::Layers,
                    "新建组件",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::NewComponent(mid));
                        ctx.bump();
                    },
                ))
                .child(ui::divider())
                .child(tree_menu_row(
                    icons::Import,
                    "导入接口",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        open_import_prompt(ctx, Some((mid, None)));
                    },
                ))
                .child(ui::divider())
                .child(tree_menu_row(
                    icons::Sliders,
                    "重命名模块",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::RenameModule(mid));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(
                    icons::Copy,
                    "复制模块",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        copy_module(ctx, mid);
                    },
                ))
                .child(ui::divider())
                .child(tree_menu_row(
                    icons::Trash,
                    "删除模块",
                    true,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::DeleteModule(mid));
                        ctx.bump();
                    },
                ));
        }
        TreeMenuTarget::Folder(id) => {
            let fid = id;
            let mid = ctx
                .state
                .with(|s| s.ws.folder(fid).map(|f| f.module).unwrap_or(0));
            card = card
                .child(tree_menu_row(
                    icons::Plus,
                    "添加 HTTP 接口",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::NewApi(fid));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(
                    icons::ChevronRight,
                    "添加其他类型接口",
                    false,
                    move || {
                        ctx.tree_menu
                            .set(Some((TreeMenuTarget::OtherTypes(fid), x, y)));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(
                    icons::File,
                    "添加 Markdown",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        quick_new_markdown(ctx, fid);
                    },
                ))
                .child(tree_menu_row(
                    icons::Folder,
                    "添加子目录",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.state.with(|s| {
                            if let Some(f) = s.ws.folders.iter_mut().find(|f| f.id == fid) {
                                f.expanded = true;
                            }
                        });
                        ctx.dialog.set(Dialog::NewFolder {
                            module: mid,
                            parent: Some(fid),
                        });
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(
                    icons::Import,
                    "导入到这里",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        open_import_prompt(ctx, Some((mid, Some(fid))));
                    },
                ))
                .child(ui::divider())
                .child(tree_menu_row(
                    icons::Sliders,
                    "重命名",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::RenameFolder(fid));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(icons::Copy, "复制", false, move || {
                    close_tree_menus(ctx);
                    copy_folder(ctx, fid);
                }))
                .child(tree_menu_row(icons::More, "更多", false, move || {
                    ctx.tree_menu
                        .set(Some((TreeMenuTarget::OtherTypes(fid), x, y)));
                    ctx.bump();
                }))
                .child(ui::divider())
                .child(tree_menu_row(icons::Trash, "删除", true, move || {
                    close_tree_menus(ctx);
                    ctx.dialog.set(Dialog::DeleteFolder(fid));
                    ctx.bump();
                }));
        }
        TreeMenuTarget::OtherTypes(id) => {
            let fid = id;
            card = card
                .child(tree_menu_row(
                    icons::ArrowLeft,
                    "返回",
                    false,
                    move || {
                        ctx.tree_menu.set(Some((TreeMenuTarget::Folder(fid), x, y)));
                        ctx.bump();
                    },
                ))
                .child(ui::divider())
                .child(menu_section("选择接口类型"))
                .child(tree_menu_row(
                    icons::File,
                    "HTTP 接口",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::NewApi(fid));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(icons::Globe, "WebSocket", false, move || {
                    close_tree_menus(ctx);
                    quick_new_ws(ctx, fid);
                }))
                .child(tree_menu_row(icons::Globe, "Socket.IO", false, move || {
                    close_tree_menus(ctx);
                    ctx.toast("此版本暂不支持 Socket.IO 接口", ToastKind::Info);
                }))
                .child(tree_menu_row(icons::Terminal, "MCP", false, move || {
                    close_tree_menus(ctx);
                    ctx.toast("此版本暂不支持 MCP 接口", ToastKind::Info);
                }))
                .child(tree_menu_row(icons::Code, "GraphQL", false, move || {
                    close_tree_menus(ctx);
                    ctx.toast("此版本暂不支持 GraphQL 接口", ToastKind::Info);
                }))
                .child(ui::divider())
                .child(tree_menu_row(
                    icons::File,
                    "Markdown 文档",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        quick_new_markdown(ctx, fid);
                    },
                ));
        }
        TreeMenuTarget::DataModel(id) => {
            card = card
                .child(tree_menu_row(
                    icons::Database,
                    "打开数据模型",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.open_tab(TabId::DataModel(id));
                    },
                ))
                .child(tree_menu_row(icons::Copy, "复制", false, move || {
                    close_tree_menus(ctx);
                    copy_data_model(ctx, id);
                }))
                .child(ui::divider())
                .child(tree_menu_row(icons::Trash, "删除", true, move || {
                    close_tree_menus(ctx);
                    ctx.dialog.set(Dialog::DeleteModel(id));
                    ctx.bump();
                }));
        }
        TreeMenuTarget::Component(id) => {
            card = card
                .child(tree_menu_row(
                    icons::Layers,
                    "打开组件",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.open_tab(TabId::Component(id));
                    },
                ))
                .child(tree_menu_row(icons::Copy, "复制", false, move || {
                    close_tree_menus(ctx);
                    copy_component(ctx, id);
                }))
                .child(ui::divider())
                .child(tree_menu_row(icons::Trash, "删除", true, move || {
                    close_tree_menus(ctx);
                    ctx.dialog.set(Dialog::DeleteComponent(id));
                    ctx.bump();
                }));
        }
        TreeMenuTarget::Api(id) => {
            card = card
                .child(tree_menu_row(
                    icons::Sliders,
                    "重命名",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::RenameApi(id));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(icons::Copy, "复制", false, move || {
                    close_tree_menus(ctx);
                    copy_api(ctx, id);
                }))
                .child(tree_menu_row(
                    icons::Folder,
                    "移动到",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        ctx.dialog.set(Dialog::MoveApi(id));
                        ctx.bump();
                    },
                ))
                .child(tree_menu_row(
                    icons::Globe,
                    "复制协作链接",
                    false,
                    move || {
                        close_tree_menus(ctx);
                        let _ = set_clipboard(format!("rustapi://api/{id}"));
                        ctx.toast("协作链接已复制", ToastKind::Success);
                    },
                ))
                .child(ui::divider())
                .child(tree_menu_row(icons::Trash, "删除", true, move || {
                    close_tree_menus(ctx);
                    ctx.dialog.set(Dialog::DeleteApi(id));
                    ctx.bump();
                }));
        }
    }
    let anchor = point(px(x), px(y));
    overlay()
        .anchor_point(move || anchor)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .w(px(206.0))
        .p(px(4.0))
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .shadow_lg()
        .child(card)
        .into_element()
}

fn close_tree_menus(ctx: Ctx) {
    ctx.add_open.set(false);
    ctx.tree_menu.set(None);
    ctx.bump();
}

/// Create an interface immediately (quick request or Markdown note) and open
/// it in the requested view.
/// The folder new interfaces go into when the person is not inside a
/// directory: the first module's root, creating a module if the project has
/// none. Unlike `ensure_folder(0)`, it never adds a second default module to
/// a project that already has one.
fn project_root(s: &mut State) -> Id {
    s.ws.root_for_new_api()
}

fn ensure_folder(s: &mut State, folder: Id) -> Id {
    if s.ws.folders.iter().any(|f| f.id == folder) {
        return folder;
    }
    if let Some(module) = s.ws.modules.first() {
        return module.root_folder;
    }
    let (_, root) = s.ws.add_module("默认模块");
    root
}

fn quick_new_api(ctx: Ctx, folder: Id, name: &str, method: &str, mode: ApiMode) -> Id {
    let mut id = 0;
    ctx.state.with(|s| {
        let folder = ensure_folder(s, folder);
        let new_id = s.ws.alloc_id();
        id = new_id;
        let mut api = ApiDef::empty(new_id, folder, name);
        api.method = method.to_string();
        s.ws.apis.push(api);
        s.tabs.push(TabId::Api(new_id));
        s.active = TabId::Api(new_id);
        s.api_mode = mode;
        s.rail = Rail::Apis;
        s.ws.folders
            .iter_mut()
            .filter(|f| f.id == folder)
            .for_each(|f| f.expanded = true);
        s.touch();
    });
    ctx.active.set(TabId::Api(id));
    ctx.api_mode.set(mode);
    ctx.rail.set(Rail::Apis);
    ctx.save();
    ctx.bump();
    id
}

fn quick_new_ws(ctx: Ctx, folder: Id) -> Id {
    let mut id = 0;
    ctx.state.with(|s| {
        let folder = ensure_folder(s, folder);
        let new_id = s.ws.alloc_id();
        id = new_id;
        let mut api = ApiDef::empty(new_id, folder, "WebSocket 接口");
        api.kind = ApiKind::WebSocket;
        api.method = "GET".to_string();
        api.url = "ws://localhost:8080/ws".to_string();
        api.tests.clear();
        api.mock_enabled = false;
        s.ws.apis.push(api);
        s.tabs.push(TabId::Api(new_id));
        s.active = TabId::Api(new_id);
        s.api_mode = ApiMode::Messages;
        s.rail = Rail::Apis;
        s.ws.folders
            .iter_mut()
            .filter(|f| f.id == folder)
            .for_each(|f| f.expanded = true);
        s.touch();
    });
    ctx.active.set(TabId::Api(id));
    ctx.api_mode.set(ApiMode::Messages);
    ctx.rail.set(Rail::Apis);
    ctx.save();
    ctx.bump();
    id
}

fn quick_new_markdown(ctx: Ctx, folder: Id) {
    let id = quick_new_api(ctx, folder, "新建文档", "GET", ApiMode::Docs);
    if id != 0 {
        ctx.state.with(|s| {
            if let Some(api) = s.ws.api_mut(id) {
                api.url = String::new();
                api.description =
                    "# 新建文档\n\n用 Markdown 记录接口说明、约定和示例。\n\n- 支持标题、列表和代码块\n- 保存后随工作空间一起持久化".to_string();
                s.touch();
            }
        });
        ctx.active.set(TabId::Api(id));
        ctx.save();
        ctx.bump();
    }
}

fn copy_api(ctx: Ctx, id: Id) {
    let mut new_id = 0;
    ctx.state.with(|s| {
        let Some(api) = s.ws.api(id).cloned() else {
            return;
        };
        new_id = s.ws.alloc_id();
        let mut copy = api;
        copy.id = new_id;
        copy.name = format!("{} 副本", copy.name);
        s.ws.apis.push(copy);
        s.tabs.push(TabId::Api(new_id));
        s.active = TabId::Api(new_id);
        s.touch();
    });
    if new_id != 0 {
        ctx.active.set(TabId::Api(new_id));
        ctx.save();
    }
    ctx.toast("接口已复制", ToastKind::Success);
    ctx.bump();
}

fn copy_folder(ctx: Ctx, id: Id) {
    ctx.state.with(|s| {
        let Some(folder) = s.ws.folder(id).cloned() else {
            return;
        };
        let new_folder = s.ws.alloc_id();
        s.ws.folders.push(Folder {
            id: new_folder,
            name: format!("{} 副本", folder.name),
            expanded: true,
            description: folder.description.clone(),
            parent: folder.parent,
            module: folder.module,
        });
        // Copy the whole subtree, keeping the relationships intact.
        let mut map: Vec<(Id, Id)> = vec![(id, new_folder)];
        let mut index = 0;
        while index < map.len() {
            let (old, new) = map[index];
            let children: Vec<Folder> =
                s.ws.folders
                    .iter()
                    .filter(|f| f.parent == Some(old))
                    .cloned()
                    .collect();
            for child in children {
                let fresh = s.ws.alloc_id();
                map.push((child.id, fresh));
                s.ws.folders.push(Folder {
                    id: fresh,
                    name: child.name,
                    expanded: child.expanded,
                    description: child.description,
                    parent: Some(new),
                    module: child.module,
                });
            }
            let copies: Vec<ApiDef> =
                s.ws.apis
                    .iter()
                    .filter(|a| a.folder == old)
                    .cloned()
                    .collect();
            for mut api in copies {
                let new_id = s.ws.alloc_id();
                api.id = new_id;
                api.folder = new;
                s.ws.apis.push(api);
            }
            index += 1;
        }
        s.touch();
    });
    ctx.save();
    ctx.toast("目录已复制", ToastKind::Success);
    ctx.bump();
}

fn copy_data_model(ctx: Ctx, id: Id) {
    ctx.state.with(|s| {
        if let Some(model) = s.ws.data_model(id).cloned() {
            let fresh = s.ws.alloc_id();
            let mut copy = model;
            copy.id = fresh;
            copy.name = format!("{} 副本", copy.name);
            copy.expanded = true;
            s.ws.data_models.push(copy);
            s.touch();
        }
    });
    ctx.toast("数据模型已复制", ToastKind::Success);
    ctx.save();
    ctx.bump();
}

fn copy_component(ctx: Ctx, id: Id) {
    ctx.state.with(|s| {
        if let Some(component) = s.ws.component(id).cloned() {
            let fresh = s.ws.alloc_id();
            let mut copy = component;
            copy.id = fresh;
            copy.name = format!("{} 副本", copy.name);
            s.ws.components.push(copy);
            s.touch();
        }
    });
    ctx.toast("组件已复制", ToastKind::Success);
    ctx.save();
    ctx.bump();
}

fn copy_module(ctx: Ctx, id: Id) {
    ctx.state.with(|s| {
        let Some(module) = s.ws.module(id).cloned() else {
            return;
        };
        let new_module = s.ws.alloc_id();
        let new_root = s.ws.alloc_id();
        s.ws.folders.push(Folder {
            id: new_root,
            name: format!("{} 副本", module.name),
            expanded: true,
            description: module.description.clone(),
            parent: None,
            module: new_module,
        });
        let mock_id = s.ws.fresh_mock_id();
        s.ws.modules.push(Module {
            id: new_module,
            name: format!("{} 副本", module.name),
            mock_id,
            expanded: true,
            description: module.description,
            root_folder: new_root,
            show_apis: module.show_apis,
            show_models: module.show_models,
            show_components: module.show_components,
        });
        let models: Vec<DataModel> =
            s.ws.data_models
                .iter()
                .filter(|m| m.module == id)
                .cloned()
                .collect();
        for mut model in models {
            model.id = s.ws.alloc_id();
            model.module = new_module;
            model.name = format!("{} 副本", model.name);
            s.ws.data_models.push(model);
        }
        let components: Vec<ComponentDef> =
            s.ws.components
                .iter()
                .filter(|c| c.module == id)
                .cloned()
                .collect();
        for mut component in components {
            component.id = s.ws.alloc_id();
            component.module = new_module;
            component.name = format!("{} 副本", component.name);
            s.ws.components.push(component);
        }
        let mut map: Vec<(Id, Id)> = vec![(module.root_folder, new_root)];
        let mut index = 0;
        while index < map.len() {
            let (old, new) = map[index];
            let children: Vec<Folder> =
                s.ws.folders
                    .iter()
                    .filter(|f| f.parent == Some(old) && f.module == id)
                    .cloned()
                    .collect();
            for child in children {
                let fresh = s.ws.alloc_id();
                map.push((child.id, fresh));
                s.ws.folders.push(Folder {
                    id: fresh,
                    name: child.name,
                    expanded: child.expanded,
                    description: child.description,
                    parent: Some(new),
                    module: new_module,
                });
            }
            let copies: Vec<ApiDef> =
                s.ws.apis
                    .iter()
                    .filter(|a| a.folder == old)
                    .cloned()
                    .collect();
            for mut api in copies {
                let new_id = s.ws.alloc_id();
                api.id = new_id;
                api.folder = new;
                s.ws.apis.push(api);
            }
            index += 1;
        }
        s.touch();
    });
    ctx.save();
    ctx.toast("模块已复制", ToastKind::Success);
    ctx.bump();
}

fn suite_list(ctx: Ctx) -> Vec<AnyElement> {
    let (suites, runs) = ctx.state.with(|s| (s.ws.suites.clone(), s.ws.runs.clone()));
    let mut out = vec![view()
        .h(px(30.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(ui::caption("测试场景"))
        .child(view().flex_1())
        .child(ui::icon_button(
            icons::Plus,
            "新建测试场景",
            move || {
                ctx.dialog.set(Dialog::NewSuite);
                ctx.bump();
            },
        ))
        .into_element()];
    for suite in &suites {
        let id = suite.id;
        let selected = ctx.active.get() == TabId::Suite(id);
        let name = suite.name.clone();
        let count = suite.api_ids.len();
        let last = suite
            .last_run_id
            .and_then(|run_id| runs.iter().find(|r| r.id == run_id))
            .map(|r| r.status == RunStatus::Passed);
        out.push(
            view()
                .h(px(40.0))
                .px(px(8.0))
                .flex_col()
                .justify_center()
                .gap(px(1.0))
                .rounded(px(ui::round(6.0)))
                .bg(if selected {
                    ui::primary().opacity(0.10)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    ctx.state.with(|s| s.selected_suite = Some(id));
                    ctx.open_tab(TabId::Suite(id));
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::icon(icons::Play, 12.0, ui::tok("success")))
                        .child(
                            text(name)
                                .flex_1()
                                .number_of_lines(1)
                                .text_size(px(ui::font(12.5)))
                                .text_color(ui::ink()),
                        )
                        .child(match last {
                            Some(true) => ui::badge("通过", ui::tok("success")),
                            Some(false) => ui::badge("失败", ui::tok("destructive")),
                            None => ui::badge("未运行", ui::muted()),
                        }),
                )
                .child(
                    text(format!("{} 个步骤", count))
                        .text_size(px(ui::font(10.5)))
                        .text_color(ui::muted()),
                )
                .into_element(),
        );
    }
    out
}

fn history_list(ctx: Ctx) -> Vec<AnyElement> {
    let history = ctx.state.with(|s| s.ws.history.clone());
    let selected = ctx.state.with(|s| s.selected_history);
    let mut out = vec![view()
        .h(px(30.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(ui::caption("请求历史"))
        .child(view().flex_1())
        .child(
            text(format!("{}", history.len()))
                .text_size(px(ui::font(10.5)))
                .text_color(ui::muted()),
        )
        .into_element()];
    for entry in history.iter().take(40) {
        let id = entry.id;
        let is_sel = selected == Some(id);
        let method = entry.method.clone();
        let name = entry.name.clone();
        let url = entry.url.clone();
        let at = entry.at.clone();
        let time_ms = entry.time_ms;
        let status = entry.status;
        let failed = history_error_line(entry).is_some();
        let initial_tab = history_initial_tab(entry);
        out.push(
            view()
                .px(px(8.0))
                .py(px(6.0))
                .flex_col()
                .gap(px(2.0))
                .rounded(px(ui::round(6.0)))
                .bg(if is_sel {
                    ui::primary().opacity(0.10)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    ctx.state.with(|s| {
                        s.selected_history = Some(id);
                        s.rail = Rail::History;
                        // Same opening tab as the deep link and the first
                        // record: error detail for a failure, Body when the
                        // request sent one, otherwise 请求参数.
                        s.history_tab = initial_tab;
                    });
                    ctx.open_tab(TabId::History);
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(ui::method_tag(&method))
                        .child(
                            text(name)
                                .flex_1()
                                .number_of_lines(1)
                                .text_size(px(ui::font(12.0)))
                                .text_color(ui::ink()),
                        )
                        .child(match status {
                            Some(code) if code < 400 && !failed => {
                                ui::badge(code.to_string(), ui::tok("success"))
                            }
                            Some(code) => ui::badge(code.to_string(), ui::tok("destructive")),
                            None => ui::badge("失败", ui::tok("destructive")),
                        }),
                )
                .child(
                    text(url)
                        .number_of_lines(1)
                        .text_size(px(ui::font(10.0)))
                        .font_family(ui::mono())
                        .text_color(ui::muted()),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(
                            text(at)
                                .flex_1()
                                .text_size(px(ui::font(9.5)))
                                .text_color(ui::muted()),
                        )
                        .child(
                            text(format!("{time_ms} ms"))
                                .text_size(px(ui::font(9.5)))
                                .text_color(ui::muted()),
                        ),
                )
                .into_element(),
        );
    }
    out
}

fn mock_sidebar(ctx: Ctx) -> Vec<AnyElement> {
    let (enabled, running, port) = ctx.state.with(|s| {
        (
            s.ws.apis.iter().filter(|a| a.mock_enabled).count(),
            s.mock.is_some(),
            s.mock_port.clone(),
        )
    });
    vec![view()
        .p(px(10.0))
        .flex_col()
        .gap(px(8.0))
        .child(
            text("本地 Mock 服务")
                .text_size(px(ui::font(13.0)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::ink()),
        )
        .child(ui::hint(
            "为已启用的接口提供可打开的 Mock 链接，示例响应无需另起服务。",
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui::badge(
                    if running { "运行中" } else { "已停止" },
                    if running {
                        ui::tok("success")
                    } else {
                        ui::muted()
                    },
                ))
                .child(
                    text(format!("端口 {}", port))
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::muted()),
                ),
        )
        .child(
            text(format!("{} 个接口已启用 Mock", enabled))
                .text_size(px(ui::font(11.5)))
                .text_color(ui::muted()),
        )
        .child(ui::primary_button("打开 Mock 面板", move || {
            ctx.open_tab(TabId::Mock)
        }))
        .into_element()]
}

fn env_sidebar(ctx: Ctx) -> Vec<AnyElement> {
    let (envs, active, selected) = ctx
        .state
        .with(|s| (s.ws.environments.clone(), s.ws.active_env, s.env_selected));
    let mut out = vec![view()
        .h(px(30.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(ui::caption("环境"))
        .child(view().flex_1())
        .child(ui::icon_button(icons::Plus, "新建环境", move || {
            let new_id = ctx.state.with(|s| {
                let id = s.ws.alloc_id();
                let name = s.ws.unique_environment_name("新环境");
                s.ws.environments.push(crate::model::Environment {
                    id,
                    name,
                    vars: vec![KvRow::new(
                        "baseUrl",
                        "https://api.example.com",
                        "接口根地址",
                    )],
                });
                s.env_selected = Some(id);
                s.ws.active_env = Some(id);
                s.touch();
                id
            });
            ctx.dialog.set(Dialog::RenameEnv {
                id: new_id,
                back: false,
            });
            ctx.bump();
        }))
        .into_element()];
    for env in &envs {
        let id = env.id;
        let name = env.name.clone();
        let is_active = active == Some(id);
        let is_sel = selected == Some(id);
        out.push(
            view()
                .h(px(36.0))
                .px(px(8.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .rounded(px(ui::round(6.0)))
                .bg(if is_sel {
                    ui::primary().opacity(0.10)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|s| s.bg(ui::tok("muted")))
                .on_context_menu(move |event: &ContextMenuEvent| {
                    ctx.env_menu
                        .set(Some((id, event.page_position.x.0, event.page_position.y.0)));
                    ctx.add_open.set(false);
                    ctx.bump();
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        s.env_selected = Some(id);
                        s.ws.active_env = Some(id);
                        s.touch();
                    });
                    ctx.open_tab(TabId::Env);
                })
                .child(ui::dot(if is_active {
                    ui::tok("success")
                } else {
                    ui::muted()
                }))
                .child(
                    text(name)
                        .flex_1()
                        .text_size(px(ui::font(12.5)))
                        .number_of_lines(1)
                        .text_color(ui::ink()),
                )
                .child(
                    text(format!("{}", env.vars.len()))
                        .text_size(px(ui::font(10.5)))
                        .text_color(ui::muted()),
                )
                .into_element(),
        );
    }
    if !envs.is_empty() {
        out.push(
            view()
                .px(px(8.0))
                .pt(px(3.0))
                .child(ui::hint("右键环境可重命名、复制、导出或删除"))
                .into_element(),
        );
    }
    out
}

fn empty_state(title: &'static str, hint: &'static str) -> View {
    view()
        .p(px(16.0))
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .child(
            text(title)
                .text_size(px(ui::font(12.5)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ui::muted()),
        )
        .child(
            text(hint)
                .text_size(px(ui::font(10.5)))
                .text_color(ui::muted()),
        )
}

// ---------------------------------------------------------------------------
// Main area
// ---------------------------------------------------------------------------

fn main_area(ctx: Ctx, wide: impl Fn() -> bool + Copy + 'static) -> impl IntoElement {
    view()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .flex_col()
        .child(
            when(
                move || !wide(),
                move || {
                    view()
                        .h(px(44.0))
                        .px(px(10.0))
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .bg(ui::card())
                        .border_b(px(1.0))
                        .border_b_color(ui::line())
                        .child(ui::icon_button(icons::Menu, "打开导航", move || {
                            ctx.drawer.set(true)
                        }))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex_col()
                                .gap(px(1.0))
                                .child(
                                    text(move || {
                                        ctx.rev.get();
                                        ctx.state.with(|s| s.ws.name.clone())
                                    })
                                    .number_of_lines(1)
                                    .text_size(px(ui::font(13.5)))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(ui::ink()),
                                )
                                .child(
                                    text(move || {
                                        ctx.rev.get();
                                        let team = ctx.state.with(|s| {
                                            s.ws.team(s.ws.active_team)
                                                .map(|t| t.name.clone())
                                                .unwrap_or_else(|| "我的团队".to_string())
                                        });
                                        format!("RustAPI Studio · {team}")
                                    })
                                    .number_of_lines(1)
                                    .text_size(px(ui::font(9.5)))
                                    .text_color(ui::muted()),
                                ),
                        )
                },
            )
            .otherwise(move || Vec::<AnyElement>::new()),
        )
        .child(
            dynamic(move || {
                if ctx.active.get() == TabId::Welcome {
                    Vec::new()
                } else {
                    vec![tab_bar(ctx).into_element()]
                }
            })
            .into_element(),
        )
        .child(view().flex_1().child(dynamic(move || {
            ctx.rev.get();
            let _ = window().width.0;
            match ctx.active.get() {
                TabId::Api(id) => render_api(ctx, id),
                TabId::DataModel(id) => render_data_model(ctx, id),
                TabId::Component(id) => render_component(ctx, id),
                TabId::Suite(id) => render_suite(ctx, id),
                TabId::History => render_history(ctx),
                TabId::Mock => render_mock(ctx),
                TabId::Env => render_env(ctx),
                TabId::Project => render_project(ctx),
                TabId::Welcome => render_welcome(ctx),
            }
        })))
}

fn tab_bar(ctx: Ctx) -> impl IntoElement {
    view()
        .h(px(42.0))
        .w_full()
        .flex_row()
        .items_center()
        .bg(ui::card())
        .border_b(px(1.0))
        .border_b_color(ui::line())
        // The project button sits before the tabs and switches projects in a
        // drop-down instead of leaving the current page for the team home.
        .child(project_switcher(ctx))
        .child(view().w(px(1.0)).h(px(18.0)).mx(px(4.0)).bg(ui::line()))
        .child(scroll().horizontal().flex_1().child(dynamic(move || {
            ctx.rev.get();
            // The project switcher above stands in for the old home tab.
            let tabs: Vec<TabId> = ctx.state.with(|s| {
                s.tabs
                    .iter()
                    .copied()
                    .filter(|t| *t != TabId::Welcome)
                    .collect()
            });
            let active = ctx.active.get();
            let mut out: Vec<AnyElement> = Vec::new();
            for tab in tabs {
                out.push(tab_item(ctx, tab, active == tab));
            }
            if out.is_empty() {
                out.push(
                    view()
                        .px(px(14.0))
                        .items_center()
                        .child(ui::hint("没有打开的接口"))
                        .into_element(),
                );
            }
            out
        })))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .pr(px(6.0))
                // Apifox keeps the environment choice at the right end of the
                // tab strip, not inside the request page.
                .when(window().width.0 >= 700.0, |v| v.child(env_switcher(ctx)))
                .child(ui::icon_button(icons::Plus, "新建接口", move || {
                    let folder = ctx
                        .state
                        .with(|s| s.ws.folders.first().map(|f| f.id).unwrap_or(0));
                    ctx.dialog.set(Dialog::NewApi(folder));
                    ctx.bump();
                })),
        )
}

/// The 项目 control at the start of the tab strip. Pressing it opens a
/// drop-down of the projects so switching one never leaves the page the
/// person is reading for the team home.
fn project_switcher(ctx: Ctx) -> impl IntoElement {
    let open = ctx.project_menu;
    view().child(
        view()
            .element_ref(&ctx.project_anchor)
            .h(px(30.0))
            .px(px(9.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(6.0)))
            .bg(if open.get() && !ctx.project_menu_sidebar.get() {
                ui::primary().opacity(0.10)
            } else {
                AdaptiveColor::TRANSPARENT
            })
            .hover(|s| s.bg(ui::tok("muted")))
            .active(|s| s.opacity(0.7))
            .on_press(move || {
                ctx.project_menu_sidebar.set(false);
                open.update(|v| *v = !*v);
                ctx.method_open.set(false);
                ctx.env_open.set(false);
                ctx.bump();
            })
            .child(ui::icon(icons::Folder, 13.0, ui::primary()))
            .child(
                text("项目")
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::ink()),
            )
            .child(ui::icon(icons::ChevronDown, 10.0, ui::muted())),
    )
}

/// The project list under the 项目 button: every project grouped by team, with
/// the current one marked, plus ways to open the home page or add a project.
fn project_menu(ctx: Ctx, anchor: &ElementRef) -> AnyElement {
    let (teams, active_project, active_team, active_apis) = ctx.state.with(|s| {
        (
            s.ws.teams.clone(),
            s.ws.active_project,
            s.ws.active_team,
            s.ws.apis.len(),
        )
    });
    let total: usize = ctx.state.with(|s| s.ws.projects.len());

    let mut ordered = teams.clone();
    // The team being worked in comes first; the rest stay in their saved
    // order so the list does not jump around between openings.
    ordered.sort_by_key(|t| if t.id == active_team { 0 } else { 1 });

    let multi_team = ordered.len() > 1;
    let mut list = view().flex_col().gap(px(1.0));
    for team in &ordered {
        let projects: Vec<Project> = ctx.state.with(|s| {
            s.ws.projects_in_team(team.id)
                .into_iter()
                .cloned()
                .collect()
        });
        if projects.is_empty() {
            continue;
        }
        if multi_team {
            list = list.child(
                view()
                    .h(px(26.0))
                    .px(px(8.0))
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::icon(icons::Users, 11.0, ui::muted()))
                    .child(
                        text(team.name.clone())
                            .text_size(px(ui::font(10.5)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui::muted()),
                    ),
            );
        }
        for project in projects {
            let selected = project.id == active_project;
            let id = project.id;
            let name = project.name.clone();
            let toast_name = name.clone();
            let count = if selected {
                active_apis
            } else {
                project.data.apis.len()
            };
            let accent = if selected { ui::primary() } else { ui::muted() };
            list = list.child(
                view()
                    .h(px(36.0))
                    .px(px(8.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .rounded(px(ui::round(5.0)))
                    .bg(if selected {
                        ui::primary().opacity(0.08)
                    } else {
                        AdaptiveColor::TRANSPARENT
                    })
                    .hover(|s| s.bg(ui::tok("muted")))
                    .on_press(move || {
                        ctx.project_menu.set(false);
                        if selected {
                            ctx.bump();
                            return;
                        }
                        ctx.open_project(id);
                        ctx.toast(format!("已切换到「{toast_name}」"), ToastKind::Success);
                    })
                    .child(ui::icon(
                        if selected {
                            icons::Check
                        } else {
                            icons::Folder
                        },
                        12.0,
                        accent,
                    ))
                    .child(
                        view()
                            .flex_1()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                text(name)
                                    .number_of_lines(1)
                                    .text_size(px(ui::font(12.0)))
                                    .text_color(if selected { ui::primary() } else { ui::ink() }),
                            )
                            .child(
                                text(format!("{count} 个接口"))
                                    .text_size(px(ui::font(9.5)))
                                    .text_color(ui::muted()),
                            ),
                    ),
            );
        }
    }
    if total == 0 {
        list = list.child(
            view()
                .px(px(8.0))
                .py(px(8.0))
                .child(ui::hint("这个团队还没有项目")),
        );
    }

    let card = view()
        .flex_col()
        .gap(px(1.0))
        .child(
            view()
                .h(px(30.0))
                .px(px(8.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui::caption("切换项目"))
                .child(view().flex_1())
                .child(
                    text(format!("{total} 个项目"))
                        .text_size(px(ui::font(10.0)))
                        .text_color(ui::muted()),
                ),
        )
        .child(scroll().max_h(px(360.0)).child(list))
        .child(ui::divider())
        .child(menu_row("项目管理…", false, move || {
            ctx.project_menu.set(false);
            ctx.open_home(None);
        }))
        .child(menu_row("新建项目", false, move || {
            ctx.project_menu.set(false);
            ctx.dialog.set(Dialog::NewProject(active_team));
            ctx.bump();
        }));

    dropdown_panel(anchor, Align::Start, 300.0, card)
}

fn tab_item(ctx: Ctx, tab: TabId, selected: bool) -> AnyElement {
    let label = tab_label(ctx, tab);
    let icon = tab_icon(tab);
    let pinned = ctx.state.with(|s| s.pinned_tabs.contains(&tab));
    let method = match tab {
        TabId::Api(id) => ctx
            .state
            .with(|s| {
                s.ws.api(id).map(|a| {
                    if a.kind == ApiKind::WebSocket {
                        "WS".to_string()
                    } else {
                        a.method.clone()
                    }
                })
            })
            .unwrap_or_default(),
        _ => String::new(),
    };
    let rail = match tab {
        TabId::Api(_) => Rail::Apis,
        TabId::DataModel(_) => Rail::Apis,
        TabId::Component(_) => Rail::Apis,
        TabId::Suite(_) => Rail::Tests,
        TabId::History => Rail::History,
        TabId::Mock => Rail::Mock,
        TabId::Env => Rail::Env,
        TabId::Project => Rail::Apis,
        TabId::Welcome => Rail::Apis,
    };
    view()
        .h(px(30.0))
        .px(px(9.0))
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .rounded(px(ui::round(6.0)))
        .bg(if selected {
            ui::primary().opacity(0.10)
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|s| s.bg(ui::tok("muted")))
        .on_context_menu(move |event: &ContextMenuEvent| {
            ctx.tab_menu.set(Some((
                tab,
                event.page_position.x.0,
                event.page_position.y.0,
            )));
            ctx.active.set(tab);
            ctx.state.with(|s| s.active = tab);
            ctx.bump();
        })
        .child(
            view()
                .flex_1()
                .h_full()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .on_press(move || {
                    ctx.active.set(tab);
                    ctx.state.with(|s| {
                        s.active = tab;
                        s.rail = rail;
                    });
                    ctx.rail.set(rail);
                    ctx.bump();
                })
                .when(pinned, |v| {
                    v.child(ui::icon(icons::Pin, 10.0, ui::primary()))
                })
                .child(if method.is_empty() {
                    ui::icon(
                        icon,
                        13.0,
                        if selected { ui::primary() } else { ui::muted() },
                    )
                    .into_element()
                } else {
                    ui::method_tag(&method).into_element()
                })
                .child(
                    text(label)
                        .text_size(px(ui::font(12.0)))
                        .text_color(if selected { ui::ink() } else { ui::muted() }),
                ),
        )
        .when(!pinned, |v| {
            v.child(
                view()
                    .w(px(16.0))
                    .h(px(16.0))
                    .items_center()
                    .justify_center()
                    .rounded(px(ui::round(4.0)))
                    .hover(|s| s.bg(ui::line()))
                    .on_press(move || ctx.close_tab(tab))
                    .child(ui::icon(icons::Close, 10.0, ui::muted())),
            )
        })
        .into_element()
}

/// The right-click menu on a tab: pin, close this one, the others, or all.
fn tab_context_menu(ctx: Ctx, tab: TabId, x: f32, y: f32) -> AnyElement {
    let pinned = ctx.state.with(|s| s.pinned_tabs.contains(&tab));
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    card = card
        .child(tree_menu_row(
            icons::Pin,
            if pinned {
                "取消固定标签页"
            } else {
                "固定标签页"
            },
            false,
            move || {
                ctx.tab_menu.set(None);
                ctx.toggle_pin_tab(tab);
            },
        ))
        .child(ui::divider())
        .child(tree_menu_row(
            icons::Close,
            "关闭当前标签页",
            false,
            move || {
                ctx.tab_menu.set(None);
                ctx.close_tab(tab);
            },
        ))
        .child(tree_menu_row(
            icons::Layers,
            "关闭其它标签页",
            false,
            move || {
                ctx.tab_menu.set(None);
                ctx.close_other_tabs(tab);
            },
        ))
        .child(tree_menu_row(
            icons::Trash,
            "关闭全部标签页",
            true,
            move || {
                ctx.tab_menu.set(None);
                ctx.close_all_tabs();
            },
        ));
    let anchor = point(px(x), px(y));
    overlay()
        .anchor_point(move || anchor)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .w(px(202.0))
        .p(px(4.0))
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .shadow_lg()
        .child(card)
        .into_element()
}

fn tab_menu_scrim(ctx: Ctx) -> AnyElement {
    overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .on_press(move || {
            ctx.tab_menu.set(None);
            ctx.bump();
        })
        .into_element()
}

/// The right-click menu on an environment: rename, duplicate, export, make
/// current, delete. It is rendered at the root so it sits above the
/// 环境管理 dialog as well as the normal environment sidebar.
fn env_menu_host(ctx: Ctx) -> AnyElement {
    dynamic(move || {
        // Inside a dialog the menu is drawn by dialog_host's own layer, so
        // this non-dialog host stays out of the way.
        if ctx.dialog.get() != Dialog::None {
            return Vec::<AnyElement>::new();
        }
        let Some((id, x, y)) = ctx.env_menu.get() else {
            return Vec::<AnyElement>::new();
        };
        vec![env_menu_scrim(ctx), env_context_menu(ctx, id, x, y)]
    })
    .into_element()
}

fn env_menu_scrim(ctx: Ctx) -> AnyElement {
    overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .on_press(move || {
            ctx.env_menu.set(None);
            ctx.bump();
        })
        .into_element()
}

fn env_context_menu(ctx: Ctx, id: Id, x: f32, y: f32) -> AnyElement {
    if ctx.state.with(|s| s.ws.env(id).is_none()) {
        return view().into_element();
    }
    let is_active = ctx.state.with(|s| s.ws.active_env == Some(id));
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));

    card = card
        .child(tree_menu_row(
            icons::Edit,
            "重命名环境",
            false,
            move || {
                let back = ctx.dialog.get() == Dialog::Environments;
                ctx.env_menu.set(None);
                ctx.dialog.set(Dialog::RenameEnv { id, back });
                ctx.bump();
            },
        ))
        .child(tree_menu_row(
            icons::Copy,
            "复制环境",
            false,
            move || {
                let new_id = ctx.state.with(|s| s.ws.duplicate_environment(id));
                ctx.env_menu.set(None);
                if let Some(new_id) = new_id {
                    ctx.state.with(|s| {
                        s.env_selected = Some(new_id);
                        s.env_tab = EnvTab::Environment;
                        if s.ws.active_env.is_none() {
                            s.ws.active_env = Some(new_id);
                        }
                        s.touch();
                    });
                    ctx.save();
                    ctx.toast("已复制环境，可在副本上继续编辑", ToastKind::Success);
                }
                ctx.bump();
            },
        ))
        .child(tree_menu_row(
            icons::Download,
            "导出环境",
            false,
            move || {
                let exported = ctx.state.with(|s| {
                    s.ws.env(id).map(|env| {
                        (
                            env.name.clone(),
                            serde_json::to_string_pretty(&crate::exporter::environment_json(env))
                                .unwrap_or_default(),
                        )
                    })
                });
                let Some((name, text)) = exported else {
                    ctx.env_menu.set(None);
                    ctx.toast("这个环境已经不存在了", ToastKind::Error);
                    ctx.bump();
                    return;
                };
                // Ask for the destination while the press is still being
                // handled, then write the document once the panel answers.
                let request = request_export_environment(&name);
                ctx.env_menu.set(None);
                Owner::detached().run(|| {
                    spawn(async move {
                        match request.await {
                            Ok(Some(path)) => match std::fs::write(&path, text) {
                                Ok(()) => ctx.toast(
                                    format!("环境“{name}”已导出到 {}", path.display()),
                                    ToastKind::Success,
                                ),
                                Err(error) => ctx
                                    .toast(format!("无法写入导出文件：{error}"), ToastKind::Error),
                            },
                            Ok(None) => {}
                            Err(error) => {
                                ctx.toast(format!("无法打开保存面板：{error}"), ToastKind::Error)
                            }
                        }
                        ctx.bump();
                    });
                });
            },
        ))
        .child(ui::divider());
    if !is_active {
        card = card.child(tree_menu_row(
            icons::Check,
            "设为当前环境",
            false,
            move || {
                ctx.state.with(|s| {
                    s.ws.active_env = Some(id);
                    s.env_selected = Some(id);
                    s.touch();
                });
                ctx.env_menu.set(None);
                ctx.save();
                ctx.toast("已切换当前环境", ToastKind::Success);
                ctx.bump();
            },
        ));
    }
    card = card.child(ui::divider()).child(tree_menu_row(
        icons::Trash,
        "删除环境",
        true,
        move || {
            let back = ctx.dialog.get() == Dialog::Environments;
            ctx.env_menu.set(None);
            ctx.dialog.set(Dialog::DeleteEnv { id, back });
            ctx.bump();
        },
    ));

    // Keep the menu on screen: near the right edge it opens leftwards, and
    // in the lower part of the window it opens upwards.
    let window_size = window();
    let x = x.clamp(8.0, (window_size.width.0 - 230.0).max(8.0));
    let above = y > window_size.height.0 * 0.62;
    let anchor = point(px(x), px(y));
    overlay()
        .anchor_point(move || anchor)
        .placement(if above {
            Placement::Top
        } else {
            Placement::Bottom
        })
        .align(Align::Start)
        .w(px(214.0))
        .p(px(4.0))
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .shadow_lg()
        .child(card)
        .into_element()
}

fn body_kind_scrim(ctx: Ctx) -> AnyElement {
    overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .on_press(move || {
            ctx.body_kind_menu.set(None);
            ctx.bump();
        })
        .into_element()
}

/// Walk a request row path: top-level rows, then array elements / object
/// fields, recursively.
fn row_at<'a>(rows: &'a [KvRow], path: &[usize]) -> Option<&'a KvRow> {
    let (first, rest) = path.split_first()?;
    let row = rows.get(*first)?;
    if rest.is_empty() {
        Some(row)
    } else {
        row_at(&row.children, rest)
    }
}

fn row_at_mut<'a>(rows: &'a mut Vec<KvRow>, path: &[usize]) -> Option<&'a mut KvRow> {
    let (first, rest) = path.split_first()?;
    let row = rows.get_mut(*first)?;
    if rest.is_empty() {
        Some(row)
    } else {
        row_at_mut(&mut row.children, rest)
    }
}

fn remove_row_at(rows: &mut Vec<KvRow>, path: &[usize]) -> bool {
    let Some((first, rest)) = path.split_first() else {
        return false;
    };
    if rest.is_empty() {
        if *first < rows.len() {
            rows.remove(*first);
            return true;
        }
        return false;
    }
    rows.get_mut(*first)
        .map(|row| remove_row_at(&mut row.children, rest))
        .unwrap_or(false)
}

fn response_field_at<'a>(fields: &'a [ResponseField], path: &[usize]) -> Option<&'a ResponseField> {
    let (first, rest) = path.split_first()?;
    let field = fields.get(*first)?;
    if rest.is_empty() {
        Some(field)
    } else {
        response_field_at(&field.children, rest)
    }
}

fn response_field_at_mut<'a>(
    fields: &'a mut Vec<ResponseField>,
    path: &[usize],
) -> Option<&'a mut ResponseField> {
    let (first, rest) = path.split_first()?;
    let field = fields.get_mut(*first)?;
    if rest.is_empty() {
        Some(field)
    } else {
        response_field_at_mut(&mut field.children, rest)
    }
}

fn remove_response_field(fields: &mut Vec<ResponseField>, path: &[usize]) -> bool {
    let Some((first, rest)) = path.split_first() else {
        return false;
    };
    if rest.is_empty() {
        if *first < fields.len() {
            fields.remove(*first);
            return true;
        }
        return false;
    }
    fields
        .get_mut(*first)
        .map(|field| remove_response_field(&mut field.children, rest))
        .unwrap_or(false)
}

fn apply_kind(ctx: Ctx, menu: &KindMenu, kind: &str) {
    ctx.state.with(|s| {
        match menu {
            KindMenu::Row {
                api, area, path, ..
            } => {
                if let Some(a) = s.ws.api_mut(*api) {
                    let rows = match area {
                        RowArea::Params => &mut a.params,
                        RowArea::Body => &mut a.body_rows,
                        RowArea::Cookies => &mut a.cookies,
                    };
                    if let Some(row) = row_at_mut(rows, path) {
                        let previous = row.kind.clone();
                        row.kind = kind.to_string();
                        if kind == "array" && row.children.is_empty() {
                            row.children.push(KvRow::empty());
                        }
                        if kind == "object" && row.children.is_empty() {
                            row.children.push(KvRow::empty());
                        }
                        if previous != kind && kind != "array" && kind != "object" {
                            row.children.clear();
                        }
                    }
                }
            }
            KindMenu::Response {
                api,
                response,
                path,
                ..
            } => {
                if let Some(a) = s.ws.api_mut(*api) {
                    if let Some(resp) = a.responses.get_mut(*response) {
                        if let Some(field) = response_field_at_mut(&mut resp.fields, path) {
                            let previous = field.kind.clone();
                            field.kind = kind.to_string();
                            if kind == "array" && field.children.is_empty() {
                                field.children.push(ResponseField::new("item", "string"));
                            }
                            if kind == "object" && field.children.is_empty() {
                                field.children.push(ResponseField::new("field", "string"));
                            }
                            if previous != kind && kind != "array" && kind != "object" {
                                field.children.clear();
                            }
                        }
                    }
                }
            }
        }
        s.touch();
    });
    ctx.body_kind_menu.set(None);
    ctx.bump();
}

/// The type list a row can choose: string / integer / boolean / number /
/// file / array / object / 引用模型.
fn kind_popup(ctx: Ctx, menu: KindMenu) -> AnyElement {
    let (current, x, y) = match &menu {
        KindMenu::Row {
            api,
            area,
            path,
            x,
            y,
        } => {
            let current = ctx.state.with(|s| {
                s.ws.api(*api)
                    .map(|a| match area {
                        RowArea::Params => row_at(&a.params, path),
                        RowArea::Body => row_at(&a.body_rows, path),
                        RowArea::Cookies => row_at(&a.cookies, path),
                    })
                    .flatten()
                    .map(|r| r.kind.clone())
                    .unwrap_or_default()
            });
            (current, *x, *y)
        }
        KindMenu::Response {
            api,
            response,
            path,
            x,
            y,
        } => {
            let current = ctx.state.with(|s| {
                s.ws.api(*api)
                    .and_then(|a| a.responses.get(*response))
                    .and_then(|r| response_field_at(&r.fields, path))
                    .map(|f| f.kind.clone())
                    .unwrap_or_default()
            });
            (current, *x, *y)
        }
    };
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    for kind in PARAM_TYPES {
        let selected = current == kind;
        let menu_for_row = menu.clone();
        card = card.child(tree_menu_row(icons::Code, kind, selected, move || {
            apply_kind(ctx, &menu_for_row, kind);
        }));
    }
    let anchor = point(px(x), px(y));
    overlay()
        .anchor_point(move || anchor)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .w(px(154.0))
        .p(px(4.0))
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .shadow_lg()
        .child(card)
        .into_element()
}

fn kind_box(ctx: Ctx, kind: &str, menu: KindMenu, width: f32) -> impl IntoElement {
    let kind = if kind.trim().is_empty() {
        "string".to_string()
    } else {
        kind.to_string()
    };
    view()
        .w(px(width))
        .h(px(28.0))
        .px(px(7.0))
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .rounded(px(ui::round(5.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .hover(|s| s.bg(ui::tok("muted")))
        .on_press(move |event: &PressEvent| {
            let mut next = menu.clone();
            match &mut next {
                KindMenu::Row { x, y, .. } | KindMenu::Response { x, y, .. } => {
                    *x = event.page_position.x.0;
                    *y = event.page_position.y.0;
                }
            }
            ctx.body_kind_menu.set(Some(next));
            ctx.bump();
        })
        .child(
            text(kind)
                .flex_1()
                .text_size(px(ui::font(11.0)))
                .text_color(ui::ink()),
        )
        .child(ui::icon(icons::ChevronDown, 10.0, ui::muted()))
}

fn tab_label(ctx: Ctx, tab: TabId) -> String {
    match tab {
        TabId::Welcome => "项目".to_string(),
        TabId::Project => "项目概览".to_string(),
        TabId::Api(id) => ctx
            .state
            .with(|s| s.ws.api(id).map(|a| a.name.clone()))
            .unwrap_or_else(|| "接口".to_string()),
        TabId::DataModel(id) => ctx
            .state
            .with(|s| s.ws.data_model(id).map(|m| m.name.clone()))
            .unwrap_or_else(|| "数据模型".to_string()),
        TabId::Component(id) => ctx
            .state
            .with(|s| s.ws.component(id).map(|c| c.name.clone()))
            .unwrap_or_else(|| "组件".to_string()),
        TabId::Suite(id) => ctx
            .state
            .with(|s| s.ws.suite(id).map(|x| x.name.clone()))
            .unwrap_or_else(|| "测试场景".to_string()),
        TabId::History => "请求历史".to_string(),
        TabId::Mock => "Mock 服务".to_string(),
        TabId::Env => "环境变量".to_string(),
    }
}

fn tab_icon(tab: TabId) -> nsh_icon::Icon {
    match tab {
        TabId::Welcome => icons::Users,
        TabId::Project => icons::Layers,
        TabId::Api(_) => icons::File,
        TabId::DataModel(_) => icons::Database,
        TabId::Component(_) => icons::Layers,
        TabId::Suite(_) => icons::Play,
        TabId::History => icons::History,
        TabId::Mock => icons::Database,
        TabId::Env => icons::Globe,
    }
}

// ---------------------------------------------------------------------------
// Empty project workspace
// ---------------------------------------------------------------------------

/// The page shown after entering a project that has no interface to select.
/// It keeps the project, its module tree and the create/import actions on
/// screen instead of bouncing back to the team home.
fn render_project(ctx: Ctx) -> AnyElement {
    let compact = window().width.0 < 760.0;
    let (id, name, description, modules, apis, models, components) = ctx.state.with(|s| {
        let project = s.ws.project(s.ws.active_project);
        (
            s.ws.active_project,
            project
                .map(|p| p.name.clone())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| s.ws.name.clone()),
            project.map(|p| p.description.clone()).unwrap_or_default(),
            s.ws.modules.len(),
            s.ws.apis.len(),
            s.ws.data_models.len(),
            s.ws.components.len(),
        )
    });
    let title = if name.trim().is_empty() {
        "未命名项目".to_string()
    } else {
        name
    };
    let initial = team_initial(&title);
    let empty_title = if modules == 0 {
        "这个项目还没有模块"
    } else {
        "这个项目还没有接口"
    };
    let empty_hint = if modules == 0 {
        "新建第一个模块来整理接口，或直接新建接口——会自动放进默认模块。"
    } else {
        "从左侧目录树或下面的按钮新建接口，也可以导入 OpenAPI / Postman / cURL。"
    };

    let new_api = move || {
        let root = ctx.state.with(|s| project_root(s));
        ctx.dialog.set(Dialog::NewApi(root));
        ctx.bump();
    };
    let import = move || {
        ctx.state.with(|s| {
            s.import_module = project_root(s);
            s.import_folder = None;
        });
        ctx.dialog.set(Dialog::Import);
        ctx.bump();
    };
    let new_module = move || {
        ctx.dialog.set(Dialog::NewModule);
        ctx.bump();
    };
    let settings = move || {
        ctx.dialog.set(Dialog::EditProject(id));
        ctx.bump();
    };

    let heading = view()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            view()
                .w(px(44.0))
                .h(px(44.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(px(ui::round(11.0)))
                .bg(ui::primary().opacity(0.12))
                .child(
                    text(initial)
                        .text_size(px(ui::font(17.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::primary()),
                ),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_col()
                .gap(px(2.0))
                .child(
                    text(title.clone())
                        .number_of_lines(1)
                        .text_size(px(ui::font(20.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink()),
                )
                .child(
                    text(format!(
                        "{modules} 个模块 · {apis} 个接口 · {models} 个数据模型 · {components} 个组件"
                    ))
                    .text_size(px(ui::font(11.5)))
                    .text_color(ui::muted()),
                ),
        );

    let actions = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui::outline_button("项目设置", settings))
        .child(ui::outline_button("导入接口", import))
        .child(ui::primary_button("新建接口", new_api));

    let header = if compact {
        view()
            .flex_col()
            .items_start()
            .gap(px(12.0))
            .child(heading)
            .child(actions)
            .into_element()
    } else {
        view()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(view().flex_1().min_w(px(0.0)).child(heading))
            .child(actions)
            .into_element()
    };

    let empty = view()
        .w_full()
        .p(px(34.0))
        .flex_col()
        .items_center()
        .gap(px(10.0))
        .rounded(px(ui::round(12.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .child(
            view()
                .w(px(52.0))
                .h(px(52.0))
                .items_center()
                .justify_center()
                .rounded(px(ui::round(14.0)))
                .bg(ui::primary().opacity(0.10))
                .child(ui::icon(icons::File, 24.0, ui::primary())),
        )
        .child(
            text(empty_title)
                .text_size(px(ui::font(15.5)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::ink()),
        )
        .child(
            text(empty_hint)
                .text_size(px(ui::font(12.0)))
                .text_color(ui::muted()),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .mt(px(6.0))
                .child(ui::outline_button("新建模块", new_module))
                .child(ui::primary_button("新建接口", new_api)),
        )
        .child(
            text("接口地址支持 {{变量}}，发送时按当前环境解析。")
                .text_size(px(ui::font(10.5)))
                .text_color(ui::muted()),
        );

    let description_card = view()
        .w_full()
        .p(px(18.0))
        .flex_col()
        .gap(px(6.0))
        .rounded(px(ui::round(10.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .child(ui::caption("项目说明"))
        .child(
            text(if description.trim().is_empty() {
                "还没有项目描述，可以在「项目设置」里补充。".to_string()
            } else {
                description
            })
            .text_size(px(ui::font(12.5)))
            .text_color(ui::muted()),
        );

    scroll()
        .child(
            view()
                .w_full()
                .p(px(if compact { 18.0 } else { 28.0 }))
                .items_start()
                .child(
                    view()
                        .w_full()
                        .max_w(px(1120.0))
                        .flex_col()
                        .gap(px(16.0))
                        .child(header)
                        .child(empty)
                        .child(description_card),
                ),
        )
        .into_element()
}

// ---------------------------------------------------------------------------
// Welcome
// ---------------------------------------------------------------------------

fn render_welcome(ctx: Ctx) -> AnyElement {
    let compact = window().width.0 < 640.0;
    let (teams, browse_team, active_project) = ctx.state.with(|s| {
        (
            s.ws.teams.clone(),
            if s.ws.teams.iter().any(|t| t.id == s.browse_team) {
                s.browse_team
            } else {
                s.ws.active_team
            },
            s.ws.active_project,
        )
    });
    let current_team = teams.iter().find(|t| t.id == browse_team).cloned();
    let projects: Vec<Project> = ctx.state.with(|s| {
        s.ws.projects_in_team(browse_team)
            .into_iter()
            .cloned()
            .collect()
    });
    let team_name = current_team
        .as_ref()
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "我的团队".to_string());
    let team_count = teams.len();
    let project_count = projects.len();

    let team_panel = {
        let mut panel = view()
            .w(px(if compact { 64.0 } else { 226.0 }))
            .h_full()
            .flex_shrink_0()
            .flex_col()
            .gap(px(4.0))
            .px(px(if compact { 8.0 } else { 12.0 }))
            .py(px(14.0))
            .bg(ui::card())
            .border_r(px(1.0))
            .border_r_color(ui::line());
        if !compact {
            panel = panel
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(9.0))
                        .px(px(4.0))
                        .pb(px(16.0))
                        .child(
                            view()
                                .w(px(30.0))
                                .h(px(30.0))
                                .items_center()
                                .justify_center()
                                .rounded(px(ui::round(8.0)))
                                .bg(ui::primary())
                                .child(ui::icon(icons::Zap, 15.0, ui::tok("primary-foreground"))),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(1.0))
                                .child(
                                    text("RustAPI Studio")
                                        .text_size(px(ui::font(13.0)))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(ui::ink()),
                                )
                                .child(
                                    text("接口协作工作台")
                                        .text_size(px(ui::font(10.0)))
                                        .text_color(ui::muted()),
                                ),
                        ),
                )
                .child(
                    view()
                        .h(px(28.0))
                        .px(px(4.0))
                        .flex_row()
                        .items_center()
                        .child(ui::caption("团队"))
                        .child(view().flex_1())
                        .child(
                            text(format!("{team_count}"))
                                .text_size(px(ui::font(10.0)))
                                .text_color(ui::muted()),
                        ),
                );
        }
        for team in &teams {
            let id = team.id;
            let selected = id == browse_team;
            let count = ctx.state.with(|s| s.ws.projects_in_team(id).len());
            let name = team.name.clone();
            let initial = team_initial(&name);
            let mut row = view()
                .h(px(38.0))
                .px(px(if compact { 4.0 } else { 7.0 }))
                .flex_row()
                .items_center()
                .gap(px(9.0))
                .rounded(px(ui::round(7.0)))
                .bg(if selected {
                    ui::primary().opacity(0.10)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|s| s.bg(ui::tok("muted")))
                .label(format!("团队：{name}"))
                .on_press(move || {
                    ctx.state.with(|s| s.browse_team = id);
                    ctx.bump();
                })
                .child(
                    view()
                        .w(px(26.0))
                        .h(px(26.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(7.0)))
                        .bg(if selected {
                            ui::primary()
                        } else {
                            ui::primary().opacity(0.13)
                        })
                        .child(
                            text(initial)
                                .text_size(px(ui::font(11.0)))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if selected {
                                    ui::tok("primary-foreground")
                                } else {
                                    ui::primary()
                                }),
                        ),
                );
            if !compact {
                row = row
                    .child(
                        text(name)
                            .flex_1()
                            .number_of_lines(1)
                            .text_size(px(ui::font(12.5)))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(ui::ink()),
                    )
                    .child(
                        text(format!("{count}"))
                            .text_size(px(ui::font(10.0)))
                            .text_color(ui::muted()),
                    );
            }
            panel = panel.child(row);
        }
        panel = panel.child(
            view()
                .h(px(36.0))
                .px(px(if compact { 4.0 } else { 7.0 }))
                .flex_row()
                .items_center()
                .gap(px(9.0))
                .rounded(px(ui::round(7.0)))
                .hover(|s| s.bg(ui::tok("muted")))
                .label("新建团队")
                .on_press(move || {
                    ctx.dialog.set(Dialog::NewTeam);
                    ctx.bump();
                })
                .child(
                    view()
                        .w(px(26.0))
                        .h(px(26.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(7.0)))
                        .border(px(1.0))
                        .border_color(ui::line())
                        .child(ui::icon(icons::Plus, 13.0, ui::primary())),
                )
                .when(!compact, |v| {
                    v.child(
                        text("新建团队")
                            .text_size(px(ui::font(12.0)))
                            .text_color(ui::primary()),
                    )
                }),
        );
        panel = panel.child(view().flex_1());
        if !compact {
            panel = panel.child(ui::divider()).child(
                view().px(px(4.0)).py(px(9.0)).child(
                    text("数据保存在本机")
                        .text_size(px(ui::font(9.5)))
                        .text_color(ui::muted()),
                ),
            );
        }
        panel.into_element()
    };

    let mut content = view().flex_col().items_start().gap(px(22.0));
    let team_avatar = view()
        .w(px(44.0))
        .h(px(44.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(ui::round(11.0)))
        .bg(ui::primary().opacity(0.12))
        .child(
            text(
                current_team
                    .as_ref()
                    .map(|t| team_initial(&t.name))
                    .unwrap_or_else(|| "团".to_string()),
            )
            .text_size(px(ui::font(18.0)))
            .font_weight(FontWeight::BOLD)
            .text_color(ui::primary()),
        );
    let team_title = view()
        .min_w(px(0.0))
        .flex_col()
        .gap(px(2.0))
        .child(
            text(team_name.clone())
                .text_size(px(ui::font(if compact { 18.0 } else { 22.0 })))
                .font_weight(FontWeight::BOLD)
                .text_color(ui::ink()),
        )
        .child(
            text(format!(
                "{project_count} 个项目 · 本地团队空间 · 所有接口与 Mock 数据都保存在这台设备"
            ))
            .text_size(px(ui::font(11.5)))
            .text_color(ui::muted()),
        );
    let team_actions = view()
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .child(ui::outline_button("团队设置", move || {
            ctx.dialog.set(Dialog::EditTeam(browse_team));
            ctx.bump();
        }))
        .child(ui::primary_button("新建项目", move || {
            ctx.dialog.set(Dialog::NewProject(browse_team));
            ctx.bump();
        }));
    if compact {
        content = content.child(
            view()
                .flex_col()
                .items_start()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(team_avatar)
                        .child(team_title),
                )
                .child(team_actions),
        );
    } else {
        content = content.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(team_avatar)
                .child(view().flex_1().child(team_title))
                .child(team_actions),
        );
    }

    content = content.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                text("项目")
                    .text_size(px(ui::font(14.0)))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui::ink()),
            )
            .child(
                text(format!("{project_count}"))
                    .text_size(px(ui::font(10.5)))
                    .text_color(ui::muted()),
            )
            .child(view().flex_1())
            .child(
                text("点按卡片进入项目")
                    .text_size(px(ui::font(10.5)))
                    .text_color(ui::muted()),
            ),
    );

    let card_width = if compact {
        (window().width.0 - 64.0 - 48.0).max(240.0)
    } else {
        260.0
    };
    let mut grid = view()
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(12.0));
    for project in &projects {
        grid = grid.child(project_card(ctx, project, active_project, card_width));
    }
    grid = grid.child(new_project_card(ctx, browse_team, &team_name, card_width));
    content = content.child(grid);

    if projects.iter().any(|p| p.id == active_project) && ctx.state.with(|s| !s.ws.apis.is_empty())
    {
        content = content.child(
            view()
                .flex_col()
                .gap(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            text("继续编辑")
                                .text_size(px(ui::font(13.0)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui::ink()),
                        )
                        .child(
                            text("当前项目")
                                .text_size(px(ui::font(10.5)))
                                .text_color(ui::muted()),
                        ),
                )
                .child(recent_apis(ctx)),
        );
    }

    view()
        .flex_1()
        .w_full()
        .h_full()
        .flex_row()
        .bg(ui::page())
        .child(team_panel)
        .child(
            scroll().flex_1().items_start().child(
                view()
                    .w_full()
                    .items_start()
                    .p(px(if compact { 16.0 } else { 28.0 }))
                    .child(
                        view()
                            .w_full()
                            .max_w(px(1120.0))
                            .items_start()
                            .child(content),
                    ),
            ),
        )
        .into_element()
}

fn project_card(ctx: Ctx, project: &Project, active_project: Id, width: f32) -> AnyElement {
    let id = project.id;
    let name = project.name.clone();
    let description = project.description.clone();
    let initial = team_initial(&name);
    let (modules, apis) = ctx.state.with(|s| s.ws.project_counts(project));
    let is_active = id == active_project;
    let updated = if project.updated_at.trim().is_empty() {
        "刚刚".to_string()
    } else {
        project.updated_at.clone()
    };
    view()
        .w(px(width))
        .h(px(158.0))
        .p(px(14.0))
        .flex_col()
        .gap(px(7.0))
        .rounded(px(ui::round(10.0)))
        .bg(ui::card())
        .border(px(if is_active { 1.5 } else { 1.0 }))
        .border_color(if is_active {
            ui::primary().opacity(0.5)
        } else {
            ui::line()
        })
        .hover(|s| s.border_color(ui::primary().opacity(0.55)))
        .label(format!("项目：{name}"))
        .on_press(move || ctx.open_project(id))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    view()
                        .w(px(34.0))
                        .h(px(34.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(9.0)))
                        .bg(ui::primary().opacity(0.12))
                        .child(
                            text(initial)
                                .text_size(px(ui::font(14.0)))
                                .font_weight(FontWeight::BOLD)
                                .text_color(ui::primary()),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(5.0))
                                .child(
                                    text(name)
                                        .flex_1()
                                        .number_of_lines(1)
                                        .text_size(px(ui::font(13.5)))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(ui::ink()),
                                )
                                .when(is_active, |v| v.child(ui::badge("当前", ui::primary()))),
                        )
                        .child(
                            text(format!("{modules} 个模块 · {apis} 个接口"))
                                .text_size(px(ui::font(10.0)))
                                .text_color(ui::muted()),
                        ),
                )
                .child(ui::icon_button(icons::More, "项目设置", move || {
                    ctx.dialog.set(Dialog::EditProject(id));
                    ctx.bump();
                })),
        )
        .child(
            text(if description.trim().is_empty() {
                "还没有项目描述".to_string()
            } else {
                description
            })
            .number_of_lines(2)
            .text_size(px(ui::font(11.5)))
            .text_color(ui::muted()),
        )
        .child(view().flex_1())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(ui::icon(icons::Clock, 11.0, ui::muted()))
                .child(
                    text(format!("更新于 {updated}"))
                        .text_size(px(ui::font(9.5)))
                        .text_color(ui::muted()),
                )
                .child(view().flex_1())
                .child(
                    // The arrow is its own target: pressing just the arrow
                    // enters the project instead of relying on the card's
                    // larger press area.
                    button()
                        .w(px(24.0))
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(5.0)))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .active(|s| s.opacity(0.6))
                        .accessibility_label("进入项目")
                        .on_press(move || ctx.open_project(id))
                        .child(ui::icon(icons::ChevronRight, 13.0, ui::primary())),
                ),
        )
        .into_element()
}

fn new_project_card(ctx: Ctx, team: Id, team_name: &str, width: f32) -> AnyElement {
    let label = team_name.to_string();
    view()
        .w(px(width))
        .h(px(158.0))
        .items_center()
        .justify_center()
        .flex_col()
        .gap(px(7.0))
        .rounded(px(ui::round(10.0)))
        .border(px(1.0))
        .border_color(ui::line())
        .bg(ui::page())
        .hover(|s| {
            s.bg(ui::tok("muted"))
                .border_color(ui::primary().opacity(0.5))
        })
        .label("新建项目")
        .on_press(move || {
            ctx.dialog.set(Dialog::NewProject(team));
            ctx.bump();
        })
        .child(
            view()
                .w(px(34.0))
                .h(px(34.0))
                .items_center()
                .justify_center()
                .rounded(px(ui::round(17.0)))
                .bg(ui::primary().opacity(0.10))
                .child(ui::icon(icons::Plus, 16.0, ui::primary())),
        )
        .child(
            text("新建项目")
                .text_size(px(ui::font(12.5)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::primary()),
        )
        .child(
            text(format!("在「{label}」下创建"))
                .number_of_lines(1)
                .text_size(px(ui::font(9.5)))
                .text_color(ui::muted()),
        )
        .into_element()
}

fn recent_apis(ctx: Ctx) -> View {
    let apis = ctx
        .state
        .with(|s| s.ws.apis.iter().take(5).cloned().collect::<Vec<_>>());
    let mut list = view().flex_col().gap(px(4.0));
    for api in apis {
        let id = api.id;
        let method = api.method.clone();
        let name = api.name.clone();
        let url = api.url.clone();
        list = list.child(
            view()
                .h(px(40.0))
                .px(px(10.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .rounded(px(ui::round(7.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || ctx.open_api(id))
                .child(ui::method_tag(&method))
                .child(
                    text(name)
                        .text_size(px(ui::font(12.5)))
                        .text_color(ui::ink()),
                )
                .child(view().flex_1())
                .child(
                    text(url)
                        .number_of_lines(1)
                        .text_size(px(ui::font(10.5)))
                        .text_color(ui::muted()),
                ),
        );
    }
    list
}

// ---------------------------------------------------------------------------
// API editor
// ---------------------------------------------------------------------------

fn resolved_ws_url(ctx: Ctx, api: &ApiDef) -> String {
    let env = ctx.active_env();
    // A WebSocket interface follows the same rule as an HTTP one: a relative
    // path is appended to the environment's 前置 URL before the handshake.
    let url = crate::http::resolve_request_url(api.url.trim(), env.as_ref());
    if let Some(rest) = url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        url
    }
}

fn connect_ws(ctx: Ctx, id: Id) {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return;
    };
    let mut url = resolved_ws_url(ctx, &api);
    if !(url.starts_with("ws://") || url.starts_with("wss://")) {
        ctx.toast(
            "WebSocket 地址需要以 ws:// 或 wss:// 开头",
            ToastKind::Error,
        );
        return;
    }
    // The handshake is a request too: resolve variables and attach the
    // project's 全局参数 so a shared token header also reaches sockets.
    let (env, global_params) = ctx
        .state
        .with(|s| (s.ws.request_environment(), s.ws.global_params.clone()));
    let mut headers: Vec<(String, String)> = api
        .headers
        .iter()
        .filter(|h| h.enabled && !h.key.trim().is_empty())
        .map(|h| {
            (
                h.key.trim().to_string(),
                crate::http::resolve_vars(h.value.trim(), env.as_ref()),
            )
        })
        .collect();
    let globals = crate::http::effective_global_params(&api, &global_params);
    crate::http::apply_global_params(&mut url, &mut headers, &globals, env.as_ref());
    ctx.state.with(|s| {
        s.ws_sessions.retain(|session| session.api_id != id);
        s.ws_sessions.push(WsSession::connect(id, &url, headers));
    });
    ctx.toast(format!("正在连接 {url}"), ToastKind::Info);
    ctx.bump();
}

fn disconnect_ws(ctx: Ctx, id: Id) {
    ctx.state.with(|s| {
        if let Some(session) = s.ws_session_mut(id) {
            session.close();
        }
    });
    ctx.toast("WebSocket 已断开", ToastKind::Info);
    ctx.bump();
}

fn render_websocket(ctx: Ctx, id: Id) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let url = resolved_ws_url(ctx, &api);
    let (status, log) = ctx.state.with(|s| {
        let session = s.ws_session(id);
        (
            session.map(|x| x.status.clone()),
            session.map(|x| x.log.clone()).unwrap_or_default(),
        )
    });
    let connected = status.as_ref().map(|s| s.connected()).unwrap_or(false);
    let status_label = status
        .as_ref()
        .map(|s| s.label().to_string())
        .unwrap_or_else(|| "未连接".to_string());
    let status_color = match &status {
        Some(WsStatus::Connected) => ui::tok("success"),
        Some(WsStatus::Connecting) => ui::tok("warning"),
        Some(WsStatus::Error(_)) => ui::tok("destructive"),
        _ => ui::muted(),
    };
    let error = match &status {
        Some(WsStatus::Error(error)) => Some(error.clone()),
        _ => None,
    };

    let mut transcript = view().flex_col().gap(px(5.0));
    if log.is_empty() {
        transcript = transcript.child(ui::hint(
            "还没有消息。点“连接”后，收到的服务端消息会显示在这里。",
        ));
    } else {
        for item in log.iter().rev().take(120).rev() {
            let color = match item.kind.as_str() {
                "sent" => ui::primary(),
                "received" => ui::tok("success"),
                "error" => ui::tok("destructive"),
                _ => ui::muted(),
            };
            let arrow = match item.kind.as_str() {
                "sent" => "↑",
                "received" => "↓",
                "error" => "!",
                _ => "·",
            };
            transcript = transcript.child(
                view()
                    .flex_row()
                    .items_start()
                    .gap(px(7.0))
                    .child(
                        text(item.at.clone())
                            .text_size(px(ui::font(10.0)))
                            .font_family(ui::mono())
                            .text_color(ui::muted()),
                    )
                    .child(
                        text(arrow)
                            .text_size(px(ui::font(11.0)))
                            .font_family(ui::mono())
                            .text_color(color),
                    )
                    .child(
                        text(item.text.clone())
                            .flex_1()
                            .text_size(px(ui::font(12.0)))
                            .font_family(ui::mono())
                            .text_color(if item.kind == "system" {
                                ui::muted()
                            } else {
                                ui::ink()
                            }),
                    ),
            );
        }
    }

    view()
        .flex_col()
        .gap(px(12.0))
        .child(
            view()
                .p(px(14.0))
                .rounded(px(ui::round(10.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .flex_col()
                .gap(px(9.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui::dot(status_color))
                        .child(
                            text(status_label)
                                .text_size(px(ui::font(13.0)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(status_color),
                        )
                        .child(
                            text(url)
                                .flex_1()
                                .number_of_lines(1)
                                .text_size(px(ui::font(11.0)))
                                .font_family(ui::mono())
                                .text_color(ui::muted()),
                        )
                        .child(ui::outline_button("清空记录", move || {
                            ctx.state.with(|s| {
                                if let Some(session) = s.ws_session_mut(id) {
                                    session.log.clear();
                                }
                            });
                            ctx.bump();
                        }))
                        .child(if connected {
                            ui::primary_button("断开", move || disconnect_ws(ctx, id))
                                .into_element()
                        } else {
                            ui::primary_button("连接", move || connect_ws(ctx, id)).into_element()
                        }),
                )
                .child(match error {
                    Some(error) => view()
                        .px(px(9.0))
                        .py(px(6.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::tok("destructive").opacity(0.10))
                        .child(
                            text(error)
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::tok("destructive")),
                        )
                        .into_element(),
                    None => view().into_element(),
                })
                .child(ui::hint(
                    "连接、发送和接收都在本地完成；文本帧会原样显示，二进制帧只显示大小。",
                )),
        )
        .child(
            view()
                .p(px(12.0))
                .rounded(px(ui::round(9.0)))
                .bg(ui::tok("muted"))
                .min_h(px(260.0))
                .max_h(px(380.0))
                .flex_col()
                .child(scroll().flex_1().child(transcript)),
        )
        .child(
            view()
                .p(px(12.0))
                .rounded(px(ui::round(9.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .flex_col()
                .gap(px(8.0))
                .child(
                    input()
                        .multiline(true)
                        .h(px(74.0))
                        .px(px(9.0))
                        .py(px(7.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::tok("muted"))
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("输入要发送的文本消息…")
                        .placeholder_color(ui::muted().light)
                        .value(move || ctx.state.with(|s| s.ws_draft.clone()))
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| s.ws_draft = text.to_string());
                        }),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui::hint("Enter 换行；发送按钮会把整段文本作为一个文本帧。"))
                        .child(view().flex_1())
                        .child(ui::primary_button("发送", move || {
                            if !connected {
                                ctx.toast("请先连接 WebSocket", ToastKind::Error);
                                return;
                            }
                            let text = ctx.state.with(|s| s.ws_draft.clone());
                            if text.trim().is_empty() {
                                return;
                            }
                            ctx.state.with(|s| {
                                if let Some(session) = s.ws_session_mut(id) {
                                    session.send_text(text.clone());
                                }
                                s.ws_draft.clear();
                            });
                            ctx.bump();
                        })),
                ),
        )
        .into_element()
}

// ---------------------------------------------------------------------------
// Data model page
// ---------------------------------------------------------------------------

fn model_json(model: &DataModel) -> String {
    let mut map = serde_json::Map::new();
    for field in &model.fields {
        if field.name.trim().is_empty() {
            continue;
        }
        let value = match field.kind.as_str() {
            "integer" => serde_json::json!(field.example.parse::<i64>().unwrap_or(0)),
            "number" => serde_json::json!(field.example.parse::<f64>().unwrap_or(0.0)),
            "boolean" => serde_json::json!(field.example == "true"),
            "object" => serde_json::json!({}),
            "array" => serde_json::json!([]),
            _ => serde_json::json!(field.example),
        };
        map.insert(field.name.clone(), value);
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(map)).unwrap_or_default()
}

fn render_data_model(ctx: Ctx, id: Id) -> AnyElement {
    let Some(model) = ctx.state.with(|s| s.ws.data_model(id).cloned()) else {
        return empty_state("数据模型不存在", "它可能已经被删除").into_element();
    };
    let module_name = ctx
        .state
        .with(|s| s.ws.module(model.module).map(|m| m.name.clone()))
        .unwrap_or_else(|| "未分配模块".to_string());
    let json = model_json(&model);
    let mut rows = view().flex_col();
    for (index, field) in model.fields.iter().enumerate() {
        let name = field.name.clone();
        let kind = field.kind.clone();
        let description = field.description.clone();
        let example = field.example.clone();
        let required = field.required;
        rows = rows.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .h(px(36.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    view().w(px(178.0)).child(
                        input()
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(ui::round(5.0)))
                            .bg(ui::card())
                            .border(px(1.0))
                            .border_color(ui::line())
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::ink())
                            .value(move || name.clone())
                            .on_change(move |text: &str| {
                                ctx.state.with(|s| {
                                    if let Some(model) = s.ws.data_model_mut(id) {
                                        if let Some(field) = model.fields.get_mut(index) {
                                            field.name = text.to_string();
                                        }
                                    }
                                    s.touch();
                                });
                            }),
                    ),
                )
                .child(
                    view().w(px(122.0)).child(
                        input()
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(ui::round(5.0)))
                            .bg(ui::card())
                            .border(px(1.0))
                            .border_color(ui::line())
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::ink())
                            .value(move || kind.clone())
                            .on_change(move |text: &str| {
                                ctx.state.with(|s| {
                                    if let Some(model) = s.ws.data_model_mut(id) {
                                        if let Some(field) = model.fields.get_mut(index) {
                                            field.kind = text.to_string();
                                        }
                                    }
                                    s.touch();
                                });
                            }),
                    ),
                )
                .child(
                    view()
                        .w(px(48.0))
                        .items_center()
                        .justify_center()
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(model) = s.ws.data_model_mut(id) {
                                    if let Some(field) = model.fields.get_mut(index) {
                                        field.required = !field.required;
                                    }
                                }
                                s.touch();
                            });
                            ctx.bump();
                        })
                        .child(import_checkbox(required, false)),
                )
                .child(
                    view().flex_1().child(
                        input()
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(ui::round(5.0)))
                            .bg(ui::card())
                            .border(px(1.0))
                            .border_color(ui::line())
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::ink())
                            .placeholder("说明")
                            .placeholder_color(ui::muted().light)
                            .value(move || description.clone())
                            .on_change(move |text: &str| {
                                ctx.state.with(|s| {
                                    if let Some(model) = s.ws.data_model_mut(id) {
                                        if let Some(field) = model.fields.get_mut(index) {
                                            field.description = text.to_string();
                                        }
                                    }
                                    s.touch();
                                });
                            }),
                    ),
                )
                .child(
                    view().w(px(150.0)).child(
                        input()
                            .h(px(28.0))
                            .px(px(7.0))
                            .rounded(px(ui::round(5.0)))
                            .bg(ui::card())
                            .border(px(1.0))
                            .border_color(ui::line())
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::ink())
                            .placeholder("示例")
                            .placeholder_color(ui::muted().light)
                            .value(move || example.clone())
                            .on_change(move |text: &str| {
                                ctx.state.with(|s| {
                                    if let Some(model) = s.ws.data_model_mut(id) {
                                        if let Some(field) = model.fields.get_mut(index) {
                                            field.example = text.to_string();
                                        }
                                    }
                                    s.touch();
                                });
                            }),
                    ),
                )
                .child(
                    view()
                        .w(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(4.0)))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(model) = s.ws.data_model_mut(id) {
                                    if index < model.fields.len() {
                                        model.fields.remove(index);
                                    }
                                }
                                s.touch();
                            });
                            ctx.bump();
                        })
                        .child(ui::icon(icons::Trash, 12.0, ui::muted())),
                )
                .into_element(),
        );
    }
    if model.fields.is_empty() {
        rows = rows.child(
            view()
                .p(px(16.0))
                .child(ui::hint("还没有字段，点「添加字段」开始定义结构"))
                .into_element(),
        );
    }

    view()
        .flex_1()
        .flex_col()
        .child(
            view()
                .px(px(22.0))
                .py(px(13.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .bg(ui::card())
                .child(
                    view()
                        .w(px(34.0))
                        .h(px(34.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(8.0)))
                        .bg(ui::primary().opacity(0.12))
                        .child(ui::icon(icons::Database, 17.0, ui::primary())),
                )
                .child(
                    view().w(px(280.0)).child(
                        input()
                            .h(px(32.0))
                            .px(px(4.0))
                            .text_size(px(ui::font(18.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ui::ink())
                            .value({
                                let name = model.name.clone();
                                move || name.clone()
                            })
                            .on_change(move |text: &str| {
                                ctx.state.with(|s| {
                                    if let Some(model) = s.ws.data_model_mut(id) {
                                        model.name = text.to_string();
                                    }
                                    s.touch();
                                });
                            }),
                    ),
                )
                .child(ui::badge(module_name, ui::muted()))
                .child(view().flex_1())
                .child(ui::outline_button("添加字段", move || {
                    ctx.state.with(|s| {
                        if let Some(model) = s.ws.data_model_mut(id) {
                            model.fields.push(ModelField::new("", "string"));
                        }
                        s.touch();
                    });
                    ctx.bump();
                }))
                .child(ui::outline_button("删除模型", move || {
                    ctx.dialog.set(Dialog::DeleteModel(id));
                    ctx.bump();
                })),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .p(px(22.0))
                    .max_w(px(1080.0))
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        view().w_full().flex_col().gap(px(4.0)).child(
                            text(model.description.clone())
                                .text_size(px(ui::font(12.5)))
                                .text_color(ui::muted()),
                        ),
                    )
                    .child(
                        view()
                            .w_full()
                            .rounded(px(ui::round(9.0)))
                            .border(px(1.0))
                            .border_color(ui::line())
                            .bg(ui::card())
                            .child(
                                view()
                                    .px(px(12.0))
                                    .py(px(9.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .border_b(px(1.0))
                                    .border_b_color(ui::line())
                                    .child(ui::icon(icons::Database, 13.0, ui::primary()))
                                    .child(
                                        text("模型结构")
                                            .text_size(px(ui::font(12.0)))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ui::ink()),
                                    )
                                    .child(view().flex_1())
                                    .child(ui::hint(format!("{} 个字段", model.fields.len()))),
                            )
                            .child(
                                view()
                                    .px(px(10.0))
                                    .h(px(29.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .bg(ui::tok("muted"))
                                    .child(column_label("字段名", 178.0))
                                    .child(column_label("类型", 122.0))
                                    .child(column_label("必填", 48.0))
                                    .child(
                                        text("说明")
                                            .flex_1()
                                            .text_size(px(ui::font(9.5)))
                                            .text_color(ui::muted()),
                                    )
                                    .child(column_label("示例", 150.0))
                                    .child(view().w(px(24.0))),
                            )
                            .child(view().px(px(10.0)).child(rows)),
                    )
                    .child(
                        view()
                            .w_full()
                            .rounded(px(ui::round(9.0)))
                            .border(px(1.0))
                            .border_color(ui::line())
                            .bg(ui::card())
                            .child(
                                view()
                                    .px(px(12.0))
                                    .py(px(9.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .border_b(px(1.0))
                                    .border_b_color(ui::line())
                                    .child(ui::icon(icons::Code, 13.0, ui::primary()))
                                    .child(
                                        text("JSON 预览")
                                            .text_size(px(ui::font(12.0)))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ui::ink()),
                                    )
                                    .child(view().flex_1())
                                    .child(ui::hint("随字段自动生成")),
                            )
                            .child(
                                view().p(px(12.0)).child(
                                    text(json)
                                        .font_family(ui::mono())
                                        .text_size(px(ui::font(11.5)))
                                        .text_color(ui::ink()),
                                ),
                            ),
                    ),
            ),
        )
        .into_element()
}

fn column_label(label: &'static str, width: f32) -> View {
    view().w(px(width)).child(
        text(label)
            .text_size(px(ui::font(9.5)))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ui::muted()),
    )
}

// ---------------------------------------------------------------------------
// Component page
// ---------------------------------------------------------------------------

fn render_component(ctx: Ctx, id: Id) -> AnyElement {
    let Some(component) = ctx.state.with(|s| s.ws.component(id).cloned()) else {
        return empty_state("组件不存在", "它可能已经被删除").into_element();
    };
    let module_name = ctx
        .state
        .with(|s| s.ws.module(component.module).map(|m| m.name.clone()))
        .unwrap_or_else(|| "未分配模块".to_string());
    let mut groups = view().flex_row().gap(px(4.0));
    for group in COMPONENT_GROUPS {
        let selected = component.group == group;
        groups = groups.child(
            view()
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    ui::primary().opacity(0.12)
                } else {
                    ui::tok("muted")
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(component) = s.ws.component_mut(id) {
                            component.group = group.to_string();
                        }
                        s.touch();
                    });
                    ctx.bump();
                })
                .child(
                    text(group)
                        .text_size(px(ui::font(11.0)))
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                ),
        );
    }
    let body = component.body.clone();
    view()
        .flex_1()
        .flex_col()
        .child(
            view()
                .px(px(22.0))
                .py(px(13.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .bg(ui::card())
                .child(
                    view()
                        .w(px(34.0))
                        .h(px(34.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(8.0)))
                        .bg(ui::primary().opacity(0.12))
                        .child(ui::icon(icons::Layers, 17.0, ui::primary())),
                )
                .child(
                    view().w(px(280.0)).child(
                        input()
                            .h(px(32.0))
                            .px(px(4.0))
                            .text_size(px(ui::font(18.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ui::ink())
                            .value({
                                let name = component.name.clone();
                                move || name.clone()
                            })
                            .on_change(move |text: &str| {
                                ctx.state.with(|s| {
                                    if let Some(component) = s.ws.component_mut(id) {
                                        component.name = text.to_string();
                                    }
                                    s.touch();
                                });
                            }),
                    ),
                )
                .child(ui::badge(component.group.clone(), ui::primary()))
                .child(ui::badge(module_name, ui::muted()))
                .child(view().flex_1())
                .child(ui::outline_button("删除组件", move || {
                    ctx.dialog.set(Dialog::DeleteComponent(id));
                    ctx.bump();
                })),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .p(px(22.0))
                    .max_w(px(980.0))
                    .flex_col()
                    .gap(px(14.0))
                    .child(ui::hint(
                        "组件是可复用的响应包装、鉴权头或默认模板，可在接口里引用。",
                    ))
                    .child(
                        view()
                            .flex_col()
                            .gap(px(5.0))
                            .child(field_label("组件分组"))
                            .child(groups),
                    )
                    .child(
                        view()
                            .flex_col()
                            .gap(px(5.0))
                            .child(field_label("说明"))
                            .child(
                                input()
                                    .h(px(32.0))
                                    .px(px(9.0))
                                    .rounded(px(ui::round(6.0)))
                                    .bg(ui::card())
                                    .border(px(1.0))
                                    .border_color(ui::line())
                                    .text_size(px(ui::font(12.0)))
                                    .text_color(ui::ink())
                                    .value({
                                        let description = component.description.clone();
                                        move || description.clone()
                                    })
                                    .on_change(move |text: &str| {
                                        ctx.state.with(|s| {
                                            if let Some(component) = s.ws.component_mut(id) {
                                                component.description = text.to_string();
                                            }
                                            s.touch();
                                        });
                                    }),
                            ),
                    )
                    .child(
                        view()
                            .w_full()
                            .rounded(px(ui::round(9.0)))
                            .border(px(1.0))
                            .border_color(ui::line())
                            .bg(ui::card())
                            .child(
                                view()
                                    .px(px(12.0))
                                    .py(px(9.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .border_b(px(1.0))
                                    .border_b_color(ui::line())
                                    .child(ui::icon(icons::Code, 13.0, ui::primary()))
                                    .child(
                                        text("组件内容")
                                            .text_size(px(ui::font(12.0)))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ui::ink()),
                                    )
                                    .child(view().flex_1())
                                    .child(ui::hint("支持 {{变量}} 占位符")),
                            )
                            .child(
                                view().p(px(12.0)).child(
                                    input()
                                        .multiline(true)
                                        .h(px(300.0))
                                        .w_full()
                                        .px(px(9.0))
                                        .py(px(8.0))
                                        .rounded(px(ui::round(6.0)))
                                        .bg(ui::tok("muted"))
                                        .border(px(1.0))
                                        .border_color(ui::line())
                                        .font_family(ui::mono())
                                        .text_size(px(ui::font(11.5)))
                                        .text_color(ui::ink())
                                        .value(move || body.clone())
                                        .on_change(move |text: &str| {
                                            ctx.state.with(|s| {
                                                if let Some(component) = s.ws.component_mut(id) {
                                                    component.body = text.to_string();
                                                }
                                                s.touch();
                                            });
                                        }),
                                ),
                            ),
                    ),
            ),
        )
        .into_element()
}

fn render_api(ctx: Ctx, id: Id) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return empty_state("接口不存在", "它可能已被删除").into_element();
    };
    let content: AnyElement = match ctx.api_mode.get() {
        ApiMode::Docs => scroll()
            .flex_1()
            .p(px(22.0))
            .child(render_api_docs(ctx, id))
            .into_element(),
        ApiMode::Edit => render_editor_mode(ctx, id, false),
        ApiMode::Run => render_editor_mode(ctx, id, true),
        ApiMode::Messages => scroll()
            .flex_1()
            .p(px(18.0))
            .child(render_websocket(ctx, id))
            .into_element(),
        ApiMode::Cases => scroll()
            .flex_1()
            .p(px(18.0))
            .child(render_api_cases(ctx, id))
            .into_element(),
        ApiMode::Mock => scroll()
            .flex_1()
            .p(px(18.0))
            .child(render_api_mock(ctx, id))
            .into_element(),
    };
    // Apifox puts the 文档/编辑/调试/测试用例/Mock switch at the very top of
    // the page. Everything else — the address bar, the title, the request
    // editor — belongs below it and changes with the selected view.
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .child(api_mode_bar(ctx, &api))
        .child(content)
        .into_element()
}

fn render_editor_mode(ctx: Ctx, id: Id, debug: bool) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let mut body = view().p(px(18.0)).flex_col().gap(px(12.0));
    // Screenshot-only: show the response editor on its own so a check can see
    // the tabs and examples without scrolling past the request editor.
    let response_only = !debug
        && std::env::var("RUSTAPI_PREVIEW")
            .map(|preview| preview == "responseedit" || preview == "responseexample")
            .unwrap_or(false);
    if !debug && !response_only {
        body = body.child(api_identity(ctx, id));
    }
    if !response_only {
        body = body.child(editor_tabs(ctx, &api));
    }
    body = body.child(dynamic(move || {
        ctx.rev.get();
        let tab = ctx.editor_tab.get();
        match tab {
            EditorTab::Params => request_params(ctx, id),
            EditorTab::Body => request_body(ctx, id),
            EditorTab::Headers => request_headers(ctx, id),
            EditorTab::Cookies => request_cookies(ctx, id),
            EditorTab::Auth => request_auth(ctx, id),
            EditorTab::Tests => request_tests(ctx, id),
            EditorTab::Response => response_definition_editor(ctx, id),
        }
    }));
    let mut column = view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        // Only 编辑 and 调试 have a top address bar. The docs preview is
        // read-only and Mock/Cases have their own pages.
        .child(address_bar(ctx, &api, debug))
        .child(scroll().flex_1().child(body));
    if debug {
        column = column.child(response_panel(ctx, &api));
    }
    column.into_element()
}

/// The editable name, status and description block above the request editor.
/// The docs view draws the same information as read-only text.
fn api_identity(ctx: Ctx, id: Id) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let folder = ctx.state.with(|s| {
        s.ws.folder(api.folder)
            .map(|f| f.name.clone())
            .unwrap_or_default()
    });
    view()
        .flex_col()
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    input()
                        .flex_1()
                        .h(px(32.0))
                        .text_size(px(ui::font(20.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink())
                        .placeholder("接口名称")
                        .value(move || {
                            ctx.rev.get();
                            ctx.state
                                .with(|s| s.ws.api(id).map(|a| a.name.clone()).unwrap_or_default())
                        })
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    a.name = text.to_string();
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(ui::badge("已发布", ui::tok("success")))
                .child(ui::badge("共享", ui::tok("info"))),
        )
        .child(
            input()
                .multiline(true)
                .h(px(56.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(ui::round(6.0)))
                .bg(ui::tok("muted"))
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(12.0)))
                .text_color(ui::ink())
                .placeholder("描述接口用途、参数与返回值…")
                .placeholder_color(ui::muted().light)
                .value(move || {
                    ctx.rev.get();
                    ctx.state.with(|s| {
                        s.ws.api(id)
                            .map(|a| a.description.clone())
                            .unwrap_or_default()
                    })
                })
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.description = text.to_string();
                            s.touch();
                        }
                    });
                }),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(18.0))
                .child(doc_meta_item("责任人", "未设置".to_string()))
                .child(doc_meta_item("标签", "无".to_string()))
                .child(doc_meta_item(
                    "目录",
                    if folder.is_empty() {
                        "未分组".to_string()
                    } else {
                        folder
                    },
                )),
        )
        .into_element()
}

/// What the address bar shows for one interface. The stored URL may be a
/// relative path (the environment 前置 URL supplies the host) or, after an
/// import whose OpenAPI server differs from the active environment, a whole
/// absolute address. In both cases the bar shows only the path the person
/// edits; for an absolute address `origin` keeps the server so changing the
/// text does not silently move the request to the environment host.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AddressPath {
    path: String,
    origin: Option<String>,
    uses_prefix: bool,
}

fn address_path(url: &str, prefix: &str) -> AddressPath {
    let parts = split_prefixed_url(url, prefix);
    if !parts.uses_prefix {
        if let Some((origin, path)) = split_absolute_address(&parts.path) {
            return AddressPath {
                path,
                origin: Some(origin.to_string()),
                uses_prefix: false,
            };
        }
    }
    AddressPath {
        path: parts.path,
        origin: None,
        uses_prefix: parts.uses_prefix,
    }
}

/// `http://host:8647/api/hermes/skills` -> (`http://host:8647`, `/api/hermes/skills`).
/// The path keeps its query string and fragment, so the bar still shows the
/// whole address after the host.
fn split_absolute_address(url: &str) -> Option<(&str, String)> {
    let scheme = ["http://", "https://", "ws://", "wss://"]
        .iter()
        .find(|scheme| url.starts_with(**scheme))?;
    let after = scheme.len();
    let rest = &url[after..];
    let cut = rest.find(|c| c == '/' || c == '?' || c == '#');
    match cut {
        Some(index) => {
            let origin_end = after + index;
            let rest = &url[origin_end..];
            let path = if rest.starts_with('/') {
                rest.to_string()
            } else {
                format!("/{rest}")
            };
            Some((&url[..origin_end], path))
        }
        None => Some((url, "/".to_string())),
    }
}

/// Store what was typed into the address bar. A path keeps the imported
/// origin, an absolute address is kept as typed, and a `{{variable}}` address
/// is left for the variable resolver.
fn store_address_path(text: &str, origin: Option<&str>, prefix: &str, uses_prefix: bool) -> String {
    let text = text.trim();
    if text.starts_with("http://")
        || text.starts_with("https://")
        || text.starts_with("ws://")
        || text.starts_with("wss://")
        || text.starts_with("{{")
    {
        return text.to_string();
    }
    let prefix = prefix.trim().trim_end_matches('/');
    let text = if !prefix.is_empty() && text.starts_with(prefix) {
        &text[prefix.len()..]
    } else {
        text
    };
    if let Some(origin) = origin {
        let origin = origin.trim_end_matches('/');
        if text.is_empty() {
            return format!("{origin}/");
        }
        if text.starts_with('/') {
            format!("{origin}{text}")
        } else {
            format!("{origin}/{text}")
        }
    } else {
        join_prefixed_url(text, true, uses_prefix)
    }
}

/// The one address bar, placed directly under the mode switch. 编辑 shows a
/// path that can be changed; 调试 shows the same path with its own send/save
/// actions; other views have no address bar at all.
fn address_bar(ctx: Ctx, api: &ApiDef, debug: bool) -> impl IntoElement {
    let id = api.id;
    let method = api.method.clone();
    let is_socket = api.kind == ApiKind::WebSocket;
    let socket_connected = ctx.state.with(|s| {
        s.ws_session(id)
            .map(|x| x.status.connected())
            .unwrap_or(false)
    });
    let prefix = ctx.state.with(|s| {
        s.ws.active_environment()
            .map(|e| e.base_url().to_string())
            .unwrap_or_default()
    });
    let shown = address_path(&api.url, &prefix);
    let prefix_missing = shown.uses_prefix && prefix.trim().is_empty();
    let path_uses_prefix = shown.uses_prefix;
    let origin_for_run = shown.origin.clone();
    let origin_for_edit = shown.origin.clone();
    let prefix_for_edit = prefix.clone();
    let prefix_for_run = prefix.clone();
    let prefix_anchor = element_ref();

    let mut row = view()
        .px(px(18.0))
        .pt(px(10.0))
        .pb(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(8.0));
    row = row.child(if is_socket {
        view()
            .h(px(36.0))
            .px(px(11.0))
            .flex_row()
            .items_center()
            .rounded(px(ui::round(7.0)))
            .bg(ui::tok("method-patch").opacity(0.12))
            .border(px(1.0))
            .border_color(ui::tok("method-patch").opacity(0.20))
            .child(
                text("WS")
                    .text_size(px(ui::font(12.0)))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ui::tok("method-patch")),
            )
            .into_element()
    } else {
        method_select(ctx, id, &method).into_element()
    });
    if is_socket {
        row = row
            .child(
                input()
                    .flex_1()
                    .h(px(36.0))
                    .px(px(10.0))
                    .rounded(px(ui::round(7.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::tok("input"))
                    .text_size(px(ui::font(12.5)))
                    .font_family(ui::mono())
                    .text_color(ui::ink())
                    .placeholder("ws://localhost:8080/ws")
                    .placeholder_color(ui::muted().light)
                    .value(move || {
                        ctx.rev.get();
                        ctx.state
                            .with(|s| s.ws.api(id).map(|a| a.url.clone()).unwrap_or_default())
                    })
                    .on_change(move |text: &str| {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                a.url = text.to_string();
                                s.touch();
                            }
                        });
                    }),
            )
            .child(if socket_connected {
                ui::primary_button("断开", move || disconnect_ws(ctx, id)).into_element()
            } else {
                ui::primary_button("连接", move || {
                    ctx.api_mode.set(ApiMode::Messages);
                    ctx.state.with(|s| s.api_mode = ApiMode::Messages);
                    connect_ws(ctx, id);
                })
                .into_element()
            });
    } else if debug {
        // The environment prefix is not editable here: it belongs to the
        // chosen environment. Clicking it is the shortcut to switch to
        // another environment's prefix, exactly like the original.
        let prefix_display = if prefix.trim().is_empty() {
            "未设置前置 URL".to_string()
        } else {
            prefix.clone()
        };
        // A prefix chip eats horizontal room the page buttons need. On a
        // narrow window it shrinks and the secondary buttons step aside so
        // 发送 always stays reachable.
        let compact = window().width.0 < 1100.0;
        let prefix_width = if compact { 150.0 } else { 250.0 };
        row = row
            .child(
                view()
                    .element_ref(&prefix_anchor)
                    .h(px(36.0))
                    .px(px(9.0))
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .rounded(px(ui::round(7.0)))
                    .bg(ui::tok("muted"))
                    .border(px(1.0))
                    .border_color(ui::line())
                    .hover(|s| s.bg(ui::card()))
                    .on_press(move || {
                        ctx.method_open.set(false);
                        ctx.env_open.set(false);
                        ctx.env_prefix_open.update(|v| *v = !*v);
                        ctx.bump();
                    })
                    .child(
                        view().max_w(px(prefix_width)).child(
                            text(prefix_display)
                                .text_size(px(ui::font(11.5)))
                                .font_family(ui::mono())
                                .text_color(ui::muted()),
                        ),
                    )
                    .child(ui::icon(icons::ChevronDown, 10.0, ui::muted())),
            )
            .child(
                input()
                    .flex_1()
                    .h(px(36.0))
                    .px(px(10.0))
                    .rounded(px(ui::round(7.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::tok("input"))
                    .text_size(px(ui::font(12.5)))
                    .font_family(ui::mono())
                    .text_color(ui::ink())
                    .placeholder("/users")
                    .placeholder_color(ui::muted().light)
                    .value(move || {
                        ctx.rev.get();
                        let (url, prefix) = ctx.state.with(|s| {
                            (
                                s.ws.api(id).map(|a| a.url.clone()).unwrap_or_default(),
                                s.ws.active_environment()
                                    .map(|e| e.base_url().to_string())
                                    .unwrap_or_default(),
                            )
                        });
                        address_path(&url, &prefix).path
                    })
                    .on_change(move |text: &str| {
                        let prefix = prefix_for_run.clone();
                        let origin = origin_for_run.clone();
                        let stored = store_address_path(text, origin.as_deref(), &prefix, true);
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                a.url = stored;
                                s.touch();
                            }
                        });
                    }),
            )
            .child(ui::primary_button("发送", move || {
                send_request(ctx, id);
            }))
            .when(!compact, |v| {
                v.child(ui::outline_button("暂存", move || {
                    ctx.save();
                    ctx.toast("已暂存当前请求", ToastKind::Success);
                    ctx.bump();
                }))
            })
            .when(!compact, |v| {
                v.child(ui::outline_button("保存为用例", move || {
                    let case_id = ctx.state.with(|s| {
                        let case_id = s.ws.alloc_id();
                        if let Some(api) = s.ws.api_mut(id) {
                            let name = format!("测试用例 {}", api.cases.len() + 1);
                            let case = ApiCase::new(case_id, &name, api);
                            api.cases.push(case);
                            s.touch();
                        }
                        case_id
                    });
                    ctx.selected_case.set(Some(case_id));
                    ctx.state.with(|s| s.selected_case = Some(case_id));
                    ctx.toast("已保存为测试用例", ToastKind::Success);
                    open_case_drawer(ctx, id, case_id);
                }))
            });
    } else {
        row = row
            .child(
                input()
                    .flex_1()
                    .h(px(36.0))
                    .px(px(10.0))
                    .rounded(px(ui::round(7.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::tok("input"))
                    .text_size(px(ui::font(12.5)))
                    .font_family(ui::mono())
                    .text_color(ui::ink())
                    .placeholder("/users")
                    .placeholder_color(ui::muted().light)
                    .value(move || {
                        ctx.rev.get();
                        let (url, prefix) = ctx.state.with(|s| {
                            (
                                s.ws.api(id).map(|a| a.url.clone()).unwrap_or_default(),
                                s.ws.active_environment()
                                    .map(|e| e.base_url().to_string())
                                    .unwrap_or_default(),
                            )
                        });
                        address_path(&url, &prefix).path
                    })
                    .on_change(move |text: &str| {
                        let prefix = prefix_for_edit.clone();
                        let origin = origin_for_edit.clone();
                        let stored =
                            store_address_path(text, origin.as_deref(), &prefix, path_uses_prefix);
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                a.url = stored;
                                s.touch();
                            }
                        });
                    }),
            )
            .child(ui::outline_button("保存", move || {
                ctx.save();
                ctx.toast("工作区已保存", ToastKind::Success);
                ctx.bump();
            }))
            .child(ui::primary_button("调试", move || {
                ctx.api_mode.set(ApiMode::Run);
                ctx.state.with(|s| s.api_mode = ApiMode::Run);
                ctx.method_open.set(false);
                ctx.env_open.set(false);
                ctx.assert_open.set(None);
                ctx.bump();
            }));
    }
    let prefix_popup = when(
        move || ctx.env_prefix_open.get(),
        move || {
            vec![
                dropdown_scrim(ctx.env_prefix_open),
                prefix_env_menu(ctx, &prefix_anchor),
            ]
        },
    );
    view()
        .flex_col()
        .child(row)
        .when(prefix_missing && !is_socket, |v| {
            v.child(view().px(px(18.0)).pb(px(6.0)).child(ui::hint(
                "当前环境还没有配置前置 URL。到左下角「环境」里填写，接口地址只填它后面的路径。",
            )))
        })
        .child(prefix_popup)
}

/// The 文档 / 编辑 / 调试 / 测试用例 / Mock switch. It is the first thing on
/// an interface page, above both the address bar and the content.
fn api_mode_bar(ctx: Ctx, api: &ApiDef) -> impl IntoElement {
    let current = ctx.api_mode.get();
    let api_id = api.id;
    let mut row = view()
        .h(px(40.0))
        .px(px(16.0))
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .border_b(px(1.0))
        .border_b_color(ui::line())
        .bg(ui::card());
    let modes: Vec<ApiMode> = if api.kind == ApiKind::WebSocket {
        vec![
            ApiMode::Docs,
            ApiMode::Edit,
            ApiMode::Messages,
            ApiMode::Mock,
        ]
    } else {
        vec![
            ApiMode::Docs,
            ApiMode::Edit,
            ApiMode::Run,
            ApiMode::Cases,
            ApiMode::Mock,
        ]
    };
    for mode in modes {
        let selected = current == mode;
        let count = match mode {
            ApiMode::Cases => api.cases.len(),
            ApiMode::Mock if api.mock_enabled => 1,
            _ => 0,
        };
        row = row.child(
            view()
                .h(px(38.0))
                .px(px(11.0))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .border_b(px(2.0))
                .border_b_color(if selected {
                    ui::primary()
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    ctx.api_mode.set(mode);
                    ctx.state.with(|s| s.api_mode = mode);
                    ctx.method_open.set(false);
                    ctx.env_open.set(false);
                    ctx.env_prefix_open.set(false);
                    ctx.assert_open.set(None);
                    ctx.bump();
                })
                .child(ui::icon(
                    mode.icon(),
                    13.0,
                    if selected { ui::primary() } else { ui::muted() },
                ))
                .child(
                    text(mode.label())
                        .text_size(px(ui::font(12.5)))
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                )
                .when(count > 0, |v| {
                    v.child(
                        text(count.to_string())
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(ui::round(8.0)))
                            .bg(ui::primary().opacity(0.10))
                            .text_size(px(ui::font(9.5)))
                            .text_color(ui::primary()),
                    )
                }),
        );
    }
    row = row.child(view().flex_1());
    if window().width.0 >= 820.0 {
        row = row.child(ui::outline_button("生成代码", move || {
            ctx.dialog.set(Dialog::Code(api_id));
            ctx.bump();
        }));
    }
    view()
        .h(px(40.0))
        .border_b(px(1.0))
        .border_b_color(ui::line())
        .bg(ui::card())
        .child(scroll().horizontal().child(row))
}

/// A real drop-down (not a click that cycles) for the request method.
fn method_select(ctx: Ctx, id: Id, method: &str) -> impl IntoElement {
    let anchor = element_ref();
    let open = ctx.method_open;
    let current = method.to_string();
    let color = method_color(&current);
    view()
        .child(
            view()
                .element_ref(&anchor)
                .h(px(36.0))
                .px(px(10.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .rounded(px(ui::round(7.0)))
                .bg(color.opacity(0.12))
                .border(px(1.0))
                .border_color(color.opacity(0.20))
                .hover(|s| s.bg(color.opacity(0.18)))
                .on_press(move || {
                    open.update(|v| *v = !*v);
                    ctx.env_open.set(false);
                    ctx.bump();
                })
                .child(
                    text(current.clone())
                        .text_size(px(ui::font(12.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color),
                )
                .child(ui::icon(icons::ChevronDown, 11.0, color)),
        )
        .child(when(
            move || ctx.method_open.get(),
            move || {
                vec![
                    dropdown_scrim(ctx.method_open),
                    method_menu(ctx, id, &anchor, &current),
                ]
            },
        ))
}

fn method_menu(ctx: Ctx, id: Id, anchor: &ElementRef, current: &str) -> AnyElement {
    const METHODS: [&str; 6] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    for method in METHODS {
        let selected = method.eq_ignore_ascii_case(current);
        let color = method_color(method);
        card = card.child(
            view()
                .h(px(30.0))
                .px(px(8.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    color.opacity(0.10)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.method = method.to_string();
                            s.touch();
                        }
                    });
                    ctx.method_open.set(false);
                    ctx.bump();
                })
                .child(
                    text(method)
                        .flex_1()
                        .text_size(px(ui::font(12.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color),
                )
                .when(selected, |v| {
                    v.child(ui::icon(icons::Check, 12.0, ui::primary()))
                }),
        );
    }
    dropdown_panel(anchor, Align::Start, 150.0, card)
}

/// The environment choice in the page's top-right corner.
///
/// The name is a reactive text: switching in the drop-down only bumps the
/// revision, it does not rebuild the tab strip, so a label captured once
/// would keep showing the environment that was active when the bar was
/// first drawn. Reading `ctx.rev` here is what makes the top bar echo the
/// environment the person just chose.
fn env_switcher(ctx: Ctx) -> impl IntoElement {
    let anchor = element_ref();
    let open = ctx.env_open;
    view()
        .child(
            view()
                .element_ref(&anchor)
                .h(px(30.0))
                .px(px(9.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .rounded(px(ui::round(7.0)))
                .border(px(1.0))
                .border_color(ui::line())
                .bg(ui::card())
                .hover(|s| s.bg(ui::tok("muted")))
                .tooltip(tooltip().child(text(move || {
                    ctx.rev.get();
                    format!("当前环境：{}", active_environment_label(ctx))
                })))
                .on_press(move || {
                    open.update(|v| *v = !*v);
                    ctx.method_open.set(false);
                    ctx.bump();
                })
                .child(ui::icon(icons::Globe, 12.0, ui::primary()))
                .child(
                    text(move || {
                        ctx.rev.get();
                        active_environment_label(ctx)
                    })
                    .number_of_lines(1)
                    .text_size(px(ui::font(11.5)))
                    .text_color(ui::ink()),
                )
                .child(ui::icon(icons::ChevronDown, 10.0, ui::muted())),
        )
        .child(when(
            move || ctx.env_open.get(),
            move || vec![dropdown_scrim(ctx.env_open), env_menu(ctx, &anchor)],
        ))
}

/// The name shown by the top environment chip. A missing environment reads
/// as 未选择环境 and a blank saved name as 未命名环境, so the switch always
/// answers "which environment am I in?" instead of leaving an empty chip.
fn active_environment_label(ctx: Ctx) -> String {
    let name = ctx
        .state
        .with(|s| s.ws.active_environment().map(|e| e.name.clone()));
    environment_display_name(name.as_deref())
}

/// A name the top chip can always show. Kept separate from the UI so the
/// two fallbacks (no environment, blank name) are covered by a unit test.
fn environment_display_name(name: Option<&str>) -> String {
    match name.map(str::trim) {
        Some(name) if !name.is_empty() => name.to_string(),
        Some(_) => "未命名环境".to_string(),
        None => "未选择环境".to_string(),
    }
}

fn env_menu(ctx: Ctx, anchor: &ElementRef) -> AnyElement {
    let (envs, active) = ctx
        .state
        .with(|s| (s.ws.environments.clone(), s.ws.active_env));
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    card = card.child(
        view()
            .px(px(8.0))
            .py(px(4.0))
            .child(ui::caption("选择环境")),
    );
    for env in &envs {
        let id = env.id;
        let selected = active == Some(id);
        let label = env.name.clone();
        card = card.child(menu_row(label, selected, move || {
            ctx.state.with(|s| {
                s.ws.active_env = Some(id);
                s.env_selected = Some(id);
                s.touch();
            });
            ctx.env_open.set(false);
            ctx.toast("已切换环境", ToastKind::Success);
            ctx.bump();
        }));
    }
    if envs.is_empty() {
        card = card.child(view().px(px(8.0)).py(px(5.0)).child(ui::hint("还没有环境")));
    }
    card = card
        .child(ui::divider())
        .child(menu_row("管理环境…", false, move || {
            ctx.env_open.set(false);
            ctx.open_tab(TabId::Env);
        }));
    dropdown_panel(anchor, Align::End, 210.0, card)
}

/// The list opened by clicking the read-only prefix on the 调试 address bar.
/// Choosing an environment replaces the prefix; the interface path stays.
fn prefix_env_menu(ctx: Ctx, anchor: &ElementRef) -> AnyElement {
    let (envs, active) = ctx
        .state
        .with(|s| (s.ws.environments.clone(), s.ws.active_env));
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    card = card.child(
        view()
            .px(px(8.0))
            .py(px(4.0))
            .child(ui::caption("切换环境前缀")),
    );
    for env in &envs {
        let id = env.id;
        let selected = active == Some(id);
        let name = env.name.clone();
        let base = env.base_url().to_string();
        card = card.child(
            view()
                .px(px(8.0))
                .py(px(6.0))
                .flex_col()
                .gap(px(2.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    ui::primary().opacity(0.08)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    ctx.state.with(|s| {
                        s.ws.active_env = Some(id);
                        s.env_selected = Some(id);
                        s.touch();
                    });
                    ctx.env_prefix_open.set(false);
                    ctx.toast("已切换环境前缀", ToastKind::Success);
                    ctx.bump();
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            text(name)
                                .flex_1()
                                .text_size(px(ui::font(12.0)))
                                .font_weight(if selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if selected { ui::primary() } else { ui::ink() }),
                        )
                        .when(selected, |v| {
                            v.child(ui::icon(icons::Check, 12.0, ui::primary()))
                        }),
                )
                .child(
                    text(if base.trim().is_empty() {
                        "（没有前置 URL）".to_string()
                    } else {
                        base
                    })
                    .text_size(px(ui::font(10.0)))
                    .font_family(ui::mono())
                    .text_color(ui::muted()),
                ),
        );
    }
    if envs.is_empty() {
        card = card.child(view().px(px(8.0)).py(px(5.0)).child(ui::hint("还没有环境")));
    }
    card = card
        .child(ui::divider())
        .child(menu_row("管理环境…", false, move || {
            ctx.env_prefix_open.set(false);
            ctx.open_tab(TabId::Env);
        }));
    dropdown_panel(anchor, Align::Start, 320.0, card)
}

fn dropdown_panel(anchor: &ElementRef, align: Align, width: f32, content: View) -> AnyElement {
    overlay()
        .anchor_content(anchor)
        .placement(Placement::Bottom)
        .align(align)
        .offset(px(6.0))
        .w(px(width))
        .p(px(4.0))
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .shadow_lg()
        .child(content)
        .into_element()
}

fn menu_row(label: impl Into<SharedString>, selected: bool, on_press: impl Fn() + 'static) -> View {
    view()
        .h(px(30.0))
        .px(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .rounded(px(ui::round(5.0)))
        .bg(if selected {
            ui::primary().opacity(0.08)
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|s| s.bg(ui::tok("muted")))
        .on_press(on_press)
        .child(
            text(label.into())
                .flex_1()
                .text_size(px(ui::font(12.0)))
                .text_color(if selected { ui::primary() } else { ui::ink() }),
        )
        .when(selected, |v| {
            v.child(ui::icon(icons::Check, 12.0, ui::primary()))
        })
}

/// A transparent full-window layer that closes a drop-down when pressed.
fn dropdown_scrim(open: Signal<bool>) -> AnyElement {
    overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .on_press(move || open.set(false))
        .into_element()
}

/// Count the rows a tab will actually send: the interface's own enabled rows
/// plus the inherited 全局参数 that an enabled own row does not shadow.
fn effective_row_count(own: &[KvRow], globals: &[GlobalParam], location: &str) -> usize {
    let own_enabled = own
        .iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
        .count();
    let inherited = globals
        .iter()
        .filter(|global| {
            global.enabled
                && global.location.eq_ignore_ascii_case(location)
                && !global.key.trim().is_empty()
                && !own
                    .iter()
                    .any(|row| row.enabled && row.key.trim() == global.key.trim())
        })
        .count();
    own_enabled + inherited
}

fn editor_tabs(ctx: Ctx, api: &ApiDef) -> impl IntoElement {
    let current = ctx.editor_tab.get();
    let project_globals = ctx.state.with(|s| s.ws.global_params.clone());
    let globals = crate::http::effective_global_params(api, &project_globals);
    let items: [(&'static str, EditorTab, usize); 7] = [
        (
            "参数",
            EditorTab::Params,
            effective_row_count(&api.params, &globals, "Query"),
        ),
        (
            "请求体",
            EditorTab::Body,
            if api.body_mode == BodyMode::None {
                0
            } else {
                1
            },
        ),
        (
            "请求头",
            EditorTab::Headers,
            effective_row_count(&api.headers, &globals, "Header"),
        ),
        (
            "Cookies",
            EditorTab::Cookies,
            effective_row_count(&api.cookies, &globals, "Cookie"),
        ),
        (
            "认证",
            EditorTab::Auth,
            if api.auth.kind == AuthKind::None {
                0
            } else {
                1
            },
        ),
        ("断言", EditorTab::Tests, api.tests.len()),
        ("返回响应", EditorTab::Response, api.responses.len()),
    ];
    let mut row = view()
        .h(px(38.0))
        .px(px(18.0))
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .border_b(px(1.0))
        .border_b_color(ui::line());
    for (label, tab, count) in items {
        let selected = current == tab;
        row = row.child(
            view()
                .h(px(36.0))
                .px(px(9.0))
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .border_b(px(2.0))
                .border_b_color(if selected {
                    ui::primary()
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .on_press(move || {
                    ctx.editor_tab.set(tab);
                    ctx.state.with(|s| s.editor_tab = tab);
                    ctx.bump();
                })
                .child(
                    text(label)
                        .text_size(px(ui::font(12.5)))
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                )
                .when(count > 0, |v| {
                    v.child(
                        text(count.to_string())
                            .text_size(px(ui::font(9.5)))
                            .text_color(ui::muted()),
                    )
                }),
        );
    }
    row = row.child(view().flex_1());
    if window().width.0 >= 820.0 {
        row = row.child(
            text(format!("{} ms 超时", api.timeout_ms))
                .text_size(px(ui::font(10.5)))
                .text_color(ui::muted()),
        );
    }
    scroll().horizontal().child(row)
}

fn request_params(ctx: Ctx, id: Id) -> AnyElement {
    // The description lives in the editable header block above these tabs,
    // exactly where Apifox keeps it; this tab only edits the parameters.
    params_editor(ctx, id).into_element()
}

fn request_headers(ctx: Ctx, id: Id) -> AnyElement {
    request_kv_editor(ctx, id, RequestKv::Headers)
}

fn request_cookies(ctx: Ctx, id: Id) -> AnyElement {
    request_kv_editor(ctx, id, RequestKv::Cookies)
}

/// The two request tables that hold plain key/value rows: 请求头 and Cookie.
/// Both look and behave the same, only the target list and field differ.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RequestKv {
    Headers,
    Cookies,
}

fn request_kv_rows(api: &ApiDef, target: RequestKv) -> &[KvRow] {
    match target {
        RequestKv::Headers => &api.headers,
        RequestKv::Cookies => &api.cookies,
    }
}

fn request_kv_rows_mut(api: &mut ApiDef, target: RequestKv) -> &mut Vec<KvRow> {
    match target {
        RequestKv::Headers => &mut api.headers,
        RequestKv::Cookies => &mut api.cookies,
    }
}

fn request_kv_editor(ctx: Ctx, id: Id, target: RequestKv) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let rows = request_kv_rows(&api, target).to_vec();
    let key_placeholder = match target {
        RequestKv::Headers => "参数名",
        RequestKv::Cookies => "Cookie 名",
    };
    let value_placeholder = match target {
        RequestKv::Headers => "值，可写 {{变量}}",
        RequestKv::Cookies => "Cookie 值，可写 {{变量}}",
    };
    let mut list = view().flex_col().gap(px(5.0));
    if target == RequestKv::Cookies {
        list = list.child(ui::hint(
            "这些 Cookie 会合并成一个 Cookie 请求头随请求发送，值里可以写 {{变量}}。",
        ));
    }
    let mut header = view()
        .h(px(26.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(4.0))
        .child(view().w(px(24.0)))
        .child(view().w(px(190.0)).child(ui::caption("参数名")))
        .child(view().flex_1().child(ui::caption("参数值")));
    if target == RequestKv::Cookies {
        header = header.child(view().w(px(110.0)).child(ui::caption("类型")));
    }
    list = list.child(
        header
            .child(view().w(px(150.0)).child(ui::caption("说明")))
            .child(view().w(px(24.0))),
    );
    let location = match target {
        RequestKv::Headers => "Header",
        RequestKv::Cookies => "Cookie",
    };
    let inherited = inherited_globals(ctx, &api, location, &rows);
    if !inherited.is_empty() {
        list = list.child(global_params_hint(ctx, inherited.len()));
        for global in inherited {
            list = list.child(global_kv_row(ctx, id, location, &global, target));
        }
    }
    for (index, row) in rows.iter().enumerate() {
        let enabled = row.enabled;
        let key = row.key.clone();
        let value = row.value.clone();
        let desc = row.desc.clone();
        let field = match target {
            RequestKv::Headers => VarField::Header(index),
            RequestKv::Cookies => VarField::Cookie(index),
        };
        list = list.child(
            view()
                .h(px(32.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    view().w(px(24.0)).items_center().child(
                        view()
                            .w(px(14.0))
                            .h(px(14.0))
                            .rounded(px(ui::round(4.0)))
                            .items_center()
                            .justify_center()
                            .bg(if enabled {
                                ui::primary()
                            } else {
                                AdaptiveColor::TRANSPARENT
                            })
                            .border(px(1.0))
                            .border_color(if enabled {
                                ui::primary()
                            } else {
                                ui::tok("input")
                            })
                            .on_press(move || {
                                ctx.state.with(|s| {
                                    if let Some(a) = s.ws.api_mut(id) {
                                        let list = request_kv_rows_mut(a, target);
                                        if let Some(r) = list.get_mut(index) {
                                            r.enabled = !r.enabled;
                                            s.touch();
                                        }
                                    }
                                });
                                ctx.bump();
                            })
                            .child(if enabled {
                                ui::icon(icons::Check, 9.0, ui::tok("primary-foreground"))
                                    .into_element()
                            } else {
                                view().into_element()
                            }),
                    ),
                )
                .child(
                    input()
                        .w(px(190.0))
                        .h(px(30.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::ink())
                        .placeholder(key_placeholder)
                        .value(key)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    let list = request_kv_rows_mut(a, target);
                                    if let Some(r) = list.get_mut(index) {
                                        r.key = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(var_field(
                    ctx,
                    id,
                    field,
                    4.0,
                    true,
                    input()
                        .flex_1()
                        .h(px(30.0))
                        .pl(px(8.0))
                        .pr(px(30.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::ink())
                        .placeholder(value_placeholder)
                        .placeholder_color(ui::muted().light)
                        .value(value)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    let list = request_kv_rows_mut(a, target);
                                    if let Some(r) = list.get_mut(index) {
                                        r.value = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                ))
                .when(target == RequestKv::Cookies, |v| {
                    let kind = rows
                        .get(index)
                        .map(|r| r.kind.clone())
                        .unwrap_or_else(|| "string".to_string());
                    v.child(kind_box(
                        ctx,
                        &kind,
                        KindMenu::Row {
                            api: id,
                            area: RowArea::Cookies,
                            path: vec![index],
                            x: 0.0,
                            y: 0.0,
                        },
                        110.0,
                    ))
                })
                .child(
                    input()
                        .w(px(150.0))
                        .h(px(30.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::muted())
                        .value(desc)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    let list = request_kv_rows_mut(a, target);
                                    if let Some(r) = list.get_mut(index) {
                                        r.desc = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(view().w(px(24.0)).items_center().child(ui::icon_button(
                    icons::Close,
                    "删除这一行",
                    move || {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                let list = request_kv_rows_mut(a, target);
                                if index < list.len() {
                                    list.remove(index);
                                    s.touch();
                                }
                            }
                        });
                        ctx.bump();
                    },
                ))),
        );
    }
    list = list.child(
        view()
            .h(px(30.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(6.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        let list = request_kv_rows_mut(a, target);
                        list.push(KvRow::empty());
                        s.touch();
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::primary()))
            .child(
                text(if target == RequestKv::Cookies {
                    "添加参数"
                } else {
                    "添加一行"
                })
                .text_size(px(ui::font(12.0)))
                .text_color(ui::primary()),
            ),
    );
    if window().width.0 < 820.0 {
        scroll()
            .horizontal()
            .child(list.min_w(px(600.0)))
            .into_element()
    } else {
        list.into_element()
    }
}

/// The 全局参数 that this request tab carries but the interface does not
/// override with an enabled row of its own. The list is rebuilt from the
/// project row every render, so a project edit is visible immediately.
fn inherited_globals(ctx: Ctx, api: &ApiDef, location: &str, own: &[KvRow]) -> Vec<GlobalParam> {
    let project = ctx.state.with(|s| s.ws.global_params.clone());
    crate::http::effective_global_params(api, &project)
        .into_iter()
        .filter(|global| global.location.eq_ignore_ascii_case(location))
        .filter(|global| {
            !own.iter()
                .any(|row| row.enabled && row.key.trim() == global.key.trim())
        })
        .collect()
}

/// The little heading above inherited rows, with a way into the project's
/// environment manager where the global rows live.
fn global_params_hint(ctx: Ctx, count: usize) -> AnyElement {
    view()
        .h(px(22.0))
        .px(px(4.0))
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .child(ui::icon(icons::Globe, 11.0, ui::primary()))
        .child(
            text(format!("全局参数 · {count} 项"))
                .text_size(px(ui::font(11.5)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::primary()),
        )
        .child(ui::hint("来自当前项目，随每个请求发送；可单独改值或停用"))
        .child(view().flex_1())
        .child(
            view()
                .px(px(5.0))
                .py(px(2.0))
                .rounded(px(ui::round(5.0)))
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    ctx.state.with(|s| s.env_tab = EnvTab::GlobalParams);
                    ctx.dialog.set(Dialog::Environments);
                    ctx.bump();
                })
                .child(
                    text("管理")
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::primary()),
                ),
        )
        .into_element()
}

/// One inherited 全局参数 row: its project default, plus the interface-level
/// enable/value override the original stores in `commonParameters`.
fn global_kv_row(
    ctx: Ctx,
    id: Id,
    location: &'static str,
    global: &GlobalParam,
    target: RequestKv,
) -> AnyElement {
    let name = global.key.trim().to_string();
    let value = global.value.clone();
    let desc = global.desc.clone();
    let kind = global.kind.clone();
    let enabled = global.enabled;
    let overridden = ctx.state.with(|s| {
        s.ws.api(id)
            .and_then(|a| a.common_override(location, &name))
            .is_some()
    });
    let toggle_name = name.clone();
    let value_name = name.clone();
    let reset_name = name.clone();
    let name_text = name.clone();
    let mut row = view()
        .h(px(32.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(view().w(px(24.0)).items_center().child(required_checkbox(
            ctx,
            enabled,
            move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        let next = !enabled;
                        a.set_common_override(location, &toggle_name, None, Some(next));
                        s.touch();
                    }
                });
                ctx.bump();
            },
        )))
        .child(
            view()
                .w(px(190.0))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(
                    text(name_text)
                        .number_of_lines(1)
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink()),
                )
                .child(
                    ui::badge("全", ui::tok("success"))
                        .tooltip(tooltip().child(text("项目全局参数，随每个请求发送"))),
                ),
        )
        .child(
            input()
                .flex_1()
                .h(px(30.0))
                .px(px(8.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(if overridden {
                    ui::primary().opacity(0.45)
                } else {
                    ui::line()
                })
                .text_size(px(ui::font(12.0)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .value(value)
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.set_common_override(
                                location,
                                &value_name,
                                Some(text.to_string()),
                                None,
                            );
                            s.touch();
                        }
                    });
                }),
        );
    if target == RequestKv::Cookies {
        row = row.child(
            view().w(px(110.0)).child(
                text(kind)
                    .text_size(px(ui::font(11.0)))
                    .text_color(ui::muted()),
            ),
        );
    }
    row.child(
        view().w(px(150.0)).child(
            text(if desc.is_empty() {
                "随每个请求发送".to_string()
            } else {
                desc
            })
            .number_of_lines(1)
            .text_size(px(ui::font(11.0)))
            .text_color(ui::muted()),
        ),
    )
    .child(view().w(px(24.0)).items_center().when(overridden, |v| {
        v.child(ui::icon_button(
            icons::Refresh,
            "恢复项目里的全局默认",
            move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        a.clear_common_override(location, &reset_name);
                        s.touch();
                    }
                });
                ctx.bump();
            },
        ))
    }))
    .into_element()
}

fn request_body(ctx: Ctx, id: Id) -> AnyElement {
    let api = ctx.state.with(|s| s.ws.api(id).cloned());
    let Some(api) = api else {
        return view().into_element();
    };
    let mode = api.body_mode;
    let mut row = view().flex_row().gap(px(4.0));
    for kind in BodyMode::all() {
        let selected = mode == kind;
        row = row.child(
            view()
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    ui::primary().opacity(0.12)
                } else {
                    ui::tok("muted")
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            let previous = a.body_mode;
                            a.body_mode = kind;
                            if kind.is_form() && a.body_rows.is_empty() && !a.body.trim().is_empty()
                            {
                                for line in a.body.lines() {
                                    let line = line.trim();
                                    if line.is_empty() || line.starts_with('#') {
                                        continue;
                                    }
                                    let (k, v) = line.split_once('=').unwrap_or((line, ""));
                                    a.body_rows.push(KvRow::new(k.trim(), v.trim(), ""));
                                }
                            }
                            if kind.is_form() && a.body_rows.is_empty() {
                                a.body_rows.push(KvRow::empty());
                            }
                            if previous.is_form() && !kind.is_form() && a.body.trim().is_empty() {
                                // Keep the last key/value input visible if
                                // the person switches to a raw body.
                                a.body = a
                                    .body_rows
                                    .iter()
                                    .filter(|r| !r.key.trim().is_empty())
                                    .map(|r| format!("{}={}", r.key, r.value))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                            }
                            s.touch();
                        }
                    });
                    ctx.bump();
                })
                .child(
                    text(kind.label())
                        .text_size(px(ui::font(11.0)))
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                ),
        );
    }

    let content = if mode.is_form() {
        body_form_editor(ctx, id, &api)
    } else {
        body_raw_editor(ctx, id, &api)
    };

    let project_globals = ctx.state.with(|s| s.ws.global_params.clone());
    let body_globals: Vec<GlobalParam> =
        crate::http::effective_global_params(&api, &project_globals)
            .into_iter()
            .filter(|global| {
                global.enabled
                    && global.location.eq_ignore_ascii_case("Body")
                    && !global.key.trim().is_empty()
            })
            .collect();

    let mut column = view()
        .flex_col()
        .gap(px(8.0))
        .child(scroll().horizontal().child(row));
    if !body_globals.is_empty() {
        // The original merges Body 全局参数 into `bodyParameterDefinitions`,
        // which only form-data and x-www-form-urlencoded requests use
        // (HttpRequestBuilder.cjs @ 0x90e4/0x94a8 and 0xba4b/0xbc74). A
        // JSON/raw body is left exactly as written, hence
        // `commonParameter.body.beginnerTips` @ 0x4E458.
        let form_body = mode.is_form();
        let names = body_globals
            .iter()
            .take(4)
            .map(|global| format!("{} = {}", global.key.trim(), global.value.trim()))
            .collect::<Vec<_>>()
            .join(" · ");
        let more = if body_globals.len() > 4 {
            format!(" 等 {} 项", body_globals.len())
        } else {
            String::new()
        };
        column = column.child(
            view()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(ui::round(6.0)))
                .bg(ui::tok("muted"))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(ui::icon(icons::Globe, 11.0, ui::primary()))
                .child(
                    text("全局 Body 参数")
                        .text_size(px(ui::font(11.5)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui::primary()),
                )
                .child(
                    text(if form_body {
                        format!("{names}{more}")
                    } else {
                        "仅对 form-data 和 x-www-form-urlencoded 形式请求有效".to_string()
                    })
                    .flex_1()
                    .number_of_lines(1)
                    .text_size(px(ui::font(11.0)))
                    .font_family(ui::mono())
                    .text_color(ui::muted()),
                )
                .child(ui::hint(if form_body {
                    "接口里同名字段优先"
                } else {
                    "当前请求体不会合并它们"
                })),
        );
    }
    column.child(content).into_element()
}

/// The request body's “示例” strip: the OpenAPI `examples` map entries as
/// tabs, the same label and order the original's RequestExampleTabs uses
/// (`api.label.examples` @ 59065 byte 6,276). Choosing a tab saves the body
/// being edited back into the example that was open and shows the chosen
/// example; typing in the editor updates that example, so switching never
/// loses an edit.
fn request_body_examples_strip(ctx: Ctx, id: Id, api: &ApiDef) -> AnyElement {
    let count = api.body_examples.len();
    let selected = api.selected_body_example.min(count.saturating_sub(1));
    // The tab row wraps instead of staying on one clipped line: a document
    // such as the Hermes gateway ships 14 named examples, and a single row
    // hid everything after the sixth one with no way to scroll to it.
    let mut tabs = view().flex_row().flex_wrap().items_center().gap(px(2.0));
    tabs = tabs.child(view().pr(px(6.0)).child(ui::caption(format!(
        "示例 {}/{}",
        selected + 1,
        count
    ))));
    for (index, example) in api.body_examples.iter().enumerate() {
        let active = index == selected;
        let name = if example.name.trim().is_empty() {
            format!("示例 {}", index + 1)
        } else {
            example.name.clone()
        };
        tabs = tabs.child(
            view()
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .bg(if active {
                    ui::primary().opacity(0.12)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(move |s| if !active { s.bg(ui::tok("muted")) } else { s })
                .active(|s| s.opacity(0.65))
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.select_body_example(index);
                            s.touch();
                        }
                    });
                    ctx.bump();
                })
                .child(
                    text(name)
                        .number_of_lines(1)
                        .text_size(px(ui::font(11.5)))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if active { ui::primary() } else { ui::muted() }),
                ),
        );
    }
    let mut strip = view().w_full().flex_col().gap(px(3.0)).child(tabs);
    // A long description (the Hermes examples carry a full curl command) sits
    // on its own line under the tabs, so it can never push the tabs away.
    if let Some(example) = api.body_examples.get(selected) {
        if !example.description.trim().is_empty() {
            strip = strip.child(
                text(example.description.clone())
                    .number_of_lines(2)
                    .text_size(px(ui::font(10.5)))
                    .text_color(ui::muted()),
            );
        }
    }
    strip.into_element()
}

/// The request-parameter table: name, type, required, example value and
/// description, matching the columns the original's editor and docs share.
fn params_editor(ctx: Ctx, id: Id) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let rows = api.params.clone();
    let mut list = view().flex_col().gap(px(4.0));
    list = list.child(
        view()
            .h(px(26.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(view().w(px(34.0)).child(ui::caption("必填")))
            .child(view().w(px(176.0)).child(ui::caption("参数名")))
            .child(view().w(px(110.0)).child(ui::caption("类型")))
            .child(view().flex_1().child(ui::caption("示例值")))
            .child(view().w(px(160.0)).child(ui::caption("说明")))
            .child(view().w(px(24.0))),
    );
    let inherited = inherited_globals(ctx, &api, "Query", &rows);
    if !inherited.is_empty() {
        list = list.child(global_params_hint(ctx, inherited.len()));
        for global in inherited {
            list = list.child(global_query_row(ctx, id, &global));
        }
    }
    for (index, row) in rows.iter().enumerate() {
        let enabled = row.enabled;
        let name = row.key.clone();
        let value = row.value.clone();
        let desc = row.desc.clone();
        let kind = row.kind.clone();
        list = list.child(
            view()
                .min_h(px(34.0))
                .px(px(4.0))
                .py(px(2.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(view().w(px(34.0)).items_center().child(required_checkbox(
                    ctx,
                    enabled,
                    move || {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                if let Some(r) = a.params.get_mut(index) {
                                    r.enabled = !r.enabled;
                                    s.touch();
                                }
                            }
                        });
                        ctx.bump();
                    },
                )))
                .child(
                    input()
                        .w(px(176.0))
                        .h(px(30.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("参数名")
                        .placeholder_color(ui::muted().light)
                        .value(move || name.clone())
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.params.get_mut(index) {
                                        r.key = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(kind_box(
                    ctx,
                    &kind,
                    KindMenu::Row {
                        api: id,
                        area: RowArea::Params,
                        path: vec![index],
                        x: 0.0,
                        y: 0.0,
                    },
                    110.0,
                ))
                .child(var_field(
                    ctx,
                    id,
                    VarField::Param(index),
                    4.0,
                    true,
                    input()
                        .flex_1()
                        .h(px(30.0))
                        .pl(px(8.0))
                        .pr(px(30.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("示例值，可写 {{变量}}")
                        .placeholder_color(ui::muted().light)
                        .value(move || value.clone())
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.params.get_mut(index) {
                                        r.value = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                ))
                .child(
                    input()
                        .w(px(160.0))
                        .h(px(30.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::muted())
                        .placeholder("说明")
                        .placeholder_color(ui::muted().light)
                        .value(move || desc.clone())
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.params.get_mut(index) {
                                        r.desc = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(view().w(px(24.0)).items_center().child(ui::icon_button(
                    icons::Close,
                    "删除这一行",
                    move || {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                if index < a.params.len() {
                                    a.params.remove(index);
                                    s.touch();
                                }
                            }
                        });
                        ctx.bump();
                    },
                ))),
        );
    }
    list = list.child(
        view()
            .h(px(30.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(6.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        // If an empty input row is already waiting, clicking
                        // again must not stack a second one beside it.
                        if !a.params.iter().any(|row| row.is_blank()) {
                            a.params.push(KvRow::empty());
                        }
                        s.touch();
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::primary()))
            .child(
                text("添加参数")
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::primary()),
            ),
    );
    if window().width.0 < 900.0 {
        scroll()
            .horizontal()
            .child(list.min_w(px(740.0)))
            .into_element()
    } else {
        list.into_element()
    }
}

/// One inherited 全局参数 Query row, laid out like the 参数 table. Its value
/// and enable flag are interface-level overrides; reset returns to the project
/// row.
fn global_query_row(ctx: Ctx, id: Id, global: &GlobalParam) -> AnyElement {
    let name = global.key.trim().to_string();
    let value = global.value.clone();
    let desc = global.desc.clone();
    let kind = global.kind.clone();
    let enabled = global.enabled;
    let overridden = ctx.state.with(|s| {
        s.ws.api(id)
            .and_then(|a| a.common_override("Query", &name))
            .is_some()
    });
    let toggle_name = name.clone();
    let value_name = name.clone();
    let reset_name = name.clone();
    view()
        .min_h(px(34.0))
        .px(px(4.0))
        .py(px(2.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(view().w(px(34.0)).items_center().child(required_checkbox(
            ctx,
            enabled,
            move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        let next = !enabled;
                        a.set_common_override("Query", &toggle_name, None, Some(next));
                        s.touch();
                    }
                });
                ctx.bump();
            },
        )))
        .child(
            view()
                .w(px(176.0))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .child(
                    text(name)
                        .number_of_lines(1)
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink()),
                )
                .child(
                    ui::badge("全", ui::tok("success"))
                        .tooltip(tooltip().child(text("项目全局参数，随每个请求发送"))),
                ),
        )
        .child(
            view().w(px(110.0)).child(
                text(kind)
                    .text_size(px(ui::font(11.0)))
                    .text_color(ui::muted()),
            ),
        )
        .child(
            input()
                .flex_1()
                .h(px(30.0))
                .px(px(8.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(if overridden {
                    ui::primary().opacity(0.45)
                } else {
                    ui::line()
                })
                .text_size(px(ui::font(12.0)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .value(value)
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.set_common_override(
                                "Query",
                                &value_name,
                                Some(text.to_string()),
                                None,
                            );
                            s.touch();
                        }
                    });
                }),
        )
        .child(
            view().w(px(160.0)).child(
                text(if desc.is_empty() {
                    "随每个请求发送".to_string()
                } else {
                    desc
                })
                .number_of_lines(1)
                .text_size(px(ui::font(11.0)))
                .text_color(ui::muted()),
            ),
        )
        .child(view().w(px(24.0)).items_center().when(overridden, |v| {
            v.child(ui::icon_button(
                icons::Refresh,
                "恢复项目里的全局默认",
                move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.clear_common_override("Query", &reset_name);
                            s.touch();
                        }
                    });
                    ctx.bump();
                },
            ))
        }))
        .into_element()
}

/// A small square tick used for "必填" in the parameter/response tables.
fn required_checkbox(ctx: Ctx, checked: bool, toggle: impl Fn() + 'static) -> View {
    let _ = ctx;
    view()
        .w(px(15.0))
        .h(px(15.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(ui::round(4.0)))
        .bg(if checked {
            ui::primary()
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .border(px(1.0))
        .border_color(if checked {
            ui::primary()
        } else {
            ui::tok("input")
        })
        .on_press(toggle)
        .child(if checked {
            ui::icon(icons::Check, 9.0, ui::tok("primary-foreground")).into_element()
        } else {
            view().into_element()
        })
}

/// The chosen file's row: an Upload button, the file name and a clear button.
/// The full path is stored as the parameter's value so the request can read
/// the file, while the row only shows its name.
fn file_value_cell(ctx: Ctx, id: Id, area: RowArea, path: Vec<usize>, value: String) -> AnyElement {
    let picked = !value.trim().is_empty();
    let name = std::path::Path::new(value.trim())
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| value.clone());
    let clear_path = path.clone();
    view()
        .flex_1()
        .h(px(28.0))
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .rounded(px(ui::round(5.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .child(
            view()
                .h(px(22.0))
                .px(px(7.0))
                .flex_row()
                .items_center()
                .gap(px(3.0))
                .rounded(px(ui::round(4.0)))
                .border(px(1.0))
                .border_color(ui::primary().opacity(0.35))
                .hover(|s| s.bg(ui::primary().opacity(0.08)))
                .on_press(move || pick_value_file(ctx, id, area, path.clone()))
                .child(ui::icon(icons::File, 10.0, ui::primary()))
                .child(
                    text("Upload")
                        .text_size(px(ui::font(10.5)))
                        .text_color(ui::primary()),
                ),
        )
        .child(
            text(if picked {
                name
            } else {
                "选择文件…".to_string()
            })
            .flex_1()
            .number_of_lines(1)
            .text_size(px(ui::font(11.0)))
            .font_family(ui::mono())
            .text_color(if picked { ui::ink() } else { ui::muted() }),
        )
        .when(picked, |v| {
            v.child(
                view()
                    .w(px(18.0))
                    .h(px(18.0))
                    .items_center()
                    .justify_center()
                    .rounded(px(ui::round(4.0)))
                    .hover(|s| s.bg(ui::tok("muted")))
                    .on_press(move || {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                let rows = match area {
                                    RowArea::Params => &mut a.params,
                                    RowArea::Body => &mut a.body_rows,
                                    RowArea::Cookies => &mut a.cookies,
                                };
                                if let Some(r) = row_at_mut(rows, &clear_path) {
                                    r.value.clear();
                                    s.touch();
                                }
                            }
                        });
                        ctx.bump();
                    })
                    .child(ui::icon(icons::Close, 9.0, ui::muted())),
            )
        })
        .into_element()
}

fn pick_value_file(ctx: Ctx, id: Id, area: RowArea, path: Vec<usize>) {
    let picked = request_value_file();
    Owner::detached().run(|| {
        spawn(async move {
            match picked.await {
                Ok(Some(paths)) => {
                    let Some(file) = paths.first() else { return };
                    let text = file.to_string_lossy().to_string();
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            let rows = match area {
                                RowArea::Params => &mut a.params,
                                RowArea::Body => &mut a.body_rows,
                                RowArea::Cookies => &mut a.cookies,
                            };
                            if let Some(r) = row_at_mut(rows, &path) {
                                r.value = text;
                                s.touch();
                            }
                        }
                    });
                    ctx.bump();
                }
                Ok(None) => {}
                Err(error) => {
                    ctx.toast(format!("无法打开文件选择器：{error}"), ToastKind::Error);
                }
            }
        });
    });
}

/// Ask the system for a data file used by a form-data parameter. As with the
/// import picker, the request is built in the press handler and the answer is
/// awaited on a detached owner so a re-render cannot cancel it.
fn request_value_file() -> std::pin::Pin<
    Box<
        dyn std::future::Future<Output = Result<Option<Vec<std::path::PathBuf>>, String>> + 'static,
    >,
> {
    use nsh_core::file_dialog::OpenDialog;
    if let Ok(path) = std::env::var("RUSTAPI_PICK_DATA_FILE") {
        return Box::pin(async move { Ok(Some(vec![std::path::PathBuf::from(path)])) });
    }
    let request = OpenDialog::files()
        .multiple(false)
        .title("选择要上传的文件")
        .button_label("选择");
    Box::pin(pick_paths(request))
}

/// A body row's value editor, chosen by its type: a file picker for `file`,
/// a count summary for `array` / `object` (their rows render underneath)
/// and a plain field for the scalar types.
fn body_value_cell(ctx: Ctx, id: Id, path: Vec<usize>, row: &KvRow) -> AnyElement {
    let kind = if row.kind.trim().is_empty() {
        "string".to_string()
    } else {
        row.kind.clone()
    };
    let value = row.value.clone();
    let path_for_edit = path.clone();
    match kind.as_str() {
        "file" => file_value_cell(ctx, id, RowArea::Body, path, value),
        "array" | "object" => {
            let count = row.children.len();
            let label = if kind == "array" {
                format!("{count} 个元素")
            } else {
                format!("{count} 个字段")
            };
            view()
                .flex_1()
                .h(px(28.0))
                .px(px(8.0))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::tok("muted"))
                .border(px(1.0))
                .border_color(ui::line())
                .child(ui::icon(
                    if kind == "array" {
                        icons::Sliders
                    } else {
                        icons::Layers
                    },
                    11.0,
                    ui::muted(),
                ))
                .child(
                    text(label)
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::muted()),
                )
                .into_element()
        }
        _ => input()
            .flex_1()
            .h(px(28.0))
            .px(px(7.0))
            .rounded(px(ui::round(5.0)))
            .bg(ui::card())
            .border(px(1.0))
            .border_color(ui::line())
            .text_size(px(ui::font(11.5)))
            .font_family(ui::mono())
            .text_color(ui::ink())
            .placeholder(if kind == "引用模型" {
                "模型名称"
            } else {
                "参数值"
            })
            .placeholder_color(ui::muted().light)
            .value(move || value.clone())
            .on_change(move |text: &str| {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        if let Some(r) = row_at_mut(&mut a.body_rows, &path_for_edit) {
                            r.value = text.to_string();
                            s.touch();
                        }
                    }
                });
            })
            .into_element(),
    }
}

/// One form-data row plus, for array/object rows, its nested children and
/// their add button.
fn body_row_view(
    ctx: Ctx,
    id: Id,
    path: Vec<usize>,
    row: &KvRow,
    depth: usize,
    array_child: bool,
) -> AnyElement {
    let enabled = row.enabled;
    let name = row.key.clone();
    let desc = row.desc.clone();
    let kind = row.kind.clone();
    let index = *path.last().unwrap_or(&0);
    let path_toggle = path.clone();
    let path_key = path.clone();
    let path_desc = path.clone();
    let path_remove = path.clone();
    let path_add = path.clone();
    let is_nested = kind == "array" || kind == "object";
    let child_kind = kind.clone();

    let mut line = view()
        .min_h(px(36.0))
        .pl(px(depth as f32 * 16.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .border_b(px(1.0))
        .border_b_color(ui::line());
    line = line.child(
        view()
            .w(px(16.0))
            .items_center()
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        if let Some(r) = row_at_mut(&mut a.body_rows, &path_toggle) {
                            r.enabled = !r.enabled;
                            s.touch();
                        }
                    }
                });
                ctx.bump();
            })
            .child(import_checkbox(enabled, false)),
    );
    line = line.child(if array_child {
        view().w(px(188.0)).child(
            text(format!("[{index}]"))
                .text_size(px(ui::font(11.0)))
                .font_family(ui::mono())
                .text_color(ui::muted()),
        )
    } else {
        view().w(px(188.0)).child(
            input()
                .h(px(28.0))
                .px(px(7.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(11.5)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .placeholder("参数名")
                .placeholder_color(ui::muted().light)
                .value(move || name.clone())
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            if let Some(r) = row_at_mut(&mut a.body_rows, &path_key) {
                                r.key = text.to_string();
                                s.touch();
                            }
                        }
                    });
                }),
        )
    });
    line = line.child(
        view()
            .w(px(218.0))
            .child(body_value_cell(ctx, id, path.clone(), row)),
    );
    line = line.child(kind_box(
        ctx,
        &kind,
        KindMenu::Row {
            api: id,
            area: RowArea::Body,
            path: path.clone(),
            x: 0.0,
            y: 0.0,
        },
        122.0,
    ));
    line = line.child(
        view().flex_1().child(
            input()
                .h(px(28.0))
                .px(px(7.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(11.5)))
                .text_color(ui::ink())
                .placeholder("说明")
                .placeholder_color(ui::muted().light)
                .value(move || desc.clone())
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            if let Some(r) = row_at_mut(&mut a.body_rows, &path_desc) {
                                r.desc = text.to_string();
                                s.touch();
                            }
                        }
                    });
                }),
        ),
    );
    line = line.child(
        view()
            .w(px(24.0))
            .items_center()
            .justify_center()
            .rounded(px(ui::round(4.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        if remove_row_at(&mut a.body_rows, &path_remove) {
                            s.touch();
                        }
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Trash, 12.0, ui::muted())),
    );

    let mut col = view().flex_col().child(line);
    if is_nested {
        for (child_index, child) in row.children.iter().enumerate() {
            let mut child_path = path.clone();
            child_path.push(child_index);
            col = col.child(body_row_view(
                ctx,
                id,
                child_path,
                child,
                depth + 1,
                child_kind == "array",
            ));
        }
        let add_label = if child_kind == "array" {
            "添加元素"
        } else {
            "添加字段"
        };
        col = col.child(
            view()
                .pl(px((depth + 1) as f32 * 16.0 + 16.0))
                .h(px(30.0))
                .child(
                    view()
                        .h(px(26.0))
                        .px(px(5.0))
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .rounded(px(ui::round(6.0)))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = row_at_mut(&mut a.body_rows, &path_add) {
                                        r.children.push(KvRow::empty());
                                        s.touch();
                                    }
                                }
                            });
                            ctx.bump();
                        })
                        .child(ui::icon(icons::Plus, 11.0, ui::primary()))
                        .child(
                            text(add_label)
                                .text_size(px(ui::font(11.5)))
                                .text_color(ui::primary()),
                        ),
                ),
        );
    }
    col.into_element()
}

/// A body row table with per-row type, matching the original's form-data and
/// x-www-form-urlencoded editors. Array rows get one dynamic value row per
/// element; object rows get key/value rows whose value type can change.
fn body_form_editor(ctx: Ctx, id: Id, api: &ApiDef) -> AnyElement {
    let mut list = view().flex_col();
    list = list.child(
        view()
            .px(px(6.0))
            .h(px(27.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .bg(ui::tok("muted"))
            .child(view().w(px(16.0)))
            .child(column_label("参数名", 188.0))
            .child(column_label("参数值", 218.0))
            .child(column_label("类型", 122.0))
            .child(
                text("说明")
                    .flex_1()
                    .text_size(px(ui::font(9.5)))
                    .text_color(ui::muted()),
            )
            .child(view().w(px(24.0))),
    );
    for (index, row) in api.body_rows.iter().enumerate() {
        list = list.child(body_row_view(ctx, id, vec![index], row, 0, false));
    }
    list = list.child(
        view()
            .h(px(30.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(6.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        a.body_rows.push(KvRow::empty());
                    }
                    s.touch();
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::primary()))
            .child(
                text("添加参数")
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::primary()),
            ),
    );
    let hint_text = if api.body_mode == BodyMode::Multipart {
        "form-data：每个参数可以单独选择类型；file 类型选择一个文件后记录完整路径，发送时读取文件；array / object 可以逐项添加值并单独设置类型。"
    } else {
        "x-www-form-urlencoded：键值对会编码成 a=1&b=2 发送。"
    };
    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            view()
                .rounded(px(ui::round(8.0)))
                .border(px(1.0))
                .border_color(ui::line())
                .bg(ui::card())
                .p(px(4.0))
                .child(if window().width.0 < 820.0 {
                    scroll()
                        .horizontal()
                        .child(list.min_w(px(680.0)))
                        .into_element()
                } else {
                    list.into_element()
                }),
        )
        .child(ui::hint(hint_text))
        .into_element()
}

fn body_raw_editor(ctx: Ctx, id: Id, api: &ApiDef) -> AnyElement {
    let placeholder = match api.body_mode {
        BodyMode::Json => "{\n  \"name\": \"Ada\"\n}",
        BodyMode::Xml => "<user>\n  <name>Ada</name>\n</user>",
        BodyMode::GraphQL => "query {\n  users { id name }\n}",
        BodyMode::Binary => "二进制内容以文本形式保存",
        BodyMode::Msgpack => "msgpack 内容以文本形式保存",
        _ => "请求体内容…",
    };
    let body = api.body.clone();
    // A JSON body is edited in the code editor so keys, strings, numbers and
    // literals are coloured while typing, like the 生成代码 and Mock editors.
    // Other modes keep the plain multiline field.
    let content: AnyElement = if api.body_mode == BodyMode::Json {
        json_body_editor(ctx, id, body)
    } else {
        input()
            .multiline(true)
            .h(px(220.0))
            .w_full()
            .pl(px(10.0))
            .pr(px(34.0))
            .py(px(8.0))
            .rounded(px(ui::round(7.0)))
            .bg(ui::card())
            .border(px(1.0))
            .border_color(ui::line())
            .text_size(px(ui::font(12.5)))
            .font_family(ui::mono())
            .text_color(ui::ink())
            .placeholder(placeholder)
            .placeholder_color(ui::muted().light)
            .value(move || body.clone())
            .on_change(move |text: &str| {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        a.set_body_text(text);
                        s.touch();
                    }
                });
            })
            .into_element()
    };
    let mut column = view().flex_col().gap(px(4.0)).child(
        view()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(ui::caption("请求体"))
            .child(view().flex_1())
            .child(ui::hint(api.body_mode.content_type())),
    );
    if api.body_mode != BodyMode::None && !api.body_examples.is_empty() {
        column = column.child(request_body_examples_strip(ctx, id, api));
    }
    column
        .child(var_field(ctx, id, VarField::Body, 6.0, false, content))
        .into_element()
}

/// The request body's JSON editor: a real code editor, so the body is
/// highlighted with the same syntax colours as the response and Mock panes
/// instead of one colour of plain text.
fn json_body_editor(ctx: Ctx, id: Id, body: String) -> AnyElement {
    view()
        .w_full()
        .h(px(220.0))
        .rounded(px(ui::round(7.0)))
        .border(px(1.0))
        .border_color(ui::line())
        .bg(ui::card())
        .child(
            editor()
                .language(SharedString::from("json"))
                .placeholder(SharedString::from("{\n  \"name\": \"Ada\"\n}"))
                .value(move || SharedString::from(body.clone()))
                .on_change(move |text: &SharedString| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.set_body_text(text);
                            s.touch();
                        }
                    });
                })
                .line_numbers(false)
                .soft_wrap(true)
                .active_line(false)
                .indent_guides(false)
                .size_full(),
        )
        .into_element()
}

fn request_auth(ctx: Ctx, id: Id) -> AnyElement {
    let auth = ctx
        .state
        .with(|s| s.ws.api(id).map(|a| a.auth.clone()).unwrap_or_default());
    let kinds = [
        ("无认证", AuthKind::None),
        ("Bearer", AuthKind::Bearer),
        ("Basic", AuthKind::Basic),
        ("API Key", AuthKind::ApiKey),
    ];
    let mut row = view().flex_row().gap(px(4.0));
    for (label, kind) in kinds {
        let selected = auth.kind == kind;
        row = row.child(
            view()
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    ui::primary().opacity(0.12)
                } else {
                    ui::tok("muted")
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.auth.kind = kind;
                            s.touch();
                        }
                    });
                    ctx.bump();
                })
                .child(
                    text(label)
                        .text_size(px(ui::font(11.0)))
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                ),
        );
    }
    let mut body = view().flex_col().gap(px(10.0)).child(row);
    match auth.kind {
        AuthKind::None => {
            body = body.child(ui::hint("这个接口不发送认证信息。"));
        }
        AuthKind::Bearer => {
            body = body.child(field_input(ctx, id, "Token", AuthField::Token, true));
        }
        AuthKind::Basic => {
            body = body
                .child(field_input(ctx, id, "用户名", AuthField::Username, false))
                .child(field_input(ctx, id, "密码", AuthField::Password, true));
        }
        AuthKind::ApiKey => {
            body = body
                .child(field_input(ctx, id, "Key", AuthField::Key, false))
                .child(field_input(ctx, id, "Value", AuthField::Value, true));
        }
    }
    body.into_element()
}

#[derive(Clone, Copy)]
enum AuthField {
    Token,
    Username,
    Password,
    Key,
    Value,
}

fn field_input(ctx: Ctx, id: Id, label: &'static str, field: AuthField, secret: bool) -> View {
    view()
        .flex_col()
        .gap(px(4.0))
        .child(ui::caption(label))
        .child(
            input()
                .h(px(32.0))
                .px(px(9.0))
                .rounded(px(ui::round(6.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(12.5)))
                .text_color(ui::ink())
                .masked(secret)
                .value(move || {
                    ctx.rev.get();
                    ctx.state.with(|s| {
                        s.ws.api(id)
                            .map(|a| match field {
                                AuthField::Token => a.auth.token.clone(),
                                AuthField::Username => a.auth.username.clone(),
                                AuthField::Password => a.auth.password.clone(),
                                AuthField::Key => a.auth.key.clone(),
                                AuthField::Value => a.auth.value.clone(),
                            })
                            .unwrap_or_default()
                    })
                })
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            match field {
                                AuthField::Token => a.auth.token = text.to_string(),
                                AuthField::Username => a.auth.username = text.to_string(),
                                AuthField::Password => a.auth.password = text.to_string(),
                                AuthField::Key => a.auth.key = text.to_string(),
                                AuthField::Value => a.auth.value = text.to_string(),
                            }
                            s.touch();
                        }
                    });
                }),
        )
}

fn request_tests(ctx: Ctx, id: Id) -> AnyElement {
    let api = ctx.state.with(|s| s.ws.api(id).cloned());
    let Some(api) = api else {
        return view().into_element();
    };
    let mut list = view().flex_col().gap(px(6.0));
    list = list.child(
        view()
            .h(px(28.0))
            .px(px(10.0))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(ui::round(6.0)))
            .bg(ui::tok("muted"))
            .child(view().w(px(190.0)).child(ui::caption("校验方式")))
            .child(view().w(px(220.0)).child(ui::caption("目标 / 值")))
            .child(view().flex_1().child(ui::caption("期望")))
            .child(view().w(px(110.0)).child(ui::caption("结果"))),
    );
    for (index, assertion) in api.tests.iter().enumerate() {
        let kind = assertion.kind;
        let target = assertion.target.clone();
        let expected = assertion.expected.clone();
        let kind_anchor = element_ref();
        let open = ctx.assert_open.get() == Some(index);
        let result = api
            .last_response
            .as_ref()
            .map(|resp| evaluate(assertion, resp));
        let kind_chip = view()
            .w(px(190.0))
            .h(px(30.0))
            .px(px(9.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(6.0)))
            .bg(ui::card())
            .border(px(1.0))
            .border_color(if open { ui::primary() } else { ui::line() })
            .element_ref(&kind_anchor)
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.assert_open
                    .update(|v| *v = if *v == Some(index) { None } else { Some(index) });
                ctx.bump();
            })
            .child(
                text(kind.label())
                    .flex_1()
                    .text_size(px(ui::font(11.5)))
                    .text_color(ui::ink()),
            )
            .child(ui::icon(icons::ChevronDown, 10.0, ui::muted()));
        list = list.child(
            view()
                .p(px(7.0))
                .rounded(px(ui::round(8.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .flex_col()
                .gap(px(4.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(kind_chip)
                        .child(
                            input()
                                .w(px(220.0))
                                .h(px(30.0))
                                .px(px(8.0))
                                .rounded(px(ui::round(5.0)))
                                .bg(ui::card())
                                .border(px(1.0))
                                .border_color(ui::line())
                                .text_size(px(ui::font(12.0)))
                                .text_color(ui::ink())
                                .placeholder(kind.hint())
                                .value(target)
                                .on_change(move |text: &str| {
                                    ctx.state.with(|s| {
                                        if let Some(a) = s.ws.api_mut(id) {
                                            if let Some(t) = a.tests.get_mut(index) {
                                                t.target = text.to_string();
                                                s.touch();
                                            }
                                        }
                                    });
                                }),
                        )
                        .child(
                            input()
                                .flex_1()
                                .h(px(30.0))
                                .px(px(8.0))
                                .rounded(px(ui::round(5.0)))
                                .bg(ui::card())
                                .border(px(1.0))
                                .border_color(ui::line())
                                .text_size(px(ui::font(12.0)))
                                .text_color(ui::ink())
                                .value(expected)
                                .on_change(move |text: &str| {
                                    ctx.state.with(|s| {
                                        if let Some(a) = s.ws.api_mut(id) {
                                            if let Some(t) = a.tests.get_mut(index) {
                                                t.expected = text.to_string();
                                                s.touch();
                                            }
                                        }
                                    });
                                }),
                        )
                        .child(view().w(px(110.0)).child(match result {
                            Some(r) if r.passed => ui::badge("通过", ui::tok("success")),
                            Some(_) => ui::badge("失败", ui::tok("destructive")),
                            None => ui::badge("未运行", ui::muted()),
                        }))
                        .child(ui::icon_button(icons::Close, "删除断言", move || {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if index < a.tests.len() {
                                        a.tests.remove(index);
                                        s.touch();
                                    }
                                }
                            });
                            ctx.bump();
                        })),
                )
                .child(when(
                    move || ctx.assert_open.get() == Some(index),
                    move || {
                        vec![
                            assert_scrim(ctx),
                            assert_kind_menu(ctx, id, index, &kind_anchor, kind),
                        ]
                    },
                )),
        );
    }
    list = list.child(
        view()
            .h(px(32.0))
            .px(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(6.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        a.tests
                            .push(Assertion::new(AssertKind::StatusEquals, "", "200"));
                        s.touch();
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::primary()))
            .child(
                text("添加断言")
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::primary()),
            ),
    );
    view()
        .flex_col()
        .gap(px(8.0))
        .child(ui::hint(
            "请求发送后，这里会按每条断言校验真实响应。校验方式可以下拉切换。",
        ))
        .child(list)
        .into_element()
}

fn assert_scrim(ctx: Ctx) -> AnyElement {
    overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .on_press(move || {
            ctx.assert_open.set(None);
            ctx.bump();
        })
        .into_element()
}

fn assert_kind_menu(
    ctx: Ctx,
    id: Id,
    index: usize,
    anchor: &ElementRef,
    current: AssertKind,
) -> AnyElement {
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    for kind in AssertKind::all() {
        let selected = kind == current;
        card = card.child(menu_row(kind.label(), selected, move || {
            ctx.state.with(|s| {
                if let Some(a) = s.ws.api_mut(id) {
                    if let Some(t) = a.tests.get_mut(index) {
                        t.kind = kind;
                        s.touch();
                    }
                }
            });
            ctx.assert_open.set(None);
            ctx.bump();
        }));
    }
    dropdown_panel(anchor, Align::Start, 230.0, card)
}

/// One inline run of Markdown: bold, italic, inline code or a link label.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MdRun {
    Plain,
    Bold,
    Italic,
    Code,
    Link,
    BoldItalic,
}

/// Split a line of Markdown into styled runs. It is deliberately small: the
/// person asked for headings, lists, bold, inline code, links and fenced
/// code to read as formatted text instead of source.
fn md_runs(line: &str) -> Vec<(String, MdRun)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<(String, MdRun)> = Vec::new();
    let mut buf = String::new();
    let mut bold = false;
    let mut italic = false;
    fn flush(buf: &mut String, out: &mut Vec<(String, MdRun)>, bold: bool, italic: bool) {
        if buf.is_empty() {
            return;
        }
        let style = match (bold, italic) {
            (true, true) => MdRun::BoldItalic,
            (true, false) => MdRun::Bold,
            (false, true) => MdRun::Italic,
            (false, false) => MdRun::Plain,
        };
        out.push((std::mem::take(buf), style));
    }
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            flush(&mut buf, &mut out, bold, italic);
            bold = !bold;
            i += 2;
            continue;
        }
        if c == '_' && i + 1 < chars.len() && chars[i + 1] == '_' {
            flush(&mut buf, &mut out, bold, italic);
            bold = !bold;
            i += 2;
            continue;
        }
        if c == '*' {
            flush(&mut buf, &mut out, bold, italic);
            italic = !italic;
            i += 1;
            continue;
        }
        if c == '`' {
            flush(&mut buf, &mut out, bold, italic);
            let mut code = String::new();
            i += 1;
            while i < chars.len() && chars[i] != '`' {
                code.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            if !code.is_empty() {
                out.push((code, MdRun::Code));
            }
            continue;
        }
        if c == '[' {
            if let Some(close) = chars[i..].iter().position(|x| *x == ']') {
                let close = i + close;
                if close + 1 < chars.len() && chars[close + 1] == '(' {
                    if let Some(end) = chars[close..].iter().position(|x| *x == ')') {
                        let end = close + end;
                        flush(&mut buf, &mut out, bold, italic);
                        let label: String = chars[i + 1..close].iter().collect();
                        out.push((label, MdRun::Link));
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        buf.push(c);
        i += 1;
    }
    flush(&mut buf, &mut out, bold, italic);
    out
}

/// One formatted line, with nested text spans for its runs.
fn md_text(line: &str, size: f32, color: AdaptiveColor) -> Text {
    let size = ui::font(size);
    let runs = md_runs(line);
    let mut out = text("")
        .text_size(px(size))
        .text_color(color)
        .line_height(px(size * 1.65));
    for (text_value, style) in runs {
        let span = text(text_value)
            .text_size(px(size))
            .text_color(match style {
                MdRun::Code | MdRun::Link => ui::primary(),
                _ => color,
            });
        let span = if matches!(style, MdRun::Bold | MdRun::BoldItalic) {
            span.font_weight(FontWeight::BOLD)
        } else {
            span
        };
        let span = if matches!(style, MdRun::Italic | MdRun::BoldItalic) {
            span.italic()
        } else {
            span
        };
        let span = if style == MdRun::Code {
            span.font_family(ui::mono())
        } else {
            span
        };
        out = out.child(span);
    }
    out
}

/// Render Markdown as a stack of native blocks. Headings, paragraphs,
/// bullet and numbered lists, quotes, rules and fenced code are enough for
/// interface descriptions and Markdown documents in this workspace.
fn markdown_blocks(markdown: &str) -> Vec<AnyElement> {
    let normalized = markdown.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut out: Vec<AnyElement> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let raw = lines[i];
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        if trimmed.starts_with("```") {
            let mut code = String::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            out.push(
                view()
                    .w_full()
                    .p(px(10.0))
                    .rounded(px(ui::round(7.0)))
                    .bg(ui::tok("muted"))
                    .border(px(1.0))
                    .border_color(ui::line())
                    .child(
                        text(code)
                            .font_family(ui::mono())
                            .text_size(px(ui::font(12.0)))
                            .line_height(px(18.0))
                            .text_color(ui::ink()),
                    )
                    .into_element(),
            );
            continue;
        }
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            let heading = trimmed[level..].trim();
            let size = match level {
                1 => 21.0,
                2 => 17.5,
                3 => 15.5,
                4 => 14.0,
                _ => 13.0,
            };
            out.push(
                view()
                    .w_full()
                    .pt(px(if level <= 2 { 8.0 } else { 4.0 }))
                    .child(md_text(heading, size, ui::ink()).font_weight(FontWeight::BOLD))
                    .into_element(),
            );
            i += 1;
            continue;
        }
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            out.push(ui::divider().into_element());
            i += 1;
            continue;
        }
        if let Some(quote) = trimmed.strip_prefix('>') {
            out.push(
                view()
                    .w_full()
                    .pl(px(10.0))
                    .py(px(2.0))
                    .border_l(px(2.0))
                    .border_l_color(ui::primary().opacity(0.5))
                    .child(md_text(quote.trim(), 12.5, ui::muted()))
                    .into_element(),
            );
            i += 1;
            continue;
        }
        let indent = (line.len() - trimmed.len()) / 2;
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            out.push(
                view()
                    .w_full()
                    .pl(px(indent as f32 * 12.0))
                    .flex_row()
                    .items_start()
                    .gap(px(7.0))
                    .child(
                        text("•")
                            .text_size(px(ui::font(12.5)))
                            .text_color(ui::primary()),
                    )
                    .child(md_text(item, 12.5, ui::ink()).flex_1().min_w(px(0.0)))
                    .into_element(),
            );
            i += 1;
            continue;
        }
        let ordered = trimmed
            .find(". ")
            .filter(|dot| trimmed[..*dot].chars().all(|c| c.is_ascii_digit()));
        if let Some(dot) = ordered {
            let number = &trimmed[..dot];
            let item = &trimmed[dot + 2..];
            out.push(
                view()
                    .w_full()
                    .pl(px(indent as f32 * 12.0))
                    .flex_row()
                    .items_start()
                    .gap(px(7.0))
                    .child(
                        text(format!("{number}."))
                            .text_size(px(ui::font(12.0)))
                            .text_color(ui::muted()),
                    )
                    .child(md_text(item, 12.5, ui::ink()).flex_1().min_w(px(0.0)))
                    .into_element(),
            );
            i += 1;
            continue;
        }
        // A paragraph runs until a blank line or another block.
        let mut paragraph = String::new();
        while i < lines.len() {
            let piece = lines[i].trim();
            if piece.is_empty()
                || piece.starts_with('#')
                || piece.starts_with("```")
                || piece.starts_with("- ")
                || piece.starts_with("* ")
                || piece.starts_with("+ ")
                || piece.starts_with('>')
            {
                break;
            }
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(piece);
            i += 1;
        }
        out.push(md_text(&paragraph, 12.8, ui::ink()).into_element());
    }
    out
}

/// The "返回响应" editor: status, body structure and any number of named
/// example bodies. This is where the interface's response definition is
/// actually written, rather than only previewed in the docs.
fn response_definition_editor(ctx: Ctx, id: Id) -> AnyElement {
    let responses = ctx.state.with(|s| {
        s.ws.api(id)
            .map(|a| a.responses.clone())
            .unwrap_or_default()
    });
    let example_body = ctx.state.with(|s| {
        s.ws.api(id)
            .map(|a| {
                if !a.response_example.trim().is_empty() {
                    a.response_example.clone()
                } else {
                    a.last_response
                        .as_ref()
                        .map(|r| r.body.clone())
                        .unwrap_or_else(|| {
                            "{\n  \"code\": 0,\n  \"message\": \"ok\"\n}".to_string()
                        })
                }
            })
            .unwrap_or_default()
    });
    let mut col = view().flex_col().gap(px(12.0));
    col = col.child(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                view()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        text("返回响应")
                            .text_size(px(ui::font(17.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ui::ink()),
                    )
                    .child(ui::hint(
                        "定义状态码、响应头的格式、返回结构，并为同一个响应保存多组示例数据。",
                    )),
            )
            .child(view().flex_1())
            .child(ui::outline_button("从当前示例生成", move || {
                let body = ctx.state.with(|s| {
                    s.ws.api(id)
                        .map(|a| {
                            if !a.response_example.trim().is_empty() {
                                a.response_example.clone()
                            } else {
                                a.last_response
                                    .as_ref()
                                    .map(|r| r.body.clone())
                                    .unwrap_or_default()
                            }
                        })
                        .unwrap_or_default()
                });
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        if a.responses.is_empty() {
                            a.responses = vec![ResponseDefinition::seeded(200, "成功响应", &body)];
                            a.selected_response = 0;
                        } else {
                            // Regenerate the status the person has open; the
                            // other statuses keep their own definitions.
                            let index =
                                a.selected_response.min(a.responses.len().saturating_sub(1));
                            let status = a.responses[index].status;
                            let name = a.responses[index].name.clone();
                            a.responses[index] = ResponseDefinition::seeded(status, &name, &body);
                        }
                        s.touch();
                    }
                });
                ctx.bump();
            })),
    );
    if responses.is_empty() {
        col = col.child(
            view()
                .p(px(16.0))
                .rounded(px(ui::round(9.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .flex_col()
                .gap(px(6.0))
                .child(
                    text("还没有定义返回响应")
                        .text_size(px(ui::font(13.0)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui::ink()),
                )
                .child(ui::hint(
                    "点「从当前示例生成」会按接口已有的示例响应创建 200 响应、字段结构和第一组示例数据；已经有响应时只重建当前选中的状态。也可以从「＋ 添加」开始。",
                )),
        );
    }
    let selected = ctx.state.with(|s| {
        s.ws.api(id)
            .map(|a| a.selected_response.min(a.responses.len().saturating_sub(1)))
            .unwrap_or(0)
    });
    if !responses.is_empty() {
        // The tab strip and the open status share one column with no gap, so
        // the active tab merges into the panel below like a card tab.
        let mut tabs_and_pane = view().flex_col();
        tabs_and_pane = tabs_and_pane.child(status_card_tabs(ctx, id, &responses, selected, true));
        for (index, response) in responses.iter().enumerate() {
            if index != selected {
                continue;
            }
            tabs_and_pane =
                tabs_and_pane.child(response_card(ctx, id, index, response, &example_body));
        }
        col = col.child(tabs_and_pane);
    }
    col.into_element()
}

fn response_card(
    ctx: Ctx,
    id: Id,
    response_index: usize,
    response: &ResponseDefinition,
    fallback_body: &str,
) -> AnyElement {
    let status = response.status.to_string();
    let name = response.name.clone();
    let description = response.description.clone();
    let content_type = response.content_type.clone();
    let tone = status_tone(response.status);
    let is_json_type = content_type.contains("json");
    let headers_open = ctx.response_headers_open;
    let fields = response.fields.clone();
    let headers = response.headers.clone();
    let examples = response.examples.clone();
    let selected = response
        .selected_example
        .min(examples.len().saturating_sub(1));
    let body = response.selected_body().to_string();
    let from_body = if body.trim().is_empty() {
        fallback_body.to_string()
    } else {
        body.clone()
    };
    let mut card = view()
        .rounded_b(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_t(px(0.0))
        .border_color(ui::line())
        .flex_col();

    // Status, response name and content type, laid out with the same labels
    // the original's response editor uses.
    card = card.child(
        view()
            .p(px(10.0))
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .border_b(px(1.0))
            .border_b_color(ui::line())
            .child(ui::hint("HTTP 状态码："))
            .child(
                view().w(px(62.0)).child(
                    input()
                        .h(px(28.0))
                        .px(px(7.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::tok("muted"))
                        .text_size(px(ui::font(12.0)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_family(ui::mono())
                        .text_color(tone.text)
                        .value(move || status.clone())
                        .on_change(move |text: &str| {
                            if let Ok(code) = text.trim().parse::<u16>() {
                                ctx.state.with(|s| {
                                    if let Some(a) = s.ws.api_mut(id) {
                                        if let Some(r) = a.responses.get_mut(response_index) {
                                            r.status = code;
                                            s.touch();
                                        }
                                    }
                                });
                            }
                        }),
                ),
            )
            .child(ui::hint("名称："))
            .child(
                input()
                    .w(px(170.0))
                    .h(px(28.0))
                    .px(px(7.0))
                    .rounded(px(ui::round(5.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::ink())
                    .placeholder("响应名称")
                    .value(move || name.clone())
                    .on_change(move |text: &str| {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                if let Some(r) = a.responses.get_mut(response_index) {
                                    r.name = text.to_string();
                                    s.touch();
                                }
                            }
                        });
                    }),
            )
            .child(ui::hint("内容格式："))
            .child(ui::badge(
                if is_json_type { "JSON" } else { "RAW" },
                ui::muted(),
            ))
            .child(
                input()
                    .w(px(200.0))
                    .h(px(28.0))
                    .px(px(7.0))
                    .rounded(px(ui::round(5.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(11.5)))
                    .font_family(ui::mono())
                    .text_color(ui::muted())
                    .placeholder("application/json")
                    .value(move || content_type.clone())
                    .on_change(move |text: &str| {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                if let Some(r) = a.responses.get_mut(response_index) {
                                    r.content_type = text.to_string();
                                    s.touch();
                                }
                            }
                        });
                    }),
            )
            .child(view().flex_1())
            .child(ui::icon_button(
                icons::Trash,
                "删除这个响应",
                move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            if response_index < a.responses.len() {
                                a.responses.remove(response_index);
                                if response_index < a.selected_response {
                                    a.selected_response -= 1;
                                }
                                a.selected_response =
                                    a.selected_response.min(a.responses.len().saturating_sub(1));
                                s.touch();
                            }
                        }
                    });
                    ctx.bump();
                },
            )),
    );
    // The status's explanation from the imported document, editable here.
    card = card.child(
        view()
            .px(px(10.0))
            .py(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .border_b(px(1.0))
            .border_b_color(ui::line())
            .child(ui::hint("说明："))
            .child(
                input()
                    .flex_1()
                    .h(px(27.0))
                    .px(px(7.0))
                    .rounded(px(ui::round(5.0)))
                    .bg(ui::card())
                    .text_size(px(ui::font(11.5)))
                    .text_color(ui::muted())
                    .placeholder("这个状态什么情况下返回，例如：请求过于频繁")
                    .value(move || description.clone())
                    .on_change(move |text: &str| {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                if let Some(r) = a.responses.get_mut(response_index) {
                                    r.description = text.to_string();
                                    s.touch();
                                }
                            }
                        });
                    }),
            ),
    );

    // Headers this status returns, e.g. `Retry-After` on a 423.
    let mut header_rows = view().flex_col();
    for (header_index, header) in headers.iter().enumerate() {
        let name = header.name.clone();
        let kind = header.kind.clone();
        let example = header.example.clone();
        let description = header.description.clone();
        header_rows = header_rows.child(
            view()
                .py(px(4.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    input()
                        .w(px(150.0))
                        .h(px(27.0))
                        .px(px(7.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("Header 名称")
                        .value(move || name.clone())
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.responses.get_mut(response_index) {
                                        if let Some(h) = r.headers.get_mut(header_index) {
                                            h.name = text.to_string();
                                            s.touch();
                                        }
                                    }
                                }
                            });
                        }),
                )
                .child(
                    input()
                        .w(px(84.0))
                        .h(px(27.0))
                        .px(px(7.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::primary())
                        .placeholder("类型")
                        .value(move || kind.clone())
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.responses.get_mut(response_index) {
                                        if let Some(h) = r.headers.get_mut(header_index) {
                                            h.kind = text.to_string();
                                            s.touch();
                                        }
                                    }
                                }
                            });
                        }),
                )
                .child(
                    input()
                        .w(px(150.0))
                        .h(px(27.0))
                        .px(px(7.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.0)))
                        .font_family(ui::mono())
                        .text_color(ui::muted())
                        .placeholder("示例值")
                        .value(move || example.clone())
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.responses.get_mut(response_index) {
                                        if let Some(h) = r.headers.get_mut(header_index) {
                                            h.example = text.to_string();
                                            s.touch();
                                        }
                                    }
                                }
                            });
                        }),
                )
                .child(
                    view()
                        .px(px(4.0))
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.responses.get_mut(response_index) {
                                        if let Some(h) = r.headers.get_mut(header_index) {
                                            h.required = !h.required;
                                            s.touch();
                                        }
                                    }
                                }
                            });
                            ctx.bump();
                        })
                        .child(ui::badge(
                            "必填",
                            if header.required {
                                ui::primary()
                            } else {
                                ui::muted()
                            },
                        )),
                )
                .child(
                    input()
                        .flex_1()
                        .h(px(27.0))
                        .px(px(7.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::muted())
                        .placeholder("说明")
                        .value(move || description.clone())
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.responses.get_mut(response_index) {
                                        if let Some(h) = r.headers.get_mut(header_index) {
                                            h.description = text.to_string();
                                            s.touch();
                                        }
                                    }
                                }
                            });
                        }),
                )
                .child(ui::icon_button(
                    icons::Trash,
                    "删除这个响应头",
                    move || {
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                if let Some(r) = a.responses.get_mut(response_index) {
                                    if header_index < r.headers.len() {
                                        r.headers.remove(header_index);
                                        s.touch();
                                    }
                                }
                            }
                        });
                        ctx.bump();
                    },
                )),
        );
    }
    // Body structure.
    let mut fields_col = view().flex_col().gap(px(4.0));
    fields_col = fields_col.child(
        view()
            .h(px(30.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(ui::icon(icons::Layers, 12.0, ui::primary()))
            .child(
                text("根节点")
                    .text_size(px(ui::font(11.5)))
                    .font_family(ui::mono())
                    .text_color(ui::ink()),
            )
            .child(ui::badge("Object", ui::muted()))
            .child(view().flex_1())
            .child(ui::hint(format!("{} 个字段", fields.len()))),
    );
    fields_col = fields_col.child(
        view()
            .h(px(26.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(view().w(px(34.0)).child(ui::caption("必填")))
            .child(view().w(px(176.0)).child(ui::caption("字段名")))
            .child(view().w(px(108.0)).child(ui::caption("类型")))
            .child(view().flex_1().child(ui::caption("示例值")))
            .child(view().w(px(170.0)).child(ui::caption("说明")))
            .child(view().w(px(24.0))),
    );
    if fields.is_empty() {
        fields_col = fields_col.child(view().px(px(6.0)).py(px(8.0)).child(ui::hint(
            "还没有返回字段，可以手动添加，或用下面的示例生成结构。",
        )));
    }
    for (field_index, field) in fields.iter().enumerate() {
        fields_col = fields_col.child(response_field_row(
            ctx,
            id,
            response_index,
            vec![field_index],
            field,
            0,
            false,
        ));
    }
    fields_col = fields_col.child(
        view()
            .h(px(30.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(6.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        if let Some(r) = a.responses.get_mut(response_index) {
                            r.fields.push(ResponseField::new("", "string"));
                            s.touch();
                        }
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::primary()))
            .child(
                text("添加字段")
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::primary()),
            ),
    );
    card = card.child(
        view()
            .p(px(10.0))
            .flex_col()
            .gap(px(5.0))
            .border_b(px(1.0))
            .border_b_color(ui::line())
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::caption("Body 返回结构"))
                    .child(view().flex_1())
                    .child(ui::outline_button("用示例生成结构", move || {
                        let body = ctx.state.with(|s| {
                            s.ws.api(id)
                                .and_then(|a| a.responses.get(response_index))
                                .map(|r| r.selected_body().to_string())
                                .unwrap_or_default()
                        });
                        if body.trim().is_empty() {
                            return;
                        }
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                if let Some(r) = a.responses.get_mut(response_index) {
                                    r.fields = fields_from_json(&body);
                                    s.touch();
                                }
                            }
                        });
                        ctx.bump();
                    })),
            )
            .child(fields_col),
    );

    card = card.child(response_examples_editor(
        ctx,
        id,
        response_index,
        &examples,
        selected,
        &from_body,
    ));
    // Headers sit under the examples and stay folded until asked for, the
    // way the original's response editor keeps them out of the way.
    let header_count = headers.len();
    let mut headers_section = view()
        .w_full()
        .flex_col()
        .border_t(px(1.0))
        .border_t_color(ui::line())
        .child(
            view()
                .px(px(10.0))
                .py(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    headers_open.set(!headers_open.get());
                    ctx.bump();
                })
                .child(ui::icon(
                    if headers_open.get() {
                        icons::ChevronDown
                    } else {
                        icons::ChevronRight
                    },
                    11.0,
                    ui::muted(),
                ))
                .child(
                    text("Headers")
                        .text_size(px(ui::font(12.0)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui::ink()),
                )
                .when(header_count > 0, |v| {
                    v.child(ui::hint(format!("{header_count} 个响应头")))
                })
                .child(view().flex_1())
                .child(ui::outline_button("添加 Header", move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            if let Some(r) = a.responses.get_mut(response_index) {
                                r.headers.push(crate::model::ResponseHeader::empty());
                                s.touch();
                            }
                        }
                    });
                    if !headers_open.get_untracked() {
                        headers_open.set(true);
                    }
                    ctx.bump();
                })),
        );
    if headers_open.get() {
        headers_section = headers_section.child(view().px(px(10.0)).pb(px(8.0)).child(
            if headers.is_empty() {
                ui::hint("还没有响应头。").into_element()
            } else {
                header_rows.into_element()
            },
        ));
    }
    card = card.child(headers_section);
    card.into_element()
}

/// Open the 添加/修改示例 dialog for one status response. `example` is None
/// when a new example is being created.
fn open_response_example_dialog(ctx: Ctx, api: Id, response: usize, example: Option<usize>) {
    let draft = ctx.state.with(|s| {
        s.ws.api(api)
            .and_then(|a| a.responses.get(response))
            .map(|r| {
                let editing = example.and_then(|index| r.examples.get(index));
                ExampleDraft {
                    name: editing.map(|e| e.name.clone()).unwrap_or_default(),
                    body: editing.map(|e| e.body.clone()).unwrap_or_default(),
                    description: editing.map(|e| e.description.clone()).unwrap_or_default(),
                    oas_key: editing.map(|e| e.oas_key.clone()).unwrap_or_default(),
                    oas_extensions: editing
                        .map(|e| e.oas_extensions.clone())
                        .unwrap_or_default(),
                    show_description: editing
                        .map(|e| !e.description.trim().is_empty())
                        .unwrap_or(false),
                    show_extensions: editing
                        .map(|e| !e.oas_extensions.trim().is_empty())
                        .unwrap_or(false),
                }
            })
            .unwrap_or_default()
    });
    ctx.example_draft.set(Some(draft));
    let dialog = Dialog::ResponseExample {
        api,
        response,
        example,
    };
    ctx.state.with(|s| s.dialog = dialog.clone());
    ctx.dialog.set(dialog);
    ctx.bump();
}

/// The examples strip inside the response editor: card tabs named after the
/// saved examples, an "+ 添加" tab, and the JSON preview of the open example.
///
/// Hovering the example content reveals the pencil and bin at its top-right,
/// the way the original's `.actions-wrap` does. Clicking the pencil opens the
/// 修改示例 dialog instead of editing the body in place.
fn response_examples_editor(
    ctx: Ctx,
    id: Id,
    response_index: usize,
    examples: &[ResponseExample],
    selected: usize,
    fallback_body: &str,
) -> AnyElement {
    let selected = selected.min(examples.len().saturating_sub(1));
    let selected_body = examples
        .get(selected)
        .map(|example| example.body.clone())
        .filter(|body| !body.trim().is_empty())
        .unwrap_or_else(|| fallback_body.to_string());
    let mut strip = view()
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_end()
        .gap(px(2.0))
        .border_b(px(1.0))
        .border_b_color(ui::line())
        .group();
    strip = strip.child(view().pb(px(7.0)).pr(px(4.0)).child(ui::caption("示例")));
    for (index, example) in examples.iter().enumerate() {
        let active = index == selected;
        let name = if example.name.trim().is_empty() {
            format!("示例 {}", index + 1)
        } else {
            example.name.clone()
        };
        strip = strip.child(
            view()
                .h(px(CARD_TAB_HEIGHT))
                .px(px(9.0))
                .mb(px(-1.0))
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .rounded_t(px(ui::round(7.0)))
                .border(px(1.0))
                .border_color(ui::line())
                .border_b_color(if active { ui::card() } else { ui::line() })
                .bg(if active { ui::card() } else { ui::tok("muted") })
                .hover(move |s| {
                    s.bg(if active {
                        ui::card()
                    } else {
                        ui::tok("accent")
                    })
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            if let Some(r) = a.responses.get_mut(response_index) {
                                r.selected_example = index;
                                s.touch();
                            }
                        }
                    });
                    ctx.bump();
                })
                .child(ui::icon(
                    icons::File,
                    10.0,
                    if active { ui::primary() } else { ui::muted() },
                ))
                .child(
                    view().max_w(px(170.0)).child(
                        text(name)
                            .number_of_lines(1)
                            .text_size(px(ui::font(11.5)))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active { ui::ink() } else { ui::muted() }),
                    ),
                ),
        );
    }
    strip = strip.child(view().flex_1());
    strip = strip.child(
        view()
            .px(px(8.0))
            .py(px(5.0))
            .mb(px(5.0))
            .rounded(px(ui::round(6.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .active(|s| s.opacity(0.65))
            .on_press(move || {
                open_response_example_dialog(ctx, id, response_index, None);
            })
            .child(
                text("＋ 添加")
                    .text_size(px(ui::font(11.5)))
                    .text_color(ui::primary()),
            ),
    );

    let mut section = view().p(px(10.0)).flex_col().gap(px(8.0)).child(strip);
    if examples.is_empty() {
        section = section.child(
            view()
                .p(px(12.0))
                .rounded(px(ui::round(6.0)))
                .bg(ui::tok("muted"))
                .flex_col()
                .gap(px(4.0))
                .child(ui::hint("内容为空"))
                .child(ui::hint(
                    "点「＋ 添加」写一组示例，文档、调试和 Mock 都会使用它。",
                )),
        );
    } else {
        let mut preview = view()
            .w_full()
            .min_h(px(64.0))
            .max_h(px(280.0))
            .relative()
            .group()
            .rounded(px(ui::round(7.0)))
            .border(px(1.0))
            .border_color(ui::line())
            .bg(ui::tok("muted"))
            .child(scroll().max_h(px(280.0)).p(px(12.0)).child(
                if serde_json::from_str::<serde_json::Value>(&selected_body).is_ok() {
                    json_view(&selected_body).into_element()
                } else {
                    text(selected_body.clone())
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .into_element()
                },
            ));
        // The original puts the example actions in the pane's top-right
        // corner (.actions-wrap) and only shows them while the example is
        // hovered; the same sits over the JSON here.
        preview = preview.child(
            view()
                .absolute()
                .top(px(4.0))
                .right(px(4.0))
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .child(
                    button()
                        .w(px(24.0))
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(5.0)))
                        .opacity(0.0)
                        .group_hover(|s| s.opacity(1.0))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .active(|s| s.opacity(0.6))
                        .accessibility_label("修改示例")
                        .on_press(move || {
                            open_response_example_dialog(ctx, id, response_index, Some(selected));
                        })
                        .child(ui::icon(icons::Edit, 13.0, ui::primary())),
                )
                .child(
                    button()
                        .w(px(24.0))
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(5.0)))
                        .opacity(0.0)
                        .group_hover(|s| s.opacity(1.0))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .active(|s| s.opacity(0.6))
                        .accessibility_label("删除这组示例")
                        .on_press(move || {
                            // The original wraps this trash in a Popconfirm
                            // (75562.4355bffa.async.js at 63,900); the removal
                            // runs only after the confirmation.
                            let dialog = Dialog::DeleteExample {
                                api: id,
                                response: response_index,
                                example: selected,
                            };
                            ctx.state.with(|s| s.dialog = dialog.clone());
                            ctx.dialog.set(dialog);
                            ctx.bump();
                        })
                        .child(ui::icon(icons::Trash, 13.0, ui::muted())),
                ),
        );
        if let Some(example) = examples.get(selected) {
            if !example.description.trim().is_empty() {
                preview = preview.child(
                    view()
                        .px(px(12.0))
                        .pb(px(8.0))
                        .child(ui::hint(example.description.clone())),
                );
            }
        }
        section = section.child(preview);
    }
    section.into_element()
}

fn response_field_row(
    ctx: Ctx,
    id: Id,
    response_index: usize,
    path: Vec<usize>,
    field: &ResponseField,
    depth: usize,
    array_child: bool,
) -> AnyElement {
    let required = field.required;
    let name = field.name.clone();
    let example = field.example.clone();
    let desc = field.description.clone();
    let kind = field.kind.clone();
    let index = *path.last().unwrap_or(&0);
    let path_required = path.clone();
    let path_name = path.clone();
    let path_example = path.clone();
    let path_desc = path.clone();
    let path_remove = path.clone();
    let path_add = path.clone();
    let nested = kind == "array" || kind == "object";
    let child_kind = kind.clone();

    let mut line = view()
        .min_h(px(34.0))
        .pl(px(depth as f32 * 16.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .border_b(px(1.0))
        .border_b_color(ui::line());
    line = line.child(view().w(px(34.0)).items_center().child(required_checkbox(
        ctx,
        required,
        move || {
            ctx.state.with(|s| {
                if let Some(a) = s.ws.api_mut(id) {
                    if let Some(r) = a.responses.get_mut(response_index) {
                        if let Some(f) = response_field_at_mut(&mut r.fields, &path_required) {
                            f.required = !f.required;
                            s.touch();
                        }
                    }
                }
            });
            ctx.bump();
        },
    )));
    line = line.child(if array_child {
        view().w(px(176.0)).child(
            text(format!("[{index}]"))
                .text_size(px(ui::font(11.0)))
                .font_family(ui::mono())
                .text_color(ui::muted()),
        )
    } else {
        view().w(px(176.0)).child(
            input()
                .h(px(28.0))
                .px(px(7.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(11.5)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .placeholder("字段名")
                .placeholder_color(ui::muted().light)
                .value(move || name.clone())
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            if let Some(r) = a.responses.get_mut(response_index) {
                                if let Some(f) = response_field_at_mut(&mut r.fields, &path_name) {
                                    f.name = text.to_string();
                                    s.touch();
                                }
                            }
                        }
                    });
                }),
        )
    });
    line = line.child(kind_box(
        ctx,
        &kind,
        KindMenu::Response {
            api: id,
            response: response_index,
            path: path.clone(),
            x: 0.0,
            y: 0.0,
        },
        108.0,
    ));
    line = line.child(
        view().flex_1().child(
            input()
                .h(px(28.0))
                .px(px(7.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(11.5)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .placeholder("示例值")
                .placeholder_color(ui::muted().light)
                .value(move || example.clone())
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            if let Some(r) = a.responses.get_mut(response_index) {
                                if let Some(f) = response_field_at_mut(&mut r.fields, &path_example)
                                {
                                    f.example = text.to_string();
                                    s.touch();
                                }
                            }
                        }
                    });
                }),
        ),
    );
    line = line.child(
        view().w(px(170.0)).child(
            input()
                .h(px(28.0))
                .px(px(7.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(11.5)))
                .text_color(ui::muted())
                .placeholder("说明")
                .placeholder_color(ui::muted().light)
                .value(move || desc.clone())
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            if let Some(r) = a.responses.get_mut(response_index) {
                                if let Some(f) = response_field_at_mut(&mut r.fields, &path_desc) {
                                    f.description = text.to_string();
                                    s.touch();
                                }
                            }
                        }
                    });
                }),
        ),
    );
    line = line.child(
        view()
            .w(px(24.0))
            .items_center()
            .justify_center()
            .rounded(px(ui::round(4.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(a) = s.ws.api_mut(id) {
                        if let Some(r) = a.responses.get_mut(response_index) {
                            if remove_response_field(&mut r.fields, &path_remove) {
                                s.touch();
                            }
                        }
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Trash, 12.0, ui::muted())),
    );

    let mut col = view().flex_col().child(line);
    if nested {
        for (child_index, child) in field.children.iter().enumerate() {
            let mut child_path = path.clone();
            child_path.push(child_index);
            col = col.child(response_field_row(
                ctx,
                id,
                response_index,
                child_path,
                child,
                depth + 1,
                child_kind == "array",
            ));
        }
        let add_label = if child_kind == "array" {
            "添加数组元素"
        } else {
            "添加子字段"
        };
        col = col.child(
            view()
                .pl(px((depth + 1) as f32 * 16.0 + 34.0))
                .h(px(28.0))
                .child(
                    view()
                        .h(px(24.0))
                        .px(px(5.0))
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .rounded(px(ui::round(5.0)))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.responses.get_mut(response_index) {
                                        if let Some(f) =
                                            response_field_at_mut(&mut r.fields, &path_add)
                                        {
                                            f.children.push(ResponseField::new("", "string"));
                                            s.touch();
                                        }
                                    }
                                }
                            });
                            ctx.bump();
                        })
                        .child(ui::icon(icons::Plus, 10.0, ui::primary()))
                        .child(
                            text(add_label)
                                .text_size(px(ui::font(10.5)))
                                .text_color(ui::primary()),
                        ),
                ),
        );
    }
    col.into_element()
}

/// The colour class Apifox gives a status code (module 17951, `xj`):
/// 2xx green, 3xx blue, 4xx gold, 5xx red, anything else blue. Each class has a
/// text, a soft background and a border token.
struct StatusTone {
    text: AdaptiveColor,
    bg: AdaptiveColor,
    border: AdaptiveColor,
}

fn status_tone(status: u16) -> StatusTone {
    let prefix = status_tone_prefix(status);
    StatusTone {
        text: ui::tok(prefix),
        bg: ui::tok(&format!("{prefix}-bg")),
        border: ui::tok(&format!("{prefix}-border")),
    }
}

/// The theme token prefix for a status code. Split out from [`status_tone`]
/// so the range rule can be tested without a reactive UI runtime.
fn status_tone_prefix(status: u16) -> &'static str {
    match status {
        200..=299 => "status-success",
        300..=399 => "status-info",
        400..=499 => "status-warning",
        // The original tests `t >= 500` with no upper bound, so 6xx and any
        // larger numeric code are red too (module 17951 function `f` at byte
        // 115,749: the last arm is the `>= 500` red, then the blue fallback).
        500..=u16::MAX => "status-danger",
        // 1xx and 0 are blue in the original (no branch matches).
        _ => "status-info",
    }
}

/// The short status name Apifox uses in a response tab (module 195331). Codes
/// not in the table fall back to the response's own description.
fn status_short_name(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "",
    }
}

/// The original's tab label rule (short status name, else the description).
/// The rebuild no longer prints it on the card tabs — the person asked for the
/// bare status code — but the rule is kept for the Mock table and the tests
/// that describe where the short names came from.
#[cfg(test)]
fn status_tab_name(response: &ResponseDefinition) -> String {
    let short = status_short_name(response.status);
    if !short.is_empty() {
        return short.to_string();
    }
    response.description.trim().to_string()
}

///
/// Apifox renders these as Ant Design card tabs (`type: "card"`): a 2 px
/// gutter, 42 px tall tabs with an 8 px top radius, the inactive tabs filled
/// with the light `fill-3` grey and the open one merged into the white card
/// below. The person asked for that shape and for the tab to carry only the
/// status code, with no "OK"/description text after it.
/// Ant Design card-tab height. The design tokens set it in
/// `dist/renderer/index.efe6d7b0.css` at byte 84,738:
/// `--ui-tabs-card-height:42px`. The docs and edit panes both use card tabs,
/// so their status cards and the nested example tabs are 42px tall.
const CARD_TAB_HEIGHT: f32 = 42.0;

fn status_card_tabs(
    ctx: Ctx,
    id: Id,
    responses: &[ResponseDefinition],
    selected: usize,
    add: bool,
) -> AnyElement {
    let mut row = view()
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_end()
        .gap(px(2.0))
        .pt(px(4.0))
        .border_b(px(1.0))
        .border_b_color(ui::line());
    if responses.is_empty() {
        row = row.child(view().pb(px(8.0)).child(ui::hint("还没有返回响应。")));
    }
    for (index, response) in responses.iter().enumerate() {
        let active = index == selected;
        let status = response.status;
        let tone = status_tone(status);
        row = row.child(
            view()
                .h(px(CARD_TAB_HEIGHT))
                .px(px(14.0))
                .mb(px(-1.0))
                .flex_row()
                .items_center()
                .justify_center()
                .rounded_t(px(ui::round(8.0)))
                .border(px(1.0))
                .border_color(ui::line())
                .border_b_color(if active { ui::card() } else { ui::line() })
                .bg(if active { ui::card() } else { ui::tok("muted") })
                .hover(move |s| {
                    s.bg(if active {
                        ui::card()
                    } else {
                        ui::tok("accent")
                    })
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            a.selected_response = index;
                            s.touch();
                        }
                    });
                    ctx.bump();
                })
                .child(
                    text(status.to_string())
                        .text_size(px(ui::font(12.5)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_family(ui::mono())
                        .text_color(tone.text),
                ),
        );
    }
    row = row.child(view().flex_1());
    if add {
        row = row.child(
            view()
                .px(px(9.0))
                .py(px(5.0))
                .mb(px(5.0))
                .rounded(px(ui::round(6.0)))
                .hover(|s| s.bg(ui::tok("muted")))
                .active(|s| s.opacity(0.65))
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(id) {
                            let used: Vec<u16> = a.responses.iter().map(|r| r.status).collect();
                            let status = [200u16, 400, 401, 404, 500]
                                .into_iter()
                                .find(|code| !used.contains(code))
                                .unwrap_or(200);
                            let response = ResponseDefinition::new(
                                status,
                                &format!("响应 {}", a.responses.len() + 1),
                            );
                            a.responses.push(response);
                            a.selected_response = a.responses.len().saturating_sub(1);
                            s.touch();
                        }
                    });
                    ctx.bump();
                })
                .child(
                    text("＋ 添加")
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::primary()),
                ),
        );
    }
    row.into_element()
}

/// The status tab row under a docs page. Same cards as the edit page; docs
/// are read-only, so there is no "+" tab.
fn doc_status_tabs(
    ctx: Ctx,
    id: Id,
    responses: &[ResponseDefinition],
    selected: usize,
) -> AnyElement {
    status_card_tabs(ctx, id, responses, selected, false)
}

/// A readable example for a status the document only described. Error
/// statuses get the usual `{"error": {...}}` shape; a code in the description
/// such as "Locked (SESSION_BUSY)" is kept as the error code.
/// A readable example for a status the document only described. The rule lives
/// in `mock::generated_response_body` so the docs page and the per-status Mock
/// server always answer the same way.
fn generated_status_body(status: u16, description: &str, name: &str) -> String {
    mock::generated_response_body(status, description, name)
}

/// The response definitions a docs page should show. Older interfaces have
/// only an example string, so a 200 response and its fields are derived from
/// it without changing the stored data.
fn effective_responses(api: &ApiDef) -> Vec<ResponseDefinition> {
    if !api.responses.is_empty() {
        return api.responses.clone();
    }
    let body = if !api.response_example.trim().is_empty() {
        api.response_example.clone()
    } else {
        api.last_response
            .as_ref()
            .map(|r| r.body.clone())
            .unwrap_or_else(|| "{\n  \"code\": 0,\n  \"message\": \"ok\"\n}".to_string())
    };
    let status = api.last_response.as_ref().map(|r| r.status).unwrap_or(200);
    vec![ResponseDefinition::seeded(status, "成功响应", &body)]
}

fn flatten_response_fields(
    fields: &[ResponseField],
    depth: usize,
    out: &mut Vec<(usize, String, String, bool, String, String)>,
) {
    for field in fields {
        out.push((
            depth,
            field.name.clone(),
            field.kind.clone(),
            field.required,
            field.example.clone(),
            field.description.clone(),
        ));
        flatten_response_fields(&field.children, depth + 1, out);
    }
}

fn flatten_kv_rows(
    rows: &[KvRow],
    depth: usize,
    out: &mut Vec<(usize, String, String, bool, String, String)>,
) {
    for row in rows {
        out.push((
            depth,
            row.key.clone(),
            row.kind.clone(),
            row.enabled,
            row.value.clone(),
            row.desc.clone(),
        ));
        flatten_kv_rows(&row.children, depth + 1, out);
    }
}

/// The rendered documentation view: what the interface is, what it takes
/// and what it returns. This is Apifox's "文档" preview.
fn render_api_docs(ctx: Ctx, id: Id) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let description = if api.description.trim().is_empty() {
        "暂无接口说明。切换到「编辑」补充接口用途、参数和返回值。".to_string()
    } else {
        api.description.clone()
    };
    let rendered_description = markdown_blocks(&description);
    let prefix = ctx.state.with(|s| {
        s.ws.active_environment()
            .map(|e| e.base_url().to_string())
            .unwrap_or_default()
    });
    let shown = address_path(&api.url, &prefix);
    // The docs preview is read-only: it shows the path as text, never an
    // editable address field. Editing is done on the 编辑 page.
    let path_display = if api.kind == ApiKind::WebSocket {
        resolve_prefixed_url(&api.url, &prefix)
    } else if shown.path.trim().is_empty() {
        "/".to_string()
    } else {
        shown.path.clone()
    };
    let folder_name = ctx.state.with(|s| {
        s.ws.folder(api.folder)
            .map(|f| f.name.clone())
            .unwrap_or_else(|| "未分组".to_string())
    });
    let updated = ctx.state.with(|s| {
        if s.last_saved.trim().is_empty() {
            "刚刚".to_string()
        } else {
            s.last_saved.clone()
        }
    });

    let mut col = view().flex_col().gap(px(16.0)).max_w(px(1120.0));

    col = col.child(
        view()
            .flex_col()
            .gap(px(8.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        text(api.name.clone())
                            .flex_1()
                            .number_of_lines(1)
                            .text_size(px(ui::font(24.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ui::ink()),
                    )
                    .child(ui::outline_button("编辑接口", move || {
                        ctx.api_mode.set(ApiMode::Edit);
                        ctx.state.with(|s| s.api_mode = ApiMode::Edit);
                        ctx.bump();
                    }))
                    .child(ui::outline_button("去调试", move || {
                        ctx.api_mode.set(ApiMode::Run);
                        ctx.state.with(|s| s.api_mode = ApiMode::Run);
                        ctx.bump();
                    })),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(ui::method_tag(&api.method))
                    .child(
                        text(path_display)
                            .text_size(px(ui::font(13.0)))
                            .font_family(ui::mono())
                            .text_color(ui::ink()),
                    )
                    .child(ui::badge("已发布", ui::tok("success")))
                    .child(ui::badge("共享", ui::tok("info"))),
            )
            .child(ui::divider())
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_start()
                    .gap(px(28.0))
                    .child(doc_meta_item("创建者", "本地用户".to_string()))
                    .child(doc_meta_item("责任人", "未设置".to_string()))
                    .child(doc_meta_item("创建时间", "本地创建".to_string()))
                    .child(doc_meta_item("修改时间", updated))
                    .child(doc_meta_item("修改者", "本地用户".to_string()))
                    .child(doc_meta_item("目录", folder_name)),
            )
            .when(!api.cases.is_empty() || !api.tests.is_empty(), |v| {
                let mut meta = view().flex_row().items_center().gap(px(8.0));
                if !api.tests.is_empty() {
                    meta = meta.child(ui::badge(
                        format!("{} 条断言", api.tests.len()),
                        ui::primary(),
                    ));
                }
                if !api.cases.is_empty() {
                    meta = meta.child(ui::badge(
                        format!("{} 个测试用例", api.cases.len()),
                        ui::tok("info"),
                    ));
                }
                if api.mock_enabled {
                    meta = meta.child(ui::badge("Mock 已启用", ui::tok("success")));
                }
                v.child(meta)
            }),
    );
    col = col.child(
        view()
            .w_full()
            .flex_col()
            .gap(px(5.0))
            .child(doc_section_heading("接口说明"))
            .children(rendered_description),
    );

    // The docs page shows the interface's Mock address too, exactly where
    // Apifox puts it: between 接口说明 and 请求参数.
    let mock_url = ctx
        .state
        .with(|s| s.ws.api(id).map(|a| s.mock_url(a)).unwrap_or_default());
    col = col.child(
        view()
            .flex_col()
            .gap(px(8.0))
            .child(doc_section_heading("Mock"))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::badge("本地 Mock", ui::tok("success")))
                    .child(ui::hint("由本机内置服务提供，即开即用")),
            )
            .child(plain_table(
                vec![
                    ("名称", Some(150.0)),
                    ("来源", Some(130.0)),
                    ("URL/参数", None),
                ],
                vec![vec![
                    format!("{} 成功", api.mock_status),
                    "接口响应".to_string(),
                    mock_url.clone(),
                ]],
                "还没有 Mock 地址",
                Some(2),
            ))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::outline_button("复制链接", {
                        let mock_url = mock_url.clone();
                        move || {
                            let _ = set_clipboard(mock_url.clone());
                            ctx.toast("Mock 链接已复制", ToastKind::Success);
                        }
                    }))
                    .child(ui::outline_button("打开链接", {
                        let mock_url = mock_url.clone();
                        move || {
                            let _ = open_url(mock_url.clone());
                        }
                    }))
                    .child(ui::hint("打开地址即可返回这里的 Mock 响应")),
            ),
    );

    let params: Vec<Vec<String>> = api
        .params
        .iter()
        .filter(|r| !r.key.trim().is_empty())
        .map(|r| {
            vec![
                r.key.clone(),
                if r.kind.trim().is_empty() {
                    "string".to_string()
                } else {
                    r.kind.clone()
                },
                if r.required { "是" } else { "否" }.to_string(),
                if r.value.is_empty() {
                    "—".to_string()
                } else {
                    r.value.clone()
                },
                if r.desc.is_empty() {
                    "—".to_string()
                } else {
                    r.desc.clone()
                },
            ]
        })
        .collect();
    col = col.child(doc_table(
        "请求参数",
        "query / path",
        vec![
            ("参数名", Some(190.0)),
            ("类型", Some(72.0)),
            ("必填", Some(58.0)),
            ("示例", Some(190.0)),
            ("说明", None),
        ],
        params,
        "这个接口没有请求参数",
    ));

    let headers: Vec<Vec<String>> = api
        .headers
        .iter()
        .filter(|r| !r.key.trim().is_empty())
        .map(|r| {
            vec![
                r.key.clone(),
                r.value.clone(),
                if r.desc.is_empty() {
                    "—".to_string()
                } else {
                    r.desc.clone()
                },
            ]
        })
        .collect();
    col = col.child(doc_table(
        "请求头",
        "headers",
        vec![
            ("名称", Some(190.0)),
            ("示例值", Some(260.0)),
            ("说明", None),
        ],
        headers,
        "没有额外的请求头",
    ));

    let cookies: Vec<Vec<String>> = api
        .cookies
        .iter()
        .filter(|r| !r.key.trim().is_empty())
        .map(|r| {
            vec![
                r.key.clone(),
                r.value.clone(),
                if r.desc.is_empty() {
                    "—".to_string()
                } else {
                    r.desc.clone()
                },
            ]
        })
        .collect();
    if !cookies.is_empty() {
        col = col.child(doc_table(
            "Cookie",
            "cookies",
            vec![
                ("名称", Some(190.0)),
                ("示例值", Some(260.0)),
                ("说明", None),
            ],
            cookies,
            "没有 Cookie",
        ));
    }

    let doc_body: AnyElement = if api.body_mode == BodyMode::None {
        ui::hint("该接口没有请求体").into_element()
    } else if api.body_mode.is_form() && !api.body_rows.is_empty() {
        let mut rows: Vec<(usize, String, String, bool, String, String)> = Vec::new();
        flatten_kv_rows(&api.body_rows, 0, &mut rows);
        let mut table = view().flex_col();
        table = table.child(
            view()
                .h(px(27.0))
                .px(px(8.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .bg(ui::tok("muted"))
                .child(view().flex_1().child(ui::caption("参数名")))
                .child(view().w(px(92.0)).child(ui::caption("类型")))
                .child(view().w(px(54.0)).child(ui::caption("启用")))
                .child(view().w(px(180.0)).child(ui::caption("示例值")))
                .child(view().w(px(140.0)).child(ui::caption("说明"))),
        );
        for (depth, name, kind, required, example, description) in rows {
            table = table.child(
                view()
                    .px(px(8.0))
                    .py(px(6.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .border_b(px(1.0))
                    .border_b_color(ui::line())
                    .child(
                        view().flex_1().pl(px(depth as f32 * 16.0)).child(
                            text(name)
                                .text_size(px(ui::font(11.5)))
                                .font_family(ui::mono())
                                .text_color(ui::ink()),
                        ),
                    )
                    .child(
                        view().w(px(92.0)).child(
                            text(kind)
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::primary()),
                        ),
                    )
                    .child(
                        view().w(px(54.0)).child(
                            text(if required { "是" } else { "否" })
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::muted()),
                        ),
                    )
                    .child(
                        view().w(px(180.0)).child(
                            text(if example.is_empty() {
                                "—".to_string()
                            } else {
                                example
                            })
                            .number_of_lines(1)
                            .text_size(px(ui::font(11.0)))
                            .font_family(ui::mono())
                            .text_color(ui::muted()),
                        ),
                    )
                    .child(
                        view().w(px(140.0)).child(
                            text(if description.is_empty() {
                                "—".to_string()
                            } else {
                                description
                            })
                            .number_of_lines(1)
                            .text_size(px(ui::font(11.0)))
                            .text_color(ui::muted()),
                        ),
                    ),
            );
        }
        view()
            .rounded(px(ui::round(7.0)))
            .border(px(1.0))
            .border_color(ui::line())
            .child(table)
            .into_element()
    } else if api.body.trim().is_empty() && api.body_examples.is_empty() {
        ui::hint("请求体还是空的").into_element()
    } else {
        // The document page keeps every named request example the OpenAPI
        // file declares, the same tabs the editor shows. Without them the
        // docs showed only examples[0] and looked like the import had thrown
        // the other 13 away.
        let mut content = view().flex_col().gap(px(8.0));
        if !api.body_examples.is_empty() {
            content = content.child(request_body_examples_strip(ctx, id, &api));
        }
        let body: AnyElement = if api.body.trim().is_empty() {
            ui::hint("内容为空").into_element()
        } else if serde_json::from_str::<serde_json::Value>(&api.body).is_ok() {
            json_view(&api.body).into_element()
        } else {
            text(api.body.clone())
                .text_size(px(ui::font(12.0)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .into_element()
        };
        content.child(body).into_element()
    };

    col = col.child(
        view()
            .rounded(px(ui::round(10.0)))
            .bg(ui::card())
            .border(px(1.0))
            .border_color(ui::line())
            .flex_col()
            .child(
                view()
                    .h(px(36.0))
                    .px(px(12.0))
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .border_b(px(1.0))
                    .border_b_color(ui::line())
                    .child(
                        text("请求体")
                            .text_size(px(ui::font(12.5)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui::ink()),
                    )
                    .child(ui::badge(api.body_mode.label(), ui::muted())),
            )
            .child(view().p(px(12.0)).child(doc_body)),
    );

    let responses = effective_responses(&api);
    let selected_response = api.selected_response.min(responses.len().saturating_sub(1));
    for (response_index, response) in responses.iter().enumerate() {
        // The docs page shows one status at a time: the tabs opened above the
        // card pick which one. A per-status card kept every result on the page
        // at once, which buried the 200 body under the error ones.
        if response_index != selected_response {
            continue;
        }
        let status = response.status;
        let tone = status_tone(status);
        let content_type = response.content_type.clone();
        let response_name = if response.name.trim().is_empty() {
            "响应".to_string()
        } else {
            response.name.clone()
        };
        let selected = response
            .selected_example
            .min(response.examples.len().saturating_sub(1));
        // A document often defines an error status with only a description.
        // Rather than an empty result, show a clearly labelled example built
        // from that description, so every status tab has its own answer.
        let generated = response.examples.is_empty();
        let body = if generated {
            generated_status_body(response.status, &response.description, &response.name)
        } else {
            response.selected_body().to_string()
        };
        let field_tree = if generated && response.fields.is_empty() {
            crate::model::fields_from_json(&body)
        } else {
            response.fields.clone()
        };
        let mut fields: Vec<(usize, String, String, bool, String, String)> = Vec::new();
        flatten_response_fields(&field_tree, 0, &mut fields);
        let field_count = fields.len();
        let mut field_rows = view().flex_col();
        field_rows = field_rows.child(
            view()
                .h(px(30.0))
                .px(px(10.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui::icon(icons::Layers, 12.0, ui::primary()))
                .child(
                    text("根节点")
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink()),
                )
                .child(ui::badge("Object", ui::muted()))
                .child(view().flex_1())
                .child(ui::hint(format!("{field_count} 个字段"))),
        );
        field_rows = field_rows.child(
            view()
                .h(px(27.0))
                .px(px(10.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .bg(ui::tok("muted"))
                .child(view().flex_1().child(ui::caption("字段名")))
                .child(view().w(px(82.0)).child(ui::caption("类型")))
                .child(view().w(px(54.0)).child(ui::caption("必填")))
                .child(view().w(px(150.0)).child(ui::caption("示例值")))
                .child(view().w(px(150.0)).child(ui::caption("说明"))),
        );
        if fields.is_empty() {
            field_rows = field_rows.child(view().px(px(10.0)).py(px(9.0)).child(ui::hint(
                "还没有定义返回结构。到「编辑 → 返回响应」里添加字段或按示例生成。",
            )));
        }
        for (depth, name, kind, required, example, description) in fields {
            field_rows = field_rows.child(
                view()
                    .px(px(10.0))
                    .py(px(6.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .border_b(px(1.0))
                    .border_b_color(ui::line())
                    .child(
                        view().flex_1().pl(px(depth as f32 * 16.0)).child(
                            text(name)
                                .text_size(px(ui::font(11.5)))
                                .font_family(ui::mono())
                                .text_color(ui::ink()),
                        ),
                    )
                    .child(
                        view().w(px(82.0)).child(
                            text(kind)
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::primary()),
                        ),
                    )
                    .child(
                        view().w(px(54.0)).child(
                            text(if required { "是" } else { "否" })
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::muted()),
                        ),
                    )
                    .child(
                        view().w(px(150.0)).child(
                            text(if example.is_empty() {
                                "—".to_string()
                            } else {
                                example
                            })
                            .number_of_lines(1)
                            .text_size(px(ui::font(11.0)))
                            .font_family(ui::mono())
                            .text_color(ui::muted()),
                        ),
                    )
                    .child(
                        view().w(px(150.0)).child(
                            text(if description.is_empty() {
                                "—".to_string()
                            } else {
                                description
                            })
                            .number_of_lines(1)
                            .text_size(px(ui::font(11.0)))
                            .text_color(ui::muted()),
                        ),
                    ),
            );
        }

        let mut example_row = view().flex_row().flex_wrap().items_center().gap(px(4.0));
        if !api.responses.is_empty() && response.examples.len() > 1 {
            for (example_index, example) in response.examples.iter().enumerate() {
                let label = if example.name.trim().is_empty() {
                    format!("示例 {}", example_index + 1)
                } else {
                    example.name.clone()
                };
                let selected_here = example_index == selected;
                example_row = example_row.child(
                    view()
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(if selected_here {
                            ui::primary().opacity(0.12)
                        } else {
                            ui::tok("muted")
                        })
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(a) = s.ws.api_mut(id) {
                                    if let Some(r) = a.responses.get_mut(response_index) {
                                        r.selected_example = example_index;
                                        s.touch();
                                    }
                                }
                            });
                            ctx.bump();
                        })
                        .child(text(label).text_size(px(ui::font(10.5))).text_color(
                            if selected_here {
                                ui::primary()
                            } else {
                                ui::muted()
                            },
                        )),
                );
            }
        }
        if response.examples.len() > 1 {
            example_row =
                example_row.child(ui::hint(format!("共 {} 组示例", response.examples.len())));
        }
        col = col.child(
            view()
                .rounded(px(ui::round(10.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .flex_col()
                .child(
                    view()
                        .px(px(12.0))
                        .pt(px(10.0))
                        .pb(px(8.0))
                        .flex_col()
                        .gap(px(7.0))
                        .border_b(px(1.0))
                        .border_b_color(ui::line())
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    text("返回响应")
                                        .text_size(px(ui::font(12.5)))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(ui::ink()),
                                )
                                .child(ui::hint(format!(
                                    "{} 种状态 · 点击状态查看各自的返回结果",
                                    responses.len()
                                )))
                                .child(view().flex_1())
                                .child(ui::outline_button("编辑响应", move || {
                                    ctx.editor_tab.set(EditorTab::Response);
                                    ctx.state.with(|s| s.editor_tab = EditorTab::Response);
                                    ctx.api_mode.set(ApiMode::Edit);
                                    ctx.state.with(|s| s.api_mode = ApiMode::Edit);
                                    ctx.bump();
                                })),
                        )
                        .child(doc_status_tabs(ctx, id, &responses, selected_response))
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    view()
                                        .px(px(7.0))
                                        .py(px(2.0))
                                        .rounded(px(ui::round(4.0)))
                                        .bg(tone.bg)
                                        .border(px(1.0))
                                        .border_color(tone.border)
                                        .child(
                                            text(format!("HTTP 状态码：{status}"))
                                                .text_size(px(ui::font(12.5)))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .font_family(ui::mono())
                                                .text_color(tone.text),
                                        ),
                                )
                                .child(ui::badge(content_type, ui::muted()))
                                .child(
                                    text(response_name)
                                        .text_size(px(ui::font(11.5)))
                                        .text_color(ui::muted()),
                                )
                                .child(view().flex_1())
                                .child(ui::hint(format!("{field_count} 个字段"))),
                        )
                        .when(
                            !response.description.trim().is_empty()
                                && response.description.trim()
                                    != response.name.trim(),
                            |v| {
                                v.child(
                                    text(response.description.clone())
                                        .text_size(px(ui::font(11.5)))
                                        .text_color(ui::muted()),
                                )
                            },
                        ),
                )
                .when(!response.headers.is_empty(), |card| {
                    let mut table = view().flex_col();
                    table = table.child(
                        view()
                            .h(px(27.0))
                            .px(px(10.0))
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .bg(ui::tok("muted"))
                            .child(view().flex_1().child(ui::caption("名称")))
                            .child(view().w(px(78.0)).child(ui::caption("类型")))
                            .child(view().w(px(150.0)).child(ui::caption("示例值")))
                            .child(view().w(px(52.0)).child(ui::caption("必填")))
                            .child(view().w(px(190.0)).child(ui::caption("说明"))),
                    );
                    for header in &response.headers {
                        table = table.child(
                            view()
                                .px(px(10.0))
                                .py(px(6.0))
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .border_b(px(1.0))
                                .border_b_color(ui::line())
                                .child(
                                    view().flex_1().child(
                                        text(header.name.clone())
                                            .text_size(px(ui::font(11.5)))
                                            .font_family(ui::mono())
                                            .text_color(ui::ink()),
                                    ),
                                )
                                .child(
                                    view().w(px(78.0)).child(
                                        text(header.kind.clone())
                                            .text_size(px(ui::font(11.0)))
                                            .text_color(ui::primary()),
                                    ),
                                )
                                .child(
                                    view().w(px(150.0)).child(
                                        text(if header.example.is_empty() {
                                            "—".to_string()
                                        } else {
                                            header.example.clone()
                                        })
                                        .number_of_lines(1)
                                        .text_size(px(ui::font(11.0)))
                                        .font_family(ui::mono())
                                        .text_color(ui::muted()),
                                    ),
                                )
                                .child(
                                    view().w(px(52.0)).child(
                                        text(if header.required { "是" } else { "否" })
                                            .text_size(px(ui::font(11.0)))
                                            .text_color(ui::muted()),
                                    ),
                                )
                                .child(
                                    view().w(px(190.0)).child(
                                        text(if header.description.is_empty() {
                                            "—".to_string()
                                        } else {
                                            header.description.clone()
                                        })
                                        .number_of_lines(1)
                                        .text_size(px(ui::font(11.0)))
                                        .text_color(ui::muted()),
                                    ),
                                ),
                        );
                    }
                    card.child(
                        view()
                            .px(px(12.0))
                            .py(px(9.0))
                            .flex_col()
                            .gap(px(6.0))
                            .child(ui::caption("Headers"))
                            .child(
                                view()
                                    .rounded(px(ui::round(7.0)))
                                    .border(px(1.0))
                                    .border_color(ui::line())
                                    .child(table),
                            ),
                    )
                })
                .child(
                    view()
                        .p(px(10.0))
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(ui::caption("Body 返回结构"))
                                .child(view().flex_1())
                                .child(ui::outline_button("编辑结构", move || {
                                    ctx.editor_tab.set(EditorTab::Response);
                                    ctx.state.with(|s| s.editor_tab = EditorTab::Response);
                                    ctx.api_mode.set(ApiMode::Edit);
                                    ctx.state.with(|s| s.api_mode = ApiMode::Edit);
                                    ctx.bump();
                                })),
                        )
                        .child(
                            view()
                                .rounded(px(ui::round(7.0)))
                                .border(px(1.0))
                                .border_color(ui::line())
                                .child(field_rows),
                        ),
                )
                .child(
                    view()
                        .p(px(10.0))
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(ui::caption("示例数据"))
                                .when(generated, |v| {
                                    v.child(ui::badge("自动生成", ui::tok("warning")))
                                })
                                .child(example_row)
                                .child(view().flex_1()),
                        )
                        .child(if body.trim().is_empty() {
                            ui::hint("这组示例还是空的。").into_element()
                        } else if serde_json::from_str::<serde_json::Value>(&body).is_ok() {
                            json_view(&body).into_element()
                        } else {
                            text(body)
                                .text_size(px(ui::font(12.0)))
                                .font_family(ui::mono())
                                .text_color(ui::ink())
                                .into_element()
                        })
                        .when(generated, |v| {
                            v.child(ui::hint(
                                "接口文档没有提供这个状态的响应体，这里按状态说明生成示例；可在「编辑 → 返回响应」里改成真实返回。",
                            ))
                        }),
                ),
        );
    }

    if !api.tests.is_empty() {
        let mut list = view().flex_col().gap(px(4.0));
        for assertion in &api.tests {
            list = list.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::dot(ui::primary()))
                    .child(
                        text(assertion.kind.label())
                            .text_size(px(ui::font(12.0)))
                            .text_color(ui::ink()),
                    )
                    .child(
                        text(format!("期望：{}", assertion.expected))
                            .text_size(px(ui::font(11.0)))
                            .text_color(ui::muted()),
                    ),
            );
        }
        col = col.child(
            view()
                .rounded(px(ui::round(10.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .p(px(12.0))
                .flex_col()
                .gap(px(6.0))
                .child(ui::caption("断言"))
                .child(list),
        );
    }

    col.into_element()
}

fn doc_meta_item(label: &'static str, value: String) -> View {
    view()
        .flex_col()
        .gap(px(2.0))
        .child(
            text(label)
                .text_size(px(ui::font(10.5)))
                .text_color(ui::muted()),
        )
        .child(
            text(value)
                .text_size(px(ui::font(11.5)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ui::ink()),
        )
}

fn doc_section_heading(label: &'static str) -> Text {
    text(label)
        .text_size(px(ui::font(14.0)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ui::ink())
}

/// The Mock address table: one row per documented response, the status code
/// painted with its class colour and every later row carrying the
/// `apifoxResponseId` selector (the original's Mock 期望 table).
fn mock_address_table(rows: &[(u16, String, String)]) -> View {
    let head = view()
        .h(px(30.0))
        .px(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .bg(ui::tok("muted"))
        .child(view().w(px(190.0)).child(ui::caption("名称")))
        .child(view().w(px(130.0)).child(ui::caption("来源")))
        .child(view().flex_1().child(ui::caption("URL/参数")));
    let mut card = view()
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .flex_col()
        .child(head);
    if rows.is_empty() {
        card = card.child(
            view()
                .px(px(12.0))
                .py(px(16.0))
                .child(ui::hint("还没有 Mock 地址")),
        );
    }
    for (status, name, url) in rows {
        let tone = status_tone(*status);
        let target = url.clone();
        card = card.child(
            view()
                .px(px(10.0))
                .py(px(7.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    view()
                        .w(px(190.0))
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            text(status.to_string())
                                .text_size(px(ui::font(11.5)))
                                .font_family(ui::mono())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tone.text),
                        )
                        .when(!name.trim().is_empty(), |v| {
                            v.child(
                                text(name.clone())
                                    .number_of_lines(1)
                                    .text_size(px(ui::font(11.0)))
                                    .text_color(ui::muted()),
                            )
                        }),
                )
                .child(
                    view().w(px(130.0)).child(
                        text("接口响应")
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::muted()),
                    ),
                )
                .child(
                    view().flex_1().child(
                        text(url.clone())
                            .number_of_lines(1)
                            .text_size(px(ui::font(11.5)))
                            .font_family(ui::mono())
                            .text_color(ui::primary())
                            .hover(|s| s.opacity(0.75))
                            .on_press(move || {
                                let _ = open_url(target.clone());
                            }),
                    ),
                ),
        );
    }
    view()
        .w_full()
        .child(scroll().horizontal().child(card.min_w(px(620.0))))
}

fn plain_table(
    columns: Vec<(&'static str, Option<f32>)>,
    rows: Vec<Vec<String>>,
    empty: &'static str,
    link_col: Option<usize>,
) -> View {
    let mut head = view()
        .h(px(30.0))
        .px(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .bg(ui::tok("muted"));
    for (label, width) in &columns {
        let cell = match width {
            Some(width) => view().w(px(*width)),
            None => view().flex_1(),
        };
        head = head.child(cell.child(ui::caption(*label)));
    }
    let mut card = view()
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .flex_col()
        .child(head);
    if rows.is_empty() {
        card = card.child(view().px(px(12.0)).py(px(16.0)).child(ui::hint(empty)));
    } else {
        for row in rows {
            let mut line = view()
                .px(px(10.0))
                .py(px(7.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_b(px(1.0))
                .border_b_color(ui::line());
            for (index, (_, width)) in columns.iter().enumerate() {
                let value = row.get(index).cloned().unwrap_or_default();
                let cell = match width {
                    Some(width) => view().w(px(*width)),
                    None => view().flex_1(),
                };
                if link_col == Some(index) {
                    let target = value.clone();
                    line = line.child(
                        cell.child(
                            text(value)
                                .text_size(px(ui::font(11.5)))
                                .font_family(ui::mono())
                                .text_color(ui::primary())
                                .hover(|s| s.opacity(0.75))
                                .on_press(move || {
                                    let _ = open_url(target.clone());
                                }),
                        ),
                    );
                } else {
                    line = line.child(
                        cell.child(
                            text(value)
                                .text_size(px(ui::font(11.5)))
                                .text_color(if index == 0 { ui::ink() } else { ui::muted() }),
                        ),
                    );
                }
            }
            card = card.child(line);
        }
    }
    view()
        .w_full()
        .child(scroll().horizontal().child(card.min_w(px(620.0))))
}

fn doc_table(
    title: &'static str,
    group: &'static str,
    columns: Vec<(&'static str, Option<f32>)>,
    rows: Vec<Vec<String>>,
    empty: &'static str,
) -> View {
    let mut head = view()
        .h(px(30.0))
        .px(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .bg(ui::tok("muted"));
    for (label, width) in &columns {
        let cell = match width {
            Some(width) => view().w(px(*width)),
            None => view().flex_1(),
        };
        head = head.child(cell.child(ui::caption(*label)));
    }
    let mut card = view()
        .rounded(px(ui::round(10.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .flex_col()
        .child(
            view()
                .h(px(36.0))
                .px(px(12.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    text(title)
                        .text_size(px(ui::font(12.5)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui::ink()),
                )
                .child(ui::hint(group))
                .child(view().flex_1())
                .child(ui::badge(rows.len().to_string(), ui::muted())),
        )
        .child(head);
    if rows.is_empty() {
        card = card.child(view().px(px(12.0)).py(px(14.0)).child(ui::hint(empty)));
    } else {
        for row in rows {
            let mut line = view()
                .px(px(10.0))
                .py(px(7.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_b(px(1.0))
                .border_b_color(ui::line());
            for (index, (_, width)) in columns.iter().enumerate() {
                let value = row.get(index).cloned().unwrap_or_default();
                let cell = match width {
                    Some(width) => view().w(px(*width)),
                    None => view().flex_1(),
                };
                line = line.child(
                    cell.child(
                        text(value)
                            .text_size(px(ui::font(11.5)))
                            .text_color(if index == 0 { ui::ink() } else { ui::muted() }),
                    ),
                );
            }
            card = card.child(line);
        }
    }
    view()
        .w_full()
        .child(scroll().horizontal().child(card.min_w(px(620.0))))
}

// ---------------------------------------------------------------------------
// Per-interface test cases
// ---------------------------------------------------------------------------

fn render_api_cases(ctx: Ctx, id: Id) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let selected = ctx
        .selected_case
        .get()
        .filter(|case_id| api.cases.iter().any(|c| c.id == *case_id));
    let active_group = ctx.state.with(|s| s.case_group.clone());
    let count_in = |group: &str| api.cases.iter().filter(|c| c.group == group).count();
    let mut col = view().flex_col().gap(px(12.0)).max_w(px(980.0));
    col = col.child(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                view()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        text("测试用例")
                            .text_size(px(ui::font(18.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ui::ink()),
                    )
                    .child(ui::hint(
                        "按正向、负向、边界值等分组保存多组参数、请求体与断言。",
                    )),
            )
            .child(view().flex_1())
            .child(ui::outline_button("全部运行", move || {
                run_all_cases(ctx, id);
            }))
            .child(ui::primary_button("新建用例", {
                let group = if active_group == "全部" {
                    CASE_GROUPS[0].to_string()
                } else {
                    active_group.clone()
                };
                move || {
                    let case_id = ctx.state.with(|s| {
                        let case_id = s.ws.alloc_id();
                        if let Some(api) = s.ws.api_mut(id) {
                            let name = format!("测试用例 {}", api.cases.len() + 1);
                            let mut case = ApiCase::new(case_id, &name, api);
                            case.group = group.clone();
                            api.cases.push(case);
                            s.touch();
                        }
                        case_id
                    });
                    ctx.selected_case.set(Some(case_id));
                    ctx.state.with(|s| s.selected_case = Some(case_id));
                    open_case_drawer(ctx, id, case_id);
                }
            })),
    );
    // Category tabs: 全部 plus the five groups, each with its own count, the
    // same way the original's 测试用例 tab filters saved cases.
    let mut filters = view().flex_row().flex_wrap().items_center().gap(px(3.0));
    let total = api.cases.len();
    for (label, group) in std::iter::once(("全部", "全部".to_string()))
        .chain(CASE_GROUPS.iter().map(|g| (*g, g.to_string())))
    {
        let selected_group = active_group == group;
        let count = if group == "全部" {
            total
        } else {
            count_in(&group)
        };
        let target = group.clone();
        filters = filters.child(
            view()
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .bg(if selected_group {
                    ui::primary().opacity(0.12)
                } else {
                    ui::tok("muted")
                })
                .on_press(move || {
                    ctx.state.with(|s| s.case_group = target.clone());
                    // Filtering the list must never dismiss an open case form:
                    // the drawer owns the case being edited, so only the tabs
                    // change here.
                    ctx.bump();
                })
                .child(
                    text(label.to_string())
                        .text_size(px(ui::font(11.5)))
                        .font_weight(if selected_group {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if selected_group {
                            ui::primary()
                        } else {
                            ui::muted()
                        }),
                )
                .child(
                    text(count.to_string())
                        .text_size(px(ui::font(10.0)))
                        .text_color(ui::muted()),
                ),
        );
    }
    col = col.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(filters)
            .child(view().flex_1())
            .child(ui::caption("分组"))
            .child(ui::badge(active_group.clone(), ui::muted())),
    );
    let visible: Vec<ApiCase> = api
        .cases
        .iter()
        .filter(|c| active_group == "全部" || c.group == active_group)
        .cloned()
        .collect();
    if visible.is_empty() {
        col = col.child(
            view()
                .p(px(28.0))
                .rounded(px(ui::round(10.0)))
                .border(px(1.0))
                .border_color(ui::line())
                .bg(ui::card())
                .items_center()
                .justify_center()
                .flex_col()
                .gap(px(6.0))
                .child(ui::icon(icons::Check, 26.0, ui::primary()))
                .child(
                    text(if api.cases.is_empty() {
                        "还没有测试用例"
                    } else {
                        "这个分组还没有用例"
                    })
                    .text_size(px(ui::font(13.0)))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ui::ink()),
                )
                .child(ui::hint(if api.cases.is_empty() {
                    "新建一个用例，保存这组参数和请求体，之后可以随时重跑。"
                } else {
                    "切换上方的分组，或新建一个归到当前分组的用例。"
                })),
        );
        return col.into_element();
    }
    for case in &visible {
        let case = case.clone();
        let open = selected == Some(case.id);
        let case_id = case.id;
        let card = view()
            .rounded(px(ui::round(9.0)))
            .bg(ui::card())
            .border(px(1.0))
            .border_color(if open {
                ui::primary().opacity(0.35)
            } else {
                ui::line()
            })
            .flex_col()
            .child(
                view()
                    .h(px(42.0))
                    .px(px(10.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(ui::icon_button(icons::Play, "运行用例", move || {
                        run_case(ctx, id, case_id);
                    }))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.0))
                                    .child(
                                        text(case.name.clone())
                                            .text_size(px(ui::font(12.5)))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ui::ink()),
                                    )
                                    .child(ui::badge(case.group.clone(), ui::muted())),
                            )
                            .child(
                                text(format!("{}  {}", api.method, api.url))
                                    .text_size(px(ui::font(10.5)))
                                    .text_color(ui::muted())
                                    .font_family(ui::mono()),
                            ),
                    )
                    .child(view().flex_1())
                    .child(match (case.last_passed, window().width.0 >= 620.0) {
                        (Some(true), true) => {
                            ui::badge(format!("通过 · {}", case.last_checked), ui::tok("success"))
                        }
                        (Some(false), true) => ui::badge(
                            format!("未通过 · {}", case.last_checked),
                            ui::tok("destructive"),
                        ),
                        (Some(true), false) => ui::badge("通过", ui::tok("success")),
                        (Some(false), false) => ui::badge("未通过", ui::tok("destructive")),
                        (None, _) => ui::badge("未运行", ui::muted()),
                    })
                    .child(
                        view()
                            .h(px(26.0))
                            .w(px(26.0))
                            .items_center()
                            .justify_center()
                            .rounded(px(ui::round(5.0)))
                            .hover(|s| s.bg(ui::tok("muted")))
                            .on_press(move || {
                                ctx.selected_case.set(Some(case_id));
                                ctx.state.with(|s| s.selected_case = Some(case_id));
                                open_case_drawer(ctx, id, case_id);
                            })
                            .child(ui::icon(
                                if open {
                                    icons::ChevronDown
                                } else {
                                    icons::ChevronRight
                                },
                                12.0,
                                ui::muted(),
                            )),
                    )
                    .child(ui::icon_button(icons::Trash, "删除用例", move || {
                        ctx.state.with(|s| {
                            if let Some(api) = s.ws.api_mut(id) {
                                api.cases.retain(|c| c.id != case_id);
                                s.touch();
                            }
                        });
                        ctx.selected_case.set(None);
                        if ctx.case_drawer.get_untracked() == Some((id, case_id)) {
                            close_case_drawer(ctx);
                        }
                        ctx.bump();
                    })),
            );
        col = col.child(card);
    }
    col.into_element()
}

fn case_editor(ctx: Ctx, api_id: Id, case: &ApiCase) -> View {
    let case_id = case.id;
    let method = ctx.state.with(|s| {
        s.ws.api(api_id)
            .map(|api| api.method.clone())
            .unwrap_or_else(|| "GET".to_string())
    });
    let mut body =
        view()
            .w_full()
            .flex_col()
            .gap(px(12.0))
            .child(
                view().flex_row().gap(px(10.0)).child(
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .flex_1()
                        .child(ui::caption("用例名称"))
                        .child(
                            input()
                                .h(px(30.0))
                                .px(px(9.0))
                                .rounded(px(ui::round(6.0)))
                                .bg(ui::card())
                                .border(px(1.0))
                                .border_color(ui::line())
                                .text_size(px(ui::font(12.0)))
                                .text_color(ui::ink())
                                .value(case.name.clone())
                                .on_change(move |text: &str| {
                                    ctx.state.with(|s| {
                                        if let Some(c) = s.ws.api_mut(api_id).and_then(|a| {
                                            a.cases.iter_mut().find(|c| c.id == case_id)
                                        }) {
                                            c.name = text.to_string();
                                            s.touch();
                                        }
                                    });
                                }),
                        ),
                ),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(ui::caption("分组"))
                    .children(CASE_GROUPS.iter().map(|item| {
                        let value = item.to_string();
                        let selected = case.group == *item;
                        view()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(ui::round(5.0)))
                            .bg(if selected {
                                ui::primary().opacity(0.12)
                            } else {
                                ui::tok("muted")
                            })
                            .on_press(move || {
                                let value = value.clone();
                                ctx.state.with(|s| {
                                    if let Some(c) = s
                                        .ws
                                        .api_mut(api_id)
                                        .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                                    {
                                        c.group = value;
                                        s.touch();
                                    }
                                });
                                ctx.bump();
                            })
                            .child(
                                text(*item)
                                    .text_size(px(ui::font(11.0)))
                                    .text_color(if selected { ui::primary() } else { ui::muted() }),
                            )
                    }))
                    .child(ui::hint("用例会出现在对应分组里")),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        view()
                            .h(px(30.0))
                            .px(px(8.0))
                            .flex_row()
                            .items_center()
                            .rounded(px(ui::round(6.0)))
                            .bg(ui::primary().opacity(0.10))
                            .child(
                                text(method)
                                    .text_size(px(ui::font(11.0)))
                                    .font_weight(FontWeight::BOLD)
                                    .font_family(ui::mono())
                                    .text_color(ui::primary()),
                            ),
                    )
                    .child(
                        view().flex_1().child(var_field(
                            ctx,
                            api_id,
                            VarField::CaseUrl(case_id),
                            4.0,
                            false,
                            input()
                                .w_full()
                                .h(px(30.0))
                                .pl(px(9.0))
                                .pr(px(30.0))
                                .rounded(px(ui::round(6.0)))
                                .bg(ui::card())
                                .border(px(1.0))
                                .border_color(ui::line())
                                .text_size(px(ui::font(12.0)))
                                .font_family(ui::mono())
                                .text_color(ui::ink())
                                .placeholder("{{baseUrl}}/users，留空则用接口地址")
                                .placeholder_color(ui::muted().light)
                                .value(case.url.clone())
                                .on_change(move |text: &str| {
                                    ctx.state.with(|s| {
                                        if let Some(c) = s.ws.api_mut(api_id).and_then(|a| {
                                            a.cases.iter_mut().find(|c| c.id == case_id)
                                        }) {
                                            c.url = text.to_string();
                                            s.touch();
                                        }
                                    });
                                }),
                        )),
                    ),
            )
            .child(case_tabs(ctx, api_id, case));
    body = body.child(match ctx.case_tab.get() {
        CaseTab::Params => case_kv_editor(ctx, api_id, case_id, CaseKv::Params),
        CaseTab::Body => case_body_editor(ctx, api_id, case),
        CaseTab::Headers => case_kv_editor(ctx, api_id, case_id, CaseKv::Headers),
        CaseTab::Cookies => case_kv_editor(ctx, api_id, case_id, CaseKv::Cookies),
        CaseTab::Auth => case_auth_editor(ctx, api_id, case),
    });
    body = body.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(ui::primary_button("运行这个用例", move || {
                run_case(ctx, api_id, case_id);
            }))
            .child(ui::hint(if case.assertions.is_empty() {
                "运行后按接口里的断言校验"
            } else {
                "运行后按用例自己的断言校验"
            })),
    );
    if let Some(response) = &case.last_response {
        // Pretty-print JSON and colour keys, strings, numbers and literals so
        // a case result reads like the 调试 response, not one wall of text.
        let viewer: AnyElement = if response.is_json() {
            json_view(&response.body).into_element()
        } else {
            text(pretty_body(&response.body))
                .text_size(px(ui::font(11.5)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .into_element()
        };
        body = body.child(
            view()
                .rounded(px(ui::round(8.0)))
                .bg(ui::tok("muted"))
                .p(px(10.0))
                .flex_col()
                .gap(px(7.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::badge(
                            format!("{} {}", response.status, response.status_text),
                            if response.status < 400 {
                                ui::tok("success")
                            } else {
                                ui::tok("destructive")
                            },
                        ))
                        .child(ui::hint(response_meta_text(response)))
                        .child(view().flex_1())
                        .when(response.is_json(), |v| {
                            v.child(ui::badge("JSON", ui::tok("info")))
                        }),
                )
                .child(
                    view()
                        .w_full()
                        .h(px(280.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .p(px(8.0))
                        .child(scroll().flex_1().child(viewer)),
                ),
        );
    }
    body
}

/// The Params / Body / Headers / Cookies / Auth strip above the case form,
/// with the same count badges the request editor uses.
fn case_tabs(ctx: Ctx, _api_id: Id, case: &ApiCase) -> impl IntoElement {
    let current = ctx.case_tab.get();
    let params = case.params.iter().filter(|r| !r.key.is_empty()).count();
    let headers = case.headers.iter().filter(|r| !r.key.is_empty()).count();
    let auth = if case.auth.kind == AuthKind::None {
        0
    } else {
        1
    };
    let items: [(&'static str, CaseTab, Option<usize>); 5] = [
        ("Params", CaseTab::Params, Some(params)),
        ("Body", CaseTab::Body, None),
        ("Headers", CaseTab::Headers, Some(headers)),
        ("Cookies", CaseTab::Cookies, None),
        ("Auth", CaseTab::Auth, Some(auth)),
    ];
    let mut row = view()
        .h(px(38.0))
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .border_b(px(1.0))
        .border_b_color(ui::line());
    for (label, tab, count) in items {
        let selected = current == tab;
        let mut item = view()
            .h(px(36.0))
            .px(px(9.0))
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .border_b(px(2.0))
            .border_b_color(if selected {
                ui::primary()
            } else {
                AdaptiveColor::TRANSPARENT
            })
            .on_press(move || {
                ctx.case_tab.set(tab);
                ctx.bump();
            })
            .child(
                text(label)
                    .text_size(px(ui::font(12.5)))
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if selected { ui::primary() } else { ui::muted() }),
            );
        if let Some(count) = count {
            item = item.child(ui::badge(count.to_string(), ui::muted()));
        }
        row = row.child(item);
    }
    row
}

#[derive(Clone, Copy)]
enum CaseKv {
    Params,
    Headers,
    Cookies,
}

fn case_rows(case: &ApiCase, target: CaseKv) -> &Vec<KvRow> {
    match target {
        CaseKv::Params => &case.params,
        CaseKv::Headers => &case.headers,
        CaseKv::Cookies => &case.cookies,
    }
}

fn case_rows_mut(case: &mut ApiCase, target: CaseKv) -> &mut Vec<KvRow> {
    match target {
        CaseKv::Params => &mut case.params,
        CaseKv::Headers => &mut case.headers,
        CaseKv::Cookies => &mut case.cookies,
    }
}

fn case_kv_editor(ctx: Ctx, api_id: Id, case_id: Id, target: CaseKv) -> AnyElement {
    let rows = ctx.state.with(|s| {
        s.ws.api(api_id)
            .and_then(|a| a.cases.iter().find(|c| c.id == case_id))
            .map(|c| case_rows(c, target).clone())
            .unwrap_or_default()
    });
    let (title, key_placeholder, add_label, value_placeholder) = match target {
        CaseKv::Params => ("Query 参数", "参数名", "添加参数", "参数值，可写 {{变量}}"),
        CaseKv::Headers => (
            "请求头",
            "Header 名",
            "添加请求头",
            "Header 值，可写 {{变量}}",
        ),
        CaseKv::Cookies => (
            "Cookie",
            "Cookie 名",
            "添加 Cookie",
            "Cookie 值，可写 {{变量}}",
        ),
    };
    let mut list = view().flex_col().gap(px(6.0)).child(ui::caption(title));
    list = list.child(
        view()
            .h(px(26.0))
            .px(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .bg(ui::tok("muted"))
            .child(column_label("参数名", 180.0))
            .child(
                text("参数值")
                    .flex_1()
                    .text_size(px(ui::font(9.5)))
                    .text_color(ui::muted()),
            )
            .child(view().w(px(24.0))),
    );
    if rows.is_empty() {
        list = list.child(
            view()
                .px(px(8.0))
                .py(px(10.0))
                .child(ui::hint("还没有参数，点下面的按钮添加一条。")),
        );
    }
    for (index, row) in rows.iter().enumerate() {
        let key = row.key.clone();
        let value = row.value.clone();
        let field = match target {
            CaseKv::Params => VarField::CaseParam(case_id, index),
            CaseKv::Headers => VarField::CaseHeader(case_id, index),
            CaseKv::Cookies => VarField::CaseCookie(case_id, index),
        };
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    input()
                        .w(px(180.0))
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::ink())
                        .placeholder(key_placeholder)
                        .value(key)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(c) =
                                    s.ws.api_mut(api_id)
                                        .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                                {
                                    if let Some(r) = case_rows_mut(c, target).get_mut(index) {
                                        r.key = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(var_field(
                    ctx,
                    api_id,
                    field,
                    3.0,
                    true,
                    input()
                        .flex_1()
                        .h(px(28.0))
                        .pl(px(8.0))
                        .pr(px(28.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder(value_placeholder)
                        .placeholder_color(ui::muted().light)
                        .value(value)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(c) =
                                    s.ws.api_mut(api_id)
                                        .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                                {
                                    if let Some(r) = case_rows_mut(c, target).get_mut(index) {
                                        r.value = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                ))
                .child(ui::icon_button(icons::Close, "删除", move || {
                    ctx.state.with(|s| {
                        if let Some(c) =
                            s.ws.api_mut(api_id)
                                .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                        {
                            let rows = case_rows_mut(c, target);
                            if index < rows.len() {
                                rows.remove(index);
                                s.touch();
                            }
                        }
                    });
                    ctx.bump();
                })),
        );
    }
    list = list.child(
        view()
            .h(px(28.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .rounded(px(ui::round(5.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(c) =
                        s.ws.api_mut(api_id)
                            .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                    {
                        case_rows_mut(c, target).push(KvRow::empty());
                        s.touch();
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 11.0, ui::primary()))
            .child(
                text(add_label)
                    .text_size(px(ui::font(11.5)))
                    .text_color(ui::primary()),
            ),
    );
    list.into_element()
}

/// The case body, with the same type strip as 编辑 mode: none, form-data,
/// x-www-form-urlencoded, JSON, XML, Text, Binary and the remaining types.
fn case_body_editor(ctx: Ctx, api_id: Id, case: &ApiCase) -> AnyElement {
    let case_id = case.id;
    let mode = case.body_mode;
    let mut row = view().flex_row().gap(px(4.0));
    for kind in BodyMode::all() {
        let selected = mode == kind;
        row = row.child(
            view()
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    ui::primary().opacity(0.12)
                } else {
                    ui::tok("muted")
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(c) =
                            s.ws.api_mut(api_id)
                                .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                        {
                            let previous = c.body_mode;
                            c.body_mode = kind;
                            if kind.is_form() && c.body_rows.is_empty() && !c.body.trim().is_empty()
                            {
                                for line in c.body.lines() {
                                    let line = line.trim();
                                    if line.is_empty() || line.starts_with('#') {
                                        continue;
                                    }
                                    let (key, value) = line.split_once('=').unwrap_or((line, ""));
                                    c.body_rows.push(KvRow::new(key.trim(), value.trim(), ""));
                                }
                            }
                            if kind.is_form() && c.body_rows.is_empty() {
                                c.body_rows.push(KvRow::empty());
                            }
                            if previous.is_form() && !kind.is_form() && c.body.trim().is_empty() {
                                c.body = c
                                    .body_rows
                                    .iter()
                                    .filter(|r| !r.key.trim().is_empty())
                                    .map(|r| format!("{}={}", r.key, r.value))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                            }
                            s.touch();
                        }
                    });
                    ctx.bump();
                })
                .child(
                    text(kind.label())
                        .text_size(px(ui::font(11.0)))
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                ),
        );
    }
    let content = if mode.is_form() {
        case_body_form_editor(ctx, api_id, case)
    } else {
        case_body_raw_editor(ctx, api_id, case)
    };
    view()
        .flex_col()
        .gap(px(8.0))
        .child(scroll().horizontal().child(row))
        .child(content)
        .into_element()
}

fn case_body_raw_editor(ctx: Ctx, api_id: Id, case: &ApiCase) -> AnyElement {
    let case_id = case.id;
    let placeholder = match case.body_mode {
        BodyMode::Json => "{\n  \"limit\": 20\n}",
        BodyMode::Xml => "<user>\n  <name>Ada</name>\n</user>",
        BodyMode::GraphQL => "query {\n  users { id name }\n}",
        BodyMode::Binary => "二进制内容以文本形式保存",
        BodyMode::Msgpack => "msgpack 内容以文本形式保存",
        BodyMode::None => "该请求没有 Body",
        _ => "请求体内容…",
    };
    let shown = if case.body_mode == BodyMode::Json {
        mock::format_json(&case.body)
    } else {
        case.body.clone()
    };
    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui::caption("请求体"))
                .child(view().flex_1())
                .child(ui::hint(case.body_mode.content_type())),
        )
        .child(var_field(
            ctx,
            api_id,
            VarField::CaseBody(case_id),
            6.0,
            false,
            input()
                .multiline(true)
                .h(px(190.0))
                .w_full()
                .pl(px(10.0))
                .pr(px(34.0))
                .py(px(8.0))
                .rounded(px(ui::round(7.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(12.5)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .placeholder(placeholder)
                .placeholder_color(ui::muted().light)
                .value(shown)
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(c) =
                            s.ws.api_mut(api_id)
                                .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                        {
                            c.body = text.to_string();
                            s.touch();
                        }
                    });
                }),
        ))
        .into_element()
}

fn case_body_form_editor(ctx: Ctx, api_id: Id, case: &ApiCase) -> AnyElement {
    let case_id = case.id;
    let mut list = view().flex_col().gap(px(4.0)).child(
        view()
            .px(px(6.0))
            .h(px(27.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .bg(ui::tok("muted"))
            .child(column_label("参数名", 170.0))
            .child(
                text("参数值")
                    .flex_1()
                    .text_size(px(ui::font(9.5)))
                    .text_color(ui::muted()),
            )
            .child(column_label("类型", 84.0))
            .child(view().w(px(24.0))),
    );
    if case.body_rows.is_empty() {
        list = list.child(
            view()
                .px(px(8.0))
                .py(px(10.0))
                .child(ui::hint("还没有表单参数，点下面的按钮添加一条。")),
        );
    }
    for (index, row) in case.body_rows.iter().enumerate() {
        let key = row.key.clone();
        let value = row.value.clone();
        let kind = row.kind.clone();
        let placeholder = if kind == "file" {
            "文件路径"
        } else {
            "参数值，可写 {{变量}}"
        };
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    input()
                        .w(px(170.0))
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::ink())
                        .placeholder("参数名")
                        .value(key)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(c) =
                                    s.ws.api_mut(api_id)
                                        .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                                {
                                    if let Some(r) = c.body_rows.get_mut(index) {
                                        r.key = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(var_field(
                    ctx,
                    api_id,
                    VarField::CaseBodyRow(case_id, index),
                    3.0,
                    true,
                    input()
                        .flex_1()
                        .h(px(28.0))
                        .pl(px(8.0))
                        .pr(px(28.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder(placeholder)
                        .placeholder_color(ui::muted().light)
                        .value(value)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(c) =
                                    s.ws.api_mut(api_id)
                                        .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                                {
                                    if let Some(r) = c.body_rows.get_mut(index) {
                                        r.value = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                ))
                .child(
                    view()
                        .w(px(84.0))
                        .h(px(28.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::tok("muted"))
                        .hover(|s| s.bg(ui::primary().opacity(0.10)))
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(c) =
                                    s.ws.api_mut(api_id)
                                        .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                                {
                                    if let Some(r) = c.body_rows.get_mut(index) {
                                        let at = PARAM_TYPES
                                            .iter()
                                            .position(|kind| *kind == r.kind)
                                            .unwrap_or(0);
                                        r.kind =
                                            PARAM_TYPES[(at + 1) % PARAM_TYPES.len()].to_string();
                                        s.touch();
                                    }
                                }
                            });
                            ctx.bump();
                        })
                        .child(
                            text(kind)
                                .text_size(px(ui::font(10.0)))
                                .font_family(ui::mono())
                                .text_color(ui::muted()),
                        ),
                )
                .child(ui::icon_button(icons::Close, "删除", move || {
                    ctx.state.with(|s| {
                        if let Some(c) =
                            s.ws.api_mut(api_id)
                                .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                        {
                            if index < c.body_rows.len() {
                                c.body_rows.remove(index);
                                s.touch();
                            }
                        }
                    });
                    ctx.bump();
                })),
        );
    }
    list = list.child(
        view()
            .h(px(28.0))
            .px(px(4.0))
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .rounded(px(ui::round(5.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(c) =
                        s.ws.api_mut(api_id)
                            .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                    {
                        c.body_rows.push(KvRow::empty());
                        s.touch();
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 11.0, ui::primary()))
            .child(
                text("添加参数")
                    .text_size(px(ui::font(11.5)))
                    .text_color(ui::primary()),
            ),
    );
    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            view()
                .rounded(px(ui::round(8.0)))
                .border(px(1.0))
                .border_color(ui::line())
                .bg(ui::card())
                .p(px(4.0))
                .child(list),
        )
        .child(ui::hint(if case.body_mode == BodyMode::Multipart {
            "form-data：每个参数可以单独选择类型；点类型标签切换 string / integer / boolean / number / file / array / object。"
        } else {
            "x-www-form-urlencoded：键值对会编码成 a=1&b=2 发送。"
        }))
        .into_element()
}

fn case_auth_editor(ctx: Ctx, api_id: Id, case: &ApiCase) -> AnyElement {
    let case_id = case.id;
    let auth = case.auth.clone();
    let mut kinds = view().flex_row().gap(px(4.0));
    for (label, kind) in [
        ("无认证", AuthKind::None),
        ("Bearer", AuthKind::Bearer),
        ("Basic", AuthKind::Basic),
        ("API Key", AuthKind::ApiKey),
    ] {
        let selected = auth.kind == kind;
        kinds = kinds.child(
            view()
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    ui::primary().opacity(0.12)
                } else {
                    ui::tok("muted")
                })
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(c) =
                            s.ws.api_mut(api_id)
                                .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                        {
                            c.auth.kind = kind;
                            s.touch();
                        }
                    });
                    ctx.bump();
                })
                .child(
                    text(label)
                        .text_size(px(ui::font(11.0)))
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                ),
        );
    }
    let mut column = view()
        .flex_col()
        .gap(px(8.0))
        .child(ui::caption("认证"))
        .child(kinds);
    match auth.kind {
        AuthKind::None => {
            column = column.child(ui::hint("这个用例不携带认证信息。"));
        }
        AuthKind::Bearer => {
            column = column.child(case_auth_input(
                ctx,
                api_id,
                case_id,
                "Token",
                auth.token,
                "{{token}}",
                |auth, text| auth.token = text.to_string(),
            ));
        }
        AuthKind::Basic => {
            column = column
                .child(case_auth_input(
                    ctx,
                    api_id,
                    case_id,
                    "用户名",
                    auth.username,
                    "username",
                    |auth, text| auth.username = text.to_string(),
                ))
                .child(case_auth_input(
                    ctx,
                    api_id,
                    case_id,
                    "密码",
                    auth.password,
                    "password",
                    |auth, text| auth.password = text.to_string(),
                ));
        }
        AuthKind::ApiKey => {
            column = column
                .child(case_auth_input(
                    ctx,
                    api_id,
                    case_id,
                    "Key",
                    auth.key,
                    "X-API-Key",
                    |auth, text| auth.key = text.to_string(),
                ))
                .child(case_auth_input(
                    ctx,
                    api_id,
                    case_id,
                    "Value",
                    auth.value,
                    "{{apikey}}",
                    |auth, text| auth.value = text.to_string(),
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::caption("添加到"))
                        .child(ui::badge(
                            match auth.add_to {
                                AuthAddTo::Header => "Header",
                                AuthAddTo::Query => "Query",
                            },
                            ui::muted(),
                        )),
                );
        }
    }
    column.into_element()
}

fn case_auth_input(
    ctx: Ctx,
    api_id: Id,
    case_id: Id,
    label: &'static str,
    value: String,
    placeholder: &str,
    set: fn(&mut Auth, &str),
) -> AnyElement {
    view()
        .flex_col()
        .gap(px(4.0))
        .child(ui::caption(label))
        .child(
            input()
                .h(px(28.0))
                .px(px(8.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .text_size(px(ui::font(11.5)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .placeholder(placeholder)
                .value(value)
                .on_change(move |text: &str| {
                    ctx.state.with(|s| {
                        if let Some(c) =
                            s.ws.api_mut(api_id)
                                .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                        {
                            set(&mut c.auth, text);
                            s.touch();
                        }
                    });
                }),
        )
        .into_element()
}

/// Open the 新建期望 drawer seeded from the interface's default Mock
/// response, or the 编辑期望 drawer from an existing row.
fn open_expectation_drawer(ctx: Ctx, api: &ApiDef, expectation: Option<&MockExpectation>) {
    let draft = match expectation {
        Some(expectation) => ExpectDraft::from_expectation(api.id, expectation),
        None => {
            let mut draft = ExpectDraft::new(api.id, MockCondition::empty());
            draft.body = if !api.mock_body.trim().is_empty() {
                api.mock_body.clone()
            } else if !api.response_example.trim().is_empty() {
                api.response_example.clone()
            } else {
                crate::mock::example_body(api)
            };
            draft.status = api.mock_status.to_string();
            draft
        }
    };
    ctx.expect_drawer.set(Some(draft));
    ctx.expect_open.set(true);
    ctx.expect_example_open.set(false);
    bump_expectation_shape(ctx);
    ctx.method_open.set(false);
    ctx.env_open.set(false);
    ctx.env_prefix_open.set(false);
    ctx.bump();
}

/// The 名称 / 条件 / 创建者 table on the Mock tab. Each row opens the drawer.
fn mock_expectations_table(ctx: Ctx, api: &ApiDef) -> View {
    let mut card = view()
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .flex_col()
        .child(
            view()
                .h(px(30.0))
                .px(px(10.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .bg(ui::tok("muted"))
                .child(view().w(px(180.0)).child(ui::caption("名称")))
                .child(view().flex_1().child(ui::caption("条件")))
                .child(view().w(px(110.0)).child(ui::caption("创建者")))
                .child(view().w(px(64.0)).child(ui::caption("状态"))),
        );
    if api.mock_expectations.is_empty() {
        card = card.child(view().px(px(12.0)).py(px(16.0)).child(ui::hint("暂无数据")));
    }
    for expectation in &api.mock_expectations {
        let api_snapshot = api.clone();
        let expectation_snapshot = expectation.clone();
        let enabled = expectation.enabled;
        card = card.child(
            view()
                .px(px(10.0))
                .py(px(7.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    open_expectation_drawer(ctx, &api_snapshot, Some(&expectation_snapshot))
                })
                .child(
                    view().w(px(180.0)).child(
                        text(expectation.name.clone())
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::ink()),
                    ),
                )
                .child(
                    view().flex_1().child(
                        text(expectation.condition_summary())
                            .text_size(px(ui::font(11.0)))
                            .font_family(ui::mono())
                            .text_color(ui::muted()),
                    ),
                )
                .child(view().w(px(110.0)).child(ui::hint("本地用户")))
                .child(view().w(px(64.0)).child(ui::badge(
                    if enabled { "启用" } else { "停用" },
                    if enabled {
                        ui::tok("success")
                    } else {
                        ui::muted()
                    },
                ))),
        );
    }
    card
}

fn render_api_mock(ctx: Ctx, id: Id) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let (port, module_mock_id, conflict_api_id) = ctx.state.with(|s| {
        (
            s.mock_port
                .trim()
                .parse::<u16>()
                .unwrap_or(mock::DEFAULT_PORT),
            s.ws.api_mock_id(&api),
            mock::path_conflict(&s.ws.apis, &api).then_some(api.id),
        )
    });
    let responses = effective_responses(&api);
    // The original hides the first default response when an enabled
    // expectation has no conditions: that expectation always answers first.
    // Module 450620 in `79800.a2ab59eb.async.js` @ 6,448 sets `t = true` and
    // @ 6,910 skips `l === 0`; later responses are still listed.
    let catch_all = mock::has_catch_all_expectation(&api.mock_expectations);
    let mock_rows: Vec<(u16, String, String)> = responses
        .iter()
        .enumerate()
        .filter(|(index, _)| mock::mock_row_is_listed(*index, catch_all))
        .map(|(index, response)| {
            let short = status_short_name(response.status);
            let name = if !short.is_empty() {
                short
            } else {
                response.description.trim()
            };
            (
                response.status,
                name.to_string(),
                mock::mock_url_for_status(
                    port,
                    &api,
                    &module_mock_id,
                    conflict_api_id,
                    response.status,
                    index,
                ),
            )
        })
        .collect();
    let enabled = api.mock_enabled;
    // Like Apifox's Mock page: a Mock address table, then expectations, then
    // the optional Mock script switch. There is no request address bar here.
    view()
        .flex_col()
        .gap(px(16.0))
        .max_w(px(980.0))
        .child(
            view()
                .flex_col()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(doc_section_heading("Mock 地址"))
                        .child(view().flex_1())
                        .child(
                            view()
                                .px(px(9.0))
                                .py(px(4.0))
                                .rounded(px(ui::round(6.0)))
                                .bg(if enabled {
                                    ui::tok("success").opacity(0.12)
                                } else {
                                    ui::tok("muted")
                                })
                                .hover(|s| s.opacity(0.8))
                                .on_press(move || {
                                    ctx.state.with(|s| {
                                        if let Some(a) = s.ws.api_mut(id) {
                                            a.mock_enabled = !a.mock_enabled;
                                            s.touch();
                                        }
                                        s.sync_mock();
                                    });
                                    ctx.bump();
                                })
                                .child(
                                    text(if enabled {
                                        "Mock 已启用"
                                    } else {
                                        "启用 Mock"
                                    })
                                    .text_size(px(ui::font(11.5)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if enabled {
                                        ui::tok("success")
                                    } else {
                                        ui::muted()
                                    }),
                                ),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::badge("本地 Mock", ui::tok("success")))
                        .child(ui::hint("由本机内置服务提供")),
                )
                .child(mock_address_table(&mock_rows))
                .child(ui::hint("点击地址即可在新浏览器页面打开。")),
        )
        .child(
            view()
                .flex_col()
                .gap(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(doc_section_heading("Mock 期望"))
                        .when(!api.mock_expectations.is_empty(), |v| {
                            v.child(ui::badge(
                                api.mock_expectations.len().to_string(),
                                ui::primary(),
                            ))
                        })
                        .child(view().flex_1())
                        .child(ui::outline_button("+ 新建期望", {
                            let api = api.clone();
                            move || open_expectation_drawer(ctx, &api, None)
                        })),
                )
                .child(mock_expectations_table(ctx, &api))
                .child(ui::hint(
                    "点击一行可编辑；条件全部匹配时期望响应优先于下面的默认 Mock 响应。",
                )),
        )
        .child(
            view()
                .flex_col()
                .gap(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(doc_section_heading("Mock 脚本"))
                        .child(ui::badge("关闭", ui::muted()))
                        .child(view().flex_1())
                        .child(ui::hint("脚本执行将在后续版本提供")),
                )
                .child(
                    view()
                        .p(px(12.0))
                        .rounded(px(ui::round(9.0)))
                        .bg(ui::tok("muted"))
                        .child(ui::hint(
                            "启用 Mock 后，打开上方地址即可返回这里的响应；无需启动后端服务。",
                        )),
                ),
        )
        .child(
            view()
                .flex_col()
                .gap(px(10.0))
                .child(doc_section_heading("Mock 响应"))
                .child(
                    view()
                        .flex_row()
                        .gap(px(12.0))
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(ui::caption("状态码"))
                                .child(
                                    input()
                                        .w(px(100.0))
                                        .h(px(30.0))
                                        .px(px(8.0))
                                        .rounded(px(ui::round(5.0)))
                                        .bg(ui::card())
                                        .border(px(1.0))
                                        .border_color(ui::line())
                                        .text_size(px(ui::font(12.0)))
                                        .text_color(ui::ink())
                                        .value(move || {
                                            ctx.rev.get();
                                            ctx.state.with(|s| {
                                                s.ws.api(id)
                                                    .map(|a| a.mock_status.to_string())
                                                    .unwrap_or_default()
                                            })
                                        })
                                        .on_change(move |text: &str| {
                                            ctx.state.with(|s| {
                                                if let Some(a) = s.ws.api_mut(id) {
                                                    a.mock_status = text.parse().unwrap_or(200);
                                                    s.touch();
                                                }
                                            });
                                        }),
                                ),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(ui::caption("延迟 (ms)"))
                                .child(
                                    input()
                                        .w(px(100.0))
                                        .h(px(30.0))
                                        .px(px(8.0))
                                        .rounded(px(ui::round(5.0)))
                                        .bg(ui::card())
                                        .border(px(1.0))
                                        .border_color(ui::line())
                                        .text_size(px(ui::font(12.0)))
                                        .text_color(ui::ink())
                                        .value(move || {
                                            ctx.rev.get();
                                            ctx.state.with(|s| {
                                                s.ws.api(id)
                                                    .map(|a| a.mock_delay_ms.to_string())
                                                    .unwrap_or_default()
                                            })
                                        })
                                        .on_change(move |text: &str| {
                                            ctx.state.with(|s| {
                                                if let Some(a) = s.ws.api_mut(id) {
                                                    a.mock_delay_ms = text.parse().unwrap_or(0);
                                                    s.touch();
                                                }
                                            });
                                        }),
                                ),
                        )
                        .child(view().flex_1()),
                )
                .child(
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(ui::caption("响应体"))
                                .child(view().flex_1())
                                .child(ui::outline_button("使用响应示例", move || {
                                    ctx.state.with(|s| {
                                        if let Some(a) = s.ws.api_mut(id) {
                                            a.mock_body = a.response_example.clone();
                                            s.touch();
                                        }
                                    });
                                    ctx.save();
                                    ctx.bump();
                                })),
                        )
                        .child(
                            view()
                                .w_full()
                                .h(px(190.0))
                                .rounded(px(ui::round(7.0)))
                                .border(px(1.0))
                                .border_color(ui::line())
                                .bg(ui::card())
                                .child(
                                    editor()
                                        .language(SharedString::from("json"))
                                        .value(move || {
                                            ctx.rev.get();
                                            let body = ctx.state.with(|s| {
                                                s.ws.api(id)
                                                    .map(|a| a.mock_body.clone())
                                                    .unwrap_or_default()
                                            });
                                            SharedString::from(crate::mock::format_json(&body))
                                        })
                                        .on_change(move |text: &SharedString| {
                                            ctx.state.with(|s| {
                                                if let Some(a) = s.ws.api_mut(id) {
                                                    a.mock_body = text.to_string();
                                                    s.touch();
                                                }
                                            });
                                        })
                                        .line_numbers(true)
                                        .soft_wrap(false)
                                        .size_full(),
                                ),
                        ),
                ),
        )
        .into_element()
}

fn response_panel(ctx: Ctx, api: &ApiDef) -> impl IntoElement {
    let id = api.id;
    let response = api.last_response.clone();
    let send_error = api.last_error.clone();
    let send_failure = api.last_failure.clone();
    let banner_failure = send_failure.clone();
    let in_flight = ctx.state.with(|s| s.is_sending(id));
    // How many enabled 全局参数 rode along with the last send. The chip is
    // the quick answer to "did my global headers go out?".
    let sent_globals = ctx.state.with(|s| {
        let sent = s.ws.api(id).and_then(|a| a.last_sent.as_ref()).is_some();
        let enabled = s.ws.global_params.iter().filter(|p| p.enabled).count();
        if sent {
            enabled
        } else {
            0
        }
    });
    let error = ctx.state.with(|s| {
        s.ws.api(id).and_then(|a| {
            a.tests.iter().find_map(|t| {
                a.last_response
                    .as_ref()
                    .map(|r| evaluate(t, r))
                    .filter(|c| !c.passed)
                    .map(|c| c.label)
            })
        })
    });
    // The person can drag the top edge to give the response more room; the
    // height is remembered in the workspace so it survives a restart.
    //
    // It is read inside a reactive style closure, not once per render. A
    // signal read here at build time would freeze the panel at the height of
    // the last full re-render; forcing a re-render on every drag move instead
    // rebuilds the drag handle, so the pointer falls off it after the first
    // pixel and the panel stops following. The closure restyles only this
    // view while the handle keeps the drag.
    view()
        .relative()
        .h(move || px(response_height_clamped(ctx)))
        .flex_shrink_0()
        .flex_col()
        .border_t(px(1.0))
        .border_t_color(move || {
            if ctx.response_hover.get() || ctx.response_dragging.get() {
                ui::primary()
            } else {
                ui::line()
            }
        })
        .bg(ui::card())
        .child(response_collapsed_strip(ctx))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .overflow_hidden()
                .flex_col()
                .child(
                    view()
                        .h(px(36.0))
                        .px(px(14.0))
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .border_b(px(1.0))
                        .border_b_color(ui::line())
                        .child(
                            text("响应")
                                .text_size(px(ui::font(12.0)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui::ink()),
                        )
                        .child(match &response {
                            _ if in_flight => ui::badge("请求发送中…", ui::tok("info")),
                            _ if send_error.is_some() => {
                                ui::badge("发送失败", ui::tok("destructive"))
                            }
                            Some(resp) => ui::badge(
                                format!("{} {}", resp.status, resp.status_text),
                                if resp.status < 400 {
                                    ui::tok("success")
                                } else {
                                    ui::tok("destructive")
                                },
                            ),
                            None => ui::badge("未发送", ui::muted()),
                        })
                        .child(
                            text(match &response {
                                _ if in_flight => "正在等待响应…".to_string(),
                                Some(resp) => response_meta_text(resp),
                                None => "点击发送运行这个请求".to_string(),
                            })
                            .text_size(px(ui::font(10.5)))
                            .text_color(ui::muted()),
                        )
                        .child(view().flex_1())
                        .when(sent_globals > 0, move |v| {
                            v.child(
                                view()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(ui::round(5.0)))
                                    .bg(ui::primary().opacity(0.12))
                                    .hover(|s| s.bg(ui::primary().opacity(0.2)))
                                    .on_press(move || {
                                        ctx.response_tab.set(ResponseTab::Request);
                                        ctx.bump();
                                    })
                                    .child(
                                        text(format!("全局参数 {sent_globals} 项已带上"))
                                            .text_size(px(ui::font(10.0)))
                                            .text_color(ui::primary()),
                                    ),
                            )
                        })
                        .child(match &response {
                            Some(resp) if resp.is_json() => ui::badge("JSON", ui::tok("info")),
                            Some(resp) => ui::badge(
                                resp.content_type
                                    .split(';')
                                    .next()
                                    .unwrap_or("text")
                                    .to_string(),
                                ui::muted(),
                            ),
                            None => ui::badge("—", ui::muted()),
                        }),
                )
                .child(
                    when(send_error.is_some(), move || {
                        let hint = banner_failure
                            .as_ref()
                            .map(|failure| failure.hint.clone())
                            .unwrap_or_default();
                        view()
                            .px(px(14.0))
                            .py(px(8.0))
                            .flex_col()
                            .gap(px(2.0))
                            .bg(ui::tok("destructive").opacity(0.08))
                            .child(
                                text(send_error.clone().unwrap_or_default())
                                    .text_size(px(ui::font(11.5)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(ui::tok("destructive")),
                            )
                            .child(
                                text(hint)
                                    .text_size(px(ui::font(10.5)))
                                    .text_color(ui::ink()),
                            )
                    })
                    .otherwise(move || Vec::<AnyElement>::new()),
                )
                .child(response_body(ctx, id, response, error, send_failure)),
        )
        .child(response_resizer(ctx))
        .child(when(
            move || ctx.response_dragging.get(),
            move || response_height_badge(ctx),
        ))
}

/// The pill that follows the divider while it is held, so the new height is
/// visible without guessing.
fn response_height_badge(ctx: Ctx) -> impl IntoElement {
    view()
        .absolute()
        .top(px(-34.0))
        .left(px(0.0))
        .right(px(0.0))
        .flex_row()
        .justify_center()
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(ui::round(6.0)))
                .bg(ui::primary())
                .child(
                    text(move || {
                        format!(
                            "响应区高度 {} px",
                            response_height_clamped(ctx).round() as i32
                        )
                    })
                    .text_size(px(ui::font(10.0)))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui::tok("primary-foreground")),
                ),
        )
}

/// The response panel's height after a drag: `start` moved by `drag_by`
/// points (up is negative), never below the original's stacked-pane minimum
/// nor above the room a window leaves for the address bar and request editor.
/// Kept apart from the view so the limits are unit-tested.
///
/// The original API-runner split pane (`dist/renderer/37730.9de4f892.async.js`
/// module 853241) lays the request above the response and gives both stacked
/// panes `rowMinSize: 338` (`layoutInits` at byte 2,821, `minSize` at byte
/// 6,501). Its initial last-pane size is `initLastPaneSizePercentage: .5`
/// (byte 2,706), so the response opens at half the split area and never below
/// 338 px.
const RESPONSE_MIN_H: f32 = 338.0;
const RESPONSE_INIT_PCT: f32 = 0.5;
/// The original's `collapseSize` (`layoutInits` @ 37730 byte 2,821): a pane
/// folded away keeps 40 px, enough for the strip that opens it again.
const RESPONSE_COLLAPSED_H: f32 = 40.0;
/// The share of a pane's minimum the pointer must travel past the clamped
/// divider before the pane folds: `threshold: [.35, .5]` @ 37730 byte 2,821.
/// The stacked pane uses `threshold[0]` (byte 6,459).
const RESPONSE_COLLAPSE_PCT: f32 = 0.35;
/// 338 × .35 = 118.3 px. The original compares the pointer's distance from
/// the clamped divider with `threshold × minSize` (`s = b * z[0]`,
/// `a = b * z[1]` @ 48579 byte 5,646); `h >= a` folds the right/bottom pane
/// to `fixedSize[1]` (byte 6,148).
const RESPONSE_COLLAPSE_AT: f32 = RESPONSE_MIN_H * RESPONSE_COLLAPSE_PCT;
/// What the rebuild keeps for the address bar, tab strip and the top of the
/// request editor. The original's request pane has its own 338 px minimum;
/// this is the rebuild's own allowance for the chrome above it.
const RESPONSE_CHROME_H: f32 = 190.0;

fn response_tallest(window_height: f32) -> f32 {
    (window_height - RESPONSE_CHROME_H).max(RESPONSE_MIN_H)
}

/// The response height a fresh workspace opens at: half of the split area,
/// like the original's `initLastPaneSizePercentage: .5`.
fn response_default_height(window_height: f32) -> f32 {
    let tallest = response_tallest(window_height);
    (tallest * RESPONSE_INIT_PCT).clamp(RESPONSE_MIN_H, tallest)
}

/// A stored height, or the 50% default when the workspace has not stored one
/// yet (`0.0`, and old workspaces whose fixed 300 px default is below the
/// original's minimum are pulled up to it by the clamp). A saved 40 is the
/// folded pane: the original's fold is view state (`fixedSide` is local
/// state, not `apiRunner.lastTabPaneSize`), but if a workspace carries 40 it
/// opens folded rather than jumping to 338.
fn response_effective_height(stored: f32, window_height: f32) -> f32 {
    if stored <= 0.0 {
        response_default_height(window_height)
    } else if response_collapsed(stored) {
        RESPONSE_COLLAPSED_H
    } else {
        stored.clamp(RESPONSE_MIN_H, response_tallest(window_height))
    }
}

/// Whether `height` is the original's folded pane (`collapseSize` 40 px).
fn response_collapsed(height: f32) -> bool {
    height <= RESPONSE_COLLAPSED_H + 0.5
}

/// The response panel's height during a drag. `start` is the height the
/// drag began at and `drag_by` how far the pointer has moved down since (up
/// is negative).
///
/// The original's split pane sets the boundary to the pointer's position
/// (`_ = l + (clientY - dividerTop)` @ 48579 byte 5,845): once the pane is
/// clamped at `rowMinSize` 338, the pointer's distance from the clamped
/// divider keeps growing. When that distance reaches
/// `threshold[0] × rowMinSize` = 118.3 px, the pane folds to
/// `collapseSize` 40 px (`h >= a` @ byte 6,148), and a folded pane reopens
/// to the minimum when the pointer travels the same distance back up
/// (`o < 0 && h >= a` @ byte 5,948).
fn response_height_for(start: f32, drag_by: f32, window_height: f32) -> f32 {
    let tallest = response_tallest(window_height);
    if response_collapsed(start) {
        if -drag_by >= RESPONSE_COLLAPSE_AT {
            RESPONSE_MIN_H.min(tallest)
        } else {
            RESPONSE_COLLAPSED_H
        }
    } else {
        let raw = start - drag_by;
        if raw >= RESPONSE_MIN_H {
            raw.min(tallest)
        } else if RESPONSE_MIN_H - raw >= RESPONSE_COLLAPSE_AT {
            RESPONSE_COLLAPSED_H
        } else {
            RESPONSE_MIN_H
        }
    }
}

/// What a drag end writes to the workspace. A folded panel stores the
/// minimum, because the original's fold is view state rather than
/// `apiRunner.lastTabPaneSize`; a restart then opens at 338 px.
fn response_saved_height(height: f32) -> f32 {
    if response_collapsed(height) {
        RESPONSE_MIN_H
    } else {
        height
    }
}

/// The height the response panel draws at: the person's saved height, kept
/// inside what the current window can show. Used by the reactive style so a
/// drag follows the pointer without rebuilding the panel.
fn response_height_clamped(ctx: Ctx) -> f32 {
    response_effective_height(ctx.response_h.get(), window().height.0)
}

/// The band on the response panel's top edge. Dragging up makes the response
/// taller and dragging down makes it shorter; the drag is reported as a
/// downward offset, so the height moves the other way.
///
/// The band is deliberately taller than the divider line and straddles it:
/// a hairline is hard to hit with a mouse. The original's debug page shows
/// the dot style (`showResizerDot` default `true`, 79267 byte 28,981), so
/// its divider is a 4 px body with 1 px padding and a three-dot grip; the
/// body turns accent on hover or while held. A quick double click restores
/// the default height.
fn response_resizer(ctx: Ctx) -> impl IntoElement {
    resize_handle()
        .axis(nsh_core::geometry::Axis::Vertical)
        .accessibility_label(move || {
            Some(SharedString::from(format!(
                "调整响应区高度，当前 {} 像素",
                response_height_clamped(ctx).round() as i32
            )))
        })
        .on_drag_start(move || {
            // Start from the height actually on screen so a shorter window
            // never makes the first drag jump (and an unset 0 opens at 50%).
            ctx.response_drag_from.set(response_effective_height(
                ctx.response_h.get_untracked(),
                window().height.0,
            ));
            ctx.response_dragging.set(true);
        })
        .on_drag_move(move |by: &Points| {
            // No `bump()` here: it would rebuild the handle (and the whole
            // page) on every move, losing the pointer after the first pixel.
            // The panel's height is a reactive style, so setting the signal
            // moves the edge immediately while this component keeps the drag.
            let height = response_height_for(ctx.response_drag_from.get(), by.0, window().height.0);
            ctx.response_h.set(height);
        })
        .on_state_change(move |state: &ResizeHandleState| {
            ctx.response_hover.set(matches!(
                state,
                ResizeHandleState::Hovered
                    | ResizeHandleState::Pressed
                    | ResizeHandleState::Dragging
            ));
        })
        .on_drag_end(move |by: &Points| {
            let now = unix_ms();
            let was_click = by.0.abs() < 3.0;
            if was_click && now.saturating_sub(ctx.response_last_click.get_untracked()) < 350 {
                // Two quick clicks in a row: back to the default height,
                // which is also a handy way out of a squashed panel.
                ctx.response_h
                    .set(response_default_height(window().height.0));
                ctx.response_last_click.set(0);
            } else if was_click {
                ctx.response_last_click.set(now);
            } else {
                ctx.response_last_click.set(0);
            }
            ctx.response_dragging.set(false);
            let height =
                response_effective_height(ctx.response_h.get_untracked(), window().height.0);
            // The original's fold is view state (`fixedSide` is local state,
            // not `apiRunner.lastTabPaneSize` @ 37730 byte 1,654), so a
            // folded panel saves the minimum: a restart opens the response
            // at 338 px instead of a 40 px sliver.
            let saved = response_saved_height(height);
            ctx.state.with(|s| {
                s.ws.ui_response_height = saved;
                s.dirty = true;
            });
            ctx.save();
        })
        .child(
            // The original's dot style, inside the 9 px band `ResizeHandle`
            // fixes: a 4 px body (`height:4px` @ CSS 20,544) with 1 px
            // padding (CSS 19,491), carrying the three-dot grip (`display:
            // inline` @ CSS 20,662).
            view()
                .w_full()
                .h(px(6.0))
                .flex_row()
                .items_center()
                .justify_center()
                .pointer_events(PointerEvents::None)
                .child(
                    view()
                        .w_full()
                        .h(px(4.0))
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap(px(3.0))
                        .bg(move || {
                            if ctx.response_hover.get() || ctx.response_dragging.get() {
                                ui::primary()
                            } else {
                                ui::line()
                            }
                        })
                        .child(grip_dot(ctx))
                        .child(grip_dot(ctx))
                        .child(grip_dot(ctx)),
                ),
        )
}

/// One dot of the divider's three-dot grip: the original's
/// `--ui-text-color-secondary` (CSS 20,662), turning the fixed `#d9d9d9`
/// while the divider is hovered or held (CSS 19,874).
fn grip_dot(ctx: Ctx) -> impl IntoElement {
    view().w(px(2.0)).h(px(2.0)).rounded(px(1.0)).bg(move || {
        if ctx.response_hover.get() || ctx.response_dragging.get() {
            ui::tok("primary-foreground")
        } else {
            ui::muted()
        }
    })
}

/// The 40 px strip a folded response leaves (`collapseSize` @ 37730 byte
/// 2,821). The original hides the folded pane and draws a clickable strip
/// (its `collapsedCompRender` @ byte 3,706) that expands it to half the
/// split area (`expand(i * .5)` @ byte 3,743).
fn response_collapsed_strip(ctx: Ctx) -> impl IntoElement {
    view()
        .h(move || {
            if response_collapsed(response_height_clamped(ctx)) {
                px(RESPONSE_COLLAPSED_H)
            } else {
                px(0.0)
            }
        })
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .cursor(Cursor::Pointer)
        .hover(|s| s.bg(ui::tok("accent")))
        .on_press(move || {
            let height = response_default_height(window().height.0);
            ctx.response_h.set(height);
            ctx.state.with(|s| {
                s.ws.ui_response_height = height;
                s.dirty = true;
            });
            ctx.save();
        })
        .child(ui::icon(icons::ChevronUp, 13.0, ui::muted()))
        .child(
            text("响应")
                .text_size(px(ui::font(11.5)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::ink()),
        )
        .child(
            text("点击展开")
                .text_size(px(ui::font(10.5)))
                .text_color(ui::muted()),
        )
}

/// What the response area shows before a request is sent: the saved examples
/// of the selected status, with a chip per example. This is the "示例数据"
/// the person expects to see without having to run the request.
fn saved_example_view(ctx: Ctx, id: Id) -> AnyElement {
    let saved = ctx.state.with(|s| {
        s.ws.api(id).map(|api| {
            let responses = effective_responses(api);
            let index = api.selected_response.min(responses.len().saturating_sub(1));
            let response = responses.get(index);
            (
                index,
                response.map(|r| r.status).unwrap_or(200),
                response.map(|r| r.examples.clone()).unwrap_or_default(),
                response.map(|r| r.selected_example).unwrap_or(0),
                api.responses.is_empty(),
            )
        })
    });
    let Some((index, status, examples, selected, derived)) = saved else {
        return ui::hint("还没有响应。发送请求后这里会显示真实的返回结果。").into_element();
    };
    if examples.is_empty() {
        return ui::hint(
            "还没有响应，这份接口文档也没有为这个状态保存示例。发送请求后这里会显示真实的返回结果。",
        )
        .into_element();
    }
    let selected = selected.min(examples.len() - 1);
    let mut header = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(ui::badge("示例数据", ui::primary()))
        .child(
            text(format!("HTTP {status} · 尚未发送，下面是保存的示例"))
                .text_size(px(ui::font(11.0)))
                .text_color(ui::muted()),
        );
    if !derived && examples.len() > 1 {
        let mut chips = view().flex_row().flex_wrap().items_center().gap(px(3.0));
        for (example_index, example) in examples.iter().enumerate() {
            let active = example_index == selected;
            let label = if example.name.trim().is_empty() {
                format!("示例 {}", example_index + 1)
            } else {
                example.name.clone()
            };
            chips = chips.child(
                view()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(ui::round(5.0)))
                    .bg(if active {
                        ui::primary().opacity(0.12)
                    } else {
                        ui::tok("muted")
                    })
                    .on_press(move || {
                        ctx.state.with(|s| {
                            if let Some(api) = s.ws.api_mut(id) {
                                if let Some(response) = api.responses.get_mut(index) {
                                    response.selected_example = example_index;
                                    s.touch();
                                }
                            }
                        });
                        ctx.bump();
                    })
                    .child(
                        text(label)
                            .number_of_lines(1)
                            .text_size(px(ui::font(10.5)))
                            .text_color(if active { ui::primary() } else { ui::muted() }),
                    ),
            );
        }
        header = header.child(chips);
    }
    let body = &examples[selected].body;
    let body_view: AnyElement = if body.trim().is_empty() {
        ui::hint("这组示例还是空的。").into_element()
    } else if serde_json::from_str::<serde_json::Value>(body).is_ok() {
        json_view(body).into_element()
    } else {
        text(body.clone())
            .text_size(px(ui::font(12.0)))
            .font_family(ui::mono())
            .text_color(ui::ink())
            .into_element()
    };
    view()
        .flex_col()
        .gap(px(7.0))
        .child(header)
        .child(body_view)
        .into_element()
}

fn response_body(
    ctx: Ctx,
    id: Id,
    response: Option<ResponseData>,
    error: Option<String>,
    failure: Option<RequestError>,
) -> AnyElement {
    let current = ctx.response_tab.get();
    let mut tabs = view()
        .h(px(32.0))
        .px(px(14.0))
        .flex_row()
        .items_center()
        .gap(px(4.0));
    for (tab, label) in [
        (ResponseTab::Body, "响应体"),
        (ResponseTab::Headers, "响应头"),
        (ResponseTab::Request, "请求"),
        (ResponseTab::Tests, "断言"),
    ] {
        let selected = current == tab;
        tabs = tabs.child(
            view()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    ui::primary().opacity(0.12)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .on_press(move || {
                    ctx.response_tab.set(tab);
                    ctx.bump();
                })
                .child(
                    text(label)
                        .text_size(px(ui::font(11.5)))
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                ),
        );
    }
    let content = match current {
        ResponseTab::Body => {
            let body_view: AnyElement = match &response {
                Some(resp) if resp.oversize => oversize_body_view(resp),
                Some(resp) if resp.is_json() => json_view(&resp.body).into_element(),
                Some(resp) => text(pretty_body(&resp.body))
                    .text_size(px(ui::font(12.0)))
                    .font_family(ui::mono())
                    .text_color(ui::ink())
                    .into_element(),
                // Before the first send the original still has something to
                // show: the examples saved on the interface's responses. Show
                // them here instead of only saying "还没有响应", so the
                // response area never looks empty for a documented API.
                None if failure.is_some() => {
                    history_failure_view(failure.as_ref().expect("checked above"))
                }
                None if error.is_none() => saved_example_view(ctx, id),
                None => text(
                    "还没有响应。\n\n发送请求后，这里会显示状态码、耗时、大小和格式化后的响应体。",
                )
                .text_size(px(ui::font(12.0)))
                .text_color(ui::muted())
                .into_element(),
            };
            view()
                .flex_1()
                .p(px(12.0))
                .child(scroll().flex_1().child(body_view))
                .into_element()
        }
        ResponseTab::Headers => {
            let mut list = view().flex_col().gap(px(3.0)).p(px(12.0));
            if let Some(resp) = &response {
                for (key, value) in &resp.headers {
                    list = list.child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(
                                text(key.clone())
                                    .w(px(190.0))
                                    .text_size(px(ui::font(11.5)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(ui::muted()),
                            )
                            .child(
                                text(value.clone())
                                    .flex_1()
                                    .text_size(px(ui::font(11.5)))
                                    .text_color(ui::ink()),
                            ),
                    );
                }
            } else {
                list = list.child(ui::hint("暂无响应头"));
            }
            scroll().flex_1().child(list).into_element()
        }
        ResponseTab::Request => {
            let sent = ctx
                .state
                .with(|s| s.ws.api(id).and_then(|a| a.last_sent.clone()));
            let mut list = view().flex_col().gap(px(5.0)).p(px(12.0));
            match sent {
                Some(sent) => {
                    list = list
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(ui::badge(sent.method.clone(), ui::primary()))
                                .child(
                                    text(sent.url.clone())
                                        .text_size(px(ui::font(11.5)))
                                        .font_family(ui::mono())
                                        .text_color(ui::ink()),
                                ),
                        )
                        .child(ui::caption(format!(
                            "请求头 · {} 项（全局参数已合并）",
                            sent.headers.len()
                        )));
                    if !sent.params.is_empty() {
                        list = list
                            .child(ui::caption(format!(
                                "请求参数 · {} 项（已按环境变量替换）",
                                sent.params.len()
                            )))
                            .child(history_params_view(Some(&sent)));
                    }
                    for (key, value) in &sent.headers {
                        list = list.child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .child(
                                    text(key.clone())
                                        .w(px(190.0))
                                        .text_size(px(ui::font(11.5)))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(ui::muted()),
                                )
                                .child(
                                    text(value.clone())
                                        .flex_1()
                                        .text_size(px(ui::font(11.5)))
                                        .font_family(ui::mono())
                                        .text_color(ui::ink()),
                                ),
                        );
                    }
                    if !sent.body.trim().is_empty() {
                        list = list.child(ui::caption("请求体")).child(
                            text(pretty_body(&sent.body))
                                .text_size(px(ui::font(11.5)))
                                .font_family(ui::mono())
                                .text_color(ui::ink()),
                        );
                    }
                }
                None => {
                    list = list.child(ui::hint(
                        "还没有发送过请求。发送一次后，这里会显示实际发出的地址、请求头（含全局参数）和请求体。",
                    ))
                }
            }
            scroll().flex_1().child(list).into_element()
        }
        ResponseTab::Tests => {
            let checks = response
                .as_ref()
                .map(|resp| {
                    ctx.state.with(|s| {
                        s.ws.api(id)
                            .map(|a| {
                                a.tests
                                    .iter()
                                    .map(|t| evaluate(t, resp))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default()
                    })
                })
                .unwrap_or_default();
            let mut list = view().flex_col().gap(px(4.0)).p(px(12.0));
            if checks.is_empty() {
                list = list.child(ui::hint("这个接口还没有断言，发送一次请求即可校验。"));
            }
            for check in checks {
                list = list.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::icon(
                            if check.passed {
                                icons::Check
                            } else {
                                icons::Close
                            },
                            12.0,
                            if check.passed {
                                ui::tok("success")
                            } else {
                                ui::tok("destructive")
                            },
                        ))
                        .child(
                            text(check.label)
                                .flex_1()
                                .text_size(px(ui::font(11.5)))
                                .text_color(ui::ink()),
                        )
                        .child(
                            text(check.actual)
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::muted()),
                        ),
                );
            }
            scroll().flex_1().child(list).into_element()
        }
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .child(tabs)
        .child(
            when(error.is_some(), move || {
                view()
                    .px(px(14.0))
                    .py(px(4.0))
                    .bg(ui::tok("destructive").opacity(0.08))
                    .child(
                        text("有断言未通过，请检查响应")
                            .text_size(px(ui::font(10.5)))
                            .text_color(ui::tok("destructive")),
                    )
            })
            .otherwise(move || Vec::<AnyElement>::new()),
        )
        .child(content)
        .into_element()
}

// ---------------------------------------------------------------------------
// Suite / history / mock / environment pages
// ---------------------------------------------------------------------------

fn render_suite(ctx: Ctx, id: Id) -> AnyElement {
    let Some(suite) = ctx.state.with(|s| s.ws.suite(id).cloned()) else {
        return empty_state("测试场景不存在", "它可能已被删除").into_element();
    };
    let apis = ctx.state.with(|s| {
        suite
            .api_ids
            .iter()
            .filter_map(|api_id| s.ws.api(*api_id).cloned())
            .collect::<Vec<_>>()
    });
    let report = suite
        .last_run_id
        .and_then(|run_id| ctx.state.with(|s| s.ws.run(run_id).cloned()));
    let running = ctx.state.with(|s| s.running == Some(id));

    let mut steps = view().flex_col().gap(px(5.0));
    for (index, api) in apis.iter().enumerate() {
        let step = report.as_ref().and_then(|r| r.steps.get(index)).cloned();
        steps = steps.child(
            view()
                .p(px(9.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .rounded(px(ui::round(7.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .child(
                    text(format!("{}", index + 1))
                        .text_size(px(ui::font(10.5)))
                        .text_color(ui::muted()),
                )
                .child(ui::method_tag(&api.method))
                .child(
                    text(api.name.clone())
                        .flex_1()
                        .text_size(px(ui::font(12.5)))
                        .text_color(ui::ink()),
                )
                .child(match &step {
                    Some(s) if s.passed() => {
                        ui::badge(format!("{} ms", s.time_ms), ui::tok("success"))
                    }
                    Some(s) => ui::badge(
                        s.status
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| "ERR".to_string()),
                        ui::tok("destructive"),
                    ),
                    None => ui::badge("待运行", ui::muted()),
                })
                .child(ui::icon_button(icons::Close, "移除步骤", {
                    let aid = api.id;
                    move || {
                        ctx.state.with(|s| {
                            if let Some(suite) = s.ws.suite_mut(id) {
                                suite.api_ids.retain(|x| *x != aid);
                                s.touch();
                            }
                        });
                        ctx.save();
                        ctx.bump();
                    }
                })),
        );
    }

    let available = ctx.state.with(|s| {
        s.ws.apis
            .iter()
            .filter(|a| !suite.api_ids.contains(&a.id))
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
    });
    let mut add_list = view().flex_col().gap(px(3.0));
    for api in &available {
        let aid = api.id;
        add_list = add_list.child(
            view()
                .h(px(32.0))
                .px(px(9.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .rounded(px(ui::round(6.0)))
                .bg(ui::tok("muted"))
                .hover(|s| s.bg(ui::tok("accent")))
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(suite) = s.ws.suite_mut(id) {
                            suite.api_ids.push(aid);
                            s.touch();
                        }
                    });
                    ctx.save();
                    ctx.bump();
                })
                .child(ui::method_tag(&api.method))
                .child(
                    text(api.name.clone())
                        .flex_1()
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::ink()),
                )
                .child(ui::icon(icons::Plus, 12.0, ui::primary())),
        );
    }

    view()
        .flex_col()
        .h_full()
        .child(
            view()
                .p(px(20.0))
                .flex_col()
                .gap(px(10.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(suite.name.clone())
                                .text_size(px(ui::font(19.0)))
                                .font_weight(FontWeight::BOLD)
                                .text_color(ui::ink()),
                        )
                        .child(match report.as_ref().map(|r| r.status) {
                            Some(RunStatus::Passed) => {
                                ui::badge("最近一次通过", ui::tok("success"))
                            }
                            Some(RunStatus::Failed) => {
                                ui::badge("最近一次失败", ui::tok("destructive"))
                            }
                            _ => ui::badge("尚未运行", ui::muted()),
                        })
                        .child(view().flex_1())
                        .child(ui::primary_button(
                            if running {
                                "运行中…"
                            } else {
                                "运行场景"
                            },
                            move || run_suite(ctx, id),
                        )),
                )
                .child(ui::hint(suite.description.clone()))
                .child(
                    view()
                        .flex_row()
                        .gap(px(14.0))
                        .child(ui::hint(format!("{} 个步骤", apis.len())))
                        .child(ui::hint(format!("{} 条场景断言", suite.assertions.len())))
                        .child(ui::hint(format!(
                            "{}",
                            if suite.stop_on_failure {
                                "失败即停止"
                            } else {
                                "失败后继续"
                            }
                        ))),
                ),
        )
        .child(
            scroll().flex_1().p(px(20.0)).child(
                view()
                    .max_w(px(900.0))
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        view()
                            .flex_col()
                            .gap(px(6.0))
                            .child(ui::caption("测试步骤"))
                            .child(steps),
                    )
                    .child(
                        view()
                            .flex_col()
                            .gap(px(5.0))
                            .child(ui::caption("添加步骤"))
                            .child(if available.is_empty() {
                                view()
                                    .child(ui::hint("所有接口都已加入这个场景。"))
                                    .into_element()
                            } else {
                                add_list.into_element()
                            }),
                    )
                    .child(run_report_view(report)),
            ),
        )
        .into_element()
}

fn run_report_view(report: Option<RunReport>) -> AnyElement {
    let Some(report) = report else {
        return view()
            .p(px(14.0))
            .rounded(px(ui::round(8.0)))
            .bg(ui::tok("muted"))
            .child(ui::hint(
                "运行一次后，这里会显示每一步的状态、耗时与断言结果。",
            ))
            .into_element();
    };
    let mut list = view().flex_col().gap(px(3.0));
    for step in &report.steps {
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui::icon(
                    if step.passed() {
                        icons::Check
                    } else {
                        icons::Close
                    },
                    11.0,
                    if step.passed() {
                        ui::tok("success")
                    } else {
                        ui::tok("destructive")
                    },
                ))
                .child(
                    text(step.name.clone())
                        .flex_1()
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::ink()),
                )
                .child(
                    text(format!("{} ms", step.time_ms))
                        .text_size(px(ui::font(10.5)))
                        .text_color(ui::muted()),
                ),
        );
    }
    view()
        .p(px(14.0))
        .rounded(px(ui::round(9.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .flex_col()
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text("运行报告")
                        .text_size(px(ui::font(13.0)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ui::ink()),
                )
                .child(match report.status {
                    RunStatus::Passed => ui::badge("全部通过", ui::tok("success")),
                    RunStatus::Failed => ui::badge("存在失败", ui::tok("destructive")),
                    RunStatus::Running => ui::badge("运行中", ui::tok("warning")),
                })
                .child(view().flex_1())
                .child(ui::hint(format!(
                    "{} · {} ms · {}/{} 断言通过",
                    report.started_at,
                    report.duration_ms,
                    report.passed_checks(),
                    report.passed_checks() + report.failed_checks()
                ))),
        )
        .child(list)
        .into_element()
}

/// The one-line failure shown in the history list and at the top of the
/// record. Structured detail wins; older rows only have the saved sentence.
fn history_error_line(entry: &HistoryEntry) -> Option<String> {
    entry
        .effective_error()
        .map(|failure| failure.headline())
        .filter(|line| !line.trim().is_empty())
}

/// Which tab a history record opens on. The original starts on 参数 and then
/// switches to Body when the saved request has one (module 41314 @ 14,269,145:
/// `r?.detail?.requestBody?.type && ... !== None && setActiveTab(Body)`).
/// A failed record opens on its error detail instead: that is this rebuild's
/// change for the person's report, not the original's tab rule.
fn history_initial_tab(entry: &HistoryEntry) -> HistoryTab {
    if history_error_line(entry).is_some() {
        return HistoryTab::Response;
    }
    let has_body = entry
        .sent
        .as_ref()
        .map(|sent| !sent.body.trim().is_empty() || sent.body_mode != "none")
        .unwrap_or(false);
    if has_body {
        HistoryTab::Body
    } else {
        HistoryTab::Params
    }
}

/// The monospace lines shown under 原始错误: the stored cause chain when there
/// is one, otherwise the message itself. Kept separate so the history page's
/// fallback for older records is testable.
fn history_error_detail_lines(failure: &RequestError) -> Vec<String> {
    let detail = failure.detail_lines();
    if detail.is_empty() {
        let message = failure.message.trim();
        if message.is_empty() {
            Vec::new()
        } else {
            vec![message.to_string()]
        }
    } else {
        detail
    }
}

fn render_history(ctx: Ctx) -> AnyElement {
    let entry = ctx.state.with(|s| {
        s.selected_history
            .and_then(|id| s.ws.history.iter().find(|h| h.id == id).cloned())
            .or_else(|| s.ws.history.first().cloned())
    });
    let Some(entry) = entry else {
        return empty_state("还没有请求历史", "发送一个请求后，这里会留下记录").into_element();
    };
    let tab = ctx.state.with(|s| s.history_tab);
    let failure = entry.effective_error();
    let sent = entry.sent.clone();

    // Header: what was called, against which environment, when and how fast.
    let status = match (entry.status, failure.as_ref()) {
        (Some(code), _) => ui::badge(
            code.to_string(),
            if code < 400 {
                ui::tok("success")
            } else {
                ui::tok("destructive")
            },
        ),
        (None, _) => ui::badge("发送失败", ui::tok("destructive")),
    };
    let env_label = sent
        .as_ref()
        .map(|sent| sent.env.clone())
        .filter(|env| !env.trim().is_empty())
        .unwrap_or_else(|| "未选择环境".to_string());
    let mut header = view()
        .p(px(18.0))
        .flex_col()
        .gap(px(7.0))
        .border_b(px(1.0))
        .border_b_color(ui::line())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::method_tag(&entry.method))
                .child(
                    text(entry.name.clone())
                        .flex_1()
                        .number_of_lines(1)
                        .text_size(px(ui::font(16.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink()),
                )
                .child(status)
                .child(ui::hint(format!("{} ms", entry.time_ms)))
                .child(ui::hint(format!("运行于 {}", entry.at))),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    text(entry.url.clone())
                        .flex_1()
                        .number_of_lines(1)
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink()),
                )
                .child(ui::icon_button(icons::Copy, "复制完整地址", {
                    let url = entry.url.clone();
                    move || {
                        let _ = set_clipboard(url.clone());
                        ctx.toast("地址已复制", ToastKind::Success);
                    }
                })),
        );
    if let Some(sent) = &sent {
        let mut meta = view().flex_row().items_center().gap(px(6.0));
        meta = meta
            .child(ui::caption("环境"))
            .child(ui::badge(env_label, ui::primary()))
            .child(view().w(px(10.0)))
            .child(ui::caption("接口地址"))
            .child(
                text(sent.base_url.clone())
                    .text_size(px(ui::font(11.0)))
                    .font_family(ui::mono())
                    .text_color(ui::muted()),
            )
            .child(view().flex_1())
            .child(ui::hint(format!(
                "{} · 大小 {}",
                entry.method,
                crate::http::format_response_size(history_display_size(&entry))
            )));
        header = header.child(meta);
    }

    // The error card is inside the scroll, above the section content, so the
    // person sees the cause and the request parameters together. On the
    // 错误详情 tab the full detail is the content, so the card would repeat it.
    let mut scrolled = view().flex_col().gap(px(12.0));
    if tab != HistoryTab::Response {
        if let Some(failure) = &failure {
            let mut card = view()
                .p(px(12.0))
                .flex_col()
                .gap(px(6.0))
                .rounded(px(ui::round(8.0)))
                .bg(ui::tok("destructive").opacity(0.06))
                .border(px(1.0))
                .border_color(ui::tok("destructive").opacity(0.28))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::icon(icons::Info, 14.0, ui::tok("destructive")))
                        .child(
                            text(failure.headline())
                                .flex_1()
                                .number_of_lines(2)
                                .text_size(px(ui::font(12.5)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui::tok("destructive")),
                        )
                        .child(ui::badge(failure.phase.clone(), ui::tok("destructive")))
                        .child(ui::hint(format!("{} ms", failure.elapsed_ms))),
                )
                .child(
                    text(failure.hint.clone())
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::ink()),
                );
            let lines = history_error_detail_lines(failure);
            if !lines.is_empty() {
                card = card.child(ui::caption("原始错误"));
                for line in lines {
                    card = card.child(
                        text(line)
                            .text_size(px(ui::font(11.0)))
                            .font_family(ui::mono())
                            .text_color(ui::muted()),
                    );
                }
            }
            scrolled = scrolled.child(card);
        }
    }
    if sent.is_none() {
        scrolled = scrolled.child(
            view()
                .p(px(10.0))
                .rounded(px(ui::round(7.0)))
                .bg(ui::tok("muted"))
                .child(
                    text("这条记录来自旧版本，只保存了地址和响应。重新发送一次后，这里会显示完整的请求参数、请求头、请求体与错误详情。")
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::muted()),
                ),
        );
    }

    let param_count = sent.as_ref().map(|s| s.params.len()).unwrap_or(0);
    let header_count = sent.as_ref().map(|s| s.headers.len()).unwrap_or(0);
    let body_present = sent
        .as_ref()
        .map(|s| !s.body.trim().is_empty() || s.body_mode != "none")
        .unwrap_or(false);
    let mut tabs = view()
        .h(px(35.0))
        .px(px(14.0))
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .border_b(px(1.0))
        .border_b_color(ui::line())
        .child(view().w(px(4.0)));
    for (value, label) in [
        (HistoryTab::Params, format!("请求参数 {param_count}")),
        (HistoryTab::Headers, format!("请求头 {header_count}")),
        (
            HistoryTab::Body,
            if body_present {
                "请求体".to_string()
            } else {
                "请求体（空）".to_string()
            },
        ),
        (
            HistoryTab::Response,
            match (&failure, &entry.response) {
                (Some(_), _) => "错误详情".to_string(),
                (None, Some(resp)) => format!("响应 {}", resp.status),
                (None, None) => "响应".to_string(),
            },
        ),
    ] {
        let selected = tab == value;
        tabs = tabs.child(
            view()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(ui::round(5.0)))
                .bg(if selected {
                    ui::primary().opacity(0.12)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .on_press(move || {
                    ctx.state.with(|s| s.history_tab = value);
                    ctx.bump();
                })
                .child(
                    text(label)
                        .text_size(px(ui::font(11.5)))
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                ),
        );
    }

    let content: AnyElement = match tab {
        HistoryTab::Params => history_params_view(sent.as_ref()),
        HistoryTab::Headers => history_headers_view(sent.as_ref()),
        HistoryTab::Body => history_body_view(sent.as_ref()),
        HistoryTab::Response => match (&failure, &entry.response) {
            (Some(failure), _) => history_failure_view(failure),
            (None, Some(response)) => history_response_view(response),
            (None, None) => ui::hint("这次请求没有拿到响应。").into_element(),
        },
    };
    scrolled = scrolled.child(content);

    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .child(header)
        .child(tabs)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .p(px(14.0))
                .child(scroll().flex_1().child(scrolled)),
        )
        .into_element()
}

fn history_params_view(sent: Option<&SentRequest>) -> AnyElement {
    let params = sent.map(|sent| sent.params.as_slice()).unwrap_or(&[]);
    if params.is_empty() {
        return ui::hint(
            "这次请求没有 Path 或 Query 参数。参数会在发送时记录实际值，包括环境变量替换后的结果。",
        )
        .into_element();
    }
    let mut table = view()
        .flex_col()
        .rounded(px(ui::round(7.0)))
        .border(px(1.0))
        .border_color(ui::line());
    table = table.child(
        view()
            .h(px(28.0))
            .px(px(9.0))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .bg(ui::tok("muted"))
            .child(view().w(px(210.0)).child(ui::caption("参数名")))
            .child(view().w(px(70.0)).child(ui::caption("位置")))
            .child(view().flex_1().child(ui::caption("实际发送值"))),
    );
    for param in params {
        table = table.child(
            view()
                .px(px(9.0))
                .py(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_t(px(1.0))
                .border_t_color(ui::line())
                .child(
                    text(param.name.clone())
                        .w(px(210.0))
                        .number_of_lines(1)
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink()),
                )
                .child(
                    view()
                        .w(px(70.0))
                        .child(ui::badge(param.location_label(), ui::tok("info"))),
                )
                .child(
                    text(if param.value.is_empty() {
                        "—".to_string()
                    } else {
                        param.value.clone()
                    })
                    .flex_1()
                    .number_of_lines(3)
                    .text_size(px(ui::font(11.5)))
                    .font_family(ui::mono())
                    .text_color(if param.value.is_empty() {
                        ui::muted()
                    } else {
                        ui::ink()
                    }),
                ),
        );
    }
    table.into_element()
}

fn history_headers_view(sent: Option<&SentRequest>) -> AnyElement {
    let headers = sent.map(|sent| sent.headers.as_slice()).unwrap_or(&[]);
    if headers.is_empty() {
        return ui::hint("这次请求没有额外的请求头。").into_element();
    }
    let mut list = view().flex_col().gap(px(3.0));
    list = list.child(
        view()
            .flex_row()
            .gap(px(8.0))
            .child(view().w(px(210.0)).child(ui::caption("名称")))
            .child(view().flex_1().child(ui::caption("发送值（含全局参数）"))),
    );
    for (key, value) in headers {
        list = list.child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(
                    text(key.clone())
                        .w(px(210.0))
                        .number_of_lines(1)
                        .text_size(px(ui::font(11.5)))
                        .font_weight(FontWeight::MEDIUM)
                        .font_family(ui::mono())
                        .text_color(ui::muted()),
                )
                .child(
                    text(value.clone())
                        .flex_1()
                        .number_of_lines(3)
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink()),
                ),
        );
    }
    list.into_element()
}

fn history_body_view(sent: Option<&SentRequest>) -> AnyElement {
    let Some(sent) = sent else {
        return ui::hint("这条记录没有保存请求体。").into_element();
    };
    if sent.body.trim().is_empty() {
        return ui::hint(format!(
            "这次请求没有请求体（Body 类型：{}）。",
            if sent.body_mode.trim().is_empty() {
                "none"
            } else {
                &sent.body_mode
            }
        ))
        .into_element();
    }
    let body: AnyElement = if serde_json::from_str::<serde_json::Value>(&sent.body).is_ok() {
        json_view(&sent.body).into_element()
    } else {
        text(pretty_body(&sent.body))
            .text_size(px(ui::font(11.5)))
            .font_family(ui::mono())
            .text_color(ui::ink())
            .into_element()
    };
    view()
        .flex_col()
        .gap(px(7.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui::caption("Body 类型"))
                .child(ui::badge(
                    if sent.body_mode.trim().is_empty() {
                        "none".to_string()
                    } else {
                        sent.body_mode.clone()
                    },
                    ui::primary(),
                ))
                .child(ui::hint("下面是实际发送的内容，变量已替换。")),
        )
        .child(body)
        .into_element()
}

/// The original refuses to render a response body over 50 MiB: module
/// 398340 passes `responseSize > Y` (Y = 0x3200000) down the "too large"
/// branch, whose text is the locale string `response.responseSizeThreshold`
/// — "返回响应超过 50MB 不显示".
fn oversize_body_view(response: &ResponseData) -> AnyElement {
    view()
        .flex_col()
        .gap(px(8.0))
        .child(ui::badge("响应体未显示", ui::tok("warning")))
        .child(
            text("返回响应超过 50MB 不显示")
                .text_size(px(ui::font(12.0)))
                .text_color(ui::ink()),
        )
        .child(ui::hint(format!(
            "响应大小 {}。响应头、状态码与耗时仍然可以查看。",
            crate::http::format_body_size(response.size)
        )))
        .into_element()
}

fn history_response_view(response: &ResponseData) -> AnyElement {
    let mut list = view().flex_col().gap(px(8.0));
    list = list
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .child(ui::badge(
                    format!("{} {}", response.status, response.status_text),
                    if response.status < 400 {
                        ui::tok("success")
                    } else {
                        ui::tok("destructive")
                    },
                ))
                .child(ui::hint(format!(
                    "{} · {}",
                    response_meta_text(response),
                    response.content_type
                ))),
        )
        .child(ui::caption(format!(
            "响应头 · {} 项",
            response.headers.len()
        )));
    for (key, value) in &response.headers {
        list = list.child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(
                    text(key.clone())
                        .w(px(210.0))
                        .text_size(px(ui::font(11.0)))
                        .font_family(ui::mono())
                        .text_color(ui::muted()),
                )
                .child(
                    text(value.clone())
                        .flex_1()
                        .text_size(px(ui::font(11.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink()),
                ),
        );
    }
    list = list
        .child(ui::caption("响应体"))
        .child(if response.oversize {
            oversize_body_view(response)
        } else if response.is_json() {
            json_view(&response.body).into_element()
        } else {
            text(pretty_body(&response.body))
                .text_size(px(ui::font(11.5)))
                .font_family(ui::mono())
                .text_color(ui::ink())
                .into_element()
        });
    list.into_element()
}

fn history_failure_view(failure: &RequestError) -> AnyElement {
    let mut list = view().flex_col().gap(px(8.0));
    let mut badges = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(ui::badge(failure.kind.clone(), ui::tok("destructive")))
        .child(ui::badge(failure.phase.clone(), ui::muted()));
    if !failure.code.trim().is_empty() {
        // The original's own error type for this failure (module 99488), so a
        // report can quote the same code the original's error panel uses.
        badges = badges.child(ui::badge(
            format!("错误码 {}", failure.code.trim()),
            ui::muted(),
        ));
    }
    list = list
        .child(badges.child(ui::hint(format!("失败前等待 {} ms", failure.elapsed_ms))))
        .child(
            text(failure.message.clone())
                .text_size(px(ui::font(12.0)))
                .font_family(ui::mono())
                .text_color(ui::ink()),
        )
        .child(ui::caption("怎么排查"))
        .child(
            text(failure.hint.clone())
                .text_size(px(ui::font(11.5)))
                .text_color(ui::ink()),
        )
        .child(ui::caption("原始错误链"));
    let lines = history_error_detail_lines(failure);
    if lines.is_empty() {
        list = list.child(ui::hint("没有更详细的错误信息。"));
    } else {
        for line in lines {
            list = list.child(
                text(line)
                    .text_size(px(ui::font(11.0)))
                    .font_family(ui::mono())
                    .text_color(ui::muted()),
            );
        }
    }
    list.into_element()
}

fn render_mock(ctx: Ctx) -> AnyElement {
    let (running, port, api_count, hits, apis, log, modules) = ctx.state.with(|s| {
        (
            s.mock.is_some(),
            s.mock_port.clone(),
            s.ws.apis.len(),
            s.mock.as_ref().map(|m| m.hits().len()).unwrap_or(0),
            s.ws.apis.clone(),
            s.mock.as_ref().map(|m| m.hits()).unwrap_or_default(),
            s.ws.modules
                .iter()
                .map(|m| (m.name.clone(), m.mock_id.clone()))
                .collect::<Vec<_>>(),
        )
    });
    let base = format!("http://127.0.0.1:{port}");
    let project_base = base.clone();

    let mut project_row = view().flex_col().gap(px(5.0));
    if modules.is_empty() {
        project_row =
            project_row.child(view().child(ui::hint("还没有模块，Mock 地址暂不包含模块 ID。")));
    }
    for (name, mock_id) in &modules {
        project_row = project_row.child(
            view()
                .h(px(32.0))
                .px(px(9.0))
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .rounded(px(ui::round(6.0)))
                .bg(ui::tok("muted"))
                .child(ui::icon(icons::Database, 12.0, ui::primary()))
                .child(
                    text(name.clone())
                        .w(px(150.0))
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::ink()),
                )
                .child(ui::hint("/m1/"))
                .child(
                    text(if mock_id.trim().is_empty() {
                        "未生成".to_string()
                    } else {
                        mock_id.clone()
                    })
                    .flex_1()
                    .text_size(px(ui::font(11.0)))
                    .font_family(ui::mono())
                    .text_color(ui::muted()),
                )
                .child(ui::icon_button(icons::Copy, "复制模块 Mock ID", {
                    let mock_id = mock_id.clone();
                    move || {
                        let _ = set_clipboard(mock_id.clone());
                        ctx.toast("模块 Mock ID 已复制", ToastKind::Success);
                    }
                })),
        );
    }
    let mut routes = view().flex_col().gap(px(5.0));
    for api in &apis {
        let id = api.id;
        let url = ctx
            .state
            .with(|s| s.ws.api(id).map(|a| s.mock_url(a)).unwrap_or_default());
        let enabled = api.mock_enabled;
        routes = routes.child(
            view()
                .min_h(px(38.0))
                .px(px(9.0))
                .py(px(5.0))
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .rounded(px(ui::round(6.0)))
                .bg(ui::card())
                .border(px(1.0))
                .border_color(ui::line())
                .child(ui::method_tag(&api.method))
                .child(
                    view()
                        .flex_1()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            text(api.name.clone())
                                .text_size(px(ui::font(12.0)))
                                .text_color(ui::ink()),
                        )
                        .child(
                            text(url.clone())
                                .text_size(px(ui::font(10.0)))
                                .font_family(ui::mono())
                                .text_color(ui::primary())
                                .hover(|s| s.opacity(0.75))
                                .on_press({
                                    let url = url.clone();
                                    move || {
                                        let _ = open_url(url.clone());
                                    }
                                }),
                        ),
                )
                .child(ui::badge(
                    if enabled {
                        "Mock 已启用"
                    } else {
                        "未启用"
                    },
                    if enabled {
                        ui::tok("success")
                    } else {
                        ui::muted()
                    },
                ))
                .child(ui::badge(api.mock_status.to_string(), ui::tok("success")))
                .child(ui::icon_button(icons::Copy, "复制 Mock 链接", {
                    let url = url.clone();
                    move || {
                        let _ = set_clipboard(url.clone());
                        ctx.toast("Mock 链接已复制", ToastKind::Success);
                    }
                }))
                .child(ui::outline_button("打开", {
                    let url = url.clone();
                    move || {
                        let _ = open_url(url.clone());
                    }
                })),
        );
    }
    let mut recent = view().flex_col().gap(px(3.0));
    for hit in log.iter().take(6) {
        recent = recent.child(
            view()
                .h(px(26.0))
                .px(px(8.0))
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .rounded(px(ui::round(5.0)))
                .bg(ui::tok("muted"))
                .child(ui::badge(hit.status.to_string(), ui::tok("success")))
                .child(
                    text(format!("{} {}", hit.method, hit.path))
                        .flex_1()
                        .text_size(px(ui::font(10.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink()),
                )
                .child(
                    text(hit.at.clone())
                        .text_size(px(ui::font(9.5)))
                        .text_color(ui::muted()),
                ),
        );
    }
    view()
        .p(px(20.0))
        .flex_col()
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text("本地 Mock 服务")
                        .text_size(px(ui::font(19.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink()),
                )
                .child(ui::badge(
                    if running { "运行中" } else { "已停止" },
                    if running {
                        ui::tok("success")
                    } else {
                        ui::muted()
                    },
                ))
                .child(view().flex_1())
                .child(ui::outline_button("复制地址", {
                    let base = project_base.clone();
                    move || {
                        let _ = set_clipboard(base.clone());
                        ctx.toast("Mock 服务地址已复制", ToastKind::Success);
                    }
                }))
                .child(ui::outline_button("打开地址", {
                    let base = project_base.clone();
                    move || {
                        let _ = open_url(base.clone());
                    }
                }))
                .child(ui::primary_button(
                    if running {
                        "停止服务"
                    } else {
                        "启动服务"
                    },
                    move || {
                        let is_running = ctx.state.with(|s| s.mock.is_some());
                        if is_running {
                            ctx.state.with(|s| {
                                s.mock_manual_stop = true;
                                s.mock = None;
                            });
                            ctx.toast("Mock 服务已停止", ToastKind::Info);
                            ctx.bump();
                            return;
                        }
                        let actual = ctx.state.with(|s| {
                            s.mock_manual_stop = false;
                            s.start_mock();
                            s.mock.as_ref().map(|m| m.port)
                        });
                        match actual {
                            Some(port) => ctx.toast(
                                format!("Mock 服务已在 127.0.0.1:{port} 启动"),
                                ToastKind::Success,
                            ),
                            None => ctx.toast("Mock 服务启动失败，请换一个端口", ToastKind::Error),
                        }
                        ctx.bump();
                    },
                )),
        )
        .child(ui::hint(format!(
            "服务随应用自动启动，每个接口都有一个可直接打开的 Mock 链接，共 {api_count} 个。"
        )))
        .child(project_row)
        .child(
            view()
                .p(px(12.0))
                .rounded(px(ui::round(8.0)))
                .bg(ui::tok("muted"))
                .flex_col()
                .gap(px(7.0))
                .child(
                    view()
                        .h(px(34.0))
                        .px(px(9.0))
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::card())
                        .on_press({
                            let base = project_base.clone();
                            move || {
                                let _ = open_url(base.clone());
                            }
                        })
                        .child(ui::icon(icons::Globe, 13.0, ui::primary()))
                        .child(
                            text(project_base.clone())
                                .flex_1()
                                .text_size(px(ui::font(11.5)))
                                .font_family(ui::mono())
                                .text_color(ui::primary()),
                        )
                        .child(ui::icon(icons::Send, 12.0, ui::muted())),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            text("端口")
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::muted()),
                        )
                        .child(
                            input()
                                .w(px(90.0))
                                .h(px(28.0))
                                .px(px(8.0))
                                .rounded(px(ui::round(5.0)))
                                .bg(ui::card())
                                .border(px(1.0))
                                .border_color(ui::line())
                                .text_size(px(ui::font(12.0)))
                                .text_color(ui::ink())
                                .value(port.clone())
                                .on_change(move |text: &str| {
                                    ctx.state.with(|s| s.mock_port = text.to_string());
                                }),
                        )
                        .child(ui::outline_button("应用并重启", move || {
                            let actual = ctx.state.with(|s| {
                                s.mock = None;
                                s.mock_manual_stop = false;
                                s.start_mock();
                                s.mock.as_ref().map(|m| m.port)
                            });
                            match actual {
                                Some(port) => ctx.toast(
                                    format!("Mock 服务已切换到端口 {port}"),
                                    ToastKind::Success,
                                ),
                                None => ctx.toast("端口不可用，请换一个端口", ToastKind::Error),
                            }
                            ctx.bump();
                        }))
                        .child(ui::hint(format!(
                            "运行中 · {hits} 次命中 · {} 个接口已启用 Mock",
                            ctx.state
                                .with(|s| s.ws.apis.iter().filter(|a| a.mock_enabled).count())
                        ))),
                ),
        )
        .child(ui::caption("接口 Mock 地址"))
        .child(routes)
        .child(ui::caption("最近请求"))
        .child(if hits == 0 {
            view()
                .child(ui::hint("还没有请求。打开上面的链接就会返回 Mock 数据。"))
                .into_element()
        } else {
            recent.into_element()
        })
        .into_element()
}

fn render_env(ctx: Ctx) -> AnyElement {
    let envs = ctx.state.with(|s| s.ws.environments.clone());
    let selected = ctx
        .state
        .with(|s| s.env_selected.or(s.ws.environments.first().map(|e| e.id)));
    let Some(env) = envs.iter().find(|e| Some(e.id) == selected).cloned() else {
        return view()
            .p(px(20.0))
            .flex_col()
            .gap(px(10.0))
            .child(
                text("还没有环境")
                    .text_size(px(ui::font(18.0)))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ui::ink()),
            )
            .child(ui::hint(
                "环境保存前置 URL 和 token 等变量；每个接口的地址都拼在环境的前置 URL 后面。",
            ))
            .child(ui::primary_button("新建环境", move || {
                let new_id = ctx.state.with(|s| {
                    let id = s.ws.alloc_id();
                    let name = s.ws.unique_environment_name("新环境");
                    s.ws.environments.push(crate::model::Environment {
                        id,
                        name,
                        vars: vec![KvRow::new(
                            "baseUrl",
                            "https://api.example.com",
                            "接口根地址",
                        )],
                    });
                    s.ws.active_env = Some(id);
                    s.env_selected = Some(id);
                    s.touch();
                    id
                });
                ctx.dialog.set(Dialog::RenameEnv {
                    id: new_id,
                    back: false,
                });
                ctx.bump();
            }))
            .into_element();
    };
    let is_active = ctx.state.with(|s| s.ws.active_env == Some(env.id));
    let mut vars = view().flex_col().gap(px(5.0));
    for (index, row) in env.vars.iter().enumerate() {
        // The 前置 URL has its own field above; it is not an ordinary variable.
        if is_base_url_key(&row.key) {
            continue;
        }
        let key = row.key.clone();
        let value = row.value.clone();
        vars = vars.child(
            view()
                .h(px(34.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    input()
                        .w(px(200.0))
                        .h(px(30.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::ink())
                        .value(key)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(e) =
                                    s.ws.environments.iter_mut().find(|e| e.id == env.id)
                                {
                                    if let Some(r) = e.vars.get_mut(index) {
                                        r.key = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(
                    input()
                        .flex_1()
                        .h(px(30.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::ink())
                        .value(value)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(e) =
                                    s.ws.environments.iter_mut().find(|e| e.id == env.id)
                                {
                                    if let Some(r) = e.vars.get_mut(index) {
                                        r.value = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(ui::icon_button(icons::Close, "删除变量", move || {
                    ctx.state.with(|s| {
                        if let Some(e) = s.ws.environments.iter_mut().find(|e| e.id == env.id) {
                            if index < e.vars.len() {
                                e.vars.remove(index);
                                s.touch();
                            }
                        }
                    });
                    ctx.bump();
                })),
        );
    }
    view()
        .p(px(20.0))
        .flex_col()
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .on_context_menu(move |event: &ContextMenuEvent| {
                    ctx.env_menu.set(Some((
                        env.id,
                        event.page_position.x.0,
                        event.page_position.y.0,
                    )));
                    ctx.bump();
                })
                .child(
                    text(env.name.clone())
                        .text_size(px(ui::font(19.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink()),
                )
                .child(ui::icon_button(icons::Edit, "重命名环境", move || {
                    ctx.env_menu.set(None);
                    ctx.dialog.set(Dialog::RenameEnv {
                        id: env.id,
                        back: false,
                    });
                    ctx.bump();
                }))
                .child(if is_active {
                    ui::badge("当前环境", ui::tok("success"))
                } else {
                    ui::badge("未启用", ui::muted())
                })
                .child(view().flex_1())
                .child(ui::outline_button(
                    "全局变量与全局参数",
                    move || {
                        ctx.state.with(|s| {
                            s.env_tab = EnvTab::GlobalVars;
                            s.dialog = Dialog::Environments;
                        });
                        ctx.dialog.set(Dialog::Environments);
                        ctx.bump();
                    },
                ))
                .child(ui::outline_button("设为当前环境", move || {
                    ctx.state.with(|s| {
                        s.ws.active_env = Some(env.id);
                        s.touch();
                    });
                    ctx.toast("已切换当前环境", ToastKind::Success);
                    ctx.bump();
                })),
        )
        .child(
            // The only place the prefix can be changed. Every interface shows
            // it read-only and appends its own path.
            view()
                .p(px(12.0))
                .rounded(px(ui::round(8.0)))
                .bg(ui::tok("muted"))
                .border(px(1.0))
                .border_color(ui::line())
                .flex_col()
                .gap(px(7.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::icon(icons::Globe, 13.0, ui::primary()))
                        .child(
                            text("前置 URL")
                                .text_size(px(ui::font(12.5)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui::ink()),
                        )
                        .child(ui::badge("环境级", ui::primary()))
                        .child(view().flex_1())
                        .child(ui::hint("切换环境时所有接口一起更新")),
                )
                .child(
                    input()
                        .h(px(34.0))
                        .w_full()
                        .px(px(9.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::tok("input"))
                        .text_size(px(ui::font(12.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("https://api.example.com")
                        .placeholder_color(ui::muted().light)
                        .value(move || {
                            ctx.rev.get();
                            ctx.state.with(|s| {
                                s.ws.env(env.id)
                                    .map(|e| e.base_url().to_string())
                                    .unwrap_or_default()
                            })
                        })
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(e) =
                                    s.ws.environments.iter_mut().find(|e| e.id == env.id)
                                {
                                    e.set_base_url(text);
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(when(
                    move || {
                        ctx.rev.get();
                        ctx.state.with(|s| {
                            s.ws.env(env.id)
                                .and_then(|e| base_url_warning(e.base_url()))
                                .is_some()
                        })
                    },
                    move || {
                        vec![text(move || {
                            ctx.rev.get();
                            ctx.state
                                .with(|s| {
                                    s.ws.env(env.id)
                                        .and_then(|e| base_url_warning(e.base_url()))
                                        .unwrap_or_default()
                                })
                                .to_string()
                        })
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::tok("warning"))
                        .into_element()]
                    },
                ))
                .child(ui::hint(
                    "所有接口的地址都拼在它后面。这里改完立即生效，接口页只显示、不能修改它。",
                )),
        )
        .child(ui::caption("变量"))
        .child(vars)
        .child(
            view()
                .h(px(30.0))
                .px(px(4.0))
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(e) = s.ws.environments.iter_mut().find(|e| e.id == env.id) {
                            e.vars.push(KvRow::empty());
                            s.touch();
                        }
                    });
                    ctx.bump();
                })
                .child(ui::icon(icons::Plus, 12.0, ui::primary()))
                .child(
                    text("添加变量")
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::primary()),
                ),
        )
        .into_element()
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

/// Insert `{{name}}` at the end of the field the person picked, then close
/// the picker. The debugger resolves it against the current environment first
/// and the project's global variables second.
fn insert_variable(ctx: Ctx, pick: VarPick, key: &str) {
    let token = format!("{{{{{key}}}}}");
    ctx.state.with(|s| {
        if let Some(api) = s.ws.api_mut(pick.api) {
            if append_variable(api, pick.field, key) {
                s.touch();
            }
        }
    });
    ctx.var_pick.set(None);
    ctx.toast(format!("已插入 {token}"), ToastKind::Success);
    ctx.bump();
}

/// Append `{{key}}` to the field the picker was opened from. Kept apart from
/// the UI so interface and test-case fields share one, tested path.
fn append_variable(api: &mut ApiDef, field: VarField, key: &str) -> bool {
    let token = format!("{{{{{key}}}}}");
    let target = match field {
        VarField::Param(index) => api.params.get_mut(index).map(|r| &mut r.value),
        VarField::Header(index) => api.headers.get_mut(index).map(|r| &mut r.value),
        VarField::Cookie(index) => api.cookies.get_mut(index).map(|r| &mut r.value),
        VarField::Body => Some(&mut api.body),
        VarField::CaseUrl(case_id) => api
            .cases
            .iter_mut()
            .find(|case| case.id == case_id)
            .map(|case| &mut case.url),
        VarField::CaseParam(case_id, index) => api
            .cases
            .iter_mut()
            .find(|case| case.id == case_id)
            .and_then(|case| case.params.get_mut(index))
            .map(|row| &mut row.value),
        VarField::CaseHeader(case_id, index) => api
            .cases
            .iter_mut()
            .find(|case| case.id == case_id)
            .and_then(|case| case.headers.get_mut(index))
            .map(|row| &mut row.value),
        VarField::CaseCookie(case_id, index) => api
            .cases
            .iter_mut()
            .find(|case| case.id == case_id)
            .and_then(|case| case.cookies.get_mut(index))
            .map(|row| &mut row.value),
        VarField::CaseBodyRow(case_id, index) => api
            .cases
            .iter_mut()
            .find(|case| case.id == case_id)
            .and_then(|case| case.body_rows.get_mut(index))
            .map(|row| &mut row.value),
        VarField::CaseBody(case_id) => api
            .cases
            .iter_mut()
            .find(|case| case.id == case_id)
            .map(|case| &mut case.body),
    };
    match target {
        Some(text) => {
            text.push_str(&token);
            true
        }
        None => false,
    }
}

/// The 读取变量 picker behind the {{ }} button. It lists the current
/// environment and the project's global variables, with their live values.
fn var_picker(ctx: Ctx) -> AnyElement {
    let Some(pick) = ctx.var_pick.get() else {
        return view().into_element();
    };
    let (env_name, env_rows, global_rows) = ctx.state.with(|s| {
        (
            s.ws.active_environment()
                .map(|e| e.name.clone())
                .unwrap_or_else(|| "未选择环境".to_string()),
            s.ws.active_environment()
                .map(|e| e.vars.clone())
                .unwrap_or_default(),
            s.ws.global_vars.clone(),
        )
    });
    let mut env_list = view().flex_col().gap(px(2.0));
    for row in env_rows
        .iter()
        .filter(|r| r.enabled && !r.key.trim().is_empty())
    {
        let key = row.key.clone();
        let value = row.value.clone();
        env_list = env_list.child(
            view()
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(ui::round(5.0)))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || insert_variable(ctx, pick, &key))
                .child(
                    text(format!("{{{{{}}}}}", row.key))
                        .w(px(190.0))
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::primary()),
                )
                .child(
                    text(value)
                        .flex_1()
                        .number_of_lines(1)
                        .text_size(px(ui::font(11.0)))
                        .font_family(ui::mono())
                        .text_color(ui::muted()),
                ),
        );
    }
    if env_rows
        .iter()
        .all(|r| !r.enabled || r.key.trim().is_empty())
    {
        env_list = env_list.child(
            view()
                .px(px(8.0))
                .py(px(4.0))
                .child(ui::hint("当前环境还没有变量")),
        );
    }
    let mut global_list = view().flex_col().gap(px(2.0));
    for row in global_rows
        .iter()
        .filter(|r| r.enabled && !r.key.trim().is_empty())
    {
        let key = row.key.clone();
        let value = row.value.clone();
        global_list = global_list.child(
            view()
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(ui::round(5.0)))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || insert_variable(ctx, pick, &key))
                .child(
                    text(format!("{{{{{}}}}}", row.key))
                        .w(px(190.0))
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::primary()),
                )
                .child(
                    text(value)
                        .flex_1()
                        .number_of_lines(1)
                        .text_size(px(ui::font(11.0)))
                        .font_family(ui::mono())
                        .text_color(ui::muted()),
                ),
        );
    }
    if global_rows
        .iter()
        .all(|r| !r.enabled || r.key.trim().is_empty())
    {
        global_list = global_list.child(
            view()
                .px(px(8.0))
                .py(px(4.0))
                .child(ui::hint("还没有全局变量")),
        );
    }
    let card = overlay_card(480.0);
    card.child(
        view()
            .flex_col()
            .gap(px(8.0))
            .child(dialog_title_with(
                "读取变量",
                "点击变量插入当前输入框，调试时按当前环境解析",
                ui::icon_button(icons::Close, "关闭", move || {
                    ctx.var_pick.set(None);
                    ctx.bump();
                })
                .into_element(),
            ))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::badge(env_name, ui::primary()))
                    .child(ui::hint("环境变量优先，其次是全局变量")),
            )
            .child(ui::caption("环境变量"))
            .child(scroll().max_h(px(180.0)).child(env_list))
            .child(ui::caption("全局变量"))
            .child(scroll().max_h(px(180.0)).child(global_list))
            .child(view().flex_row().justify_end().child(ui::outline_button(
                "取消",
                move || {
                    ctx.var_pick.set(None);
                    ctx.bump();
                },
            ))),
    )
    .into_element()
}

/// The variable hint lives inside the field's right edge and only shows while
/// the field is hovered, like the original's reference icon. It is absolutely
/// positioned over the input so no separate button column is needed.
fn var_icon(ctx: Ctx, api: Id, field: VarField, top: f32) -> AnyElement {
    button()
        .absolute()
        .right(px(3.0))
        .top(px(top))
        .z_index(2)
        .w(px(22.0))
        .h(px(22.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(ui::round(4.0)))
        .opacity(0.0)
        .group_hover(|s| s.opacity(1.0))
        .hover(|s| s.bg(ui::tok("muted")))
        .active(|s| s.opacity(0.6))
        .accessibility_label("读取变量")
        .on_press(move || {
            ctx.var_pick.set(Some(VarPick { api, field }));
            ctx.bump();
        })
        .child(ui::icon(icons::Braces, 13.0, ui::muted()))
        .into_element()
}

/// Wrap one value field so `var_icon` can sit at its right edge. `grow` makes
/// the wrapper take the remaining width in a table row; the body editor uses
/// the full column width instead.
fn var_field(
    ctx: Ctx,
    api: Id,
    field: VarField,
    top: f32,
    grow: bool,
    input: impl IntoElement,
) -> AnyElement {
    let wrapper = view().relative().flex_row().items_center().group();
    let wrapper = if grow {
        wrapper.flex_1()
    } else {
        wrapper.w_full()
    };
    wrapper
        .child(input)
        .child(var_icon(ctx, api, field, top))
        .into_element()
}

fn dialog_host(ctx: Ctx) -> impl IntoElement {
    dynamic(move || {
        ctx.rev.get();
        let mut overlays: Vec<AnyElement> = Vec::new();
        if ctx.var_pick.get().is_some() {
            overlays.push(var_picker(ctx));
        }
        overlays.extend(match ctx.dialog.get() {
            Dialog::None => Vec::new(),
            Dialog::Import => vec![import_dialog(ctx)],
            Dialog::Environments => vec![env_dialog(ctx)],
            Dialog::RenameEnv { id, back } => vec![rename_env_dialog(ctx, id, back)],
            Dialog::DeleteEnv { id, back } => vec![delete_env_dialog(ctx, id, back)],
            Dialog::NewApi(folder) => vec![new_api_dialog(ctx, folder)],
            Dialog::NewFolder { module, parent } => {
                vec![new_folder_dialog(ctx, module, parent)]
            }
            Dialog::NewModule => vec![new_module_dialog(ctx)],
            Dialog::NewTeam => vec![new_team_dialog(ctx)],
            Dialog::NewProject(team) => vec![new_project_dialog(ctx, team)],
            Dialog::EditProject(id) => vec![edit_project_dialog(ctx, id)],
            Dialog::DeleteProject(id) => vec![confirm_dialog(
                ctx,
                "删除项目",
                "项目里的模块、接口、数据模型和测试场景都会一起删除，此操作无法恢复。",
                "删除项目",
                move || {
                    ctx.state.with(|s| {
                        let was_active = s.ws.active_project == id;
                        let fallback = s.ws.projects.iter().find(|p| p.id != id).map(|p| p.id);
                        s.ws.projects.retain(|p| p.id != id);
                        if was_active {
                            match fallback {
                                Some(next) => {
                                    s.activate_project(next);
                                }
                                None => {
                                    let team = s.ws.teams.first().map(|t| t.id).unwrap_or(0);
                                    let (project, _) =
                                        s.ws.create_project(team, "新项目", "开始定义接口。");
                                    s.activate_project(project);
                                }
                            }
                        }
                        s.dialog = Dialog::None;
                        s.touch();
                    });
                    let active = ctx.state.with(|s| s.active);
                    ctx.active.set(active);
                    ctx.dialog.set(Dialog::None);
                    ctx.toast("项目已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::EditTeam(id) => vec![edit_team_dialog(ctx, id)],
            Dialog::DeleteTeam(id) => vec![confirm_dialog(
                ctx,
                "删除团队",
                "团队下的所有项目、接口和测试数据都会一起删除，此操作无法恢复。",
                "删除团队",
                move || {
                    ctx.state.with(|s| {
                        let active = s.ws.active_project;
                        let removing_active =
                            s.ws.projects.iter().any(|p| p.id == active && p.team == id);
                        s.ws.projects.retain(|p| p.team != id);
                        s.ws.teams.retain(|t| t.id != id);
                        if s.ws.teams.is_empty() {
                            let team = s.ws.create_team("我的团队", "");
                            s.ws.active_team = team;
                            s.browse_team = team;
                        }
                        if removing_active || s.ws.projects.is_empty() {
                            let fallback = s.ws.projects.first().map(|p| p.id);
                            match fallback {
                                Some(next) => {
                                    s.activate_project(next);
                                }
                                None => {
                                    let team = s.ws.teams.first().map(|t| t.id).unwrap_or(0);
                                    let (project, _) =
                                        s.ws.create_project(team, "新项目", "开始定义接口。");
                                    s.activate_project(project);
                                }
                            }
                        }
                        if !s.ws.teams.iter().any(|t| t.id == s.browse_team) {
                            s.browse_team =
                                s.ws.teams.first().map(|t| t.id).unwrap_or(s.ws.active_team);
                        }
                        s.dialog = Dialog::None;
                        s.touch();
                    });
                    let active = ctx.state.with(|s| s.active);
                    ctx.active.set(active);
                    ctx.dialog.set(Dialog::None);
                    ctx.toast("团队已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::NewModel(module) => vec![new_model_dialog(ctx, module)],
            Dialog::NewComponent(module) => vec![new_component_dialog(ctx, module)],
            Dialog::DeleteModel(id) => vec![confirm_dialog(
                ctx,
                "删除数据模型",
                "引用这个模型的接口不会删除，但会失去模型结构。",
                "删除模型",
                move || {
                    ctx.state.with(|s| {
                        s.ws.data_models.retain(|m| m.id != id);
                        s.tabs.retain(|t| *t != TabId::DataModel(id));
                        if s.active == TabId::DataModel(id) {
                            s.active = s.tabs.first().copied().unwrap_or(TabId::Welcome);
                        }
                        s.touch();
                    });
                    let active = ctx.state.with(|s| s.active);
                    ctx.active.set(active);
                    ctx.dialog.set(Dialog::None);
                    ctx.toast("数据模型已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::DeleteComponent(id) => vec![confirm_dialog(
                ctx,
                "删除组件",
                "引用这个组件的接口不会删除，但需要重新选择组件。",
                "删除组件",
                move || {
                    ctx.state.with(|s| {
                        s.ws.components.retain(|c| c.id != id);
                        s.tabs.retain(|t| *t != TabId::Component(id));
                        if s.active == TabId::Component(id) {
                            s.active = s.tabs.first().copied().unwrap_or(TabId::Welcome);
                        }
                        s.touch();
                    });
                    let active = ctx.state.with(|s| s.active);
                    ctx.active.set(active);
                    ctx.dialog.set(Dialog::None);
                    ctx.toast("组件已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::RenameModule(id) => vec![rename_module_dialog(ctx, id)],
            Dialog::DeleteModule(id) => vec![confirm_dialog(
                ctx,
                "删除模块",
                "模块里的所有目录和接口都会一起删除，此操作无法恢复。",
                "删除模块",
                move || {
                    ctx.state.with(|s| {
                        let folder_ids: Vec<Id> =
                            s.ws.folders
                                .iter()
                                .filter(|f| f.module == id)
                                .map(|f| f.id)
                                .collect();
                        let api_ids: Vec<Id> =
                            s.ws.apis
                                .iter()
                                .filter(|a| folder_ids.contains(&a.folder))
                                .map(|a| a.id)
                                .collect();
                        s.ws.apis.retain(|a| !folder_ids.contains(&a.folder));
                        s.ws.folders.retain(|f| f.module != id);
                        s.ws.modules.retain(|m| m.id != id);
                        s.tabs
                            .retain(|t| !matches!(t, TabId::Api(i) if api_ids.contains(i)));
                        if matches!(s.active, TabId::Api(i) if api_ids.contains(&i)) {
                            s.active = s.tabs.first().copied().unwrap_or(TabId::Project);
                        }
                        s.touch();
                    });
                    let active = ctx.state.with(|s| s.active);
                    ctx.active.set(active);
                    ctx.dialog.set(Dialog::None);
                    ctx.toast("模块已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::RenameFolder(id) => vec![rename_folder_dialog(ctx, id)],
            Dialog::RenameApi(id) => vec![rename_api_dialog(ctx, id)],
            Dialog::MoveApi(id) => vec![move_api_dialog(ctx, id)],
            Dialog::DeleteApi(id) => vec![confirm_dialog(
                ctx,
                "删除接口",
                "删除后无法恢复，相关的请求历史会保留。",
                "删除",
                move || {
                    ctx.state.with(|s| {
                        s.ws.apis.retain(|a| a.id != id);
                        s.tabs.retain(|t| *t != TabId::Api(id));
                        if s.active == TabId::Api(id) {
                            s.active = s.tabs.first().copied().unwrap_or(TabId::Project);
                        }
                        s.touch();
                    });
                    let active = ctx.state.with(|s| s.active);
                    ctx.active.set(active);
                    ctx.dialog.set(Dialog::None);
                    ctx.toast("接口已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::DeleteFolder(id) => vec![confirm_dialog(
                ctx,
                "删除目录",
                "目录里的子目录和接口会一起删除，此操作无法恢复。",
                "删除目录",
                move || {
                    ctx.state.with(|s| {
                        let folder_ids = s.ws.folder_and_descendants(id);
                        let ids: Vec<Id> =
                            s.ws.apis
                                .iter()
                                .filter(|a| folder_ids.contains(&a.folder))
                                .map(|a| a.id)
                                .collect();
                        s.ws.apis.retain(|a| !folder_ids.contains(&a.folder));
                        s.ws.folders.retain(|f| !folder_ids.contains(&f.id));
                        s.tabs
                            .retain(|t| !matches!(t, TabId::Api(i) if ids.contains(i)));
                        if matches!(s.active, TabId::Api(i) if ids.contains(&i)) {
                            s.active = s.tabs.first().copied().unwrap_or(TabId::Project);
                        }
                        s.touch();
                    });
                    let active = ctx.state.with(|s| s.active);
                    ctx.active.set(active);
                    ctx.dialog.set(Dialog::None);
                    ctx.toast("目录已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::DeleteSuite(id) => vec![confirm_dialog(
                ctx,
                "删除测试场景",
                "场景和它的运行报告会一起删除。",
                "删除",
                move || {
                    ctx.state.with(|s| {
                        s.ws.suites.retain(|x| x.id != id);
                        s.ws.runs.retain(|r| r.suite_id != id);
                        s.tabs.retain(|t| *t != TabId::Suite(id));
                        s.touch();
                    });
                    ctx.dialog.set(Dialog::None);
                    ctx.toast("测试场景已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::NewSuite => vec![new_suite_dialog(ctx)],
            Dialog::Code(id) => vec![code_dialog(ctx, id)],
            Dialog::ResponseExample {
                api,
                response,
                example,
            } => vec![response_example_dialog(ctx, api, response, example)],
            Dialog::DeleteExample {
                api,
                response,
                example,
            } => vec![confirm_dialog(
                ctx,
                "删除示例",
                "确定删除这组示例？删除后无法恢复。",
                "删除",
                move || {
                    ctx.state.with(|s| {
                        if let Some(a) = s.ws.api_mut(api) {
                            if let Some(r) = a.responses.get_mut(response) {
                                if example < r.examples.len() {
                                    r.examples.remove(example);
                                    r.selected_example =
                                        r.selected_example.min(r.examples.len().saturating_sub(1));
                                }
                            }
                        }
                        s.touch();
                    });
                    ctx.example_draft.set(None);
                    ctx.dialog.set(Dialog::None);
                    ctx.state.with(|s| s.dialog = Dialog::None);
                    ctx.save();
                    ctx.toast("示例已删除", ToastKind::Info);
                    ctx.bump();
                },
            )],
            Dialog::Settings => vec![settings_dialog(ctx)],
            Dialog::About => vec![about_dialog(ctx)],
        });
        // 通用 and 关于 are popups *above* 设置, so they form a second layer
        // rather than replacing the window. Their close button only clears
        // this layer.
        if ctx.dialog.get() == Dialog::Settings {
            let prefs = ctx.theme_prefs.get();
            match ctx.settings_popup.get() {
                Some(SettingsTab::General) => overlays.push(general_settings(ctx, &prefs)),
                Some(SettingsTab::About) => overlays.push(about_settings(ctx)),
                _ => {}
            }
        }
        // A dialog is drawn in its own overlay layer, so the environment
        // menu has to join that layer to appear above the dialog card.
        if ctx.dialog.get() != Dialog::None {
            if let Some((id, x, y)) = ctx.env_menu.get() {
                overlays.push(env_menu_scrim(ctx));
                overlays.push(env_context_menu(ctx, id, x, y));
            }
        }
        overlays
    })
}

/// A dialog card: the caller fills it, and `into_element` puts it over a
/// dimmed backdrop. Filling the card (not the backdrop) is what gives the
/// dialog its background and shadow.
struct DialogCard {
    width: f32,
    content: View,
}

impl DialogCard {
    fn child(mut self, child: impl IntoElement) -> Self {
        self.content = self.content.child(child);
        self
    }

    fn into_element(self) -> AnyElement {
        // A fixed width (not a percentage) keeps the card on screen when a
        // long path or a row of buttons would otherwise widen it past the
        // window on a phone.
        let available = (window().width.0 - 48.0).max(280.0);
        let dialog_width = available.min(self.width).max(280.0);
        let card = self
            .content
            .w(px(dialog_width))
            .min_w(px(0.0))
            .max_w(px(self.width))
            .p(px(18.0))
            .rounded(px(ui::round(12.0)))
            .bg(ui::card())
            .border(px(1.0))
            .border_color(ui::line())
            .shadow_lg();
        overlay()
            .absolute()
            .inset(px(0.0))
            .w_full()
            .h_full()
            .bg(rgba(0x0F172A80))
            .child(
                view()
                    .absolute()
                    .inset(px(0.0))
                    .w_full()
                    .h_full()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .p(px(24.0))
                    .child(card),
            )
            .into_element()
    }
}

fn overlay_card(width: f32) -> DialogCard {
    DialogCard {
        width,
        content: view().flex_col(),
    }
}

fn settings_dialog(ctx: Ctx) -> AnyElement {
    let prefs = ctx.theme_prefs.get();
    let narrow = window().width.0 < 760.0;
    let pane_height = (window().height.0 - 88.0).clamp(360.0, 748.0);
    // 通用 and 关于 are separate popups layered above this window, not panes
    // inside it. Keeping the base window on 外观 means closing either popup
    // reveals 设置 again, so the person can carry on switching themes.
    let body = appearance_settings(ctx, &prefs);
    let pane = if narrow {
        view()
            .flex_col()
            .gap(px(10.0))
            .h(px(pane_height))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(settings_nav_item(ctx, SettingsTab::Appearance, "外观"))
                    .child(settings_nav_item(ctx, SettingsTab::General, "通用"))
                    .child(settings_nav_item(ctx, SettingsTab::About, "关于")),
            )
            .child(body)
    } else {
        view()
            .flex_row()
            .gap(px(18.0))
            .h(px(566.0))
            .child(
                view()
                    .w(px(178.0))
                    .h_full()
                    .flex_col()
                    .gap(px(2.0))
                    .p(px(8.0))
                    .rounded(px(ui::round(10.0)))
                    .bg(ui::tok("muted"))
                    .child(
                        text("设置")
                            .px(px(8.0))
                            .py(px(6.0))
                            .text_size(px(ui::font(14.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ui::ink()),
                    )
                    .child(settings_nav_caption("偏好设置"))
                    .child(settings_nav_item(ctx, SettingsTab::Appearance, "外观"))
                    .child(settings_nav_item(ctx, SettingsTab::General, "通用"))
                    .child(settings_nav_caption("应用"))
                    .child(settings_nav_item(ctx, SettingsTab::About, "关于 RustAPI"))
                    .child(view().flex_1())
                    .child(
                        text(format!("RustAPI Studio {}", crate::update::VERSION))
                            .px(px(8.0))
                            .text_size(px(ui::font(10.5)))
                            .text_color(ui::muted()),
                    ),
            )
            .child(body)
    };
    overlay_card(900.0).child(pane).into_element()
}

fn settings_nav_caption(label: &'static str) -> View {
    view().px(px(8.0)).py(px(7.0)).child(
        text(label)
            .text_size(px(ui::font(10.5)))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ui::muted()),
    )
}

fn settings_nav_item(ctx: Ctx, tab: SettingsTab, label: &'static str) -> View {
    let selected = if tab == SettingsTab::Appearance {
        ctx.settings_popup.get().is_none()
    } else {
        ctx.settings_popup.get() == Some(tab)
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(9.0))
        .py(px(7.0))
        .rounded(px(ui::round(7.0)))
        .bg(if selected {
            ui::primary().opacity(0.12)
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|s| s.bg(ui::primary().opacity(0.08)))
        .active(|s| s.opacity(0.7))
        .on_press(move || {
            // 外观 is the window itself; the other two are popups that
            // close back to this window.
            if tab == SettingsTab::Appearance {
                ctx.settings_popup.set(None);
            } else {
                ctx.settings_popup.set(Some(tab));
            }
            ctx.bump();
        })
        .child(
            text(label)
                .text_size(px(ui::font(12.0)))
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if selected { ui::primary() } else { ui::ink() }),
        )
}

fn appearance_settings(ctx: Ctx, prefs: &ThemePrefs) -> AnyElement {
    let workspace = workspace_path()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "尚未选择工作区".to_string());
    let workspace_tail = if workspace.chars().count() > 64 {
        let skip = workspace.chars().count() - 60;
        format!("…{}", workspace.chars().skip(skip).collect::<String>())
    } else {
        workspace.clone()
    };
    let body = view()
        .w_full()
        .min_w(px(0.0))
        .flex_col()
        .gap(px(16.0))
        .child(dialog_title("外观", "背景、主色、字体大小与界面风格", ctx))
        .child(settings_block(
            "背景",
            "跟随系统时，电脑切换浅色或深色会立即生效",
            view().flex_row().flex_wrap().gap(px(10.0)).children(vec![
                appearance_card(
                    ctx,
                    "system",
                    icons::Monitor,
                    "跟随系统",
                    "与电脑外观保持一致",
                ),
                appearance_card(ctx, "light", icons::Sun, "浅色", "始终使用亮色背景"),
                appearance_card(ctx, "dark", icons::Moon, "深色", "始终使用暗色背景"),
            ]),
        ))
        .child(settings_block(
            "主色",
            "按钮、链接与高亮文字会使用这里的颜色",
            view().flex_row().flex_wrap().gap(px(12.0)).children(
                theme::ACCENTS
                    .iter()
                    .map(|accent| accent_swatch(ctx, prefs, accent)),
            ),
        ))
        .child(settings_block(
            "字体大小",
            "调整整个界面文字的大小",
            view()
                .flex_col()
                .gap(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .children(
                            theme::FONT_SCALES
                                .iter()
                                .map(|scale| font_scale_choice(ctx, prefs, *scale)),
                        ),
                )
                .child(
                    text("预览：接口调试、自动化测试与本地 Mock")
                        .text_size(px(ui::font(13.0)))
                        .text_color(ui::ink()),
                ),
        ))
        .child(settings_block(
            "界面风格",
            "圆角与描边的整体手感",
            view().flex_row().flex_wrap().gap(px(10.0)).children(
                theme::STYLES
                    .iter()
                    .map(|style| style_choice(ctx, prefs, style)),
            ),
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(format!("工作区：{workspace_tail}"))
                        .flex_1()
                        .text_size(px(ui::font(10.5)))
                        .text_color(ui::muted()),
                )
                .child(ui::outline_button("恢复默认", move || {
                    ctx.set_theme(ThemePrefs::default());
                    ctx.toast("外观已恢复默认", ToastKind::Success);
                }))
                .child(ui::primary_button("完成", move || {
                    ctx.dialog.set(Dialog::None);
                    ctx.bump();
                })),
        );
    scroll().flex_1().min_w(px(0.0)).child(body).into_element()
}

fn settings_block(title: &'static str, detail: &'static str, content: View) -> View {
    view()
        .flex_col()
        .gap(px(7.0))
        .child(
            text(title)
                .text_size(px(ui::font(12.5)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::ink()),
        )
        .child(
            text(detail)
                .text_size(px(ui::font(10.5)))
                .text_color(ui::muted()),
        )
        .child(content)
}

fn appearance_card(
    ctx: Ctx,
    mode: &'static str,
    icon: nsh_icon::Icon,
    name: &'static str,
    detail: &'static str,
) -> View {
    let selected = ctx.theme_prefs.get().mode == mode;
    view()
        .flex_1()
        .min_w(px(140.0))
        .p(px(11.0))
        .rounded(px(ui::round(9.0)))
        .bg(if selected {
            ui::primary().opacity(0.08)
        } else {
            ui::card()
        })
        .border(px(if selected { 2.0 } else { 1.0 }))
        .border_color(if selected { ui::primary() } else { ui::line() })
        .hover(|s| s.border_color(ui::primary().opacity(0.6)))
        .active(|s| s.opacity(0.75))
        .on_press(move || {
            let mut prefs = ctx.theme_prefs.get();
            prefs.mode = mode.to_string();
            ctx.set_theme(prefs);
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::icon(
                    icon,
                    16.0,
                    if selected { ui::primary() } else { ui::muted() },
                ))
                .child(
                    view()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            text(name)
                                .text_size(px(ui::font(12.0)))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(ui::ink()),
                        )
                        .child(
                            text(detail)
                                .text_size(px(ui::font(10.0)))
                                .text_color(ui::muted()),
                        ),
                ),
        )
}

fn accent_swatch(ctx: Ctx, prefs: &ThemePrefs, accent: &'static theme::Accent) -> View {
    let selected = prefs.accent == accent.id;
    let color = AdaptiveColor::rgb(accent.light, accent.dark);
    let on_color = AdaptiveColor::new(color.light.readable_text(), color.dark.readable_text());
    view()
        .flex_1()
        .min_w(px(54.0))
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .on_press(move || {
            let mut prefs = ctx.theme_prefs.get();
            prefs.accent = accent.id.to_string();
            ctx.set_theme(prefs);
        })
        .child(
            view()
                .w(px(27.0))
                .h(px(27.0))
                .items_center()
                .justify_center()
                .rounded(px(14.0))
                .bg(color)
                .border(px(if selected { 2.0 } else { 1.0 }))
                .border_color(if selected { ui::ink() } else { ui::line() })
                .child(if selected {
                    ui::icon(icons::Check, 13.0, on_color).into_element()
                } else {
                    view().into_element()
                }),
        )
        .child(
            text(accent.name)
                .text_size(px(ui::font(10.0)))
                .text_color(if selected { ui::ink() } else { ui::muted() }),
        )
}

fn font_scale_choice(ctx: Ctx, prefs: &ThemePrefs, scale: f32) -> nsh_base::ButtonElement {
    let selected = (prefs.font_scale - scale).abs() < 0.001;
    nsh_base::button()
        .px(px(11.0))
        .py(px(5.0))
        .rounded(px(ui::round(6.0)))
        .bg(if selected {
            ui::primary()
        } else {
            ui::tok("card")
        })
        .border(px(1.0))
        .border_color(if selected { ui::primary() } else { ui::line() })
        .hover(|s| s.bg(ui::primary().opacity(0.12)))
        .active(|s| s.opacity(0.7))
        .on_press(move || {
            let mut prefs = ctx.theme_prefs.get();
            prefs.font_scale = scale;
            ctx.set_theme(prefs);
        })
        .child(
            text(format!("{}%", (scale * 100.0).round() as i32))
                .text_size(px(ui::font(11.0)))
                .text_color(if selected {
                    ui::tok("primary-foreground")
                } else {
                    ui::ink()
                }),
        )
}

fn style_choice(ctx: Ctx, prefs: &ThemePrefs, style: &'static theme::Style) -> View {
    let selected = prefs.style == style.id;
    view()
        .flex_1()
        .min_w(px(130.0))
        .p(px(10.0))
        .rounded(px(ui::round(9.0)))
        .bg(if selected {
            ui::primary().opacity(0.08)
        } else {
            ui::card()
        })
        .border(px(if selected { 2.0 } else { 1.0 }))
        .border_color(if selected { ui::primary() } else { ui::line() })
        .hover(|s| s.border_color(ui::primary().opacity(0.6)))
        .active(|s| s.opacity(0.75))
        .on_press(move || {
            let mut prefs = ctx.theme_prefs.get();
            prefs.style = style.id.to_string();
            ctx.set_theme(prefs);
        })
        .child(
            view()
                .flex_col()
                .gap(px(2.0))
                .child(
                    text(style.name)
                        .text_size(px(ui::font(12.0)))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(ui::ink()),
                )
                .child(
                    text(style.detail)
                        .text_size(px(ui::font(10.0)))
                        .text_color(ui::muted()),
                ),
        )
}

fn general_settings(ctx: Ctx, prefs: &ThemePrefs) -> AnyElement {
    let workspace = workspace_path()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "尚未选择工作区".to_string());
    let env_name = ctx
        .state
        .with(|s| s.ws.active_environment().map(|e| e.name.clone()))
        .unwrap_or_else(|| "未选择".to_string());
    let api_count = ctx.state.with(|s| s.ws.apis.len());
    let accent = theme::accent(&prefs.accent);
    overlay_card(640.0)
        .child(
            view()
                .flex_col()
                .gap(px(12.0))
                .child(dialog_title_with(
                    "通用",
                    "当前外观、请求与本地数据",
                    settings_popup_close(ctx, "关闭通用"),
                ))
                .child(settings_section(
                    "外观",
                    vec![
                        settings_line("背景", prefs.mode_label(), None),
                        settings_line("主色", format!("{}（{}）", accent.name, accent.id), None),
                        settings_line("界面风格", theme::style(&prefs.style).name, None),
                        settings_line(
                            "字体大小",
                            format!("{}%", (prefs.font_scale * 100.0).round() as i32),
                            None,
                        ),
                    ],
                ))
                .child(settings_section(
                    "请求",
                    vec![
                        settings_line("自动保存", "修改后 5 秒写入本地", Some("已开启")),
                        settings_line("当前环境", env_name, None),
                        settings_line("接口数量", format!("{api_count} 个接口"), None),
                    ],
                ))
                .child(settings_section(
                    "数据",
                    vec![
                        settings_line("工作区文件", workspace, None),
                        settings_line("备份", "导出 OpenAPI 到剪贴板", None),
                    ],
                ))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(view().flex_1())
                        .child(ui::outline_button("导出 OpenAPI", move || {
                            let value = ctx.state.with(|s| crate::exporter::to_openapi(&s.ws));
                            if let Ok(text) = serde_json::to_string_pretty(&value) {
                                let _ = set_clipboard(text);
                                ctx.toast("OpenAPI 文档已复制", ToastKind::Success);
                            }
                        }))
                        .child(
                            ui::primary_button("完成", move || {
                                // 完成 closes this popup only; 设置 stays open
                                // underneath so the person can keep browsing.
                                ctx.settings_popup.set(None);
                                ctx.bump();
                            })
                            .accessibility_label("完成通用设置"),
                        ),
                ),
        )
        .into_element()
}

fn about_settings(ctx: Ctx) -> AnyElement {
    let update = ctx.update_view.get();
    let version = crate::update::VERSION;
    let phase = update.phase;
    // The card is at most 640 wide and pads 18 px on each side; the status
    // panel adds another 10, so the progress bar is measured from that.
    let card_w = (window().width.0 - 48.0).max(280.0).min(640.0);
    let bar_w = (card_w - 56.0).max(160.0);

    let mut content = view()
        .flex_col()
        .gap(px(12.0))
        .child(dialog_title_with(
            "关于",
            "RustAPI Studio",
            settings_popup_close(ctx, "关闭关于"),
        ))
        .child(
            view()
                .flex_col()
                .gap(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text("RustAPI Studio")
                                .text_size(px(ui::font(20.0)))
                                .font_weight(FontWeight::BOLD)
                                .text_color(ui::ink()),
                        )
                        .child(ui::badge(format!("v{version}"), ui::primary()))
                        .child(view().flex_1())
                        .child(update_check_button(ctx, phase)),
                )
                .child(ui::hint(
                    "用 Native Shell 与 Rust 构建的本地优先 API 工作台：接口文档、编辑、调试、自动化测试、Mock、WebSocket 与导入导出都保存在这台电脑上。",
                )),
        );

    if let Some(panel) = update_panel(ctx, &update, bar_w) {
        content = content.child(panel);
    }

    content = content
        .child(ui::divider())
        .child(
            view()
                .flex_col()
                .gap(px(6.0))
                .child(settings_line("界面框架", "Native Shell (NSH) + Rust", None))
                .child(settings_line("主题", "浅色 / 深色 / 跟随系统", None))
                .child(settings_line("数据", "只保存在本机，不上传云端", None))
                .child(settings_line(
                    "更新来源",
                    format!("GitHub · {}", crate::update::repo()),
                    None,
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(view().flex_1())
                .child(
                    ui::primary_button("完成", move || {
                        // Like the X, 完成 only dismisses this popup and
                        // returns to 设置.
                        ctx.settings_popup.set(None);
                        ctx.bump();
                    })
                    .accessibility_label("完成关于设置"),
                ),
        );
    overlay_card(640.0).child(content).into_element()
}

/// The 检查更新 button beside the version. It is the original's primary
/// "检查更新" action (`app.setting.menu.version.checkUpdate`), with its
/// disabled "检查更新中" state while a request is in flight.
fn update_check_button(ctx: Ctx, phase: crate::update::Phase) -> AnyElement {
    // The original's one button doubles as the state indicator, with a
    // 124 px minimum width so its label changes do not move the layout.
    let (label, busy) = match phase {
        crate::update::Phase::Checking => ("检查更新中…", true),
        crate::update::Phase::Downloading => ("下载中…", true),
        _ => ("检查更新", false),
    };
    ui::outline_button_icon(icons::Refresh, label, move || start_update_check(ctx))
        .min_w(px(124.0))
        .disabled(busy)
        .into_element()
}

/// The expanding area under the version row. It is absent until a check
/// starts, so the About page looks unchanged on first open.
fn update_panel(ctx: Ctx, state: &crate::update::UpdateView, bar_w: f32) -> Option<AnyElement> {
    let phase = state.phase;
    if phase == crate::update::Phase::Idle {
        return None;
    }
    let mut panel = view()
        .flex_col()
        .gap(px(7.0))
        .p(px(10.0))
        .rounded(px(ui::round(8.0)))
        .bg(ui::tok("muted"))
        .border(px(1.0))
        .border_color(ui::line());
    match phase {
        crate::update::Phase::Idle => {}
        crate::update::Phase::Checking => {
            panel = panel.child(update_status_row(
                icons::Refresh,
                ui::muted(),
                "正在检查更新…".to_string(),
            ));
        }
        crate::update::Phase::UpToDate => {
            panel = panel.child(update_status_row(
                icons::Check,
                ui::tok("success"),
                format!(
                    "您现在使用的版本为最新版本（{}），无需更新",
                    crate::update::VERSION
                ),
            ));
            if !state.checked_at.is_empty() {
                panel = panel.child(ui::hint(format!("上次检查 {}", state.checked_at)));
            }
        }
        crate::update::Phase::Available => {
            panel = panel.child(update_status_row(
                icons::Sparkles,
                ui::tok("warning"),
                format!("发现新版本 v{}", state.latest),
            ));
            if !state.notes.trim().is_empty() {
                let mut notes = view().w_full().flex_col().gap(px(1.0));
                for line in state.notes.lines().take(80) {
                    notes = notes.child(
                        text(line.to_string())
                            .text_size(px(ui::font(11.0)))
                            .text_color(ui::muted()),
                    );
                }
                panel = panel.child(scroll().max_h(px(108.0)).w_full().child(notes));
            }
            let mut actions = view()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(px(6.0))
                .child(ui::hint(if state.asset_size > 0 {
                    format!(
                        "适用于当前系统的安装包 · {}",
                        crate::http::human_size(state.asset_size)
                    )
                } else {
                    "这个版本没有适用于当前系统的安装包".to_string()
                }))
                .child(view().flex_1());
            if !state.html_url.trim().is_empty() {
                let url = state.html_url.clone();
                actions = actions.child(ui::outline_button("查看更新日志", move || {
                    open_update_page(ctx, url.clone())
                }));
            }
            if !state.asset_url.trim().is_empty() {
                actions = actions.child(ui::primary_button("去下载", move || {
                    start_update_download(ctx)
                }));
            }
            panel = panel.child(actions);
        }
        crate::update::Phase::Downloading => {
            let percent = state.percent();
            panel = panel.child(update_status_row(
                icons::Download,
                ui::primary(),
                format!("正在下载 {}（{percent}%）", state.asset_name),
            ));
            let fill = (bar_w * state.fraction()).max(0.0);
            panel = panel.child(
                view()
                    .w(px(bar_w))
                    .h(px(8.0))
                    .rounded(px(4.0))
                    .bg(ui::card())
                    .child(
                        view()
                            .w(px(fill))
                            .h(px(8.0))
                            .rounded(px(4.0))
                            .bg(ui::primary()),
                    ),
            );
            let total = if state.total > 0 {
                state.total
            } else {
                state.asset_size
            };
            let speed = if state.speed > 0 {
                format!(" · {}/s", crate::http::human_size(state.speed))
            } else {
                String::new()
            };
            panel = panel.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        ui::hint(format!(
                            "{} / {}{speed}",
                            crate::http::human_size(state.received),
                            crate::http::human_size(total)
                        ))
                        .flex_1(),
                    )
                    .child(ui::outline_button("取消", move || {
                        cancel_update_download(ctx)
                    })),
            );
        }
        crate::update::Phase::Downloaded => {
            panel = panel.child(update_status_row(
                icons::Check,
                ui::tok("success"),
                "新版本已下载完成，可以打开安装包完成升级".to_string(),
            ));
            panel = panel.child(
                text(state.path.clone())
                    .text_size(px(ui::font(10.5)))
                    .font_family(ui::mono())
                    .text_color(ui::muted()),
            );
            let path = state.path.clone();
            let path_for_reveal = state.path.clone();
            panel = panel.child(
                view()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(ui::primary_button("打开安装包", move || {
                        if let Err(error) =
                            crate::update::open_downloaded(std::path::Path::new(&path))
                        {
                            ctx.toast(error, ToastKind::Error);
                            ctx.bump();
                        }
                    }))
                    .child(ui::outline_button("打开所在文件夹", move || {
                        if let Err(error) =
                            crate::update::reveal_downloaded(std::path::Path::new(&path_for_reveal))
                        {
                            ctx.toast(error, ToastKind::Error);
                            ctx.bump();
                        }
                    }))
                    .child(view().flex_1())
                    .when(!state.html_url.trim().is_empty(), |row| {
                        let url = state.html_url.clone();
                        row.child(ui::outline_button("查看更新日志", move || {
                            open_update_page(ctx, url.clone())
                        }))
                    }),
            );
        }
        crate::update::Phase::Failed => {
            panel = panel.child(update_status_row(
                icons::Info,
                ui::tok("destructive"),
                format!("更新失败：{}", state.error),
            ));
            let retry_download = !state.asset_url.trim().is_empty();
            panel = panel.child(
                view()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(view().flex_1())
                    .child(ui::outline_button("打开 Releases 页面", move || {
                        open_update_page(ctx, crate::update::releases_url(&crate::update::repo()))
                    }))
                    .child(ui::outline_button("重试", move || {
                        if retry_download {
                            start_update_download(ctx);
                        } else {
                            start_update_check(ctx);
                        }
                    })),
            );
        }
    }
    Some(panel.into_element())
}

fn update_status_row(icon: nsh_icon::Icon, color: AdaptiveColor, message: String) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(ui::icon(icon, 13.0, color))
        .child(
            text(message)
                .flex_1()
                .text_size(px(ui::font(12.0)))
                .text_color(ui::ink()),
        )
}

/// Ask GitHub for the latest release, on a blocking thread so the window
/// keeps drawing. The result is turned into the About page's view.
fn start_update_check(ctx: Ctx) {
    if ctx.update_view.get_untracked().phase == crate::update::Phase::Checking {
        return;
    }
    // While a transfer is running the same button is disabled; this guard
    // also covers a press that arrives in the same frame.
    if ctx.state.with(|s| s.update_job.is_some()) {
        return;
    }
    let checking = crate::update::UpdateView {
        phase: crate::update::Phase::Checking,
        current: crate::update::VERSION.to_string(),
        ..Default::default()
    };
    ctx.update_view.set(checking);
    // The launch/hourly check runs while the person may be typing in the
    // editor. Only the settings window shows this state, so only rebuild
    // when it is open; otherwise the signal change alone is invisible.
    if ctx.dialog.get_untracked() == Dialog::Settings {
        ctx.bump();
    }
    let repo = crate::update::repo();
    Owner::detached().run(move || {
        spawn(async move {
            let result = match blocking(move || crate::update::check_latest(&repo)).await {
                Ok(result) => result,
                Err(error) => Err(format!("检查更新任务失败：{error}")),
            };
            let view = match result {
                Ok((release, asset)) => {
                    crate::update::view_for(release, asset, crate::update::VERSION)
                }
                Err(error) => crate::update::UpdateView::failed(error),
            };
            let download_now = view.phase == crate::update::Phase::Available
                && std::env::var("RUSTAPI_UPDATE_AUTODOWNLOAD").is_ok();
            ctx.update_view.set(view);
            ctx.bump();
            // Development hook: continue from a successful check straight to
            // the download, so the whole flow can be checked in one run.
            if download_now {
                set_timeout(Duration::from_millis(250), move || {
                    start_update_download(ctx)
                });
            }
        });
    });
}

/// Start the in-app download of the asset offered by the current release.
fn start_update_download(ctx: Ctx) {
    let view = ctx.update_view.get_untracked();
    if view.asset_url.trim().is_empty() {
        return;
    }
    let Some(dir) = crate::update::download_dir() else {
        ctx.toast("无法找到下载目录，请检查系统设置", ToastKind::Error);
        ctx.bump();
        return;
    };
    let dest = dir.join(crate::update::safe_file_name(
        &view.asset_name,
        &view.asset_url,
    ));
    let job = crate::update::Download::new(view.asset_size);
    ctx.state.with(|s| s.update_job = Some(job.clone()));

    let mut next = view;
    next.phase = crate::update::Phase::Downloading;
    next.received = 0;
    next.total = next.asset_size;
    next.speed = 0;
    next.error.clear();
    ctx.update_view.set(next);
    ctx.bump();

    let url = ctx.update_view.get_untracked().asset_url;
    let sha256 = ctx.update_view.get_untracked().asset_sha256;
    Owner::detached().run(move || {
        spawn(async move {
            let worker = job.clone();
            let path = dest.clone();
            let expected = if sha256.trim().is_empty() {
                None
            } else {
                Some(sha256)
            };
            let result = blocking(move || {
                crate::update::download(&worker, &url, &path, expected.as_deref())
            })
            .await;
            if let Err(error) = result {
                job.fail(format!("下载任务失败：{error}"));
            }
            ctx.bump();
        });
    });
}

fn cancel_update_download(ctx: Ctx) {
    ctx.state.with(|s| {
        if let Some(job) = &s.update_job {
            job.cancel();
        }
    });
    ctx.bump();
}

fn open_update_page(ctx: Ctx, url: String) {
    if let Err(error) = crate::update::open_url(&url) {
        ctx.toast(error, ToastKind::Error);
        ctx.bump();
    }
}

/// Static About-page states for screenshots. Only read when
/// `RUSTAPI_UPDATE_PREVIEW` is set; it never reaches the network.
fn update_preview(name: &str) -> Option<crate::update::UpdateView> {
    let version = crate::update::VERSION.to_string();
    let platform = match crate::update::Platform::current() {
        crate::update::Platform::Macos => "macOS-universal.dmg",
        crate::update::Platform::Windows => "windows-x86_64.zip",
        crate::update::Platform::Linux => "linux-x86_64.tar.gz",
    };
    let mut view = crate::update::UpdateView::new();
    view.current = version.clone();
    match name {
        "checking" => view.phase = crate::update::Phase::Checking,
        "uptodate" => {
            view.phase = crate::update::Phase::UpToDate;
            view.latest = version;
            view.checked_at = "14:32".to_string();
        }
        "available" => {
            view.phase = crate::update::Phase::Available;
            view.latest = "1.0.13".to_string();
            view.asset_name = format!("RustAPI-Studio-1.0.13-{platform}");
            view.asset_url = "https://example.test/RustAPI-Studio.dmg".to_string();
            view.asset_size = 29_219_956;
            view.html_url =
                "https://github.com/nabaonan/api-studio/releases/tag/v1.0.13".to_string();
            view.notes = "新功能\n\n- 关于页可以直接检查更新，并在软件内下载新版本（abc1234）\n- 下载时显示进度、速度与取消按钮（def5678）\n\n修复\n\n- 环境前置地址与相对路径拼接（cbc5acf）".to_string();
            view.checked_at = "14:32".to_string();
        }
        "downloading" => {
            view.phase = crate::update::Phase::Downloading;
            view.latest = "1.0.13".to_string();
            view.asset_name = format!("RustAPI-Studio-1.0.13-{platform}");
            view.asset_url = "https://example.test/RustAPI-Studio.dmg".to_string();
            view.asset_size = 29_219_956;
            view.total = 29_219_956;
            view.received = 12_284_416;
            view.speed = 2_412_544;
            view.html_url =
                "https://github.com/nabaonan/api-studio/releases/tag/v1.0.13".to_string();
        }
        "downloaded" => {
            view.phase = crate::update::Phase::Downloaded;
            view.latest = "1.0.13".to_string();
            view.asset_name = format!("RustAPI-Studio-1.0.13-{platform}");
            view.asset_size = 29_219_956;
            view.received = 29_219_956;
            view.total = 29_219_956;
            view.path = format!("/Users/me/Library/Application Support/RustAPI Studio/updates/RustAPI-Studio-1.0.13-{platform}");
            view.html_url =
                "https://github.com/nabaonan/api-studio/releases/tag/v1.0.13".to_string();
        }
        "error" => {
            view.phase = crate::update::Phase::Failed;
            view.error = "无法连接 GitHub，请检查网络后重试".to_string();
        }
        _ => return None,
    }
    Some(view)
}

fn settings_section(title: &'static str, lines: Vec<View>) -> View {
    let mut section = view().flex_col().gap(px(6.0)).child(
        text(title)
            .text_size(px(ui::font(12.0)))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ui::ink()),
    );
    for line in lines {
        section = section.child(line);
    }
    section
}

fn settings_line(
    label: &'static str,
    value: impl Into<SharedString>,
    badge: Option<&'static str>,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            text(label)
                .w(px(110.0))
                .text_size(px(ui::font(11.5)))
                .text_color(ui::muted()),
        )
        .child(
            text(value.into())
                .flex_1()
                .text_size(px(ui::font(11.5)))
                .text_color(ui::ink()),
        )
        .child(match badge {
            Some(badge) => ui::badge(badge, ui::tok("success")).into_element(),
            None => view().into_element(),
        })
}

/// The close button for a popup opened from 设置. It dismisses only that
/// popup and leaves the settings window open underneath.
fn settings_popup_close(ctx: Ctx, label: &'static str) -> AnyElement {
    ui::icon_button(icons::Close, label, move || {
        ctx.settings_popup.set(None);
        ctx.bump();
    })
    .into_element()
}

fn dialog_title(title: &'static str, subtitle: &'static str, ctx: Ctx) -> View {
    dialog_title_with(
        title,
        subtitle,
        ui::icon_button(icons::Close, "关闭", move || {
            ctx.dialog.set(Dialog::None);
            ctx.bump();
        })
        .into_element(),
    )
}

/// The same heading with a caller-provided close action. The variable picker
/// is not a `Dialog`, so it must clear `var_pick` rather than `dialog`; using
/// the ordinary heading made its X appear to do nothing.
fn dialog_title_with(title: &'static str, subtitle: &'static str, close: AnyElement) -> View {
    // The close button shares the title row, so its top and right gaps are
    // both the card's padding (the same inset on every side). It used to sit
    // at the end of the subtitle row, which put it visibly too low.
    view()
        .flex_col()
        .gap(px(3.0))
        .child(
            view()
                .flex_row()
                .items_start()
                .gap(px(8.0))
                .child(
                    text(title)
                        .flex_1()
                        .text_size(px(ui::font(16.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink()),
                )
                .child(close),
        )
        .child(ui::hint(subtitle))
}

/// Show the import prompt. `destination` preselects a module/directory when
/// the import starts from that module's right-click menu; `None` means no
/// module was chosen, so the preview offers to create one.
///
/// This never opens the system panel: a click on "导入接口" must always show
/// the prompt, even if an earlier panel request never answered.
fn open_import_prompt(ctx: Ctx, destination: Option<(Id, Option<Id>)>) {
    ctx.state.with(|s| {
        if let Some((module, folder)) = destination {
            s.import_module = module;
            s.import_folder = folder;
        } else {
            s.import_module = 0;
            s.import_folder = None;
        }
        s.import_preview = None;
        s.import_status = None;
        s.import_kind = "OpenAPI/Swagger".to_string();
        s.dialog = Dialog::Import;
    });
    ctx.dialog.set(Dialog::Import);
    ctx.bump();
}

/// Open the system file picker from the import prompt. The request is built
/// in the click handler and the answer is awaited on the engine thread.
fn pick_import_file(ctx: Ctx, destination: Option<(Id, Option<Id>)>) {
    // The prompt is already open: this is only ever called from its
    // "选择文件…" button. Re-opening it would invalidate the button's view
    // and with it the task waiting for the panel's answer, so the chosen
    // file would never reach the preview.
    // A very short guard stops a double click from stacking two panels. It
    // expires, so a panel that failed to appear can never wedge the import
    // flow: the next click tries again.
    let request_now = ctx.state.with(|s| {
        let fresh = s
            .picking_since
            .map_or(true, |at| at.elapsed() > Duration::from_secs(5));
        if s.picking_file && !fresh {
            return false;
        }
        s.picking_file = true;
        s.picking_since = Some(Instant::now());
        true
    });
    if !request_now {
        return;
    }
    let picked = request_import_file();
    // The wait must outlive the dialog's view: a re-render while the system
    // panel is open would otherwise cancel the task and drop the chosen
    // path before it reaches the preview. A detached owner keeps it.
    Owner::detached().run(|| {
        spawn(async move {
            let picked = picked.await;
            ctx.state.with(|s| {
                s.picking_file = false;
                s.picking_since = None;
            });
            match picked {
                Ok(Some(paths)) => {
                    let Some(path) = paths.first() else { return };
                    let path_text = path.to_string_lossy().to_string();
                    let file_name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path_text.clone());
                    match crate::importer::import_file(&path_text) {
                        Ok(outcome) => open_import_preview(ctx, outcome, file_name, destination),
                        Err(error) => {
                            ctx.state.with(|s| {
                                s.import_status =
                                    Some((format!("无法识别这个文件：{error}"), false));
                            });
                            ctx.bump();
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    ctx.state.with(|s| {
                        s.import_status = Some((format!("无法打开文件选择器：{error}"), false));
                    });
                    ctx.bump();
                }
            }
        });
    });
}

/// Ask the system where to save an exported environment document.
fn request_export_environment(
    name: &str,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<Option<std::path::PathBuf>, String>> + 'static>,
> {
    use nsh_core::file_dialog::{FileFilter, SaveDialog};
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let safe = safe.trim();
    let file_name = format!(
        "{}.json",
        if safe.is_empty() { "environment" } else { safe }
    );
    if let Ok(path) = std::env::var("RUSTAPI_EXPORT_PATH") {
        return Box::pin(async move { Ok(Some(std::path::PathBuf::from(path))) });
    }
    let request = SaveDialog::new()
        .file_name(file_name)
        .filter(FileFilter::new("环境 JSON", ["json"]))
        .title("导出环境")
        .button_label("导出");
    Box::pin(pick_save_path(request))
}

/// The interface document types the open panel offers.
const IMPORT_EXTENSIONS: [&str; 6] = ["json", "yaml", "yml", "txt", "har", "md"];

/// Ask the system for an interface document.
///
/// The request is created in the click handler, so the engine dispatches it
/// while it is still handling the press; a request created later inside a
/// spawned task never reaches the platform. The returned answer is awaited
/// off the UI thread.
fn request_import_file() -> std::pin::Pin<
    Box<
        dyn std::future::Future<Output = Result<Option<Vec<std::path::PathBuf>>, String>> + 'static,
    >,
> {
    use nsh_core::file_dialog::{FileFilter, OpenDialog};
    // A headless UI test can stand in for the person's choice in the system
    // panel, so the whole select-parse-preview chain is exercised end to end.
    if let Ok(path) = std::env::var("RUSTAPI_PICK_FILE") {
        return Box::pin(async move { Ok(Some(vec![std::path::PathBuf::from(path)])) });
    }
    let request = OpenDialog::files()
        .multiple(false)
        .filter(FileFilter::new("接口文档", IMPORT_EXTENSIONS))
        .title("选择要导入的接口文件")
        .button_label("导入");
    Box::pin(pick_paths(request))
}

fn build_import_preview(
    ws: &mut Workspace,
    outcome: crate::importer::ImportOutcome,
    file_name: String,
    destination: Option<(Id, Option<Id>)>,
) -> ImportPreview {
    if ws.modules.is_empty() {
        ws.add_module("默认模块");
    }
    let chosen = destination
        .map(|(module, _)| module)
        .filter(|module| ws.module(*module).is_some());
    let source_title = if outcome.source.trim().is_empty() {
        file_name
            .rsplit_once('.')
            .map(|(name, _)| name.to_string())
            .unwrap_or_else(|| file_name.clone())
    } else {
        outcome.source.trim().to_string()
    };
    // Importing the same document again continues in the module the first
    // import created, instead of adding a second module with the same name
    // and a fresh copy of every interface. The person can still switch to
    // 创建新模块 by hand when they really want a separate copy.
    let same_named = if chosen.is_none() {
        ws.modules
            .iter()
            .find(|m| m.name.trim().eq_ignore_ascii_case(source_title.trim()))
            .map(|m| m.id)
    } else {
        None
    };
    let target_module = chosen
        .or(same_named)
        .or_else(|| ws.modules.first().map(|m| m.id))
        .unwrap_or(0);
    let candidates: Vec<ImportCandidate> = outcome
        .apis
        .iter()
        .cloned()
        .map(|api| ImportCandidate {
            folder: api.folder,
            selected: true,
            api,
        })
        .collect();
    ImportPreview {
        source_name: file_name,
        source_title: source_title.clone(),
        candidates,
        folder_names: outcome.folders,
        models: outcome.models,
        components: outcome.components,
        variables: outcome.variables,
        environment: outcome.environment,
        warnings: outcome.warnings,
        search: String::new(),
        create_new_module: chosen.is_none() && same_named.is_none(),
        new_module_name: source_title,
        target_module,
        target_folder: destination
            .and_then(|(_, folder)| folder)
            .filter(|folder| ws.folder(*folder).map(|f| f.module) == Some(target_module)),
    }
}

fn open_import_preview(
    ctx: Ctx,
    outcome: crate::importer::ImportOutcome,
    file_name: String,
    destination: Option<(Id, Option<Id>)>,
) {
    ctx.state.with(|s| {
        s.set_import_preview(outcome, file_name, destination);
    });
    // The overlay is driven by this signal. The start screen sets it too, so
    // a preview never depends on which entry point happened to open the
    // dialog first (file panel, pasted text or the toolbar).
    ctx.dialog.set(Dialog::Import);
    ctx.bump();
}

fn import_checkbox(checked: bool, partial: bool) -> View {
    let active = checked || partial;
    view()
        .w(px(15.0))
        .h(px(15.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(ui::round(3.5)))
        .border(px(1.0))
        .border_color(if active {
            ui::primary()
        } else {
            ui::tok("input")
        })
        .bg(if active { ui::primary() } else { ui::card() })
        .child(if partial && !checked {
            view()
                .w(px(7.0))
                .h(px(1.8))
                .rounded(px(ui::round(1.0)))
                .bg(ui::tok("primary-foreground"))
                .into_element()
        } else if checked {
            ui::icon(icons::Check, 10.0, ui::tok("primary-foreground")).into_element()
        } else {
            view().into_element()
        })
}

fn toggle_import_candidate(ctx: Ctx, index: usize) {
    ctx.state.with(|s| {
        if let Some(preview) = s.import_preview.as_mut() {
            preview.toggle_candidate(index);
        }
    });
    ctx.import_rev.update(|v| *v = v.wrapping_add(1));
}

fn toggle_import_folder(ctx: Ctx, folder: u64) {
    ctx.state.with(|s| {
        if let Some(preview) = s.import_preview.as_mut() {
            preview.toggle_folder(folder);
        }
    });
    ctx.import_rev.update(|v| *v = v.wrapping_add(1));
}

fn import_dialog(ctx: Ctx) -> AnyElement {
    let preview = ctx.state.with(|s| s.import_preview.clone());
    let status = ctx.state.with(|s| s.import_status.clone());
    match preview {
        None => import_start_dialog(ctx, status),
        Some(preview) if preview.environment.is_some() => {
            import_environment_dialog(ctx, preview, status)
        }
        Some(preview) => import_preview_dialog(ctx, preview, status),
    }
}

/// Step one: a file picker, not a path field. Pasting cURL or a document
/// body is kept as a secondary option.
fn import_start_dialog(ctx: Ctx, status: Option<(String, bool)>) -> AnyElement {
    let paste_mode = ctx.state.with(|s| s.import_kind == "粘贴文本");
    let card = overlay_card(640.0);
    let mut body = view().flex_col().gap(px(12.0)).child(dialog_title(
        "导入接口",
        "选择本地文件，先预览再决定导入哪些接口",
        ctx,
    ));
    if paste_mode {
        body = body
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::icon_button(
                        icons::ArrowLeft,
                        "返回选择文件",
                        move || {
                            ctx.state
                                .with(|s| s.import_kind = "OpenAPI/Swagger".to_string());
                            ctx.bump();
                        },
                    ))
                    .child(
                        text("粘贴 cURL 命令或接口文档")
                            .text_size(px(ui::font(12.5)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui::ink()),
                    ),
            )
            .child(
                input()
                    .multiline(true)
                    .h(px(230.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(ui::round(7.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::ink())
                    .placeholder(
                        "curl 'https://api.example.com/users' -H 'Accept: application/json'…",
                    )
                    .placeholder_color(ui::muted().light)
                    .value(move || {
                        ctx.rev.get();
                        ctx.state.with(|s| s.import_text.clone())
                    })
                    .on_change(move |text: &str| {
                        ctx.state.with(|s| s.import_text = text.to_string());
                    }),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("解析文本", move || {
                        let text = ctx.state.with(|s| s.import_text.clone());
                        match crate::importer::import_text(&text) {
                            Ok(outcome) => {
                                open_import_preview(ctx, outcome, "粘贴的文本".to_string(), None)
                            }
                            Err(error) => {
                                ctx.state.with(|s| {
                                    s.import_status =
                                        Some((format!("无法识别这段文本：{error}"), false))
                                });
                                ctx.bump();
                            }
                        }
                    })),
            );
    } else {
        body = body
            .child(
                view()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .p(px(28.0))
                    .rounded(px(ui::round(10.0)))
                    .border(px(1.0))
                    .border_color(ui::line())
                    .bg(ui::tok("muted"))
                    .child(ui::icon(icons::Import, 30.0, ui::primary()))
                    .child(
                        text("选择要导入的文件")
                            .text_size(px(ui::font(14.0)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui::ink()),
                    )
                    .child(ui::hint(
                        "支持 OpenAPI / Swagger、Postman Collection、cURL 文本，以及本应用导出的环境 JSON",
                    ))
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(ui::primary_button("选择文件…", move || {
                                let destination = ctx.state.with(|s| {
                                    (s.import_module != 0)
                                        .then_some((s.import_module, s.import_folder))
                                });
                                pick_import_file(ctx, destination);
                            }))
                            .child(ui::outline_button("粘贴 cURL / 文本", move || {
                                ctx.state.with(|s| {
                                    s.import_kind = "粘贴文本".to_string();
                                });
                                ctx.bump();
                            })),
                    ),
            )
            .child(
                view()
                    .flex_col()
                    .gap(px(5.0))
                    .child(ui::hint("或者直接粘贴这台电脑上的文件路径"))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                input()
                                    .flex_1()
                                    .h(px(30.0))
                                    .px(px(8.0))
                                    .rounded(px(ui::round(6.0)))
                                    .bg(ui::card())
                                    .border(px(1.0))
                                    .border_color(ui::line())
                                    .text_size(px(ui::font(12.0)))
                                    .text_color(ui::ink())
                                    .placeholder("/Users/我/Downloads/openapi.json")
                                    .placeholder_color(ui::muted().light)
                                    .value(move || {
                                        ctx.rev.get();
                                        ctx.state.with(|s| s.import_file.clone())
                                    })
                                    .on_change(move |text: &str| {
                                        ctx.state.with(|s| s.import_file = text.to_string());
                                    }),
                            )
                            .child(ui::outline_button("读取并预览", move || {
                                let path = ctx.state.with(|s| s.import_file.clone());
                                let destination = ctx.state.with(|s| {
                                    (s.import_module != 0)
                                        .then_some((s.import_module, s.import_folder))
                                });
                                let file_name = std::path::Path::new(&path)
                                    .file_name()
                                    .map(|name| name.to_string_lossy().to_string())
                                    .unwrap_or_else(|| path.clone());
                                match crate::importer::import_file(&path) {
                                    Ok(outcome) => {
                                        open_import_preview(ctx, outcome, file_name, destination)
                                    }
                                    Err(error) => {
                                        ctx.state.with(|s| {
                                            s.import_status =
                                                Some((format!("无法读取这个文件：{error}"), false));
                                        });
                                        ctx.bump();
                                    }
                                }
                            })),
                    ),
            );
    }
    body = body
        .child(match status {
            Some((message, ok)) => import_status_banner(message, ok),
            None => view().into_element(),
        })
        .child(ui::hint(
            "文件只在这台电脑上读取。选择后会出现导入预览：接口可勾选并指定模块，环境文件会显示变量后再导入。",
        ));
    card.child(body).into_element()
}

fn import_status_banner(message: String, ok: bool) -> AnyElement {
    view()
        .px(px(9.0))
        .py(px(6.0))
        .rounded(px(ui::round(6.0)))
        .bg(if ok {
            ui::tok("success").opacity(0.10)
        } else {
            ui::tok("destructive").opacity(0.10)
        })
        .child(
            text(message)
                .text_size(px(ui::font(11.5)))
                .text_color(if ok {
                    ui::tok("success")
                } else {
                    ui::tok("destructive")
                }),
        )
        .into_element()
}

/// Step two: the "导入预览 & 配置" screen from the reference: a tickable API
/// tree on the left, destination options on the right.
/// Step two for an environment export: show its name and variables, then add
/// it (or replace the variables of an existing environment with that name).
fn import_environment_dialog(
    ctx: Ctx,
    preview: ImportPreview,
    status: Option<(String, bool)>,
) -> AnyElement {
    let Some(environment) = preview.environment.clone() else {
        return import_start_dialog(ctx, status);
    };
    let existing = ctx.state.with(|s| {
        s.ws.environments
            .iter()
            .find(|env| env.name.trim() == environment.name.trim())
            .map(|env| env.id)
    });
    let mut table = view()
        .w_full()
        .flex_col()
        .rounded(px(ui::round(7.0)))
        .border(px(1.0))
        .border_color(ui::line());
    table = table.child(
        view()
            .h(px(28.0))
            .px(px(9.0))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .bg(ui::tok("muted"))
            .child(view().w(px(160.0)).child(ui::caption("变量名")))
            .child(view().flex_1().child(ui::caption("值")))
            .child(view().w(px(170.0)).child(ui::caption("说明")))
            .child(view().w(px(46.0)).child(ui::caption("启用"))),
    );
    for row in &environment.vars {
        table = table.child(
            view()
                .px(px(9.0))
                .py(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    view().w(px(160.0)).child(
                        text(row.key.clone())
                            .number_of_lines(1)
                            .text_size(px(ui::font(11.5)))
                            .font_family(ui::mono())
                            .text_color(ui::ink()),
                    ),
                )
                .child(
                    view().flex_1().child(
                        text(row.value.clone())
                            .number_of_lines(1)
                            .text_size(px(ui::font(11.5)))
                            .font_family(ui::mono())
                            .text_color(ui::muted()),
                    ),
                )
                .child(
                    view().w(px(170.0)).child(
                        text(if row.desc.trim().is_empty() {
                            "—".to_string()
                        } else {
                            row.desc.clone()
                        })
                        .number_of_lines(1)
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::muted()),
                    ),
                )
                .child(
                    view().w(px(46.0)).child(
                        text(if row.enabled { "是" } else { "否" })
                            .text_size(px(ui::font(11.0)))
                            .text_color(ui::muted()),
                    ),
                ),
        );
    }
    let count = environment.vars.len();
    let name = environment.name.clone();
    overlay_card(660.0)
        .child(
            view()
                .flex_col()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_1()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    text("导入环境")
                                        .text_size(px(ui::font(16.0)))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(ui::ink()),
                                )
                                .child(
                                    text(format!("{} · {} 个变量", preview.source_name, count))
                                        .text_size(px(ui::font(11.0)))
                                        .text_color(ui::muted()),
                                ),
                        )
                        .child(ui::icon_button(icons::Close, "关闭", move || {
                            ctx.state.with(|s| s.import_preview = None);
                            ctx.dialog.set(Dialog::None);
                            ctx.bump();
                        })),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui::badge("环境", ui::primary()))
                        .child(
                            text(name)
                                .text_size(px(ui::font(12.5)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui::ink()),
                        )
                        .child(view().flex_1())
                        .child(ui::hint(if existing.is_some() {
                            "导入后将更新同名环境的变量"
                        } else {
                            "导入后会成为当前环境"
                        })),
                )
                .child(scroll().max_h(px(300.0)).child(table))
                .child(match status {
                    Some((message, ok)) => import_status_banner(message, ok),
                    None => view().into_element(),
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::hint(
                            "环境 JSON 只在这台电脑上读取，导入后可继续在「环境」里编辑。",
                        ))
                        .child(view().flex_1())
                        .child(ui::outline_button("取消", move || {
                            ctx.state.with(|s| s.import_preview = None);
                            ctx.dialog.set(Dialog::None);
                            ctx.bump();
                        }))
                        .child(ui::primary_button("确定导入", move || {
                            apply_environment_import(ctx);
                        })),
                ),
        )
        .into_element()
}

/// Add the previewed environment, or update the one with the same name, and
/// make it the active environment so its 前置 URL takes effect immediately.
/// Add or update the imported environment. Returns its final name, its
/// variable count and whether an existing environment was replaced.
fn apply_environment_to_workspace(
    ws: &mut Workspace,
    environment: &crate::importer::ImportedEnvironment,
) -> (String, usize, bool) {
    let name = if environment.name.trim().is_empty() {
        "导入的环境".to_string()
    } else {
        environment.name.trim().to_string()
    };
    let count = environment.vars.len();
    let existing = ws
        .environments
        .iter()
        .position(|env| env.name.trim() == name);
    match existing {
        Some(index) => {
            let id = ws.environments[index].id;
            ws.environments[index] = crate::model::Environment {
                id,
                name: name.clone(),
                vars: environment.vars.clone(),
            };
            ws.active_env = Some(id);
            (name, count, true)
        }
        None => {
            let id = ws.alloc_id();
            ws.environments.push(crate::model::Environment {
                id,
                name: name.clone(),
                vars: environment.vars.clone(),
            });
            ws.active_env = Some(id);
            (name, count, false)
        }
    }
}

fn apply_environment_import(ctx: Ctx) {
    let environment = ctx.state.with(|s| {
        s.import_preview
            .as_ref()
            .and_then(|preview| preview.environment.clone())
    });
    let Some(environment) = environment else {
        return;
    };
    let (name, count, _) = ctx
        .state
        .with(|s| apply_environment_to_workspace(&mut s.ws, &environment));
    ctx.state.with(|s| {
        s.import_preview = None;
        s.import_status = None;
        s.dirty = true;
        s.touch();
    });
    ctx.dialog.set(Dialog::None);
    ctx.toast(
        format!("已导入环境「{name}」（{count} 个变量）"),
        ToastKind::Success,
    );
    ctx.bump();
}

fn import_preview_dialog(
    ctx: Ctx,
    preview: ImportPreview,
    status: Option<(String, bool)>,
) -> AnyElement {
    let search = signal(String::new());
    let modules = ctx.state.with(|s| s.ws.modules.clone());
    let folder_paths = ctx.state.with(|s| {
        s.ws.folders
            .iter()
            .map(|f| (f.id, f.module, s.ws.folder_path(f.id)))
            .collect::<Vec<_>>()
    });
    let selected = preview.selected_count();

    // -- left: preview tree ------------------------------------------------
    // Read the preview from state on every revision. A snapshot captured here
    // once would freeze the checkboxes and the folder counts: clicking a row
    // would still import it, and the person would see the tick never change.
    let preview_fallback = preview.clone();
    let tree_rows = dynamic(move || {
        ctx.import_rev.get();
        let preview = ctx
            .state
            .with(|s| s.import_preview.clone())
            .unwrap_or_else(|| preview_fallback.clone());
        let preview = &preview;
        let query = search.get().to_ascii_lowercase();
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut folders: Vec<(u64, String)> = Vec::new();
        for (index, candidate) in preview.candidates.iter().enumerate() {
            let folder_name = preview
                .folder_names
                .get(candidate.folder as usize)
                .cloned()
                .unwrap_or_else(|| "导入的接口".to_string());
            if !folders.iter().any(|(id, _)| *id == candidate.folder) {
                folders.push((candidate.folder, folder_name));
            }
            let _ = index;
        }
        for (folder, name) in folders {
            let rows_in_folder: Vec<(usize, &ImportCandidate)> = preview
                .candidates
                .iter()
                .enumerate()
                .filter(|(_, c)| c.folder == folder)
                .collect();
            let visible: Vec<(usize, &ImportCandidate)> = rows_in_folder
                .iter()
                .filter(|(_, c)| {
                    query.is_empty()
                        || c.api.name.to_ascii_lowercase().contains(&query)
                        || c.api.url.to_ascii_lowercase().contains(&query)
                })
                .copied()
                .collect();
            if visible.is_empty() {
                continue;
            }
            let chosen = rows_in_folder.iter().filter(|(_, c)| c.selected).count();
            let all = rows_in_folder.len();
            let folder_for_toggle = folder;
            rows.push(
                view()
                    .h(px(29.0))
                    .px(px(4.0))
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(ui::round(5.0)))
                    .hover(|s| s.bg(ui::tok("muted")))
                    .on_press(move || toggle_import_folder(ctx, folder_for_toggle))
                    .child(import_checkbox(chosen == all, chosen > 0 && chosen < all))
                    .child(ui::icon(icons::ChevronDown, 10.0, ui::muted()))
                    .child(ui::icon(icons::Folder, 12.0, ui::tok("primary")))
                    .child(
                        text(name)
                            .flex_1()
                            .text_size(px(ui::font(11.5)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui::ink()),
                    )
                    .child(
                        text(format!("{chosen}/{all}"))
                            .text_size(px(ui::font(9.5)))
                            .text_color(ui::muted()),
                    )
                    .into_element(),
            );
            for (index, candidate) in visible {
                let checked = candidate.selected;
                rows.push(
                    view()
                        .h(px(29.0))
                        .pl(px(24.0))
                        .pr(px(4.0))
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .rounded(px(ui::round(5.0)))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .on_press(move || toggle_import_candidate(ctx, index))
                        .child(import_checkbox(checked, false))
                        .child(ui::method_tag(&candidate.api.method))
                        .child(
                            text(candidate.api.name.clone())
                                .flex_1()
                                .text_size(px(ui::font(11.5)))
                                .number_of_lines(1)
                                .text_color(ui::ink()),
                        )
                        .child(
                            text(candidate.api.url.clone())
                                .max_w(px(180.0))
                                .text_size(px(ui::font(9.5)))
                                .number_of_lines(1)
                                .text_color(ui::muted()),
                        )
                        .child({
                            // Show that the request examples were understood
                            // before the import commits, so a document with a
                            // large examples map doesn't look unparsed.
                            let examples = candidate.api.body_examples.len();
                            if examples == 0 {
                                view().into_element()
                            } else {
                                text(format!("{examples} 组入参示例"))
                                    .text_size(px(ui::font(9.5)))
                                    .text_color(ui::primary())
                                    .into_element()
                            }
                        })
                        .into_element(),
                );
            }
            rows.push(view().h(px(3.0)).into_element());
        }
        if rows.is_empty() {
            rows.push(
                view()
                    .p(px(18.0))
                    .child(ui::hint("没有匹配的接口"))
                    .into_element(),
            );
        }
        rows
    });

    // -- right: destination ------------------------------------------------
    let mut module_rows = view().flex_col().gap(px(2.0));
    for module in &modules {
        let id = module.id;
        let active = !preview.create_new_module && preview.target_module == id;
        module_rows = module_rows.child(
            view()
                .h(px(27.0))
                .px(px(7.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .rounded(px(ui::round(5.0)))
                .bg(if active {
                    ui::primary().opacity(0.10)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    ctx.state.with(|s| {
                        if let Some(p) = s.import_preview.as_mut() {
                            p.create_new_module = false;
                            p.target_module = id;
                            p.target_folder = None;
                        }
                    });
                    ctx.bump();
                })
                .child(import_checkbox(active, false))
                .child(
                    text(module.name.clone())
                        .flex_1()
                        .text_size(px(ui::font(11.5)))
                        .text_color(if active { ui::primary() } else { ui::ink() }),
                )
                .child(
                    text(ctx.state.with(|s| s.ws.module_api_count(id)).to_string())
                        .text_size(px(ui::font(9.5)))
                        .text_color(ui::muted()),
                )
                .into_element(),
        );
    }

    let mut folder_rows = view().flex_row().flex_wrap().gap(px(4.0));
    if !preview.create_new_module {
        let target = preview.target_module;
        let root = ctx
            .state
            .with(|s| s.ws.module(target).map(|m| m.root_folder))
            .unwrap_or(0);
        let root_selected = preview.target_folder.is_none();
        folder_rows =
            folder_rows.child(
                view()
                    .px(px(7.0))
                    .py(px(3.0))
                    .rounded(px(ui::round(5.0)))
                    .bg(if root_selected {
                        ui::primary().opacity(0.12)
                    } else {
                        ui::tok("muted")
                    })
                    .on_press(move || {
                        ctx.state.with(|s| {
                            if let Some(p) = s.import_preview.as_mut() {
                                p.target_folder = None;
                            }
                        });
                        ctx.bump();
                    })
                    .child(text("根目录").text_size(px(ui::font(10.5))).text_color(
                        if root_selected {
                            ui::primary()
                        } else {
                            ui::muted()
                        },
                    )),
            );
        for (id, module, path) in &folder_paths {
            if *module != target || *id == root {
                continue;
            }
            let id = *id;
            let selected = preview.target_folder == Some(id);
            let label = if path.is_empty() {
                "未命名目录".to_string()
            } else {
                path.clone()
            };
            folder_rows = folder_rows.child(
                view()
                    .px(px(7.0))
                    .py(px(3.0))
                    .rounded(px(ui::round(5.0)))
                    .bg(if selected {
                        ui::primary().opacity(0.12)
                    } else {
                        ui::tok("muted")
                    })
                    .on_press(move || {
                        ctx.state.with(|s| {
                            if let Some(p) = s.import_preview.as_mut() {
                                p.target_folder = Some(id);
                            }
                        });
                        ctx.bump();
                    })
                    .child(
                        text(label)
                            .text_size(px(ui::font(10.5)))
                            .text_color(if selected { ui::primary() } else { ui::muted() }),
                    ),
            );
        }
    }

    let mut right = view()
        .w(px(306.0))
        .flex_shrink_0()
        .flex_col()
        .gap(px(8.0))
        .p(px(11.0))
        .rounded(px(ui::round(9.0)))
        .bg(ui::tok("muted"))
        .child(
            text("导入到：")
                .text_size(px(ui::font(11.5)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ui::ink()),
        )
        .child(
            view()
                .flex_row()
                .gap(px(14.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(p) = s.import_preview.as_mut() {
                                    p.create_new_module = true;
                                    p.target_folder = None;
                                }
                            });
                            ctx.bump();
                        })
                        .child(import_checkbox(preview.create_new_module, false))
                        .child(
                            text("创建新模块")
                                .text_size(px(ui::font(11.5)))
                                .text_color(ui::ink()),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .on_press(move || {
                            ctx.state.with(|s| {
                                if let Some(p) = s.import_preview.as_mut() {
                                    p.create_new_module = false;
                                    p.target_folder = None;
                                }
                            });
                            ctx.bump();
                        })
                        .child(import_checkbox(!preview.create_new_module, false))
                        .child(
                            text("已有模块")
                                .text_size(px(ui::font(11.5)))
                                .text_color(ui::ink()),
                        ),
                ),
        );
    if preview.create_new_module {
        right = right
            .child(field_label("新模块名称"))
            .child(
                input()
                    .h(px(30.0))
                    .px(px(8.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::ink())
                    .value({
                        let name = preview.new_module_name.clone();
                        move || name.clone()
                    })
                    .on_change(move |text: &str| {
                        ctx.state.with(|s| {
                            if let Some(p) = s.import_preview.as_mut() {
                                p.new_module_name = text.to_string();
                            }
                        });
                    }),
            )
            .child(ui::hint(
                "新模块会出现在左侧接口树，并自动展开「接口」部分。",
            ));
    } else {
        right = right
            .child(field_label("选择模块"))
            .child(scroll().max_h(px(130.0)).child(module_rows))
            .child(field_label("指定目标目录"))
            .child(scroll().max_h(px(92.0)).child(folder_rows))
            .child(ui::hint("不选目录时，接口放在模块的「接口」根下。"));
    }
    right = right.child(ui::divider()).child(
        view()
            .flex_col()
            .gap(px(4.0))
            .child(
                text("导入说明")
                    .text_size(px(ui::font(10.5)))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui::ink()),
            )
            .child(ui::hint("• 每个接口自动生成一个调试用例"))
            .child(ui::hint("• OpenAPI Servers 导入为环境变量"))
            .child(ui::hint(
                "• components/schemas 导入为数据模型，responses 导入为响应组件",
            ))
            .child(ui::hint("• 只导入左侧勾选的接口"))
            .child(ui::hint("• 新建接口统一放进「接口」部分")),
    );

    // -- footer ------------------------------------------------------------
    let card = overlay_card(900.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        view()
                            .flex_1()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                text("导入预览 & 配置")
                                    .text_size(px(ui::font(16.0)))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(ui::ink()),
                            )
                            .child(
                                text(format!(
                                    "{} · {} 个接口",
                                    preview.source_name,
                                    preview.candidates.len()
                                ))
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::muted()),
                            ),
                    )
                    .child(ui::icon_button(icons::Close, "关闭", move || {
                        ctx.state.with(|s| s.import_preview = None);
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    })),
            )
            .child(
                view()
                    .flex_row()
                    .gap(px(10.0))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex_col()
                            .gap(px(5.0))
                            .child(
                                view()
                                    .h(px(30.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .px(px(8.0))
                                    .rounded(px(ui::round(6.0)))
                                    .bg(ui::tok("muted"))
                                    .child(ui::icon(icons::Search, 12.0, ui::muted()))
                                    .child(
                                        input()
                                            .flex_1()
                                            .text_size(px(ui::font(11.5)))
                                            .text_color(ui::ink())
                                            .placeholder("搜索接口名或路径…")
                                            .placeholder_color(ui::muted().light)
                                            .value(move || search.get())
                                            .on_change(move |text: &str| {
                                                search.set(text.to_string())
                                            }),
                                    )
                                    .child(dynamic(move || {
                                        ctx.import_rev.get();
                                        let (chosen, all) = ctx.state.with(|s| {
                                            s.import_preview
                                                .as_ref()
                                                .map(|p| (p.selected_count(), p.candidates.len()))
                                                .unwrap_or((0, 0))
                                        });
                                        vec![ui::hint(format!("已选 {chosen} / {all}"))
                                            .into_element()]
                                    })),
                            )
                            .child(
                                scroll()
                                    .h(px(348.0))
                                    .rounded(px(ui::round(7.0)))
                                    .border(px(1.0))
                                    .border_color(ui::line())
                                    .p(px(4.0))
                                    .child(tree_rows),
                            ),
                    )
                    .child(right),
            )
            .child(match status {
                Some((message, ok)) => import_status_banner(message, ok),
                None => view().into_element(),
            })
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(dynamic(move || {
                        // The count follows the ticks in place, so it never
                        // disagrees with what 确定导入 will write.
                        ctx.import_rev.get();
                        let selected = ctx.state.with(|s| {
                            s.import_preview
                                .as_ref()
                                .map(|p| p.selected_count())
                                .unwrap_or(selected)
                        });
                        vec![ui::hint(format!(
                            "将把 {selected} 个接口{}导入到{}",
                            if preview.models.is_empty() && preview.components.is_empty() {
                                String::new()
                            } else {
                                format!(
                                    "、{} 个数据模型、{} 个组件",
                                    preview.models.len(),
                                    preview.components.len()
                                )
                            },
                            if preview.create_new_module {
                                format!("新模块「{}」", preview.new_module_name)
                            } else {
                                modules
                                    .iter()
                                    .find(|m| m.id == preview.target_module)
                                    .map(|m| m.name.clone())
                                    .unwrap_or_else(|| "所选模块".to_string())
                            }
                        ))
                        .into_element()]
                    }))
                    .child(view().flex_1())
                    .child(ui::outline_button("取消", move || {
                        ctx.state.with(|s| s.import_preview = None);
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("确定导入", move || {
                        apply_import_preview(ctx);
                    })),
            ),
    )
    .into_element()
}

/// The module a directory belongs to, used while matching an imported
/// interface against the ones already in the target module.
fn api_module(folders: &[Folder], folder: Id) -> Option<Id> {
    folders.iter().find(|f| f.id == folder).map(|f| f.module)
}

/// The path part of an endpoint, with `{{baseUrl}}` and an absolute origin
/// removed, so an import that spells the same route differently still
/// matches the existing interface.
fn canonical_api_endpoint(url: &str) -> String {
    let raw = url.trim();
    let raw = raw
        .strip_prefix("{{baseUrl}}")
        .or_else(|| raw.strip_prefix("{{ baseUrl }}"))
        .unwrap_or(raw);
    if let Ok(parsed) = url::Url::parse(raw) {
        if matches!(parsed.scheme(), "http" | "https") {
            let path = parsed.path();
            return if path.is_empty() {
                "/".to_string()
            } else {
                path.to_string()
            };
        }
    }
    let path = raw
        .split(['?', '#'])
        .next()
        .unwrap_or(raw)
        .trim_start_matches('/');
    format!("/{path}")
}

fn same_api_endpoint(a: &ApiDef, b: &ApiDef) -> bool {
    a.kind == b.kind
        && a.method.trim().eq_ignore_ascii_case(b.method.trim())
        && canonical_api_endpoint(&a.url) == canonical_api_endpoint(&b.url)
}

fn apply_import_to_workspace(
    ws: &mut Workspace,
    preview: &ImportPreview,
) -> (Option<Id>, usize, usize, usize) {
    let (module, base_parent) = if preview.create_new_module {
        let name = if preview.new_module_name.trim().is_empty() {
            "导入的模块".to_string()
        } else {
            preview.new_module_name.trim().to_string()
        };
        let (module, root) = ws.add_module(&name);
        (module, root)
    } else {
        let module = if ws.module(preview.target_module).is_some() {
            preview.target_module
        } else {
            ws.modules.first().map(|m| m.id).unwrap_or(0)
        };
        if module == 0 {
            let (module, root) = ws.add_module("默认模块");
            (module, root)
        } else {
            let parent = preview
                .target_folder
                .filter(|id| ws.folder(*id).map(|f| f.module) == Some(module))
                .or_else(|| ws.module(module).map(|m| m.root_folder))
                .unwrap_or(0);
            (module, parent)
        }
    };

    // Only the folders used by ticked interfaces are created, below the
    // chosen target directory.
    let mut folder_ids = vec![0u64; preview.folder_names.len()];
    for candidate in preview.candidates.iter().filter(|c| c.selected) {
        let index = candidate.folder as usize;
        if index >= folder_ids.len() || folder_ids[index] != 0 {
            continue;
        }
        let raw = preview
            .folder_names
            .get(index)
            .cloned()
            .unwrap_or_else(|| "导入的接口".to_string());
        let name = if raw.trim().is_empty() {
            "导入的接口".to_string()
        } else {
            raw.trim().to_string()
        };
        let existing = ws
            .folders
            .iter()
            .find(|f| f.name == name && f.module == module && f.parent == Some(base_parent))
            .map(|f| f.id);
        let id = match existing {
            Some(id) => id,
            None => {
                let id = ws.alloc_id();
                ws.folders.push(Folder {
                    id,
                    name,
                    expanded: true,
                    description: String::new(),
                    parent: Some(base_parent),
                    module,
                });
                id
            }
        };
        folder_ids[index] = id;
    }

    if let Some(m) = ws.module_mut(module) {
        m.expanded = true;
        m.show_apis = true;
    }
    if let Some(folder) = ws.folder_mut(base_parent) {
        folder.expanded = true;
    }

    // The imported server becomes the environment's 前置 URL when the
    // environment does not already have a meaningful one. Interfaces then
    // store only their paths, so switching environment moves them together.
    let imported_base = preview
        .variables
        .iter()
        .find(|(key, _)| is_base_url_key(key))
        .map(|(_, value)| value.trim().trim_end_matches('/').to_string());
    let env_current = ws
        .active_environment()
        .map(|env| env.base_url().trim().trim_end_matches('/').to_string())
        .unwrap_or_default();
    let adopt_base = imported_base.is_some()
        && (env_current.is_empty()
            || env_current.contains("example.com")
            || env_current.contains("localhost:8080"));

    let mut first_api = None;
    let mut imported = 0usize;
    let mut updated = 0usize;
    for candidate in preview.candidates.iter().filter(|c| c.selected) {
        let mut api = candidate.api.clone();
        if let Some(base) = &imported_base {
            if api.url.starts_with('/') {
                if adopt_base || env_current == *base {
                    api.url = format!("{{{{baseUrl}}}}{}", api.url);
                } else {
                    // The target environment points somewhere else; keep the
                    // document's own server on these interfaces.
                    api.url = format!("{base}{}", api.url);
                }
            }
        }
        let folder = folder_ids
            .get(candidate.folder as usize)
            .copied()
            .filter(|id| *id != 0)
            .unwrap_or(base_parent);

        // A repeated import must update the interface the person already
        // has, not add a second row with the same verb and path. Match on
        // method + endpoint inside the target module, ignoring the
        // environment prefix so `{{baseUrl}}/users` and a full URL still
        // count as the same interface.
        let existing = ws.apis.iter().enumerate().find_map(|(index, old)| {
            (api_module(&ws.folders, old.folder) == Some(module) && same_api_endpoint(old, &api))
                .then_some(index)
        });
        if let Some(index) = existing {
            let keep_id = ws.apis[index].id;
            let duplicate_ids: Vec<Id> = ws
                .apis
                .iter()
                .filter(|old| {
                    old.id != keep_id
                        && api_module(&ws.folders, old.folder) == Some(module)
                        && same_api_endpoint(old, &api)
                })
                .map(|old| old.id)
                .collect();
            {
                let old = &mut ws.apis[index];
                // Keep everything the person may have configured on this
                // interface: tabs, assertions, saved cases, Mock setup and
                // the last response stay; the request/response definition is
                // replaced by the imported one.
                api.id = keep_id;
                api.folder = folder;
                api.cases = std::mem::take(&mut old.cases);
                api.tests = std::mem::take(&mut old.tests);
                api.timeout_ms = old.timeout_ms;
                api.mock_enabled = old.mock_enabled;
                api.mock_status = old.mock_status;
                api.mock_body = std::mem::take(&mut old.mock_body);
                api.mock_delay_ms = old.mock_delay_ms;
                api.mock_expectations = std::mem::take(&mut old.mock_expectations);
                api.last_response = old.last_response.take();
                api.last_error = old.last_error.take();
                api.ws_messages = std::mem::take(&mut old.ws_messages);
                // A re-import replaces the definition, but an older document
                // often carries no examples at all. Replacing then silently
                // erases the examples the person already had (and the Mock
                // body that came from them). Keep them for a status the new
                // document left empty.
                for new_response in &mut api.responses {
                    if !new_response.examples.is_empty() {
                        continue;
                    }
                    if let Some(old_response) = old
                        .responses
                        .iter()
                        .find(|r| r.status == new_response.status)
                    {
                        if !old_response.examples.is_empty() {
                            new_response.examples = old_response.examples.clone();
                            new_response.selected_example = old_response
                                .selected_example
                                .min(new_response.examples.len() - 1);
                            if new_response.fields.is_empty() {
                                new_response.fields = old_response.fields.clone();
                            }
                        }
                    }
                }
                if api.responses.is_empty() && !old.responses.is_empty() {
                    api.responses = old.responses.clone();
                    api.selected_response = old.selected_response;
                }
                if api.response_example.trim().is_empty() && !old.response_example.trim().is_empty()
                {
                    api.response_example = old.response_example.clone();
                }
                if api.body_examples.is_empty()
                    && !old.body_examples.is_empty()
                    && api.body_mode != BodyMode::None
                {
                    api.body_examples = old.body_examples.clone();
                    api.selected_body_example = old
                        .selected_body_example
                        .min(api.body_examples.len().saturating_sub(1));
                }
            }
            ws.apis[index] = api;
            if !duplicate_ids.is_empty() {
                ws.apis.retain(|old| !duplicate_ids.contains(&old.id));
            }
            first_api.get_or_insert(keep_id);
            updated += 1;
            continue;
        }

        api.id = ws.alloc_id();
        api.folder = folder;
        api.last_response = None;
        api.last_error = None;
        api.mock_enabled = true;
        if first_api.is_none() {
            first_api = Some(api.id);
        }
        imported += 1;
        ws.apis.push(api);
    }

    // Data models and components parsed from the document live beside the
    // imported interfaces in the same module.
    if let Some(m) = ws.module_mut(module) {
        m.show_apis = true;
        if !preview.models.is_empty() {
            m.show_models = true;
        }
        if !preview.components.is_empty() {
            m.show_components = true;
        }
    }
    for imported_model in &preview.models {
        if let Some(existing) = ws
            .data_models
            .iter_mut()
            .find(|m| m.module == module && m.name == imported_model.name)
        {
            existing.description = imported_model.description.clone();
            existing.fields = imported_model.fields.clone();
            existing.expanded = true;
        } else {
            let mut model = imported_model.clone();
            model.id = ws.alloc_id();
            model.module = module;
            ws.data_models.push(model);
        }
    }
    for imported_component in &preview.components {
        if let Some(existing) = ws
            .components
            .iter_mut()
            .find(|c| c.module == module && c.name == imported_component.name)
        {
            existing.group = imported_component.group.clone();
            existing.description = imported_component.description.clone();
            existing.body = imported_component.body.clone();
        } else {
            let mut component = imported_component.clone();
            component.id = ws.alloc_id();
            component.module = module;
            ws.components.push(component);
        }
    }

    if !preview.variables.is_empty() {
        if adopt_base {
            if let Some(base) = &imported_base {
                if ws.environments.is_empty() {
                    let env_id = ws.alloc_id();
                    ws.environments.push(crate::model::Environment {
                        id: env_id,
                        name: "导入的环境".to_string(),
                        vars: vec![KvRow::new("baseUrl", base, "前置 URL")],
                    });
                    ws.active_env = Some(env_id);
                } else {
                    let env_id = ws
                        .active_env
                        .or_else(|| ws.environments.first().map(|e| e.id));
                    if let Some(env) =
                        env_id.and_then(|id| ws.environments.iter_mut().find(|e| e.id == id))
                    {
                        env.set_base_url(base);
                    }
                }
            }
        }
        let env_id = ws
            .active_env
            .or_else(|| ws.environments.first().map(|e| e.id));
        if let Some(env) = env_id.and_then(|id| ws.environments.iter_mut().find(|e| e.id == id)) {
            for (key, value) in &preview.variables {
                if is_base_url_key(key) {
                    continue;
                }
                if !env.vars.iter().any(|v| &v.key == key) {
                    env.vars.push(KvRow::new(key, value, "导入的变量"));
                }
            }
        }
    }

    (first_api, imported, updated, preview.warnings.len())
}

fn apply_import_preview(ctx: Ctx) {
    let preview = ctx.state.with(|s| s.import_preview.clone());
    let Some(preview) = preview else { return };
    if preview.environment.is_some() {
        apply_environment_import(ctx);
        return;
    }
    if preview.selected_count() == 0 {
        ctx.toast("请至少勾选一个接口", ToastKind::Info);
        return;
    }
    let (first_api, imported, updated, warnings) = ctx
        .state
        .with(|s| apply_import_to_workspace(&mut s.ws, &preview));
    let model_count = preview.models.len();
    let component_count = preview.components.len();
    let summary = if updated > 0 {
        if imported > 0 {
            format!("已导入 {imported} 个接口，更新 {updated} 个")
        } else {
            format!("已更新 {updated} 个接口")
        }
    } else {
        format!("已导入 {imported} 个接口")
    };
    ctx.state.with(|s| {
        s.import_preview = None;
        s.import_kind = "OpenAPI/Swagger".to_string();
        s.import_status = Some((
            format!(
                "{summary}{}{}{}",
                if model_count > 0 {
                    format!("、{model_count} 个数据模型")
                } else {
                    String::new()
                },
                if component_count > 0 {
                    format!("、{component_count} 个组件")
                } else {
                    String::new()
                },
                if warnings > 0 {
                    format!("，{} 条提示", warnings)
                } else {
                    String::new()
                }
            ),
            true,
        ));
        s.dialog = Dialog::None;
        s.touch();
        if let Some(id) = first_api {
            s.active = TabId::Api(id);
            // Land on the part the document actually filled. A spec whose
            // request parameters live in headers or named body examples
            // otherwise opens on an empty Params tab and looks unparsed.
            s.editor_tab =
                s.ws.api(id)
                    .map(|a| {
                        if a.body_mode != BodyMode::None {
                            EditorTab::Body
                        } else if a.headers.iter().any(|row| !row.key.trim().is_empty()) {
                            EditorTab::Headers
                        } else {
                            EditorTab::Params
                        }
                    })
                    .unwrap_or(EditorTab::Params);
            s.rail = Rail::Apis;
            if !s.tabs.contains(&TabId::Api(id)) {
                s.tabs.push(TabId::Api(id));
            }
        }
    });
    let active = ctx.state.with(|s| s.active);
    let editor_tab = ctx.state.with(|s| s.editor_tab);
    ctx.active.set(active);
    ctx.editor_tab.set(editor_tab);
    ctx.rail.set(Rail::Apis);
    ctx.dialog.set(Dialog::None);
    ctx.toast(
        format!(
            "{summary}{}{}",
            if model_count > 0 {
                format!("、{model_count} 个数据模型")
            } else {
                String::new()
            },
            if component_count > 0 {
                format!("、{component_count} 个组件")
            } else {
                String::new()
            }
        ),
        ToastKind::Success,
    );
    ctx.save();
    ctx.bump();
}

fn env_dialog(ctx: Ctx) -> AnyElement {
    let tab = ctx.state.with(|s| s.env_tab);
    let envs = ctx.state.with(|s| s.ws.environments.clone());
    let selected = ctx.state.with(|s| s.env_selected);
    let global_count = ctx.state.with(|s| s.ws.global_vars.len());
    let param_count = ctx.state.with(|s| s.ws.global_params.len());

    let mut nav = view().flex_col().gap(px(2.0));
    nav = nav
        .child(view().px(px(4.0)).pb(px(3.0)).child(ui::caption("全局")))
        .child(env_nav_item(
            ctx,
            None,
            "全局变量",
            icons::Database,
            tab == EnvTab::GlobalVars,
            global_count,
            move || {
                ctx.state.with(|s| s.env_tab = EnvTab::GlobalVars);
                ctx.bump();
            },
        ))
        .child(env_nav_item(
            ctx,
            None,
            "全局参数",
            icons::Sliders,
            tab == EnvTab::GlobalParams,
            param_count,
            move || {
                ctx.state.with(|s| s.env_tab = EnvTab::GlobalParams);
                ctx.bump();
            },
        ))
        .child(
            view()
                .px(px(9.0))
                .py(px(5.0))
                .rounded(px(ui::round(5.0)))
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .child(ui::icon(icons::Layers, 13.0, ui::muted()))
                .child(
                    text("Vault Secrets")
                        .flex_1()
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::muted()),
                )
                .child(ui::badge("占位", ui::muted())),
        )
        .child(
            view()
                .px(px(4.0))
                .pt(px(10.0))
                .pb(px(3.0))
                .flex_row()
                .items_center()
                .child(view().flex_1().child(ui::caption("环境")))
                .child(
                    view()
                        .w(px(20.0))
                        .h(px(20.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(ui::round(4.0)))
                        .hover(|s| s.bg(ui::tok("muted")))
                        .on_press(move || {
                            let new_id = ctx.state.with(|s| {
                                let id = s.ws.alloc_id();
                                let name = s.ws.unique_environment_name("新环境");
                                s.ws.environments.push(crate::model::Environment {
                                    id,
                                    name,
                                    vars: vec![KvRow::new(
                                        "baseUrl",
                                        "https://api.example.com",
                                        "接口根地址",
                                    )],
                                });
                                s.env_selected = Some(id);
                                s.env_tab = EnvTab::Environment;
                                s.ws.active_env = Some(id);
                                s.touch();
                                id
                            });
                            ctx.env_menu.set(None);
                            ctx.dialog.set(Dialog::RenameEnv {
                                id: new_id,
                                back: true,
                            });
                            ctx.bump();
                        })
                        .child(ui::icon(icons::Plus, 11.0, ui::primary())),
                ),
        );
    for env in &envs {
        let id = env.id;
        let name = env.name.clone();
        let is_active = ctx
            .state
            .with(|s| s.ws.active_env == Some(id))
            .then(|| "当前".to_string());
        nav = nav.child(env_nav_item(
            ctx,
            Some(id),
            &name,
            icons::Globe,
            tab == EnvTab::Environment && selected == Some(id),
            0,
            move || {
                ctx.state.with(|s| {
                    s.env_selected = Some(id);
                    s.env_tab = EnvTab::Environment;
                });
                ctx.bump();
            },
        ));
        let _ = is_active;
    }
    if envs.is_empty() {
        nav = nav.child(view().px(px(9.0)).py(px(6.0)).child(ui::hint("还没有环境")));
    }

    let pane: AnyElement = match tab {
        EnvTab::GlobalVars => global_vars_pane(ctx),
        EnvTab::GlobalParams => global_params_pane(ctx),
        EnvTab::Environment => env_edit_pane(ctx),
    };

    let card = overlay_card(900.0);
    card.child(
        view()
            .flex_col()
            .gap(px(12.0))
            .child(dialog_title(
                "环境管理",
                "全局变量与全局参数对所有环境生效；环境自己的变量优先",
                ctx,
            ))
            .child(
                view()
                    .h(px(520.0))
                    .flex_row()
                    .gap(px(12.0))
                    .child(
                        view()
                            .w(px(196.0))
                            .flex_col()
                            .gap(px(1.0))
                            .p(px(8.0))
                            .rounded(px(ui::round(9.0)))
                            .bg(ui::tok("muted"))
                            .child(scroll().flex_1().child(nav)),
                    )
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .rounded(px(ui::round(9.0)))
                            .border(px(1.0))
                            .border_color(ui::line())
                            .child(scroll().flex_1().child(view().p(px(14.0)).child(pane))),
                    ),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::hint(
                        "右键环境可重命名、复制、导出或删除 · 修改立即保存",
                    ))
                    .child(view().flex_1())
                    .child(ui::outline_button("保存并关闭", move || {
                        ctx.save();
                        ctx.dialog.set(Dialog::None);
                        ctx.toast("环境与全局配置已保存", ToastKind::Success);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("保存", move || {
                        ctx.save();
                        ctx.toast("已保存", ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn env_nav_item(
    ctx: Ctx,
    env: Option<Id>,
    label: &str,
    icon: nsh_icon::Icon,
    active: bool,
    count: usize,
    on_press: impl Fn() + 'static,
) -> View {
    let mut item = view()
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(ui::round(6.0)))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .bg(if active {
            ui::card()
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|s| s.bg(ui::card()))
        .on_press(on_press)
        .child(ui::icon(
            icon,
            13.0,
            if active { ui::primary() } else { ui::muted() },
        ))
        .child(
            text(label.to_string())
                .flex_1()
                .number_of_lines(1)
                .text_size(px(ui::font(12.0)))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { ui::ink() } else { ui::muted() }),
        )
        .when(count > 0, |v| {
            v.child(ui::badge(count.to_string(), ui::muted()))
        });
    if let Some(id) = env {
        item = item.on_context_menu(move |event: &ContextMenuEvent| {
            ctx.env_menu
                .set(Some((id, event.page_position.x.0, event.page_position.y.0)));
            ctx.bump();
        });
    }
    item
}

/// 全局变量: project-wide names shared by every environment. The debugger
/// reads an environment value first and falls back to this list.
fn global_vars_pane(ctx: Ctx) -> AnyElement {
    let rows = ctx.state.with(|s| s.ws.global_vars.clone());
    let mut list = view().flex_col().gap(px(4.0));
    list = list
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    text("全局变量")
                        .text_size(px(ui::font(15.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink()),
                )
                .child(ui::badge("项目内共享", ui::primary()))
                .child(view().flex_1())
                .child(ui::hint("在示例值里写 {{变量名}}，调试时自动读取")),
        )
        .child(ui::hint(
            "环境变量优先；当前环境没有同名变量时读取这里的值。变量值里还可以再引用其他变量。",
        ))
        .child(
            view()
                .h(px(28.0))
                .px(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .bg(ui::tok("muted"))
                .rounded(px(ui::round(5.0)))
                .child(view().w(px(190.0)).child(ui::caption("变量名")))
                .child(view().flex_1().child(ui::caption("值")))
                .child(view().w(px(190.0)).child(ui::caption("说明")))
                .child(view().w(px(24.0))),
        );
    for (index, row) in rows.iter().enumerate() {
        let key = row.key.clone();
        let value = row.value.clone();
        let desc = row.desc.clone();
        list = list.child(
            view()
                .h(px(32.0))
                .px(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    input()
                        .w(px(190.0))
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("变量名")
                        .placeholder_color(ui::muted().light)
                        .value(key)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(r) = s.ws.global_vars.get_mut(index) {
                                    r.key = text.to_string();
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(
                    input()
                        .flex_1()
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("值，可写 {{另一个变量}}")
                        .placeholder_color(ui::muted().light)
                        .value(value)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(r) = s.ws.global_vars.get_mut(index) {
                                    r.value = text.to_string();
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(
                    input()
                        .w(px(190.0))
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::muted())
                        .placeholder("说明")
                        .placeholder_color(ui::muted().light)
                        .value(desc)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(r) = s.ws.global_vars.get_mut(index) {
                                    r.desc = text.to_string();
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(view().w(px(24.0)).child(ui::icon_button(
                    icons::Close,
                    "删除变量",
                    move || {
                        ctx.state.with(|s| {
                            if index < s.ws.global_vars.len() {
                                s.ws.global_vars.remove(index);
                                s.touch();
                            }
                        });
                        ctx.bump();
                    },
                ))),
        );
    }
    list = list.child(
        view()
            .h(px(30.0))
            .px(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(5.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    s.ws.global_vars.push(KvRow::empty());
                    s.touch();
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::primary()))
            .child(
                text("添加变量")
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::primary()),
            ),
    );
    list.into_element()
}

/// 全局参数: Header / Cookie / Query / Body values attached to every request.
fn global_params_pane(ctx: Ctx) -> AnyElement {
    let params = ctx.state.with(|s| s.ws.global_params.clone());
    let project_name = ctx.state.with(|s| s.ws.name.clone());
    let kind = ctx.state.with(|s| s.global_param_kind.clone());
    let counts: Vec<usize> = GLOBAL_PARAM_KINDS
        .iter()
        .map(|location| {
            params
                .iter()
                .filter(|p| p.location.eq_ignore_ascii_case(location))
                .count()
        })
        .collect();
    let mut tabs = view().flex_row().items_center().gap(px(3.0));
    for (index, location) in GLOBAL_PARAM_KINDS.iter().enumerate() {
        let location = location.to_string();
        let target = location.clone();
        let selected = kind.eq_ignore_ascii_case(&location);
        tabs = tabs.child(
            view()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .bg(if selected {
                    ui::primary().opacity(0.12)
                } else {
                    ui::tok("muted")
                })
                .on_press(move || {
                    ctx.state.with(|s| s.global_param_kind = target.clone());
                    ctx.bump();
                })
                .child(
                    text(location.clone())
                        .text_size(px(ui::font(11.5)))
                        .text_color(if selected { ui::primary() } else { ui::muted() }),
                )
                .child(
                    text(counts[index].to_string())
                        .text_size(px(ui::font(10.0)))
                        .text_color(ui::muted()),
                ),
        );
    }

    let enabled_total = params.iter().filter(|p| p.enabled).count();
    let in_tab: Vec<&GlobalParam> = params
        .iter()
        .filter(|p| p.location.eq_ignore_ascii_case(&kind))
        .collect();
    let tab_all_enabled = !in_tab.is_empty() && in_tab.iter().all(|p| p.enabled);
    let tab_has_params = !in_tab.is_empty();
    // The original validates a parameter list before saving: every row needs
    // a name (`commonParameter.title.nameNotNull.message` = "参数名不能为空")
    // and a repeated name is refused (`positionWithNoRepeat` = "存在同名参数，
    // 请修改"); locale.zh-CN @ 0x4E458 area. The settings pane shows the same
    // messages instead of silently dropping the row.
    let empty_name = in_tab.iter().any(|p| p.key.trim().is_empty());
    let mut repeated_name = false;
    for (index, param) in in_tab.iter().enumerate() {
        let name = param.key.trim();
        if name.is_empty() {
            continue;
        }
        if in_tab[..index]
            .iter()
            .any(|earlier| earlier.key.trim() == name)
        {
            repeated_name = true;
            break;
        }
    }
    let toggle_kind = kind.clone();
    let mut list = view().flex_col().gap(px(4.0));
    list = list
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    text("全局参数")
                        .text_size(px(ui::font(15.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink()),
                )
                .child(ui::badge(
                    format!("已启用 {enabled_total} 项"),
                    ui::primary(),
                ))
                .child(ui::badge(
                    if project_name.trim().is_empty() {
                        "当前项目".to_string()
                    } else {
                        project_name
                    },
                    ui::muted(),
                ))
                .child(ui::hint("当前项目内所有接口 · 随每个请求发送"))
                .child(view().flex_1())
                .when(tab_has_params, move |v| {
                    v.child(
                        view()
                            .px(px(7.0))
                            .py(px(3.0))
                            .rounded(px(ui::round(5.0)))
                            .hover(|s| s.bg(ui::tok("muted")))
                            .on_press(move || {
                                ctx.state.with(|s| {
                                    for p in s.ws.global_params.iter_mut() {
                                        if p.location.eq_ignore_ascii_case(&toggle_kind) {
                                            p.enabled = !tab_all_enabled;
                                        }
                                    }
                                    s.touch();
                                });
                                ctx.bump();
                            })
                            .child(
                                text(if tab_all_enabled {
                                    "全部停用"
                                } else {
                                    "全部启用"
                                })
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::primary()),
                            ),
                    )
                })
                .child(ui::hint("接口自己的同名参数优先")),
        )
        .child(tabs)
        .child(
            view()
                .h(px(28.0))
                .px(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .bg(ui::tok("muted"))
                .rounded(px(ui::round(5.0)))
                .child(view().w(px(170.0)).child(ui::caption("参数名")))
                .child(view().w(px(70.0)).child(ui::caption("类型")))
                .child(view().flex_1().child(ui::caption("默认值")))
                .child(view().w(px(55.0)).child(ui::caption("启用")))
                .child(view().w(px(170.0)).child(ui::caption("说明")))
                .child(view().w(px(24.0))),
        );
    let visible: Vec<usize> = params
        .iter()
        .enumerate()
        .filter(|(_, p)| p.location.eq_ignore_ascii_case(&kind))
        .map(|(index, _)| index)
        .collect();
    if visible.is_empty() {
        list = list.child(
            view()
                .p(px(14.0))
                .items_center()
                .justify_center()
                .flex_col()
                .gap(px(4.0))
                .child(ui::hint(format!("还没有 {kind} 全局参数")))
                .child(ui::hint(
                    "点下面的「添加参数」，它会附加到当前项目的每个请求。",
                )),
        );
    }
    for index in visible {
        let param = params[index].clone();
        let enabled = param.enabled;
        let enabled_for_toggle = enabled;
        let key = param.key.clone();
        let value = param.value.clone();
        let desc = param.desc.clone();
        list = list.child(
            view()
                .h(px(32.0))
                .px(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    input()
                        .w(px(170.0))
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("参数名")
                        .placeholder_color(ui::muted().light)
                        .value(key)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(p) = s.ws.global_params.get_mut(index) {
                                    p.key = text.to_string();
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(
                    view().w(px(70.0)).child(
                        text(param.kind.clone())
                            .text_size(px(ui::font(11.0)))
                            .text_color(ui::muted()),
                    ),
                )
                .child(
                    input()
                        .flex_1()
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("默认值，可写 {{变量}}")
                        .placeholder_color(ui::muted().light)
                        .value(value)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(p) = s.ws.global_params.get_mut(index) {
                                    p.value = text.to_string();
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(view().w(px(55.0)).items_center().child(required_checkbox(
                    ctx,
                    enabled,
                    move || {
                        ctx.state.with(|s| {
                            if let Some(p) = s.ws.global_params.get_mut(index) {
                                p.enabled = !enabled_for_toggle;
                                s.touch();
                            }
                        });
                        ctx.bump();
                    },
                )))
                .child(
                    input()
                        .w(px(170.0))
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::muted())
                        .placeholder("说明")
                        .placeholder_color(ui::muted().light)
                        .value(desc)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(p) = s.ws.global_params.get_mut(index) {
                                    p.desc = text.to_string();
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(view().w(px(24.0)).child(ui::icon_button(
                    icons::Close,
                    "删除参数",
                    move || {
                        ctx.state.with(|s| {
                            if index < s.ws.global_params.len() {
                                s.ws.global_params.remove(index);
                                s.touch();
                            }
                        });
                        ctx.bump();
                    },
                ))),
        );
    }
    let mut warnings: Vec<&str> = Vec::new();
    if empty_name {
        warnings.push("参数名不能为空");
    }
    if repeated_name {
        warnings.push("存在同名参数，请修改");
    }
    if !warnings.is_empty() {
        list = list.child(
            view().px(px(6.0)).py(px(2.0)).child(
                text(warnings.join("；"))
                    .text_size(px(ui::font(11.0)))
                    .text_color(ui::primary()),
            ),
        );
    }
    if kind == "Body" {
        // `commonParameter.body.beginnerTips` @ 0x4E458.
        list = list.child(view().px(px(6.0)).py(px(2.0)).child(ui::hint(
            "Body 类型的全局参数仅对 form-data 和 x-www-form-urlencoded 形式请求有效",
        )));
    }
    let add_kind = kind.clone();
    list = list.child(
        view()
            .h(px(30.0))
            .px(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(5.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    s.ws.global_params.push(GlobalParam::empty(&add_kind));
                    s.touch();
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::primary()))
            .child(
                text("添加参数")
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::primary()),
            ),
    );
    list.into_element()
}

/// One environment: name, 前置 URL and its own variables.
fn env_edit_pane(ctx: Ctx) -> AnyElement {
    let selected = ctx
        .state
        .with(|s| s.env_selected.or(s.ws.environments.first().map(|e| e.id)));
    let Some(env) = ctx
        .state
        .with(|s| selected.and_then(|id| s.ws.environments.iter().find(|e| e.id == id).cloned()))
    else {
        return view()
            .items_center()
            .justify_center()
            .flex_col()
            .gap(px(6.0))
            .child(ui::hint("还没有环境"))
            .into_element();
    };
    let is_active = ctx.state.with(|s| s.ws.active_env == Some(env.id));
    let mut vars = view().flex_col().gap(px(4.0));
    vars = vars.child(
        view()
            .h(px(28.0))
            .px(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .bg(ui::tok("muted"))
            .rounded(px(ui::round(5.0)))
            .child(view().w(px(190.0)).child(ui::caption("变量名")))
            .child(view().flex_1().child(ui::caption("值")))
            .child(view().w(px(170.0)).child(ui::caption("说明")))
            .child(view().w(px(24.0))),
    );
    for (index, row) in env.vars.iter().enumerate() {
        if is_base_url_key(&row.key) {
            continue;
        }
        let key = row.key.clone();
        let value = row.value.clone();
        let desc = row.desc.clone();
        vars = vars.child(
            view()
                .h(px(32.0))
                .px(px(6.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    input()
                        .w(px(190.0))
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .value(key)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(e) =
                                    s.ws.environments.iter_mut().find(|e| e.id == env.id)
                                {
                                    if let Some(r) = e.vars.get_mut(index) {
                                        r.key = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(
                    input()
                        .flex_1()
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.5)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .value(value)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(e) =
                                    s.ws.environments.iter_mut().find(|e| e.id == env.id)
                                {
                                    if let Some(r) = e.vars.get_mut(index) {
                                        r.value = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(
                    input()
                        .w(px(170.0))
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::muted())
                        .value(desc)
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(e) =
                                    s.ws.environments.iter_mut().find(|e| e.id == env.id)
                                {
                                    if let Some(r) = e.vars.get_mut(index) {
                                        r.desc = text.to_string();
                                        s.touch();
                                    }
                                }
                            });
                        }),
                )
                .child(view().w(px(24.0)).child(ui::icon_button(
                    icons::Close,
                    "删除变量",
                    move || {
                        ctx.state.with(|s| {
                            if let Some(e) = s.ws.environments.iter_mut().find(|e| e.id == env.id) {
                                if index < e.vars.len() {
                                    e.vars.remove(index);
                                    s.touch();
                                }
                            }
                        });
                        ctx.bump();
                    },
                ))),
        );
    }
    vars = vars.child(
        view()
            .h(px(30.0))
            .px(px(6.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .rounded(px(ui::round(5.0)))
            .hover(|s| s.bg(ui::tok("muted")))
            .on_press(move || {
                ctx.state.with(|s| {
                    if let Some(e) = s.ws.environments.iter_mut().find(|e| e.id == env.id) {
                        e.vars.push(KvRow::empty());
                        s.touch();
                    }
                });
                ctx.bump();
            })
            .child(ui::icon(icons::Plus, 12.0, ui::primary()))
            .child(
                text("添加变量")
                    .text_size(px(ui::font(12.0)))
                    .text_color(ui::primary()),
            ),
    );

    view()
        .flex_col()
        .gap(px(10.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    input()
                        .w(px(240.0))
                        .h(px(32.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(15.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink())
                        .value(env.name.clone())
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(e) =
                                    s.ws.environments.iter_mut().find(|e| e.id == env.id)
                                {
                                    e.name = text.to_string();
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(if is_active {
                    ui::badge("当前环境", ui::tok("success"))
                } else {
                    ui::badge("未启用", ui::muted())
                })
                .child(view().flex_1())
                .when(!is_active, |v| {
                    v.child(ui::outline_button("设为当前环境", move || {
                        ctx.state.with(|s| {
                            s.ws.active_env = Some(env.id);
                            s.touch();
                        });
                        ctx.toast("已切换当前环境", ToastKind::Success);
                        ctx.bump();
                    }))
                }),
        )
        .child(
            view()
                .p(px(10.0))
                .rounded(px(ui::round(8.0)))
                .bg(ui::tok("muted"))
                .flex_col()
                .gap(px(6.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::icon(icons::Globe, 13.0, ui::primary()))
                        .child(
                            text("前置 URL")
                                .text_size(px(ui::font(12.0)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui::ink()),
                        )
                        .child(ui::badge("环境级", ui::primary())),
                )
                .child(
                    input()
                        .h(px(32.0))
                        .w_full()
                        .px(px(9.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::tok("input"))
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder("https://api.example.com")
                        .placeholder_color(ui::muted().light)
                        .value(move || {
                            ctx.rev.get();
                            ctx.state.with(|s| {
                                s.ws.env(env.id)
                                    .map(|e| e.base_url().to_string())
                                    .unwrap_or_default()
                            })
                        })
                        .on_change(move |text: &str| {
                            ctx.state.with(|s| {
                                if let Some(e) =
                                    s.ws.environments.iter_mut().find(|e| e.id == env.id)
                                {
                                    e.set_base_url(text);
                                    s.touch();
                                }
                            });
                        }),
                )
                .child(when(
                    move || {
                        ctx.rev.get();
                        ctx.state.with(|s| {
                            s.ws.env(env.id)
                                .and_then(|e| base_url_warning(e.base_url()))
                                .is_some()
                        })
                    },
                    move || {
                        vec![text(move || {
                            ctx.rev.get();
                            ctx.state
                                .with(|s| {
                                    s.ws.env(env.id)
                                        .and_then(|e| base_url_warning(e.base_url()))
                                        .unwrap_or_default()
                                })
                                .to_string()
                        })
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::tok("warning"))
                        .into_element()]
                    },
                ))
                .child(ui::hint("所有接口的地址都拼在它后面")),
        )
        .child(ui::caption("环境变量"))
        .child(vars)
        .into_element()
}

fn new_api_dialog(ctx: Ctx, folder: Id) -> AnyElement {
    let (folders, name, method) = ctx.state.with(|s| {
        (
            s.ws.folders.clone(),
            "新建接口".to_string(),
            "GET".to_string(),
        )
    });
    let input_name = signal(name);
    let input_method = signal(method);
    let input_folder = signal(folder);
    let card = overlay_card(460.0);
    let mut folder_row = view().flex_row().gap(px(4.0));
    for f in &folders {
        let id = f.id;
        let path = ctx.state.with(|s| s.ws.folder_path(id));
        let label = if path.is_empty() {
            f.name.clone()
        } else {
            path
        };
        folder_row = folder_row.child(
            view()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .bg(move || {
                    if input_folder.get() == id {
                        ui::primary().opacity(0.12)
                    } else {
                        ui::tok("muted")
                    }
                })
                .on_press(move || input_folder.set(id))
                .child(
                    text(label)
                        .text_size(px(ui::font(11.0)))
                        .text_color(move || {
                            if input_folder.get() == id {
                                ui::primary()
                            } else {
                                ui::muted()
                            }
                        }),
                ),
        );
    }
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "新建接口",
                "给它一个名字，稍后可以继续编辑",
                ctx,
            ))
            .child(field_label("名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || input_name.get())
                    .on_change(move |text: &str| input_name.set(text.to_string())),
            )
            .child(field_label("请求方法"))
            .child(
                view()
                    .flex_row()
                    .gap(px(4.0))
                    .child(method_chip(input_method, "GET"))
                    .child(method_chip(input_method, "POST"))
                    .child(method_chip(input_method, "PUT"))
                    .child(method_chip(input_method, "DELETE")),
            )
            .child(field_label("分组"))
            .child(folder_row)
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("创建", move || {
                        let name = input_name.get();
                        let method = input_method.get();
                        let folder = input_folder.get();
                        let mut new_id = 0;
                        ctx.state.with(|s| {
                            if s.ws.modules.is_empty() {
                                s.ws.add_module("默认模块");
                            }
                            let folder = ensure_folder(s, folder);
                            let id = s.ws.alloc_id();
                            new_id = id;
                            let mut api = ApiDef::empty(
                                id,
                                folder,
                                if name.trim().is_empty() {
                                    "新建接口"
                                } else {
                                    name.trim()
                                },
                            );
                            api.method = method;
                            s.ws.apis.push(api);
                            s.tabs.push(TabId::Api(id));
                            s.active = TabId::Api(id);
                            s.rail = Rail::Apis;
                            s.dialog = Dialog::None;
                            s.touch();
                        });
                        ctx.active.set(TabId::Api(new_id));
                        ctx.rail.set(Rail::Apis);
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn method_chip(signal: Signal<String>, method: &'static str) -> View {
    view()
        .px(px(9.0))
        .py(px(4.0))
        .rounded(px(ui::round(5.0)))
        .bg(move || {
            if signal.get() == method {
                ui::primary().opacity(0.12)
            } else {
                ui::tok("muted")
            }
        })
        .on_press(move || signal.set(method.to_string()))
        .child(
            text(method)
                .text_size(px(ui::font(11.0)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if signal.get() == method {
                        ui::primary()
                    } else {
                        ui::muted()
                    }
                }),
        )
}

fn new_folder_dialog(ctx: Ctx, module: Id, parent: Option<Id>) -> AnyElement {
    let name = signal(String::from("新目录"));
    let nested = parent.is_some();
    let card = overlay_card(400.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                if nested {
                    "新建子目录"
                } else {
                    "新建接口目录"
                },
                if nested {
                    "子目录会显示在当前目录下方"
                } else {
                    "目录会显示在所选模块下方"
                },
                ctx,
            ))
            .child(field_label(if nested {
                "子目录名称"
            } else {
                "目录名称"
            }))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("创建目录", move || {
                        let name = name.get();
                        let label = if name.trim().is_empty() {
                            "新目录".to_string()
                        } else {
                            name.trim().to_string()
                        };
                        ctx.state.with(|s| {
                            let module = if s.ws.module(module).is_some() {
                                module
                            } else {
                                s.ws.modules.first().map(|m| m.id).unwrap_or(0)
                            };
                            if module == 0 {
                                return;
                            }
                            let parent = parent.filter(|id| s.ws.folder(*id).is_some());
                            let id = s.ws.alloc_id();
                            s.ws.folders.push(Folder {
                                id,
                                name: label.clone(),
                                expanded: true,
                                description: String::new(),
                                parent,
                                module,
                            });
                            if let Some(m) = s.ws.module_mut(module) {
                                m.expanded = true;
                            }
                            if let Some(parent) = parent {
                                if let Some(f) = s.ws.folder_mut(parent) {
                                    f.expanded = true;
                                }
                            }
                            s.dialog = Dialog::None;
                            s.touch();
                        });
                        ctx.example_draft.set(None);
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast(format!("已创建目录“{label}”"), ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn new_model_dialog(ctx: Ctx, module: Id) -> AnyElement {
    let name = signal(String::from("NewModel"));
    let card = overlay_card(440.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "新建数据模型",
                "数据模型会显示在模块的「数据模型」部分",
                ctx,
            ))
            .child(field_label("模型名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(ui::hint("创建后可以添加字段、查看自动生成的 JSON 结构。"))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("创建模型", move || {
                        let name = name.get();
                        let label = if name.trim().is_empty() {
                            "NewModel".to_string()
                        } else {
                            name.trim().to_string()
                        };
                        let mut new_id = 0;
                        ctx.state.with(|s| {
                            let module = if s.ws.module(module).is_some() {
                                module
                            } else {
                                s.ws.modules.first().map(|m| m.id).unwrap_or(0)
                            };
                            if module == 0 {
                                return;
                            }
                            let id = s.ws.alloc_id();
                            new_id = id;
                            s.ws.data_models.push(DataModel {
                                id,
                                module,
                                name: label.clone(),
                                description: String::new(),
                                fields: vec![ModelField::new("id", "integer")],
                                expanded: true,
                            });
                            if let Some(m) = s.ws.module_mut(module) {
                                m.expanded = true;
                                m.show_models = true;
                            }
                            s.dialog = Dialog::None;
                            s.active = TabId::DataModel(id);
                            if !s.tabs.contains(&TabId::DataModel(id)) {
                                s.tabs.push(TabId::DataModel(id));
                            }
                            s.touch();
                        });
                        if new_id != 0 {
                            ctx.active.set(TabId::DataModel(new_id));
                        }
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast(format!("已创建数据模型“{label}”"), ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn new_component_dialog(ctx: Ctx, module: Id) -> AnyElement {
    let name = signal(String::from("新组件"));
    let selected_group = ctx.state.with(|s| s.dialog_group.clone());
    let mut groups = view().flex_row().flex_wrap().gap(px(4.0));
    for group in COMPONENT_GROUPS {
        let active = selected_group == group;
        groups = groups.child(
            view()
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(ui::round(5.0)))
                .bg(if active {
                    ui::primary().opacity(0.12)
                } else {
                    ui::tok("muted")
                })
                .on_press(move || {
                    ctx.state.with(|s| s.dialog_group = group.to_string());
                    ctx.bump();
                })
                .child(
                    text(group)
                        .text_size(px(ui::font(11.0)))
                        .text_color(if active { ui::primary() } else { ui::muted() }),
                ),
        );
    }
    let card = overlay_card(460.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "新建组件",
                "组件会显示在模块的「组件库」部分",
                ctx,
            ))
            .child(field_label("组件分组"))
            .child(groups)
            .child(field_label("组件名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(ui::hint("创建后可以编辑说明和组件内容（支持 {{变量}}）。"))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("创建组件", move || {
                        let name = name.get();
                        let label = if name.trim().is_empty() {
                            "新组件".to_string()
                        } else {
                            name.trim().to_string()
                        };
                        let mut new_id = 0;
                        ctx.state.with(|s| {
                            let module = if s.ws.module(module).is_some() {
                                module
                            } else {
                                s.ws.modules.first().map(|m| m.id).unwrap_or(0)
                            };
                            if module == 0 {
                                return;
                            }
                            let id = s.ws.alloc_id();
                            new_id = id;
                            let group = s.dialog_group.clone();
                            s.ws.components.push(ComponentDef {
                                id,
                                module,
                                name: label.clone(),
                                group,
                                description: String::new(),
                                body: "{}".to_string(),
                            });
                            if let Some(m) = s.ws.module_mut(module) {
                                m.expanded = true;
                                m.show_components = true;
                            }
                            s.dialog = Dialog::None;
                            s.active = TabId::Component(id);
                            if !s.tabs.contains(&TabId::Component(id)) {
                                s.tabs.push(TabId::Component(id));
                            }
                            s.touch();
                        });
                        if new_id != 0 {
                            ctx.active.set(TabId::Component(new_id));
                        }
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast(format!("已创建组件“{label}”"), ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn new_module_dialog(ctx: Ctx) -> AnyElement {
    let name = signal(String::from("新模块"));
    let card = overlay_card(420.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "新建模块",
                "模块是接口树的最上层，目录和接口都放在模块里",
                ctx,
            ))
            .child(field_label("模块名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(ui::hint(
                "创建后可以在模块里新建目录、导入 OpenAPI/Swagger，或直接添加接口。",
            ))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("创建模块", move || {
                        let name = name.get();
                        let label = if name.trim().is_empty() {
                            "新模块".to_string()
                        } else {
                            name.trim().to_string()
                        };
                        ctx.state.with(|s| {
                            s.ws.add_module(&label);
                            s.import_module = s.ws.modules.last().map(|m| m.id).unwrap_or(0);
                            s.dialog = Dialog::None;
                            s.touch();
                        });
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast(format!("已创建模块“{label}”"), ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn rename_env_dialog(ctx: Ctx, id: Id, back: bool) -> AnyElement {
    let initial = ctx
        .state
        .with(|s| s.ws.env(id).map(|e| e.name.clone()).unwrap_or_default());
    let name = signal(initial);
    let card = overlay_card(400.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "重命名环境",
                "名称会显示在环境列表和顶部环境切换器里",
                ctx,
            ))
            .child(field_label("环境名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(ui::hint(
                "以后也可以随时在环境列表里右键环境，选择「重命名环境」。",
            ))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(if back {
                            Dialog::Environments
                        } else {
                            Dialog::None
                        });
                        ctx.bump();
                    }))
                    .child(ui::primary_button("保存", move || {
                        let name = name.get();
                        ctx.state.with(|s| {
                            if let Some(env) = s.ws.environments.iter_mut().find(|e| e.id == id) {
                                env.name = if name.trim().is_empty() {
                                    "未命名环境".to_string()
                                } else {
                                    name.trim().to_string()
                                };
                                s.touch();
                            }
                            s.dialog = Dialog::None;
                        });
                        ctx.dialog.set(if back {
                            Dialog::Environments
                        } else {
                            Dialog::None
                        });
                        ctx.save();
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn delete_env_dialog(ctx: Ctx, id: Id, back: bool) -> AnyElement {
    let (name, is_active, only_one) = ctx.state.with(|s| {
        (
            s.ws.env(id).map(|e| e.name.clone()).unwrap_or_default(),
            s.ws.active_env == Some(id),
            s.ws.environments.len() <= 1,
        )
    });
    let message = if only_one {
        "这是最后一个环境。删除后接口仍会保留，但请求不再有环境变量。"
    } else if is_active {
        "它是当前环境，删除后会自动切换到另一个环境；接口与测试不会被删除。"
    } else {
        "它的前置 URL 与全部变量会一起删除；接口与测试不会被删除。"
    };
    let card = overlay_card(400.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title("删除环境", message, ctx))
            .child(ui::hint(format!("环境名称：{name}")))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.env_menu.set(None);
                        ctx.dialog.set(if back {
                            Dialog::Environments
                        } else {
                            Dialog::None
                        });
                        ctx.bump();
                    }))
                    .child(ui::primary_button("删除环境", move || {
                        ctx.state.with(|s| {
                            if s.ws.remove_environment(id) {
                                if s.env_selected == Some(id) {
                                    s.env_selected = s.ws.environments.first().map(|e| e.id);
                                }
                                s.touch();
                            }
                        });
                        let active = ctx.state.with(|s| s.active);
                        ctx.active.set(active);
                        ctx.env_menu.set(None);
                        ctx.dialog.set(if back {
                            Dialog::Environments
                        } else {
                            Dialog::None
                        });
                        ctx.save();
                        ctx.toast(format!("已删除环境“{name}”"), ToastKind::Info);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn rename_module_dialog(ctx: Ctx, id: Id) -> AnyElement {
    let initial = ctx
        .state
        .with(|s| s.ws.module(id).map(|m| m.name.clone()).unwrap_or_default());
    let name = signal(initial);
    let card = overlay_card(400.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "重命名模块",
                "名称会显示在左侧接口树的最上层",
                ctx,
            ))
            .child(field_label("模块名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("保存", move || {
                        let name = name.get();
                        ctx.state.with(|s| {
                            if let Some(m) = s.ws.module_mut(id) {
                                m.name = if name.trim().is_empty() {
                                    "未命名模块".to_string()
                                } else {
                                    name.trim().to_string()
                                };
                                s.touch();
                            }
                            s.dialog = Dialog::None;
                        });
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn rename_folder_dialog(ctx: Ctx, id: Id) -> AnyElement {
    let initial = ctx
        .state
        .with(|s| s.ws.folder(id).map(|f| f.name.clone()).unwrap_or_default());
    let name = signal(initial);
    let card = overlay_card(400.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title("重命名分组", "名称会显示在左侧接口树中", ctx))
            .child(field_label("分组名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("保存", move || {
                        let name = name.get();
                        ctx.state.with(|s| {
                            if let Some(f) = s.ws.folders.iter_mut().find(|f| f.id == id) {
                                f.name = name;
                                s.touch();
                            }
                            s.dialog = Dialog::None;
                        });
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn rename_api_dialog(ctx: Ctx, id: Id) -> AnyElement {
    let initial = ctx
        .state
        .with(|s| s.ws.api(id).map(|a| a.name.clone()).unwrap_or_default());
    let name = signal(initial);
    let card = overlay_card(420.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "重命名接口",
                "名称会显示在左侧接口树和文档标题中",
                ctx,
            ))
            .child(field_label("接口名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("保存", move || {
                        let name = name.get();
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(id) {
                                a.name = if name.trim().is_empty() {
                                    "未命名接口".to_string()
                                } else {
                                    name.trim().to_string()
                                };
                                s.touch();
                            }
                            s.dialog = Dialog::None;
                        });
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn move_api_dialog(ctx: Ctx, id: Id) -> AnyElement {
    let (folders, current) = ctx.state.with(|s| {
        (
            s.ws.folders.clone(),
            s.ws.api(id).map(|a| a.folder).unwrap_or(0),
        )
    });
    let selected = signal(current);
    let card = overlay_card(440.0);
    let mut chips = view().flex_row().gap(px(4.0));
    for folder in &folders {
        let fid = folder.id;
        let path = ctx.state.with(|s| s.ws.folder_path(fid));
        let label = if path.is_empty() {
            folder.name.clone()
        } else {
            path
        };
        chips = chips.child(
            view()
                .px(px(9.0))
                .py(px(5.0))
                .rounded(px(ui::round(5.0)))
                .bg(move || {
                    if selected.get() == fid {
                        ui::primary().opacity(0.12)
                    } else {
                        ui::tok("muted")
                    }
                })
                .on_press(move || selected.set(fid))
                .child(
                    text(label)
                        .text_size(px(ui::font(11.5)))
                        .text_color(move || {
                            if selected.get() == fid {
                                ui::primary()
                            } else {
                                ui::muted()
                            }
                        }),
                ),
        );
    }
    let picker: AnyElement = if folders.is_empty() {
        view()
            .child(ui::hint("还没有目录，保存时会自动创建默认目录"))
            .into_element()
    } else {
        chips.into_element()
    };
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title("移动到目录", "选择接口要放进的目录", ctx))
            .child(field_label("目标目录"))
            .child(picker)
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("移动", move || {
                        let target = selected.get();
                        ctx.state.with(|s| {
                            if s.ws.modules.is_empty() {
                                s.ws.add_module("默认模块");
                            }
                            let target = ensure_folder(s, target);
                            if let Some(a) = s.ws.api_mut(id) {
                                a.folder = target;
                            }
                            if let Some(module_id) = s.ws.folder(target).map(|f| f.module) {
                                if let Some(module) = s.ws.module_mut(module_id) {
                                    module.expanded = true;
                                }
                            }
                            s.ws.folders
                                .iter_mut()
                                .filter(|f| f.id == target)
                                .for_each(|f| f.expanded = true);
                            s.touch();
                        });
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast("接口已移动", ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn new_team_dialog(ctx: Ctx) -> AnyElement {
    let name = signal(String::from("新团队"));
    let description = signal(String::new());
    let card = overlay_card(440.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "新建团队",
                "团队用于管理多个项目，成员与项目都归属于团队",
                ctx,
            ))
            .child(field_label("团队名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(field_label("团队说明（可选）"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .placeholder("例如：负责支付与会员业务")
                    .placeholder_color(ui::muted().light)
                    .value(move || description.get())
                    .on_change(move |text: &str| description.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("创建团队", move || {
                        let name = name.get();
                        let description = description.get();
                        let id = ctx.state.with(|s| {
                            let id = s.ws.create_team(
                                if name.trim().is_empty() {
                                    "新团队"
                                } else {
                                    name.trim()
                                },
                                &description,
                            );
                            s.browse_team = id;
                            s.touch();
                            id
                        });
                        let _ = id;
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast("团队已创建", ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn new_project_dialog(ctx: Ctx, team: Id) -> AnyElement {
    let name = signal(String::from("新项目"));
    let description = signal(String::new());
    let team_name = ctx
        .state
        .with(|s| s.ws.team(team).map(|t| t.name.clone()))
        .unwrap_or_else(|| "当前团队".to_string());
    let card = overlay_card(460.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "新建项目",
                "项目里包含模块、接口、数据模型、Mock 与测试场景",
                ctx,
            ))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(9.0))
                    .py(px(5.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::primary().opacity(0.08))
                    .child(ui::icon(icons::Users, 12.0, ui::primary()))
                    .child(
                        text(format!("将创建在「{team_name}」下"))
                            .text_size(px(ui::font(11.0)))
                            .text_color(ui::primary()),
                    ),
            )
            .child(field_label("项目名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(field_label("项目说明（可选）"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .placeholder("例如：面向 App 的账号与订单接口")
                    .placeholder_color(ui::muted().light)
                    .value(move || description.get())
                    .on_change(move |text: &str| description.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("创建并进入", move || {
                        let name = name.get();
                        let description = description.get();
                        ctx.dialog.set(Dialog::None);
                        ctx.create_and_open_project(
                            team,
                            if name.trim().is_empty() {
                                "未命名项目"
                            } else {
                                name.trim()
                            },
                            &description,
                        );
                    })),
            ),
    )
    .into_element()
}

fn edit_project_dialog(ctx: Ctx, id: Id) -> AnyElement {
    let Some(project) = ctx.state.with(|s| s.ws.project(id).cloned()) else {
        return view().into_element();
    };
    let name = signal(project.name.clone());
    let description = signal(project.description.clone());
    let card = overlay_card(460.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "项目设置",
                "修改项目名称和说明，或把项目从团队中删除",
                ctx,
            ))
            .child(field_label("项目名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(field_label("项目说明"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || description.get())
                    .on_change(move |text: &str| description.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::outline_button("删除项目", move || {
                        ctx.dialog.set(Dialog::DeleteProject(id));
                        ctx.bump();
                    }))
                    .child(view().flex_1())
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("保存", move || {
                        let name = name.get();
                        let description = description.get();
                        ctx.state.with(|s| {
                            let active = s.ws.active_project == id;
                            let clean = if name.trim().is_empty() {
                                "未命名项目".to_string()
                            } else {
                                name.trim().to_string()
                            };
                            if let Some(project) = s.ws.project_mut(id) {
                                project.name = clean.clone();
                                project.description = description.trim().to_string();
                                project.updated_at = now_label();
                                project.data.name = clean.clone();
                            }
                            if active {
                                s.ws.name = clean;
                            }
                            s.touch();
                        });
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast("项目已更新", ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn edit_team_dialog(ctx: Ctx, id: Id) -> AnyElement {
    let Some(team) = ctx.state.with(|s| s.ws.team(id).cloned()) else {
        return view().into_element();
    };
    let name = signal(team.name.clone());
    let description = signal(team.description.clone());
    let card = overlay_card(440.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "团队设置",
                "团队名称会显示在项目首页和项目切换器中",
                ctx,
            ))
            .child(field_label("团队名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(field_label("团队说明"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || description.get())
                    .on_change(move |text: &str| description.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::outline_button("删除团队", move || {
                        ctx.dialog.set(Dialog::DeleteTeam(id));
                        ctx.bump();
                    }))
                    .child(view().flex_1())
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("保存", move || {
                        let name = name.get();
                        let description = description.get();
                        ctx.state.with(|s| {
                            if let Some(team) = s.ws.team_mut(id) {
                                team.name = if name.trim().is_empty() {
                                    "我的团队".to_string()
                                } else {
                                    name.trim().to_string()
                                };
                                team.description = description.trim().to_string();
                            }
                            s.touch();
                        });
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast("团队已更新", ToastKind::Success);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn new_suite_dialog(ctx: Ctx) -> AnyElement {
    let name = signal(String::from("新测试场景"));
    let card = overlay_card(420.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(
                "新建测试场景",
                "把几个接口串成一条自动化流程",
                ctx,
            ))
            .child(field_label("场景名称"))
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .value(move || name.get())
                    .on_change(move |text: &str| name.set(text.to_string())),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button("创建", move || {
                        let name = name.get();
                        let mut new_id = 0;
                        ctx.state.with(|s| {
                            let id = s.ws.alloc_id();
                            new_id = id;
                            let api_ids = s.ws.apis.iter().take(1).map(|a| a.id).collect();
                            s.ws.suites.push(TestSuite {
                                id,
                                name: if name.trim().is_empty() {
                                    "新测试场景".to_string()
                                } else {
                                    name.trim().to_string()
                                },
                                description: String::new(),
                                api_ids,
                                assertions: Vec::new(),
                                stop_on_failure: false,
                                last_run_id: None,
                            });
                            s.selected_suite = Some(id);
                            s.tabs.push(TabId::Suite(id));
                            s.active = TabId::Suite(id);
                            s.rail = Rail::Tests;
                            s.dialog = Dialog::None;
                            s.touch();
                        });
                        ctx.active.set(TabId::Suite(new_id));
                        ctx.rail.set(Rail::Tests);
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn about_dialog(ctx: Ctx) -> AnyElement {
    let card = overlay_card(420.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title("关于 RustAPI Studio", "用 Native Shell 与 Rust 构建", ctx))
            .child(ui::body("一个本地优先的接口工作台：导入、调试、断言、Mock 与自动化测试。"))
            .child(ui::hint("界面使用 NSH 原生组件与主题令牌，同一套代码可运行在 macOS、Windows、Linux、iOS、Android 与 Web。"))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("复制 OpenAPI", move || {
                        let value = ctx.state.with(|s| crate::exporter::to_openapi(&s.ws));
                        if let Ok(text) = serde_json::to_string_pretty(&value) {
                            let _ = set_clipboard(text);
                            ctx.toast("OpenAPI 文档已复制", ToastKind::Success);
                        }
                    }))
                    .child(ui::primary_button("知道了", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

/// The explanation shown by the small ⓘ beside "OAS key". The original's
/// tooltip is the locale string `responseExample.oasKey.tips` plus the
/// `OAS-key.png` diagram (2527.4ac45ab4.async.js at 11,974): the same
/// sentence, with a short example map drawn as text instead of the picture.
fn oas_key_help() -> AnyElement {
    let mut code = view()
        .p(px(8.0))
        .rounded(px(ui::round(6.0)))
        .bg(ui::tok("muted"))
        .flex_col()
        .gap(px(1.0));
    for line in [
        "examples:",
        "  foo:",
        "    summary: A foo example",
        "    value:",
        "      foo: bar",
        "  bar:",
        "    summary: A bar example",
        "    value:",
        "      bar: baz",
    ] {
        code = code.child(
            text(line)
                .font_family(ui::mono())
                .text_size(px(ui::font(10.5)))
                .text_color(ui::muted()),
        );
    }
    view()
        .w(px(340.0))
        .p(px(10.0))
        .rounded(px(ui::round(8.0)))
        .bg(ui::card())
        .border(px(1.0))
        .border_color(ui::line())
        .flex_col()
        .gap(px(6.0))
        .child(
            text("该值将在导入和导出 OpenAPI 文件时用作对应的字段名。")
                .text_size(px(ui::font(11.5)))
                .text_color(ui::ink()),
        )
        .child(code)
        .into_element()
}

/// The 添加示例 / 修改示例 dialog. It edits one example's name, JSON body,
/// OAS key and note; the response editor itself stays read-only so the body
/// is never edited in two places at once.
fn response_example_dialog(
    ctx: Ctx,
    api: Id,
    response_index: usize,
    example: Option<usize>,
) -> AnyElement {
    let (
        exists,
        _status,
        initial_name,
        initial_body,
        initial_description,
        initial_key,
        initial_extensions,
        count,
    ) = ctx.state.with(|s| {
        s.ws.api(api)
            .and_then(|a| a.responses.get(response_index))
            .map(|r| {
                let editing = example.and_then(|index| r.examples.get(index));
                (
                    true,
                    r.status,
                    editing.map(|e| e.name.clone()).unwrap_or_default(),
                    editing.map(|e| e.body.clone()).unwrap_or_default(),
                    editing.map(|e| e.description.clone()).unwrap_or_default(),
                    editing.map(|e| e.oas_key.clone()).unwrap_or_default(),
                    editing
                        .map(|e| e.oas_extensions.clone())
                        .unwrap_or_default(),
                    r.examples.len(),
                )
            })
            .unwrap_or((
                false,
                200,
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                0,
            ))
    });
    if !exists {
        return view().into_element();
    }
    let is_new = example.is_none();
    let title: &'static str = if is_new {
        "添加示例"
    } else {
        "修改示例"
    };
    // The draft signal lives on the context, so a redraw from 自动生成 or the
    // description toggle cannot drop what has been typed.
    let show_initial_description = !initial_description.trim().is_empty();
    let show_initial_extensions = !initial_extensions.trim().is_empty();
    let draft = ctx.example_draft.get_untracked().unwrap_or(ExampleDraft {
        name: initial_name,
        body: initial_body,
        description: initial_description,
        oas_key: initial_key,
        oas_extensions: initial_extensions,
        show_description: show_initial_description,
        show_extensions: show_initial_extensions,
    });
    let name = signal(draft.name.clone());
    let body = signal(draft.body.clone());
    let description = signal(draft.description.clone());
    let oas_key = signal(draft.oas_key.clone());
    let oas_extensions = signal(draft.oas_extensions.clone());
    let show_description = signal(draft.show_description);
    let show_extensions = signal(draft.show_extensions);
    // The newer dialog rejects a duplicate OAS key inside the same response
    // (`Duplicate OAS key` validator, 2527.4ac45ab4.async.js at byte 16,308).
    let duplicate_key = move || {
        let key = oas_key.get().trim().to_string();
        if key.is_empty() {
            false
        } else {
            ctx.state.with(|s| {
                s.ws.api(api)
                    .and_then(|a| a.responses.get(response_index))
                    .map(|r| r.oas_key_taken(example, &key))
                    .unwrap_or(false)
            })
        }
    };
    let sync = move || {
        ctx.example_draft.set(Some(ExampleDraft {
            name: name.get(),
            body: body.get(),
            description: description.get(),
            oas_key: oas_key.get(),
            oas_extensions: oas_extensions.get(),
            show_description: show_description.get(),
            show_extensions: show_extensions.get(),
        }));
    };
    // The extensions field is a JSON object; the original parses it and
    // spreads it into the example (`...oasExtensions`, 56,618). A malformed
    // value blocks saving instead of silently dropping it.
    let extensions_invalid = move || {
        let raw = oas_extensions.get().trim().to_string();
        !raw.is_empty()
            && !matches!(
                serde_json::from_str::<serde_json::Value>(&raw),
                Ok(serde_json::Value::Object(_))
            )
    };
    let editor_h = (window().height.0 * 0.34).clamp(180.0, 320.0);

    let close = move || {
        ctx.example_draft.set(None);
        ctx.dialog.set(Dialog::None);
        ctx.state.with(|s| s.dialog = Dialog::None);
        ctx.bump();
    };
    let close_x = move || {
        ctx.example_draft.set(None);
        ctx.dialog.set(Dialog::None);
        ctx.state.with(|s| s.dialog = Dialog::None);
        ctx.bump();
    };

    // The original opens this dialog with Ant Design `size:"720"`
    // (2527.4ac45ab4.async.js at byte 17,743).
    let card = overlay_card(720.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        text(title)
                            .flex_1()
                            .text_size(px(ui::font(16.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ui::ink()),
                    )
                    .child(ui::icon_button(icons::Close, "关闭", close_x)),
            )
            .child(field_label("示例名称"))
            .child(
                input()
                    .w_full()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .placeholder(if is_new {
                        "例如：成功示例"
                    } else {
                        "示例名称"
                    })
                    .value(move || name.get())
                    .on_change(move |text: &str| {
                        name.set(text.to_string());
                        sync();
                    }),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::caption("示例值"))
                    .child(view().flex_1())
                    .child(
                        view()
                            .px(px(6.0))
                            .py(px(3.0))
                            .rounded(px(ui::round(5.0)))
                            .hover(|s| s.bg(ui::tok("muted")))
                            .on_press(move || {
                                let sample = ctx.state.with(|s| {
                                    s.ws.api(api)
                                        .and_then(|a| a.responses.get(response_index))
                                        .map(|r| r.selected_body().to_string())
                                        .unwrap_or_default()
                                });
                                let sample = if sample.trim().is_empty() {
                                    "{\n    \n}".to_string()
                                } else {
                                    // The dialog auto-generates with four spaces
                                    // (75562.4355bffa.async.js at byte 60,370).
                                    crate::mock::format_json_indented(&sample, 4)
                                };
                                body.set(sample.clone());
                                sync();
                                ctx.bump();
                            })
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(3.0))
                                    .child(ui::icon(icons::Refresh, 11.0, ui::primary()))
                                    .child(
                                        text("自动生成")
                                            .text_size(px(ui::font(11.0)))
                                            .text_color(ui::primary()),
                                    ),
                            ),
                    ),
            )
            .child(
                view()
                    .w_full()
                    .h(px(editor_h))
                    .rounded(px(ui::round(7.0)))
                    .border(px(1.0))
                    .border_color(ui::line())
                    .bg(ui::tok("muted"))
                    .child(
                        editor()
                            .language(SharedString::from("json"))
                            .value(move || SharedString::from(body.get()))
                            .on_change(move |text: &SharedString| {
                                body.set(text.to_string());
                                sync();
                            })
                            .line_numbers(true)
                            .soft_wrap(false)
                            .size_full(),
                    ),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .child(ui::caption("OAS key"))
                    .child(
                        view()
                            .tooltip(tooltip().child(oas_key_help()))
                            .child(ui::icon(icons::Info, 12.0, ui::muted())),
                    ),
            )
            .child(
                input()
                    .w_full()
                    .h(px(30.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::line())
                    .text_size(px(ui::font(12.0)))
                    .font_family(ui::mono())
                    .text_color(ui::ink())
                    .placeholder("导出 OpenAPI 时用作示例的键名，可留空")
                    .value(move || oas_key.get())
                    .on_change(move |text: &str| {
                        // The warning below is reactive; rebuilding the
                        // dialog here would replace this input on every
                        // character (and end an IME composition).
                        oas_key.set(text.to_string());
                        sync();
                    }),
            )
            .child(dynamic(move || {
                if duplicate_key() {
                    vec![text("Duplicate OAS key")
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::tok("status-danger"))
                        .into_element()]
                } else {
                    Vec::new()
                }
            }))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        view()
                            .px(px(6.0))
                            .py(px(3.0))
                            .rounded(px(ui::round(5.0)))
                            .hover(|s| s.bg(ui::tok("muted")))
                            .on_press(move || {
                                let next = !show_description.get();
                                show_description.set(next);
                                sync();
                                ctx.bump();
                            })
                            .child(
                                text(if show_description.get() {
                                    "− 描述"
                                } else {
                                    "+ 描述"
                                })
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::primary()),
                            ),
                    )
                    .child(
                        view()
                            .px(px(6.0))
                            .py(px(3.0))
                            .rounded(px(ui::round(5.0)))
                            .hover(|s| s.bg(ui::tok("muted")))
                            .on_press(move || {
                                let next = !show_extensions.get();
                                show_extensions.set(next);
                                sync();
                                ctx.bump();
                            })
                            .child(
                                text(if show_extensions.get() {
                                    "− OAS 扩展"
                                } else {
                                    "+ OAS 扩展"
                                })
                                .text_size(px(ui::font(11.0)))
                                .text_color(ui::primary()),
                            ),
                    )
                    .child(view().flex_1()),
            )
            .when(show_description.get(), |v| {
                v.child(
                    input()
                        .w_full()
                        .h(px(30.0))
                        .px(px(9.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::ink())
                        .placeholder("这组示例的用途，例如：重复请求时返回")
                        .value(move || description.get())
                        .on_change(move |text: &str| {
                            description.set(text.to_string());
                            sync();
                        }),
                )
            })
            .when(show_extensions.get(), |v| {
                v.child(
                    input()
                        .w_full()
                        .h(px(30.0))
                        .px(px(9.0))
                        .rounded(px(ui::round(6.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(move || {
                            if extensions_invalid() {
                                ui::tok("status-danger")
                            } else {
                                ui::line()
                            }
                        })
                        .text_size(px(ui::font(12.0)))
                        .font_family(ui::mono())
                        .text_color(ui::ink())
                        .placeholder(r#"{"x-...": "..."}"#)
                        .value(move || oas_extensions.get())
                        .on_change(move |text: &str| {
                            oas_extensions.set(text.to_string());
                            sync();
                        }),
                )
            })
            .child(dynamic(move || {
                if extensions_invalid() {
                    vec![text("OAS 扩展必须是 JSON 对象")
                        .text_size(px(ui::font(11.0)))
                        .text_color(ui::tok("status-danger"))
                        .into_element()]
                } else {
                    Vec::new()
                }
            }))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(view().flex_1())
                    .child(ui::outline_button("取消", close))
                    .child(ui::primary_button("确定", move || {
                        let key = oas_key.get().trim().to_string();
                        let key_is_taken = !key.is_empty()
                            && ctx.state.with(|s| {
                                s.ws.api(api)
                                    .and_then(|a| a.responses.get(response_index))
                                    .map(|r| r.oas_key_taken(example, &key))
                                    .unwrap_or(false)
                            });
                        if key_is_taken {
                            ctx.bump();
                            return;
                        }
                        let name = name.get().trim().to_string();
                        let name = if name.is_empty() {
                            format!("示例 {}", count + 1)
                        } else {
                            name
                        };
                        // The dialog saves with four spaces: onFinish does
                        // JSON.stringify(JSON.parse(data), null, 4) at
                        // 75562.4355bffa.async.js byte 60,991.
                        let body = {
                            let raw = body.get();
                            if raw.trim().is_empty() {
                                String::new()
                            } else {
                                crate::mock::format_json_indented(&raw, 4)
                            }
                        };
                        let description = description.get().trim().to_string();
                        let oas_key = oas_key.get().trim().to_string();
                        let oas_extensions = oas_extensions.get().trim().to_string();
                        if !oas_extensions.is_empty()
                            && !matches!(
                                serde_json::from_str::<serde_json::Value>(&oas_extensions),
                                Ok(serde_json::Value::Object(_))
                            )
                        {
                            ctx.bump();
                            return;
                        }
                        ctx.state.with(|s| {
                            if let Some(a) = s.ws.api_mut(api) {
                                if let Some(r) = a.responses.get_mut(response_index) {
                                    let target = example
                                        .and_then(|index| {
                                            if index < r.examples.len() {
                                                Some(index)
                                            } else {
                                                None
                                            }
                                        })
                                        .unwrap_or_else(|| {
                                            r.examples.push(ResponseExample::new(&name, &body));
                                            r.examples.len() - 1
                                        });
                                    if let Some(e) = r.examples.get_mut(target) {
                                        e.name = name.clone();
                                        e.body = body.clone();
                                        e.description = description.clone();
                                        e.oas_key = oas_key.clone();
                                        e.oas_extensions = oas_extensions.clone();
                                    }
                                    r.selected_example = target;
                                    if response_index == 0 {
                                        a.response_example = body.clone();
                                        a.mock_body = body.clone();
                                    }
                                    s.dialog = Dialog::None;
                                    s.touch();
                                }
                            }
                        });
                        ctx.dialog.set(Dialog::None);
                        ctx.save();
                        ctx.toast(
                            if is_new {
                                "已添加示例"
                            } else {
                                "示例已保存"
                            },
                            ToastKind::Success,
                        );
                        ctx.bump();
                    })),
            ),
    )
    .into_element()
}

fn confirm_dialog(
    ctx: Ctx,
    title: &'static str,
    message: &'static str,
    action: &'static str,
    on_confirm: impl Fn() + 'static,
) -> AnyElement {
    let card = overlay_card(400.0);
    card.child(
        view()
            .flex_col()
            .gap(px(10.0))
            .child(dialog_title(title, message, ctx))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui::outline_button("取消", move || {
                        ctx.dialog.set(Dialog::None);
                        ctx.bump();
                    }))
                    .child(ui::primary_button(action, on_confirm)),
            ),
    )
    .into_element()
}

fn field_label(label: &'static str) -> View {
    view().child(ui::caption(label))
}

// ---------------------------------------------------------------------------
// Drawer (narrow windows)
// ---------------------------------------------------------------------------

fn drawer(ctx: Ctx) -> AnyElement {
    overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .flex_row()
        .bg(rgba(0x0F172A4D))
        .on_press(move || ctx.drawer.set(false))
        .child(rail(ctx))
        .child(sidebar(ctx))
        .into_element()
}

fn expectation_drawer_host(ctx: Ctx) -> AnyElement {
    dynamic(move || {
        // Only these two decide whether the drawer is rebuilt; reading the
        // draft here would remount every input on each typed character.
        let open = ctx.expect_open.get();
        let _structure = ctx.expect_rev.get();
        let _sample_menu = ctx.expect_example_open.get();
        if !open {
            return Vec::new();
        }
        let Some(draft) = ctx.expect_drawer.get_untracked() else {
            return Vec::new();
        };
        vec![expectation_drawer(ctx, draft)]
    })
    .into_element()
}

fn bump_expectation_shape(ctx: Ctx) {
    ctx.expect_rev.update(|v| *v = v.wrapping_add(1));
}

fn close_expectation_drawer(ctx: Ctx) {
    ctx.expect_open.set(false);
    ctx.expect_example_open.set(false);
    ctx.expect_drawer.set(None);
    bump_expectation_shape(ctx);
}

/// A small square-ish chip used for the drawer's position / comparator
/// choices instead of a nested pop-up that would cover the form.
fn drawer_choice(label: &'static str, selected: bool, on_press: impl Fn() + 'static) -> View {
    view()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(ui::round(5.0)))
        .border(px(1.0))
        .border_color(if selected {
            ui::primary().opacity(0.45)
        } else {
            ui::line()
        })
        .bg(if selected {
            ui::primary().opacity(0.12)
        } else {
            ui::card()
        })
        .on_press(on_press)
        .child(
            text(label)
                .text_size(px(ui::font(10.5)))
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if selected { ui::primary() } else { ui::muted() }),
        )
}

fn drawer_label(text_value: &'static str) -> View {
    view().w(px(52.0)).child(ui::hint(text_value))
}

fn expectation_condition_row(ctx: Ctx, index: usize, condition: &MockCondition) -> View {
    let condition = condition.clone();
    let location = condition.location.clone();
    let comparator = condition.comparator.clone();
    let mut locations = view().flex_row().items_center().gap(px(4.0));
    for choice in ["Query", "Header", "Path", "Body"] {
        let selected = location == choice;
        locations = locations.child(drawer_choice(choice, selected, move || {
            ctx.expect_drawer.update(|d| {
                if let Some(d) = d {
                    if let Some(condition) = d.conditions.get_mut(index) {
                        condition.location = choice.to_string();
                    }
                }
            });
            ctx.bump();
        }));
    }
    let mut comparators = view().flex_row().items_center().gap(px(4.0));
    for choice in ["等于", "不等于", "包含", "存在"] {
        let selected = comparator == choice;
        comparators = comparators.child(drawer_choice(choice, selected, move || {
            ctx.expect_drawer.update(|d| {
                if let Some(d) = d {
                    if let Some(condition) = d.conditions.get_mut(index) {
                        condition.comparator = choice.to_string();
                    }
                }
            });
            ctx.bump();
        }));
    }
    view()
        .p(px(10.0))
        .rounded(px(ui::round(8.0)))
        .bg(ui::tok("muted"))
        .flex_col()
        .gap(px(7.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui::caption(format!("条件 {}", index + 1)))
                .child(view().flex_1())
                .child(ui::icon_button(icons::Close, "删除条件", move || {
                    ctx.expect_drawer.update(|d| {
                        if let Some(d) = d {
                            if index < d.conditions.len() {
                                d.conditions.remove(index);
                            }
                            if d.conditions.is_empty() {
                                d.conditions.push(MockCondition::empty());
                            }
                        }
                    });
                    bump_expectation_shape(ctx);
                    ctx.bump();
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(drawer_label("参数位置"))
                .child(locations),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(drawer_label("参数名"))
                .child(
                    input()
                        .flex_1()
                        .h(px(30.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::ink())
                        .placeholder("例如 limit")
                        .placeholder_color(ui::muted().light)
                        .value(move || {
                            ctx.rev.get();
                            ctx.expect_drawer
                                .get()
                                .and_then(|d| d.conditions.get(index).map(|c| c.key.clone()))
                                .unwrap_or_default()
                        })
                        .on_change(move |text: &str| {
                            ctx.expect_drawer.update(|d| {
                                if let Some(d) = d {
                                    if let Some(condition) = d.conditions.get_mut(index) {
                                        condition.key = text.to_string();
                                    }
                                }
                            });
                        }),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(drawer_label("比较"))
                .child(comparators),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(drawer_label("参数值"))
                .child(
                    input()
                        .flex_1()
                        .h(px(30.0))
                        .px(px(8.0))
                        .rounded(px(ui::round(5.0)))
                        .bg(ui::card())
                        .border(px(1.0))
                        .border_color(ui::line())
                        .text_size(px(ui::font(12.0)))
                        .text_color(ui::ink())
                        .placeholder("期望匹配的值")
                        .placeholder_color(ui::muted().light)
                        .value(move || {
                            ctx.rev.get();
                            ctx.expect_drawer
                                .get()
                                .and_then(|d| d.conditions.get(index).map(|c| c.value.clone()))
                                .unwrap_or_default()
                        })
                        .on_change(move |text: &str| {
                            ctx.expect_drawer.update(|d| {
                                if let Some(d) = d {
                                    if let Some(condition) = d.conditions.get_mut(index) {
                                        condition.value = text.to_string();
                                    }
                                }
                            });
                        }),
                ),
        )
}

/// The right-side drawer opened by + 新建期望 / clicking an expectation row.
fn expectation_drawer(ctx: Ctx, draft: ExpectDraft) -> AnyElement {
    let width = (window().width.0 * 0.46)
        .min(640.0)
        .min(window().width.0 - 32.0)
        .max(320.0);
    let editing = draft.editing.is_some();
    let api_id = draft.api;
    let tab = draft.tab;
    let enabled = draft.enabled;
    let example_anchor = element_ref();
    let example_open = ctx.expect_example_open;

    let mut content = view().flex_col().gap(px(14.0));
    content = content.child(
        view()
            .flex_col()
            .gap(px(5.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(3.0))
                    .child(
                        text("期望名称")
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::ink()),
                    )
                    .child(
                        text("*")
                            .text_size(px(ui::font(11.5)))
                            .text_color(ui::tok("destructive")),
                    ),
            )
            .child(
                input()
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded(px(ui::round(6.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(ui::tok("input"))
                    .text_size(px(ui::font(12.5)))
                    .text_color(ui::ink())
                    .placeholder("给这个期望起个名字")
                    .placeholder_color(ui::muted().light)
                    .value(move || {
                        ctx.rev.get();
                        ctx.expect_drawer.get().map(|d| d.name).unwrap_or_default()
                    })
                    .on_change(move |text: &str| {
                        ctx.expect_drawer.update(|d| {
                            if let Some(d) = d {
                                d.name = text.to_string();
                            }
                        });
                    }),
            ),
    );

    let mut conditions = view().flex_col().gap(px(8.0));
    for (index, condition) in draft.conditions.iter().enumerate() {
        conditions = conditions.child(expectation_condition_row(ctx, index, condition));
    }
    content = content.child(
        view()
            .flex_col()
            .gap(px(8.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(ui::caption("参数条件"))
                    .child(view().flex_1())
                    .child(ui::outline_button("+ 添加条件", move || {
                        ctx.expect_drawer.update(|d| {
                            if let Some(d) = d {
                                d.conditions.push(MockCondition::empty());
                            }
                        });
                        bump_expectation_shape(ctx);
                        ctx.bump();
                    })),
            )
            .child(conditions),
    );

    content = content.child(ui::divider());

    // 返回数据: Body / Headers / 更多设置.
    let mut tabs = view().flex_row().items_center().gap(px(4.0));
    for (index, label) in [(0u8, "Body"), (1, "Headers"), (2, "更多设置")] {
        let selected = tab == index;
        tabs = tabs.child(drawer_choice(label, selected, move || {
            ctx.expect_drawer.update(|d| {
                if let Some(d) = d {
                    d.tab = index;
                }
            });
            bump_expectation_shape(ctx);
            ctx.bump();
        }));
    }
    content = content.child(
        view()
            .flex_col()
            .gap(px(8.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(ui::caption("返回数据"))
                    .child(view().flex_1())
                    .child(tabs)
                    .when(tab == 0, |v| {
                        v.child(ui::outline_button("自动生成", move || {
                            let generated = ctx
                                .state
                                .with(|s| s.ws.api(api_id).map(crate::mock::generated_example));
                            if let Some(body) = generated {
                                ctx.expect_drawer.update(|d| {
                                    if let Some(d) = d {
                                        d.body = body;
                                    }
                                });
                                bump_expectation_shape(ctx);
                                ctx.toast("已生成示例数据", ToastKind::Success);
                                ctx.bump();
                            }
                        }))
                    })
                    .when(tab == 0, |v| {
                        v.child(
                            view()
                                .element_ref(&example_anchor)
                                .h(px(26.0))
                                .px(px(8.0))
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .rounded(px(ui::round(6.0)))
                                .border(px(1.0))
                                .border_color(ui::line())
                                .bg(ui::card())
                                .hover(|s| s.bg(ui::tok("muted")))
                                .on_press(move || {
                                    ctx.expect_example_open.update(|v| *v = !*v);
                                    bump_expectation_shape(ctx);
                                    ctx.bump();
                                })
                                .child(
                                    text("示例数据")
                                        .text_size(px(ui::font(11.0)))
                                        .text_color(ui::ink()),
                                )
                                .child(ui::icon(icons::ChevronDown, 10.0, ui::muted())),
                        )
                    }),
            )
            .when(tab == 0, |v| {
                v.child(
                    view()
                        .w_full()
                        .h(px(220.0))
                        .rounded(px(ui::round(6.0)))
                        .border(px(1.0))
                        .border_color(ui::line())
                        .bg(ui::card())
                        .child(
                            editor()
                                .language(SharedString::from("json"))
                                .value(move || {
                                    ctx.rev.get();
                                    let body =
                                        ctx.expect_drawer.get().map(|d| d.body).unwrap_or_default();
                                    SharedString::from(crate::mock::format_json(&body))
                                })
                                .on_change(move |text: &SharedString| {
                                    ctx.expect_drawer.update(|d| {
                                        if let Some(d) = d {
                                            d.body = text.to_string();
                                        }
                                    });
                                })
                                .line_numbers(true)
                                .soft_wrap(false)
                                .size_full(),
                        ),
                )
            })
            .when(tab == 1, |v| {
                let mut rows = view().flex_col().gap(px(5.0));
                for index in 0..draft.headers.len() {
                    rows = rows.child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                input()
                                    .w(px(150.0))
                                    .h(px(30.0))
                                    .px(px(8.0))
                                    .rounded(px(ui::round(5.0)))
                                    .bg(ui::card())
                                    .border(px(1.0))
                                    .border_color(ui::line())
                                    .text_size(px(ui::font(11.5)))
                                    .text_color(ui::ink())
                                    .placeholder("Header")
                                    .placeholder_color(ui::muted().light)
                                    .value(move || {
                                        ctx.rev.get();
                                        ctx.expect_drawer
                                            .get()
                                            .and_then(|d| {
                                                d.headers.get(index).map(|r| r.key.clone())
                                            })
                                            .unwrap_or_default()
                                    })
                                    .on_change(move |text: &str| {
                                        ctx.expect_drawer.update(|d| {
                                            if let Some(d) = d {
                                                if let Some(row) = d.headers.get_mut(index) {
                                                    row.key = text.to_string();
                                                }
                                            }
                                        });
                                    }),
                            )
                            .child(
                                input()
                                    .flex_1()
                                    .h(px(30.0))
                                    .px(px(8.0))
                                    .rounded(px(ui::round(5.0)))
                                    .bg(ui::card())
                                    .border(px(1.0))
                                    .border_color(ui::line())
                                    .text_size(px(ui::font(11.5)))
                                    .text_color(ui::ink())
                                    .placeholder("值")
                                    .placeholder_color(ui::muted().light)
                                    .value(move || {
                                        ctx.rev.get();
                                        ctx.expect_drawer
                                            .get()
                                            .and_then(|d| {
                                                d.headers.get(index).map(|r| r.value.clone())
                                            })
                                            .unwrap_or_default()
                                    })
                                    .on_change(move |text: &str| {
                                        ctx.expect_drawer.update(|d| {
                                            if let Some(d) = d {
                                                if let Some(row) = d.headers.get_mut(index) {
                                                    row.value = text.to_string();
                                                }
                                            }
                                        });
                                    }),
                            )
                            .child(ui::icon_button(icons::Close, "删除 Header", move || {
                                ctx.expect_drawer.update(|d| {
                                    if let Some(d) = d {
                                        if index < d.headers.len() {
                                            d.headers.remove(index);
                                        }
                                    }
                                });
                                bump_expectation_shape(ctx);
                                ctx.bump();
                            })),
                    );
                }
                v.child(rows).child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(ui::outline_button("+ 添加 Header", move || {
                            ctx.expect_drawer.update(|d| {
                                if let Some(d) = d {
                                    d.headers.push(KvRow::empty());
                                }
                            });
                            bump_expectation_shape(ctx);
                            ctx.bump();
                        }))
                        .child(ui::hint("仅在这个期望匹配时附加到响应")),
                )
            })
            .when(tab == 2, |v| {
                v.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(ui::hint("状态码"))
                                .child(
                                    input()
                                        .w(px(100.0))
                                        .h(px(30.0))
                                        .px(px(8.0))
                                        .rounded(px(ui::round(5.0)))
                                        .bg(ui::card())
                                        .border(px(1.0))
                                        .border_color(ui::line())
                                        .text_size(px(ui::font(12.0)))
                                        .text_color(ui::ink())
                                        .value(move || {
                                            ctx.rev.get();
                                            ctx.expect_drawer
                                                .get()
                                                .map(|d| d.status)
                                                .unwrap_or_default()
                                        })
                                        .on_change(move |text: &str| {
                                            ctx.expect_drawer.update(|d| {
                                                if let Some(d) = d {
                                                    d.status = text.to_string();
                                                }
                                            });
                                        }),
                                ),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(ui::hint("启用"))
                                .child(drawer_choice(
                                    if enabled { "已启用" } else { "已停用" },
                                    enabled,
                                    move || {
                                        ctx.expect_drawer.update(|d| {
                                            if let Some(d) = d {
                                                d.enabled = !d.enabled;
                                            }
                                        });
                                        bump_expectation_shape(ctx);
                                        ctx.bump();
                                    },
                                )),
                        ),
                )
            }),
    );

    let panel = view()
        .w(px(width))
        .h_full()
        .flex_col()
        .bg(ui::card())
        .border_l(px(1.0))
        .border_l_color(ui::line())
        .shadow_lg()
        .child(
            view()
                .h(px(56.0))
                .px(px(16.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    text(if editing {
                        "编辑期望"
                    } else {
                        "新建期望"
                    })
                    .flex_1()
                    .text_size(px(ui::font(15.0)))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ui::ink()),
                )
                .child(ui::icon_button(icons::Close, "关闭", move || {
                    close_expectation_drawer(ctx);
                    ctx.bump();
                })),
        )
        .child(scroll().flex_1().child(view().p(px(16.0)).child(content)))
        .child(
            view()
                .h(px(58.0))
                .px(px(16.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_t(px(1.0))
                .border_t_color(ui::line())
                .when(editing, |v| {
                    v.child(ui::outline_button("删除期望", {
                        let editing_id = draft.editing;
                        move || {
                            if let Some(expectation_id) = editing_id {
                                ctx.state.with(|s| {
                                    if let Some(api) = s.ws.api_mut(api_id) {
                                        api.mock_expectations.retain(|e| e.id != expectation_id);
                                        s.touch();
                                    }
                                    s.sync_mock();
                                });
                            }
                            close_expectation_drawer(ctx);
                            ctx.toast("期望已删除", ToastKind::Info);
                            ctx.bump();
                        }
                    }))
                })
                .child(view().flex_1())
                .child(ui::outline_button("取消", move || {
                    close_expectation_drawer(ctx);
                    ctx.bump();
                }))
                .child(ui::primary_button("保存", move || {
                    let Some(draft) = ctx.expect_drawer.get() else {
                        return;
                    };
                    let name = draft.name.trim().to_string();
                    if name.is_empty() {
                        ctx.toast("请填写期望名称", ToastKind::Error);
                        ctx.bump();
                        return;
                    }
                    let conditions: Vec<MockCondition> = draft
                        .conditions
                        .iter()
                        .filter(|c| !c.key.trim().is_empty())
                        .cloned()
                        .collect();
                    let headers: Vec<KvRow> = draft
                        .headers
                        .iter()
                        .filter(|r| !r.key.trim().is_empty())
                        .cloned()
                        .collect();
                    let status = draft.status.trim().parse::<u16>().unwrap_or(200).max(100);
                    let enabled = draft.enabled;
                    let body = draft.body.clone();
                    let editing_id = draft.editing;
                    ctx.state.with(|s| {
                        let expectation_id = editing_id.unwrap_or_else(|| s.ws.alloc_id());
                        if let Some(api) = s.ws.api_mut(api_id) {
                            if let Some(existing) = api
                                .mock_expectations
                                .iter_mut()
                                .find(|e| e.id == expectation_id)
                            {
                                existing.name = name.clone();
                                existing.conditions = conditions.clone();
                                existing.status = status;
                                existing.body = body.clone();
                                existing.headers = headers.clone();
                                existing.enabled = enabled;
                            } else {
                                api.mock_expectations.push(MockExpectation {
                                    id: expectation_id,
                                    name: name.clone(),
                                    conditions: conditions.clone(),
                                    status,
                                    body: body.clone(),
                                    headers: headers.clone(),
                                    enabled,
                                });
                            }
                            s.touch();
                        }
                        s.sync_mock();
                    });
                    close_expectation_drawer(ctx);
                    ctx.toast("期望已保存", ToastKind::Success);
                    ctx.bump();
                })),
        );

    let mut shell = overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .flex_row()
        .justify_end()
        .bg(rgba(0x0F172A4D))
        .child(panel);
    if example_open.get() {
        shell = shell
            .child(dropdown_scrim(example_open))
            .child(expectation_sample_menu(ctx, api_id, &example_anchor));
    }
    shell.into_element()
}

/// One row of the 示例数据 drop-down: its label and the JSON it inserts.
fn mock_sample_sources(api: &ApiDef) -> Vec<(String, String)> {
    let mut sources = Vec::new();
    for response in &api.responses {
        for example in &response.examples {
            let status = if response.name.trim().is_empty() {
                format!("{}", response.status)
            } else {
                format!("{} {}", response.status, response.name)
            };
            sources.push((
                format!("{} · {}", status, example.name),
                crate::mock::format_json(&example.body),
            ));
        }
    }
    if !api.response_example.trim().is_empty() {
        sources.push((
            "接口响应示例".to_string(),
            crate::mock::format_json(&api.response_example),
        ));
    }
    sources.push((
        "自动生成（优先字段示例值）".to_string(),
        crate::mock::generated_example(api),
    ));
    if !api.mock_body.trim().is_empty() {
        sources.push((
            "当前 Mock 响应".to_string(),
            crate::mock::format_json(&api.mock_body),
        ));
    }
    if let Some(response) = &api.last_response {
        if !response.body.trim().is_empty() {
            sources.push((
                "最近一次调试响应".to_string(),
                crate::mock::format_json(&response.body),
            ));
        }
    }
    let mut seen = std::collections::HashSet::new();
    sources.retain(|(_, body)| seen.insert(body.clone()));
    sources
}

/// The 示例数据 pop-up on the right of the expectation drawer's Body line.
fn expectation_sample_menu(ctx: Ctx, api_id: Id, anchor: &ElementRef) -> AnyElement {
    let sources = ctx.state.with(|s| {
        s.ws.api(api_id)
            .map(mock_sample_sources)
            .unwrap_or_default()
    });
    let mut card = view().p(px(4.0)).flex_col().gap(px(1.0));
    card = card.child(
        view()
            .px(px(8.0))
            .py(px(4.0))
            .child(ui::caption("选择示例数据")),
    );
    if sources.is_empty() {
        card = card.child(view().p(px(8.0)).child(ui::hint("这个接口还没有示例数据")));
    }
    for (label, body) in sources {
        let preview = body
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(42)
            .collect::<String>();
        card = card.child(
            view()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(ui::round(5.0)))
                .flex_col()
                .gap(px(2.0))
                .hover(|s| s.bg(ui::tok("muted")))
                .on_press(move || {
                    let body = body.clone();
                    ctx.expect_drawer.update(|d| {
                        if let Some(d) = d {
                            d.body = body.clone();
                        }
                    });
                    ctx.expect_example_open.set(false);
                    bump_expectation_shape(ctx);
                    ctx.toast("已填入示例数据", ToastKind::Success);
                    ctx.bump();
                })
                .child(
                    text(label)
                        .text_size(px(ui::font(11.5)))
                        .text_color(ui::ink()),
                )
                .child(
                    text(preview)
                        .number_of_lines(1)
                        .text_size(px(ui::font(10.0)))
                        .font_family(ui::mono())
                        .text_color(ui::muted()),
                ),
        );
    }
    dropdown_panel(anchor, Align::End, 360.0, card)
}

/// Open the right-side 新建/编辑用例 form. Kept outside the case list so
/// filtering by group cannot dismiss the form the person is filling in.
fn open_case_drawer(ctx: Ctx, api_id: Id, case_id: Id) {
    ctx.case_drawer.set(Some((api_id, case_id)));
    ctx.case_open.set(true);
    ctx.bump();
}

fn close_case_drawer(ctx: Ctx) {
    ctx.case_open.set(false);
    ctx.case_drawer.set(None);
    ctx.bump();
}

fn case_drawer_host(ctx: Ctx) -> AnyElement {
    dynamic(move || {
        if !ctx.case_open.get() {
            return Vec::new();
        }
        // Typing in a field does not bump the revision, but choosing a group,
        // adding a parameter row or running does; redraw then so the chips and
        // rows reflect the saved case.
        ctx.rev.get();
        let Some((api_id, case_id)) = ctx.case_drawer.get_untracked() else {
            return Vec::new();
        };
        let case = ctx.state.with(|s| {
            s.ws.api(api_id)
                .and_then(|api| api.cases.iter().find(|case| case.id == case_id))
                .cloned()
        });
        match case {
            Some(case) => vec![case_drawer_panel(ctx, api_id, &case)],
            None => Vec::new(),
        }
    })
    .into_element()
}

fn case_drawer_panel(ctx: Ctx, api_id: Id, case: &ApiCase) -> AnyElement {
    let width = (window().width.0 * 0.52)
        .min(700.0)
        .min(window().width.0 - 24.0)
        .max(340.0);
    let group = case.group.clone();
    let panel = view()
        .w(px(width))
        .h_full()
        .flex_col()
        .bg(ui::card())
        .border_l(px(1.0))
        .border_l_color(ui::line())
        .shadow_lg()
        .child(
            view()
                .h(px(58.0))
                .px(px(16.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    view()
                        .flex_1()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            text("测试用例")
                                .text_size(px(ui::font(15.0)))
                                .font_weight(FontWeight::BOLD)
                                .text_color(ui::ink()),
                        )
                        .child(ui::hint("修改会立即保存在这个接口下")),
                )
                .child(ui::badge(group, ui::muted()))
                .child(ui::icon_button(
                    icons::Close,
                    "关闭用例抽屉",
                    move || {
                        close_case_drawer(ctx);
                    },
                )),
        )
        .child(
            scroll()
                .flex_1()
                .child(view().p(px(16.0)).child(case_editor(ctx, api_id, case))),
        )
        .child(
            view()
                .h(px(56.0))
                .px(px(16.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_t(px(1.0))
                .border_t_color(ui::line())
                .child(ui::hint("切到其他分组不会关闭这个抽屉"))
                .child(view().flex_1())
                .child(ui::outline_button("关闭", move || {
                    close_case_drawer(ctx);
                }))
                .child(ui::primary_button("保存", move || {
                    ctx.save();
                    close_case_drawer(ctx);
                    ctx.toast("测试用例已保存", ToastKind::Success);
                })),
        );

    overlay()
        .absolute()
        .inset(px(0.0))
        .w_full()
        .h_full()
        .flex_row()
        .justify_end()
        .bg(rgba(0x0F172A4D))
        .child(panel)
        .into_element()
}

fn toast_host(ctx: Ctx) -> impl IntoElement {
    dynamic(move || {
        let Some(toast) = ctx.toast.get() else {
            return Vec::new();
        };
        let (bg, fg, icon) = match toast.kind {
            ToastKind::Success => (ui::tok("success"), ui::tok("success"), icons::Check),
            ToastKind::Error => (ui::tok("destructive"), ui::tok("destructive"), icons::Close),
            ToastKind::Info => (ui::tok("info"), ui::tok("info"), icons::Zap),
        };
        vec![overlay()
            .absolute()
            .inset(px(0.0))
            .w_full()
            .h_full()
            .pointer_events(PointerEvents::None)
            .child(
                view()
                    .absolute()
                    .right(px(18.0))
                    .bottom(px(18.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(ui::round(8.0)))
                    .bg(ui::card())
                    .border(px(1.0))
                    .border_color(bg.opacity(0.35))
                    .shadow_md()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .child(ui::icon(icon, 14.0, fg))
                    .child(
                        text(toast.text)
                            .text_size(px(ui::font(12.0)))
                            .text_color(ui::ink()),
                    ),
            )
            .into_element()]
    })
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

fn send_request(ctx: Ctx, id: Id) {
    let (api, env, global_params) = ctx.state.with(|s| {
        (
            s.ws.api(id).cloned(),
            s.ws.request_environment(),
            s.ws.global_params.clone(),
        )
    });
    let Some(api) = api else { return };
    let timeout_ms = api.timeout_ms.max(1_000);
    let token = ctx.state.with(|s| s.begin_request(id, timeout_ms));
    ctx.bump();
    let request = crate::http::prepare_with(&api, env.as_ref(), &global_params);
    // Snapshot the attempt before handing it to the worker. Prepared requests
    // keep the actual headers and final address; a preparation failure still
    // lists the parameters, headers and body the person meant to send, which
    // is what makes the error understandable in 请求历史.
    let sent = match &request {
        Ok(prepared) => SentRequest::from_prepared(&api, env.as_ref(), &global_params, prepared),
        Err(_) => SentRequest::from_api(&api, env.as_ref(), &global_params),
    };
    let name = api.name.clone();
    let history_sent = sent.clone();
    ctx.state.with(|s| {
        if let Some(api) = s.ws.api_mut(id) {
            api.last_sent = Some(sent);
        }
    });
    // The task is detached from the button that started it: a view that goes
    // away must not cancel the request and leave the interface stuck.
    Owner::detached().run(move || {
        spawn(async move {
            let attempt_started = Instant::now();
            let result: Result<ResponseData, RequestError> = match request {
                Ok(request) => {
                    let request_url = request.url.clone();
                    match blocking(move || crate::http::send_prepared_detailed(&request)).await {
                        Ok(Ok(mut response)) => {
                            response.url = request_url;
                            Ok(response)
                        }
                        Ok(Err(failure)) => Err(failure),
                        Err(error) => {
                            let mut failure =
                                crate::http::failure_from_text(format!("请求任务失败：{error}"));
                            failure.elapsed_ms = attempt_started.elapsed().as_millis() as u64;
                            Err(failure)
                        }
                    }
                }
                Err(error) => Err(crate::http::prepare_failure(error)),
            };
            let mut history_saved = true;
            ctx.state.with(|s| {
                // A newer send for this interface owns the response pane.
                let newest = s.end_request(token);
                if !newest {
                    return;
                }
                match result {
                    Ok(response) => {
                        if let Some(api) = s.ws.api_mut(id) {
                            api.last_response = Some(response.clone());
                            api.last_error = None;
                            api.last_failure = None;
                        }
                        let history_id = s.ws.alloc_id();
                        history_saved = s.ws.add_history(HistoryEntry {
                            id: history_id,
                            api_id: id,
                            name,
                            method: history_sent.method.clone(),
                            url: response.url.clone(),
                            status: Some(response.status),
                            time_ms: response.time_ms,
                            size: response.size,
                            at: now_label(),
                            error: None,
                            response: Some(response),
                            sent: Some(history_sent),
                            error_detail: None,
                        });
                        s.touch();
                    }
                    Err(failure) => {
                        let headline = failure.headline();
                        if let Some(api) = s.ws.api_mut(id) {
                            // The pane must describe this attempt, not the last
                            // successful one: a stale body under a 发送失败
                            // badge would hide the error the person is after.
                            api.last_response = None;
                            api.last_error = Some(headline.clone());
                            api.last_failure = Some(failure.clone());
                        }
                        let history_id = s.ws.alloc_id();
                        s.ws.add_history(HistoryEntry {
                            id: history_id,
                            api_id: id,
                            name,
                            method: history_sent.method.clone(),
                            url: history_sent.url.clone(),
                            status: None,
                            time_ms: failure.elapsed_ms,
                            size: 0,
                            at: now_label(),
                            error: Some(headline),
                            response: None,
                            sent: Some(history_sent),
                            error_detail: Some(failure),
                        });
                        s.touch();
                    }
                }
            });
            if !history_saved {
                // The original refuses to store a row over 2 MiB and tells the
                // person (requestHistory.oversize); otherwise a very large
                // response would silently vanish from 请求历史.
                ctx.toast(
                    "本次请求与响应内容过大，不会自动保存至「请求历史」中",
                    ToastKind::Info,
                );
            }
            ctx.save();
            ctx.bump();
        });
    });
}

fn case_api(api: &ApiDef, case: &ApiCase) -> ApiDef {
    let mut request_api = api.clone();
    if !case.url.trim().is_empty() {
        request_api.url = case.url.clone();
    }
    request_api.params = case.params.clone();
    request_api.headers = case.headers.clone();
    request_api.body = case.body.clone();
    request_api.body_mode = case.body_mode;
    request_api.body_rows = case.body_rows.clone();
    request_api.auth = case.auth.clone();
    // The case owns its Cookie tab; the interface's rows were replaced by the
    // case's in the block below, so don't pack the inherited list twice.
    request_api.cookies = Vec::new();
    if !case.body.trim().is_empty() && request_api.body_mode == BodyMode::None {
        request_api.body_mode = BodyMode::Json;
    }
    // Cookie rows travel as one Cookie header, the way the original packs the
    // case's Cookie tab into the request.
    let cookies = case
        .cookies
        .iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
        .map(|row| format!("{}={}", row.key.trim(), row.value.trim()))
        .collect::<Vec<_>>()
        .join("; ");
    if !cookies.is_empty() {
        if let Some(row) = request_api
            .headers
            .iter_mut()
            .find(|row| row.key.eq_ignore_ascii_case("cookie"))
        {
            if row.value.trim().is_empty() {
                row.value = cookies;
            } else {
                row.value = format!("{}; {}", row.value.trim(), cookies);
            }
        } else {
            request_api.headers.push(KvRow::new("Cookie", &cookies, ""));
        }
    }
    request_api
}

fn run_case(ctx: Ctx, api_id: Id, case_id: Id) {
    let Some((api, case, env, global_params)) = ctx.state.with(|s| {
        let api = s.ws.api(api_id).cloned()?;
        let case = api.cases.iter().find(|c| c.id == case_id).cloned()?;
        Some((
            api,
            case,
            s.ws.request_environment(),
            s.ws.global_params.clone(),
        ))
    }) else {
        return;
    };
    let request_api = case_api(&api, &case);
    let assertions = if case.assertions.is_empty() {
        api.tests.clone()
    } else {
        case.assertions.clone()
    };
    let token = ctx
        .state
        .with(|s| s.begin_request(api_id, api.timeout_ms.max(1_000)));
    ctx.bump();
    let request = crate::http::prepare_with(&request_api, env.as_ref(), &global_params);
    let sent = match &request {
        Ok(prepared) => {
            SentRequest::from_prepared(&request_api, env.as_ref(), &global_params, prepared)
        }
        Err(_) => SentRequest::from_api(&request_api, env.as_ref(), &global_params),
    };
    let interface_name = api.name.clone();
    Owner::detached().run(move || {
        spawn(async move {
            let attempt_started = Instant::now();
            let result: Result<ResponseData, RequestError> = match request {
                Ok(request) => {
                    let request_url = request.url.clone();
                    match blocking(move || crate::http::send_prepared_detailed(&request)).await {
                        Ok(Ok(mut response)) => {
                            response.url = request_url;
                            Ok(response)
                        }
                        Ok(Err(failure)) => Err(failure),
                        Err(error) => {
                            let mut failure =
                                crate::http::failure_from_text(format!("请求任务失败：{error}"));
                            failure.elapsed_ms = attempt_started.elapsed().as_millis() as u64;
                            Err(failure)
                        }
                    }
                }
                Err(error) => Err(crate::http::prepare_failure(error)),
            };
            ctx.state.with(|s| {
                let newest = s.end_request(token);
                if !newest {
                    return;
                }
                match result {
                    Ok(response) => {
                        let checks: Vec<CheckResult> =
                            assertions.iter().map(|a| evaluate(a, &response)).collect();
                        let passed = checks.iter().all(|c| c.passed);
                        if let Some(case) =
                            s.ws.api_mut(api_id)
                                .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                        {
                            case.last_response = Some(response.clone());
                            case.last_passed = Some(passed);
                            case.last_checked = format!("{} ms", response.time_ms);
                        }
                        let history_id = s.ws.alloc_id();
                        s.ws.add_history(HistoryEntry {
                            id: history_id,
                            api_id,
                            name: interface_name,
                            method: sent.method.clone(),
                            url: response.url.clone(),
                            status: Some(response.status),
                            time_ms: response.time_ms,
                            size: response.size,
                            at: now_label(),
                            error: None,
                            response: Some(response),
                            sent: Some(sent),
                            error_detail: None,
                        });
                        s.touch();
                    }
                    Err(failure) => {
                        let headline = failure.headline();
                        if let Some(case) =
                            s.ws.api_mut(api_id)
                                .and_then(|a| a.cases.iter_mut().find(|c| c.id == case_id))
                        {
                            case.last_response = None;
                            case.last_passed = Some(false);
                            case.last_checked = format!("请求失败：{}", failure.kind);
                        }
                        let history_id = s.ws.alloc_id();
                        s.ws.add_history(HistoryEntry {
                            id: history_id,
                            api_id,
                            name: interface_name,
                            method: sent.method.clone(),
                            url: sent.url.clone(),
                            status: None,
                            time_ms: failure.elapsed_ms,
                            size: 0,
                            at: now_label(),
                            error: Some(headline),
                            response: None,
                            sent: Some(sent),
                            error_detail: Some(failure),
                        });
                        s.touch();
                    }
                }
            });
            ctx.save();
            ctx.bump();
        });
    });
}

fn run_all_cases(ctx: Ctx, api_id: Id) {
    let Some((api, cases, env, global_params)) = ctx.state.with(|s| {
        let api = s.ws.api(api_id).cloned()?;
        let cases = api.cases.clone();
        Some((
            api,
            cases,
            s.ws.request_environment(),
            s.ws.global_params.clone(),
        ))
    }) else {
        return;
    };
    if cases.is_empty() {
        ctx.toast("还没有测试用例", ToastKind::Info);
        return;
    }
    let timeout = api.timeout_ms.max(1_000) * cases.len() as u64 + 30_000;
    let token = ctx.state.with(|s| s.begin_request(api_id, timeout));
    ctx.toast(format!("开始运行 {} 个用例", cases.len()), ToastKind::Info);
    ctx.bump();
    Owner::detached().run(move || {
        spawn(async move {
            for case in cases {
                let request_api = case_api(&api, &case);
                let assertions = if case.assertions.is_empty() {
                    api.tests.clone()
                } else {
                    case.assertions.clone()
                };
                let attempt_started = Instant::now();
                let request = crate::http::prepare_with(&request_api, env.as_ref(), &global_params);
                let sent = match &request {
                    Ok(prepared) => SentRequest::from_prepared(
                        &request_api,
                        env.as_ref(),
                        &global_params,
                        prepared,
                    ),
                    Err(_) => SentRequest::from_api(&request_api, env.as_ref(), &global_params),
                };
                let result: Result<ResponseData, RequestError> = match request {
                    Ok(request) => {
                        let request_url = request.url.clone();
                        match blocking(move || crate::http::send_prepared_detailed(&request)).await
                        {
                            Ok(Ok(mut response)) => {
                                response.url = request_url;
                                Ok(response)
                            }
                            Ok(Err(failure)) => Err(failure),
                            Err(error) => {
                                let mut failure = crate::http::failure_from_text(format!(
                                    "请求任务失败：{error}"
                                ));
                                failure.elapsed_ms = attempt_started.elapsed().as_millis() as u64;
                                Err(failure)
                            }
                        }
                    }
                    Err(error) => Err(crate::http::prepare_failure(error)),
                };
                match result {
                    Ok(response) => {
                        let checks: Vec<CheckResult> =
                            assertions.iter().map(|a| evaluate(a, &response)).collect();
                        let passed = checks.iter().all(|c| c.passed);
                        ctx.state.with(|s| {
                            if let Some(case) =
                                s.ws.api_mut(api_id)
                                    .and_then(|a| a.cases.iter_mut().find(|c| c.id == case.id))
                            {
                                case.last_response = Some(response.clone());
                                case.last_passed = Some(passed);
                                case.last_checked = format!("{} ms", response.time_ms);
                            }
                            let history_id = s.ws.alloc_id();
                            s.ws.add_history(HistoryEntry {
                                id: history_id,
                                api_id,
                                name: api.name.clone(),
                                method: sent.method.clone(),
                                url: response.url.clone(),
                                status: Some(response.status),
                                time_ms: response.time_ms,
                                size: response.size,
                                at: now_label(),
                                error: None,
                                response: Some(response),
                                sent: Some(sent),
                                error_detail: None,
                            });
                            s.touch();
                        });
                    }
                    Err(failure) => {
                        let headline = failure.headline();
                        ctx.state.with(|s| {
                            if let Some(case) =
                                s.ws.api_mut(api_id)
                                    .and_then(|a| a.cases.iter_mut().find(|c| c.id == case.id))
                            {
                                case.last_response = None;
                                case.last_passed = Some(false);
                                case.last_checked = format!("请求失败：{}", failure.kind);
                            }
                            let history_id = s.ws.alloc_id();
                            s.ws.add_history(HistoryEntry {
                                id: history_id,
                                api_id,
                                name: api.name.clone(),
                                method: sent.method.clone(),
                                url: sent.url.clone(),
                                status: None,
                                time_ms: failure.elapsed_ms,
                                size: 0,
                                at: now_label(),
                                error: Some(headline),
                                response: None,
                                sent: Some(sent),
                                error_detail: Some(failure),
                            });
                            s.touch();
                        });
                    }
                }
                ctx.bump();
            }
            ctx.state.with(|s| {
                s.end_request(token);
            });
            ctx.toast("测试用例运行完成", ToastKind::Success);
            ctx.save();
            ctx.bump();
        });
    });
}

fn run_suite(ctx: Ctx, suite_id: Id) {
    if ctx.state.with(|s| s.running.is_some()) {
        ctx.toast("已有测试正在运行", ToastKind::Info);
        return;
    }
    let (suite, apis, env, global_params) = ctx.state.with(|s| {
        let suite = s.ws.suite(suite_id).cloned();
        let apis = suite
            .as_ref()
            .map(|suite| {
                suite
                    .api_ids
                    .iter()
                    .filter_map(|id| s.ws.api(*id).cloned())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        (
            suite,
            apis,
            s.ws.request_environment(),
            s.ws.global_params.clone(),
        )
    });
    let (Some(suite), global_params) = (suite, global_params) else {
        return;
    };
    if apis.is_empty() {
        ctx.toast("请先为测试场景添加接口步骤", ToastKind::Error);
        return;
    }
    let run_id = ctx.state.with(|s| s.ws.alloc_id());
    let report = RunReport {
        id: run_id,
        suite_id,
        suite_name: suite.name.clone(),
        started_at: now_label(),
        duration_ms: 0,
        status: RunStatus::Running,
        steps: Vec::new(),
    };
    ctx.state.with(|s| {
        s.running = Some(suite_id);
        s.ws.push_run(report);
        s.touch();
    });
    ctx.bump();

    let suite_assertions = suite.assertions.clone();
    let stop_on_failure = suite.stop_on_failure;
    spawn(async move {
        let started = Instant::now();
        let mut steps = Vec::new();
        let mut failed = false;
        let total = apis.len();
        for (index, api) in apis.into_iter().enumerate() {
            if failed && stop_on_failure {
                break;
            }
            let mut result = StepResult {
                api_id: api.id,
                name: api.name.clone(),
                method: api.method.clone(),
                url: api.url.clone(),
                status: None,
                time_ms: 0,
                size: 0,
                error: None,
                checks: Vec::new(),
                response: None,
            };
            match crate::http::prepare_with(&api, env.as_ref(), &global_params) {
                Ok(request) => {
                    result.url = request.url.clone();
                    let sent = blocking(move || crate::http::send_prepared(&request)).await;
                    match sent {
                        Ok(Ok(response)) => {
                            let mut checks: Vec<CheckResult> =
                                api.tests.iter().map(|a| evaluate(a, &response)).collect();
                            if index + 1 == total || !suite_assertions.is_empty() {
                                for assertion in &suite_assertions {
                                    checks.push(evaluate(assertion, &response));
                                }
                            }
                            result.status = Some(response.status);
                            result.time_ms = response.time_ms;
                            result.size = response.size;
                            result.checks = checks;
                            result.response = Some(response);
                        }
                        Ok(Err(error)) => {
                            result.error = Some(error);
                        }
                        Err(error) => {
                            result.error = Some(format!("请求任务失败：{error}"));
                        }
                    }
                }
                Err(error) => result.error = Some(error),
            }
            failed |= !result.passed();
            steps.push(result);
        }
        let duration = started.elapsed().as_millis() as u64;
        ctx.state.with(|s| {
            s.running = None;
            if let Some(report) = s.ws.runs.iter_mut().find(|r| r.id == run_id) {
                report.duration_ms = duration;
                report.status = if steps.iter().all(|step| step.passed()) && !steps.is_empty() {
                    RunStatus::Passed
                } else {
                    RunStatus::Failed
                };
                report.steps = steps;
                let status = report.status;
                if let Some(suite) = s.ws.suites.iter_mut().find(|x| x.id == suite_id) {
                    suite.last_run_id = Some(run_id);
                }
                s.touch();
                let _ = status;
            }
        });
        ctx.save();
        ctx.bump();
    });
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn pretty_body(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| body.to_string())
    } else {
        body.to_string()
    }
}

/// Older saved rows kept the response size only on the snapshot; prefer it so
/// the list and the detail page agree.
fn history_display_size(entry: &HistoryEntry) -> u64 {
    entry.response.as_ref().map_or(entry.size, |resp| resp.size)
}

/// "耗时 123 ms · 大小 1.23 K", the response summary bar's wording.
/// The original's bar (module 48791) leaves the duration blank when it is
/// unknown and writes the size as `0` / `512 B` / `1.23 K` / `1.23 M`.
fn response_meta_text(response: &ResponseData) -> String {
    let time = crate::http::format_response_time(response.time_ms);
    let size = crate::http::format_response_size(response.size);
    if time.is_empty() {
        format!("大小 {size}")
    } else {
        format!("耗时 {time} · 大小 {size}")
    }
}

fn rgba(hex: u32) -> AdaptiveColor {
    AdaptiveColor::new(nsh_core::color::rgba(hex), nsh_core::color::rgba(hex))
}

fn method_color(method: &str) -> AdaptiveColor {
    let key = match method.to_ascii_uppercase().as_str() {
        "GET" => "method-get",
        "POST" => "method-post",
        "PUT" => "method-put",
        "PATCH" => "method-patch",
        "DELETE" => "method-delete",
        _ => "method-other",
    };
    ui::tok(key)
}

// ---------------------------------------------------------------------------
// JSON syntax view and code snippets
// ---------------------------------------------------------------------------

fn json_view(body: &str) -> View {
    // The stored example may be compact or hand-written without indentation;
    // format it here so every JSON block reads with the same two-space layout.
    let body = pretty_body(body);
    let mut list = view().flex_col().flex_shrink_0();
    for line in body.lines().take(600) {
        list = list.child(json_line(line));
    }
    list
}

fn json_line(line: &str) -> View {
    let indent = line.chars().take_while(|c| *c == ' ').count();
    let line = line.trim_start_matches(' ');
    let mut row = view().flex_row().flex_shrink_0();
    if indent > 0 {
        // Text nodes drop leading whitespace, so draw the nesting as padding.
        row = row.pl(px(indent as f32 * ui::font(12.0) * 0.6));
    }
    if line.trim().is_empty() {
        return row.child(
            text(" ")
                .text_size(px(ui::font(12.0)))
                .font_family(ui::mono())
                .text_color(ui::muted()),
        );
    }
    for (text_part, color) in json_spans(line) {
        if text_part.is_empty() {
            continue;
        }
        row = row.child(
            text(text_part)
                .text_size(px(ui::font(12.0)))
                .font_family(ui::mono())
                .text_color(color),
        );
    }
    row
}

fn json_spans(line: &str) -> Vec<(String, AdaptiveColor)> {
    let key_color = ui::tok("json-key");
    let string_color = ui::tok("json-string");
    let number_color = ui::tok("json-number");
    let literal_color = ui::tok("json-literal");
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            let start = i;
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' {
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let s: String = chars[start..i.min(chars.len())].iter().collect();
            let rest: String = chars[i.min(chars.len())..].iter().collect();
            let key = rest.trim_start().starts_with(':');
            out.push((s, if key { key_color } else { string_color }));
        } else if c.is_ascii_digit() || c == '-' {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || chars[i] == '.'
                    || chars[i] == 'e'
                    || chars[i] == 'E'
                    || chars[i] == '+'
                    || chars[i] == '-')
            {
                i += 1;
            }
            out.push((chars[start..i].iter().collect(), number_color));
        } else if c.is_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_alphanumeric() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let color = if word == "true" || word == "false" || word == "null" {
                literal_color
            } else {
                ui::ink()
            };
            out.push((word, color));
        } else {
            let start = i;
            i += 1;
            while i < chars.len()
                && !(chars[i] == '"'
                    || chars[i].is_ascii_digit()
                    || chars[i].is_alphabetic()
                    || chars[i] == '-')
            {
                i += 1;
            }
            out.push((chars[start..i].iter().collect(), ui::muted()));
        }
    }
    out
}

/// The colour of one highlighted token in the generated-code pane.
fn syntax_color(token: crate::syntax::Token) -> AdaptiveColor {
    use crate::syntax::Token;
    match token {
        Token::Plain => ui::ink(),
        Token::Keyword => ui::tok("syntax-keyword"),
        Token::Type => ui::tok("syntax-type"),
        Token::String => ui::tok("syntax-string"),
        Token::Number => ui::tok("syntax-number"),
        Token::Comment => ui::tok("syntax-comment"),
        Token::Function => ui::tok("syntax-function"),
        Token::Variable => ui::tok("syntax-variable"),
        Token::Property => ui::tok("syntax-property"),
        Token::Operator | Token::Punctuation => ui::tok("syntax-operator"),
    }
}

fn code_dialog(ctx: Ctx, id: Id) -> AnyElement {
    let Some(api) = ctx.state.with(|s| s.ws.api(id).cloned()) else {
        return view().into_element();
    };
    let language_index = ctx.code_lang.get().min(crate::codegen::LANGUAGES.len() - 1);
    let language = &crate::codegen::LANGUAGES[language_index];
    let variant = ctx.code_tab.get().min(language.variants.len() - 1);
    let code = crate::codegen::snippet(&api, language_index, variant);
    let width = (window().width.0 - 72.0).min(980.0).max(560.0);
    let height = (window().height.0 - 120.0).clamp(420.0, 660.0);
    // Explicit heights: a flex row nested in a card whose height is set does
    // not always stretch its children, and the code pane used to end after
    // two lines and leave the lower half of the window blank.
    let body_height = height - 52.0;
    let code_height = body_height - 52.0 - 44.0 - 28.0;

    // Left: every language, each with the number of snippet variants it
    // offers. This is the list in the reference's 生成代码 window.
    let mut languages = view().flex_col().gap(px(1.0));
    for (index, entry) in crate::codegen::LANGUAGES.iter().enumerate() {
        let selected = index == language_index;
        languages = languages.child(
            view()
                .h(px(30.0))
                .px(px(9.0))
                .rounded(px(ui::round(6.0)))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .bg(if selected {
                    ui::primary().opacity(0.11)
                } else {
                    AdaptiveColor::TRANSPARENT
                })
                .hover(|style| style.bg(ui::tok("muted")))
                .on_press(move || {
                    ctx.code_lang.set(index);
                    ctx.code_tab.set(0);
                    ctx.bump();
                })
                .child(
                    text(entry.name)
                        .text_size(px(ui::font(12.0)))
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if selected { ui::primary() } else { ui::ink() }),
                )
                .child(
                    text(format!("({})", entry.variants.len()))
                        .text_size(px(ui::font(10.0)))
                        .text_color(ui::muted()),
                )
                .child(view().flex_1()),
        );
    }

    // Right: the chosen language's variants as tabs, then the snippet.
    let mut variants = view().flex_row().items_center().gap(px(4.0)).flex_wrap();
    for (index, name) in language.variants.iter().enumerate() {
        let selected = index == variant;
        variants = variants.child(drawer_choice(name, selected, move || {
            ctx.code_tab.set(index);
            ctx.bump();
        }));
    }

    let pane = view()
        .flex_1()
        .min_w(px(0.0))
        .h(px(body_height))
        .flex_col()
        .child(
            view()
                .h(px(52.0))
                .px(px(14.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(
                    text(language.name)
                        .text_size(px(ui::font(15.0)))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ui::ink()),
                )
                .child(ui::badge(
                    format!("{} 种写法", language.variants.len()),
                    ui::muted(),
                ))
                .child(view().flex_1())
                .child(ui::outline_button("复制代码", {
                    let code = code.clone();
                    move || {
                        let _ = set_clipboard(code.clone());
                        ctx.toast("已复制到剪贴板", ToastKind::Success);
                    }
                })),
        )
        .child(
            view()
                .px(px(14.0))
                .py(px(10.0))
                .border_b(px(1.0))
                .border_b_color(ui::line())
                .child(variants),
        )
        .child(
            view().h(px(code_height)).p(px(14.0)).child(
                scroll().h_full().child(
                    scroll().horizontal().child(
                        view()
                            .w_full()
                            .min_w(px(600.0))
                            .min_h(px(code_height - 28.0))
                            .p(px(12.0))
                            .rounded(px(ui::round(8.0)))
                            .bg(ui::tok("muted"))
                            .flex_col()
                            .children({
                                let highlighted = crate::syntax::highlight(language.name, &code);
                                highlighted.into_iter().map(|spans| {
                                    let mut row = view().flex_row().flex_shrink_0();
                                    if spans.is_empty()
                                        || spans.iter().all(|(part, _)| part.trim().is_empty())
                                    {
                                        row = row.child(
                                            text(" ")
                                                .text_size(px(ui::font(11.5)))
                                                .font_family(ui::mono())
                                                .text_color(ui::muted()),
                                        );
                                    } else {
                                        row =
                                            row.children(spans.into_iter().map(|(part, token)| {
                                                text(part)
                                                    .text_size(px(ui::font(11.5)))
                                                    .font_family(ui::mono())
                                                    .text_color(syntax_color(token))
                                            }));
                                    }
                                    row
                                })
                            }),
                    ),
                ),
            ),
        );

    let card = overlay_card(width);
    card.child(
        view()
            .h(px(height))
            .flex_col()
            .child(
                view()
                    .h(px(52.0))
                    .px(px(16.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .border_b(px(1.0))
                    .border_b_color(ui::line())
                    .child(
                        text("生成代码")
                            .text_size(px(ui::font(16.0)))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ui::ink()),
                    )
                    .child(ui::hint(format!("{} {}", api.method, api.url)))
                    .child(view().flex_1())
                    .child(ui::icon_button(
                        icons::Close,
                        "关闭生成代码",
                        move || {
                            ctx.dialog.set(Dialog::None);
                            ctx.bump();
                        },
                    )),
            )
            .child(
                view()
                    .h(px(body_height))
                    .flex_row()
                    .child(
                        view()
                            .w(px(190.0))
                            .h(px(body_height))
                            .p(px(8.0))
                            .border_r(px(1.0))
                            .border_r_color(ui::line())
                            .child(scroll().h_full().child(languages)),
                    )
                    .child(pane),
            ),
    )
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = r#"{
        "openapi": "3.0.1",
        "info": { "title": "Demo API", "version": "1" },
        "paths": {
            "/users": {
                "get": { "tags": ["用户中心"], "summary": "获取用户列表", "responses": { "200": { "description": "ok" } } },
                "post": { "tags": ["用户中心"], "summary": "创建用户", "responses": { "200": { "description": "ok" } } }
            }
        }
    }"#;

    #[test]
    fn the_top_environment_chip_always_has_a_name() {
        // The chip must never be blank: a deleted selection and a blank
        // saved name both get a readable fallback.
        assert_eq!(environment_display_name(Some("测试环境")), "测试环境");
        assert_eq!(environment_display_name(Some("  测试环境  ")), "测试环境");
        assert_eq!(environment_display_name(Some("   ")), "未命名环境");
        assert_eq!(environment_display_name(None), "未选择环境");
    }

    #[test]
    fn docs_json_blocks_are_pretty_printed() {
        // Examples saved by imports or older versions can be compact; the
        // docs view must still show them with two-space indentation.
        assert_eq!(
            pretty_body(r#"{"profile":{"status":"configured"},"total":2}"#),
            "{\n  \"profile\": {\n    \"status\": \"configured\"\n  },\n  \"total\": 2\n}"
        );
        assert_eq!(pretty_body("plain text"), "plain text");
    }

    #[test]
    fn tree_method_labels_are_short_and_keep_delete_readable() {
        assert_eq!(short_method("GET"), "GET");
        assert_eq!(short_method("POST"), "POST");
        assert_eq!(short_method("PUT"), "PUT");
        assert_eq!(short_method("DELETE"), "DEL");
        assert_eq!(short_method("PATCH"), "PAT");
        assert_eq!(short_method("OPTIONS"), "OPT");
        assert_eq!(short_method("WebSocket"), "WS");
        assert_eq!(short_method("PROPFIND"), "PROP");
    }

    #[test]
    fn markdown_inline_runs_carry_their_styles() {
        let runs = md_runs("**粗体**、`code`、[链接](https://example.com)和*斜体*");
        assert!(runs
            .iter()
            .any(|(text, kind)| text == "粗体" && *kind == MdRun::Bold));
        assert!(runs
            .iter()
            .any(|(text, kind)| text == "code" && *kind == MdRun::Code));
        assert!(runs
            .iter()
            .any(|(text, kind)| text == "链接" && *kind == MdRun::Link));
        assert!(runs
            .iter()
            .any(|(text, kind)| text == "斜体" && *kind == MdRun::Italic));
        assert!(runs.iter().all(|(text, _)| !text.contains('*')));
    }

    #[test]
    fn import_preview_selects_and_applies_into_a_new_module() {
        let mut ws = seed::demo_workspace();
        let modules_before = ws.modules.len();
        let outcome = crate::importer::import_text(DOC).expect("parse openapi");
        let mut preview = build_import_preview(&mut ws, outcome, "demo.json".to_string(), None);
        assert!(preview.create_new_module);
        assert_eq!(preview.candidates.len(), 2);
        assert_eq!(preview.selected_count(), 2);
        preview.new_module_name = "导入模块".to_string();

        // Unticking the second interface must leave it out.
        preview.candidates[1].selected = false;
        let (first, imported, _, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!(imported, 1);
        assert!(first.is_some());
        assert_eq!(ws.modules.len(), modules_before + 1);
        let module = ws
            .modules
            .iter()
            .find(|m| m.name == "导入模块")
            .expect("new module");
        assert!(ws.module_api_count(module.id) == 1);
        let tag_folder = ws
            .folders
            .iter()
            .find(|f| f.module == module.id && f.name == "用户中心")
            .expect("tag folder under the new module");
        assert_eq!(
            ws.api(first.unwrap()).map(|a| a.folder),
            Some(tag_folder.id)
        );
    }

    #[test]
    fn importing_the_same_document_twice_updates_the_same_interfaces() {
        let mut ws = seed::demo_workspace();
        // Use a fresh module so the seeded /users interfaces cannot match.
        let (module, root) = ws.add_module("重复导入测试");
        let count_before = ws.module_api_count(module);

        let outcome = crate::importer::import_text(DOC).expect("parse openapi");
        let mut preview = build_import_preview(
            &mut ws,
            outcome,
            "demo.json".to_string(),
            Some((module, Some(root))),
        );
        let (first, created, updated, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!((created, updated), (2, 0));
        let first_id = first.expect("first imported api");

        // A local edit must be replaced by the document on the next import,
        // while the row (and its id) stays the same.
        ws.api_mut(first_id).expect("api").name = "本地改名".to_string();
        let outcome = crate::importer::import_text(DOC).expect("parse openapi");
        preview = build_import_preview(
            &mut ws,
            outcome,
            "demo.json".to_string(),
            Some((module, Some(root))),
        );
        let (same_first, created, updated, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!((created, updated), (0, 2));
        assert_eq!(same_first, Some(first_id));
        assert_eq!(ws.module_api_count(module), count_before + 2);
        assert_eq!(
            ws.api(first_id).expect("api").name,
            "获取用户列表",
            "the imported definition overwrites the local name"
        );
    }

    #[test]
    fn reimporting_the_same_document_reuses_the_module_it_created() {
        let mut ws = seed::demo_workspace();
        let modules_before = ws.modules.len();

        // The first import has no destination, so it creates "Demo API".
        let outcome = crate::importer::import_text(DOC).expect("parse openapi");
        let preview = build_import_preview(&mut ws, outcome, "demo.json".to_string(), None);
        assert!(preview.create_new_module);
        let (_, created, _, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!(created, 2);
        assert_eq!(ws.modules.len(), modules_before + 1);
        let module = ws
            .modules
            .iter()
            .find(|m| m.name == "Demo API")
            .expect("module from the first import");
        let module_id = module.id;

        // The same file dropped on the toolbar again targets that module
        // instead of creating "Demo API 2" and duplicating its interfaces.
        let outcome = crate::importer::import_text(DOC).expect("parse openapi");
        let preview = build_import_preview(&mut ws, outcome, "demo.json".to_string(), None);
        assert!(!preview.create_new_module);
        assert_eq!(preview.target_module, module_id);
        let (_, created, updated, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!((created, updated), (0, 2));
        assert_eq!(ws.modules.len(), modules_before + 1);
        assert_eq!(ws.module_api_count(module_id), 2);
    }

    #[test]
    fn exact_duplicates_saved_by_an_old_import_are_merged() {
        let mut ws = seed::demo_workspace();
        let mut copy = ws.apis.first().expect("seeded api").clone();
        copy.id = ws.alloc_id();
        ws.apis.push(copy);
        let before = ws.apis.len();
        assert_eq!(ws.dedupe_imported_apis(), 1);
        assert_eq!(ws.apis.len(), before - 1);
    }

    const MODEL_DOC: &str = r#"{
        "openapi": "3.0.1",
        "info": { "title": "Models", "version": "1" },
        "paths": {
            "/users": {
                "get": { "tags": ["用户中心"], "summary": "获取用户列表", "responses": { "200": { "description": "ok" } } }
            }
        },
        "components": {
            "schemas": {
                "User": { "type": "object", "properties": { "id": { "type": "integer" }, "name": { "type": "string" } } }
            },
            "responses": {
                "ErrorBody": {
                    "description": "错误",
                    "content": { "application/json": { "schema": { "type": "object", "properties": { "message": { "type": "string" } } } } }
                }
            }
        }
    }"#;

    #[test]
    fn importing_also_creates_data_models_and_components() {
        let mut ws = seed::demo_workspace();
        let models_before = ws.data_models.len();
        let components_before = ws.components.len();
        let outcome = crate::importer::import_text(MODEL_DOC).expect("parse openapi");
        let mut preview = build_import_preview(&mut ws, outcome, "models.json".to_string(), None);
        preview.new_module_name = "模型导入".to_string();
        apply_import_to_workspace(&mut ws, &preview);
        assert!(ws.data_models.len() > models_before);
        assert!(ws.components.len() > components_before);
        let module = ws
            .modules
            .iter()
            .find(|m| m.name == "模型导入")
            .expect("new module");
        let user = ws
            .data_models
            .iter()
            .find(|m| m.module == module.id && m.name == "User")
            .expect("imported data model");
        assert!(user
            .fields
            .iter()
            .any(|f| f.name == "id" && f.kind == "integer"));
        let error = ws
            .components
            .iter()
            .find(|c| c.module == module.id && c.name == "ErrorBody")
            .expect("imported response component");
        assert_eq!(error.group, "响应组件");
        assert!(error.body.contains("message"));
    }

    const SERVER_DOC: &str = r#"{
        "openapi": "3.0.1",
        "info": { "title": "Gateway", "version": "1" },
        "servers": [{ "url": "http://localhost:8648" }],
        "paths": {
            "/v1/jobs": {
                "get": { "tags": ["Jobs"], "summary": "定时任务列表", "responses": { "200": { "description": "ok" } } }
            }
        }
    }"#;

    #[test]
    fn imported_openapi_server_becomes_the_environment_prefix() {
        let mut ws = seed::demo_workspace();
        let env_id = ws.active_env.expect("active env");
        ws.environments
            .iter_mut()
            .find(|env| env.id == env_id)
            .unwrap()
            .set_base_url("https://api.example.com");
        let outcome = crate::importer::import_text(SERVER_DOC).expect("parse openapi");
        let mut preview = build_import_preview(&mut ws, outcome, "gateway.json".to_string(), None);
        preview.create_new_module = true;
        let (first, imported, _, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!(imported, 1);
        let api = ws.api(first.expect("imported api")).expect("api");
        assert_eq!(api.url, "{{baseUrl}}/v1/jobs");
        assert_eq!(ws.env(env_id).unwrap().base_url(), "http://localhost:8648");
    }

    #[test]
    fn import_keeps_its_own_server_when_the_environment_is_elsewhere() {
        let mut ws = seed::demo_workspace();
        let env_id = ws.active_env.expect("active env");
        ws.environments
            .iter_mut()
            .find(|env| env.id == env_id)
            .unwrap()
            .set_base_url("https://prod.test");
        let outcome = crate::importer::import_text(SERVER_DOC).expect("parse openapi");
        let mut preview = build_import_preview(&mut ws, outcome, "gateway.json".to_string(), None);
        preview.create_new_module = true;
        let (first, imported, _, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!(imported, 1);
        let api = ws.api(first.expect("imported api")).expect("api");
        assert_eq!(api.url, "http://localhost:8648/v1/jobs");
        assert_eq!(ws.env(env_id).unwrap().base_url(), "https://prod.test");
    }

    #[test]
    fn absolute_import_address_shows_only_the_interface_path() {
        // attachments/picture-99.png and picture-100.png: the imported
        // Hermes interface keeps http://127.0.0.1:8647, while the active
        // environment is elsewhere. Both the 编辑 and 调试 bars must show the
        // interface path, not the host.
        let shown = address_path(
            "http://127.0.0.1:8647/api/hermes/skills",
            "http://192.168.5.9/agentic",
        );
        assert_eq!(shown.path, "/api/hermes/skills");
        assert_eq!(shown.origin.as_deref(), Some("http://127.0.0.1:8647"));
        assert!(!shown.uses_prefix);
        assert!(!shown.path.contains("127.0.0.1"));
    }

    #[test]
    fn absolute_import_address_keeps_its_query_in_the_shown_path() {
        let shown = address_path(
            "http://127.0.0.1:8647/api/hermes/skills?scope=market#top",
            "",
        );
        assert_eq!(shown.path, "/api/hermes/skills?scope=market#top");
        assert_eq!(shown.origin.as_deref(), Some("http://127.0.0.1:8647"));
    }

    #[test]
    fn editing_the_shown_path_keeps_the_imported_server() {
        let stored = store_address_path(
            "/api/hermes/skills/other",
            Some("http://127.0.0.1:8647"),
            "http://192.168.5.9/agentic",
            false,
        );
        assert_eq!(stored, "http://127.0.0.1:8647/api/hermes/skills/other");
        // A pasted absolute address still wins over the stored origin.
        assert_eq!(
            store_address_path(
                "https://other.test/v2/items",
                Some("http://127.0.0.1:8647"),
                "",
                false
            ),
            "https://other.test/v2/items"
        );
        // Sending still goes to the imported server, not the environment
        // prefix shown beside the path.
        let mut env = crate::model::Environment {
            id: 1,
            name: "开发环境".to_string(),
            vars: Vec::new(),
        };
        env.set_base_url("http://192.168.5.9/agentic");
        assert_eq!(
            crate::http::resolve_request_url(&stored, Some(&env)),
            "http://127.0.0.1:8647/api/hermes/skills/other"
        );
    }

    #[test]
    fn editing_a_relative_address_still_uses_the_environment_prefix() {
        assert_eq!(
            store_address_path("/api/hermes/skills", None, "http://127.0.0.1:8647", true),
            "{{baseUrl}}/api/hermes/skills"
        );
        let shown = address_path("{{baseUrl}}/v1/jobs", "https://api.test");
        assert_eq!(shown.path, "/v1/jobs");
        assert!(shown.origin.is_none());
        assert!(shown.uses_prefix);
    }

    #[test]
    fn environment_prefixed_absolute_address_loses_only_the_prefix() {
        let shown = address_path(
            "http://127.0.0.1:8647/api/hermes/skills",
            "http://127.0.0.1:8647",
        );
        assert_eq!(shown.path, "/api/hermes/skills");
        assert!(shown.origin.is_none());
        assert!(shown.uses_prefix);
    }

    #[test]
    fn import_preview_can_add_to_an_existing_module_and_folder() {
        let mut ws = seed::demo_workspace();
        let (module, root) = ws.add_module("导入目标");
        let outcome = crate::importer::import_text(DOC).expect("parse openapi");
        let mut preview = build_import_preview(
            &mut ws,
            outcome,
            "demo.json".to_string(),
            Some((module, Some(root))),
        );
        assert!(!preview.create_new_module);
        assert_eq!(preview.target_module, module);
        preview.toggle_all();
        assert_eq!(preview.selected_count(), 0);
        preview.toggle_folder(0);
        assert_eq!(preview.selected_count(), 2);
        let (_, imported, _, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!(imported, 2);
        let folder = ws
            .folders
            .iter()
            .find(|f| f.module == module && f.parent == Some(root) && f.name == "用户中心")
            .expect("imported tag folder under the chosen directory");
        assert_eq!(ws.api_count_in_folder(folder.id), 2);
    }

    #[test]
    fn an_empty_project_opens_its_workspace_instead_of_the_home_page() {
        let mut ws = seed::blank_workspace();
        let (module, _) = ws.add_module("默认模块");
        ws.migrate();
        ws.active_project = ws.projects.first().map(|p| p.id).unwrap_or(0);
        let mut tabs: Vec<TabId> = Vec::new();
        let mut active = TabId::Welcome;
        let mut mode = ApiMode::Docs;

        let opened = resume_active_project(&ws, &mut tabs, &mut active, &mut mode);

        assert_eq!(opened, None);
        assert_eq!(active, TabId::Project);
        assert!(tabs.contains(&TabId::Project));
        assert!(ws.modules.iter().any(|m| m.id == module));
    }

    #[test]
    fn an_empty_project_stays_empty_and_remains_enterable() {
        let mut ws = seed::blank_workspace();
        let team = ws.create_team("团队", "");
        let (project, _) = ws.create_project(team, "空项目", "");
        ws.migrate();
        assert_eq!(ws.active_project, project);
        assert!(ws.apis.is_empty());
        assert!(ws.modules.is_empty(), "no module is invented on entry");
        let mut tabs = vec![TabId::Project];
        let mut active = TabId::Project;
        let mut mode = ApiMode::Docs;
        assert_eq!(
            resume_active_project(&ws, &mut tabs, &mut active, &mut mode),
            None
        );
        assert_eq!(active, TabId::Project);
    }

    #[test]
    fn a_blank_workspace_gets_a_team_but_no_default_project() {
        let mut ws = seed::blank_workspace();
        ws.migrate();
        assert_eq!(ws.projects.len(), 0, "no demo project is created");
        assert_eq!(ws.teams.len(), 1);
        assert_eq!(ws.active_project, 0);
        assert!(ws.apis.is_empty());
    }

    #[test]
    fn reopening_the_active_project_from_home_opens_its_interface() {
        let ws = seed::demo_workspace();
        let first = ws.apis.first().expect("seeded api").id;
        let mut tabs: Vec<TabId> = ws.apis.iter().take(3).map(|a| TabId::Api(a.id)).collect();
        // The person pressed 首页, so the home tab is active while the
        // project stays active. Pressing its card must leave the home page.
        let mut active = TabId::Welcome;
        let mut mode = ApiMode::Docs;

        let opened = resume_active_project(&ws, &mut tabs, &mut active, &mut mode);

        assert_eq!(opened, Some(first));
        assert_eq!(active, TabId::Api(first));
        assert!(tabs.contains(&TabId::Api(first)));
        assert_eq!(mode, ApiMode::Docs);
    }

    #[test]
    fn test_case_fields_accept_variables() {
        let mut ws = seed::demo_workspace();
        let api_id = ws.apis.first().expect("seeded api").id;
        let case_id = ws.api(api_id).expect("api").cases[0].id;
        let api = ws.api_mut(api_id).expect("api");
        assert!(append_variable(api, VarField::CaseUrl(case_id), "baseUrl"));
        assert!(append_variable(
            api,
            VarField::CaseParam(case_id, 0),
            "limit"
        ));
        assert!(append_variable(api, VarField::CaseBody(case_id), "token"));
        let case = api.cases.iter().find(|c| c.id == case_id).unwrap();
        assert_eq!(case.url, "{{baseUrl}}");
        assert_eq!(case.params[0].value, "10{{limit}}");
        assert_eq!(case.body, "{{token}}");
        // A field that does not exist is reported, not silently dropped.
        assert!(!append_variable(
            api,
            VarField::CaseParam(case_id, 99),
            "nope"
        ));
    }

    #[test]
    fn a_case_body_keeps_its_type_form_rows_cookies_and_auth() {
        let mut ws = seed::demo_workspace();
        let api_id = ws.apis.first().expect("seeded api").id;
        let case_id = ws.api(api_id).expect("api").cases[0].id;
        {
            let api = ws.api_mut(api_id).expect("api");
            let case = api
                .cases
                .iter_mut()
                .find(|case| case.id == case_id)
                .expect("case");
            case.body_mode = BodyMode::Multipart;
            case.body_rows = vec![KvRow::new("avatar", "/tmp/avatar.png", "")];
            case.body_rows[0].kind = "file".to_string();
            case.cookies = vec![KvRow::new("session", "abc", "")];
            case.auth.kind = AuthKind::Bearer;
            case.auth.token = "{{token}}".to_string();
        }
        let api = ws.api(api_id).expect("api");
        let case = api
            .cases
            .iter()
            .find(|case| case.id == case_id)
            .expect("case");
        let request = case_api(api, case);
        assert_eq!(request.body_mode, BodyMode::Multipart);
        assert_eq!(request.body_rows[0].kind, "file");
        assert_eq!(request.auth.kind, AuthKind::Bearer);
        let cookie = request
            .headers
            .iter()
            .find(|row| row.key.eq_ignore_ascii_case("cookie"))
            .expect("cookie header");
        assert_eq!(cookie.value, "session=abc");
    }

    #[test]
    fn a_new_case_inherits_the_interface_body_type() {
        let mut ws = seed::demo_workspace();
        let api_id = ws.apis.first().expect("seeded api").id;
        let id = ws.apis.iter().map(|api| api.id).max().unwrap_or(0) + 1;
        let api = ws.api_mut(api_id).expect("api");
        api.body_mode = BodyMode::FormUrlEncoded;
        api.body_rows = vec![KvRow::new("name", "Ada", "")];
        let case = ApiCase::new(id, "新用例", api);
        assert_eq!(case.body_mode, BodyMode::FormUrlEncoded);
        assert_eq!(case.body_rows.len(), 1);
    }

    #[test]
    fn sample_sources_offer_saved_examples_and_the_last_response() {
        let ws = seed::demo_workspace();
        let api = ws
            .apis
            .iter()
            .find(|api| api.name == "获取用户列表")
            .expect("seeded list api");
        let sources = mock_sample_sources(api);
        assert!(sources.len() >= 2);
        assert!(sources[0].0.contains("示例"));
        assert!(sources[0].1.contains("\n  "), "{}", sources[0].1);
        assert!(sources[0].1.contains("\"id\""));
        assert!(sources.iter().any(|(label, _)| label == "最近一次调试响应"));
        assert!(sources.iter().all(|(_, body)| !body.is_empty()));
    }

    #[test]
    fn reopening_a_project_keeps_the_interface_already_open() {
        let ws = seed::demo_workspace();
        let second = ws.apis.get(1).expect("second seeded api").id;
        let mut tabs = vec![TabId::Api(second)];
        let mut active = TabId::Api(second);
        let mut mode = ApiMode::Run;

        let opened = resume_active_project(&ws, &mut tabs, &mut active, &mut mode);

        assert_eq!(opened, Some(second));
        assert_eq!(active, TabId::Api(second));
        assert_eq!(mode, ApiMode::Run);
        assert_eq!(tabs, vec![TabId::Api(second)]);
    }

    #[test]
    fn a_described_status_gets_its_own_generated_example() {
        let locked = generated_status_body(423, "Locked (SESSION_BUSY)", "已锁定");
        assert!(locked.contains("\"SESSION_BUSY\""));
        assert!(locked.contains("Locked (SESSION_BUSY)"));
        assert!(locked.contains("\"error\""));

        let conflict = generated_status_body(409, "Conflict (e.g. INPUT_DUPLICATE)", "");
        assert!(conflict.contains("\"INPUT_DUPLICATE\""));

        let ok = generated_status_body(200, "Success", "成功");
        assert!(ok.contains("\"status\": 200"));
        assert!(ok.contains("Success"));

        let plain = generated_status_body(202, "Accepted (async in_progress)", "");
        assert!(plain.contains("\"status\": 202"));
        assert!(plain.contains("Accepted (async in_progress)"));
    }

    #[test]
    fn the_seeded_failed_history_row_explains_itself() {
        let ws = seed::demo_workspace();
        let entry = ws.history.first().expect("seeded history");
        let line = history_error_line(entry).expect("failed row has a headline");
        assert!(line.contains("连接被拒绝"), "{line}");
        assert_eq!(entry.status, None);
        let failure = entry.error_detail.as_ref().expect("structured detail");
        assert_eq!(failure.phase, "发送请求");
        assert!(history_error_detail_lines(failure).len() >= 2);
        assert!(failure.hint.contains("服务"), "{}", failure.hint);
        let sent = entry.sent.as_ref().expect("request snapshot");
        assert!(
            sent.params
                .iter()
                .any(|param| param.name == "channel" && param.value == "web"),
            "{:?}",
            sent.params
        );
        assert!(sent.headers.iter().any(|(key, _)| key == "X-Request-Id"));
        assert!(sent.body.contains("A-1024"));
    }

    #[test]
    fn an_old_failed_row_falls_back_to_its_saved_message() {
        let failure = RequestError {
            message: "旧版只保存了这句话".to_string(),
            ..RequestError::default()
        };
        assert_eq!(
            history_error_detail_lines(&failure),
            vec!["旧版只保存了这句话".to_string()]
        );
    }

    #[test]
    fn a_history_record_opens_on_the_tab_the_original_selects() {
        // Module 41314 @ 14,269,145: after loading a record the original moves
        // from 参数 to Body when the saved request body's type is not None.
        // A failed record opens on 错误详情 instead (this rebuild's change).
        let ws = seed::demo_workspace();
        let failed = ws.history.first().expect("seeded history");
        assert_eq!(history_initial_tab(failed), HistoryTab::Response);

        let mut ok = failed.clone();
        ok.error = None;
        ok.error_detail = None;
        ok.sent = Some(SentRequest {
            body_mode: "JSON".to_string(),
            body: "{\"a\":1}".to_string(),
            ..ok.sent.clone().expect("request snapshot")
        });
        assert_eq!(history_initial_tab(&ok), HistoryTab::Body);

        if let Some(sent) = ok.sent.as_mut() {
            sent.body_mode = "none".to_string();
            sent.body.clear();
        }
        assert_eq!(history_initial_tab(&ok), HistoryTab::Params);
    }

    #[test]
    fn status_tone_keeps_five_hundred_and_up_red() {
        // The original's last numeric arm is `t >= 500` with no upper bound
        // (module 17951 function `f` at byte 115,749), so 6xx is red as well.
        assert_eq!(status_tone_prefix(200), "status-success");
        assert_eq!(status_tone_prefix(302), "status-info");
        assert_eq!(status_tone_prefix(404), "status-warning");
        assert_eq!(status_tone_prefix(599), "status-danger");
        assert_eq!(status_tone_prefix(600), "status-danger");
        assert_eq!(status_tone_prefix(999), "status-danger");
        assert_eq!(status_tone_prefix(103), "status-info");
    }

    #[test]
    fn response_tabs_use_apifox_short_names_and_fall_back_to_the_description() {
        assert_eq!(status_short_name(200), "OK");
        assert_eq!(status_short_name(401), "Unauthorized");
        assert_eq!(status_short_name(409), "Conflict");
        assert_eq!(status_short_name(423), "");

        let locked = ResponseDefinition {
            status: 423,
            description: "Locked (SESSION_BUSY)".to_string(),
            ..ResponseDefinition::new(423, "")
        };
        assert_eq!(status_tab_name(&locked), "Locked (SESSION_BUSY)");
        let accepted = ResponseDefinition {
            status: 202,
            description: "Accepted (async in_progress)".to_string(),
            ..ResponseDefinition::new(202, "")
        };
        assert_eq!(status_tab_name(&accepted), "Accepted (async in_progress)");
        let bare = ResponseDefinition::new(500, "");
        assert_eq!(status_tab_name(&bare), "Server Error");
    }

    #[test]
    fn dragging_the_response_divider_up_grows_and_down_shrinks() {
        // Up is a negative drag offset: the top edge moves up, the panel
        // gets taller. Down does the opposite.
        assert_eq!(response_height_for(300.0, -80.0, 987.0), 380.0);
        // Down stops at the original's 338 px stacked-pane minimum.
        assert_eq!(response_height_for(380.0, 60.0, 987.0), 338.0);
    }

    #[test]
    fn the_response_divider_stops_at_its_limits() {
        // A downward drag that only just passes the minimum is clamped to
        // the original's rowMinSize, 338 px.
        assert_eq!(response_height_for(400.0, 100.0, 987.0), 338.0);
        // A long downward drag folds the panel to collapseSize, 40 px: the
        // pointer is 900 - 338 = 562 px past the clamped divider, well over
        // threshold[0] (0.35) × 338 = 118.3 px.
        assert_eq!(response_height_for(300.0, 900.0, 987.0), 40.0);
        // A long upward drag leaves room for the address bar and editor.
        assert_eq!(response_height_for(300.0, -2000.0, 987.0), 797.0);
        // A short window never produces a negative or too-small panel.
        assert_eq!(response_height_for(300.0, -2000.0, 320.0), 338.0);
        // Starting from a stored height taller than the window shows is
        // pulled back to what fits before the first drag.
        assert_eq!(response_height_for(760.0, 0.0, 600.0), 410.0);
    }

    #[test]
    fn the_response_folds_only_once_the_pointer_passes_the_original_threshold() {
        // The original folds when the pointer is threshold[0] × rowMinSize
        // = 118.3 px past the clamped divider (48579 byte 6,148). 100 px
        // past the minimum is still 338.
        assert_eq!(response_height_for(400.0, 162.0, 987.0), 338.0);
        // 130 px past it folds to the 40 px collapse size.
        assert_eq!(response_height_for(400.0, 192.0, 987.0), 40.0);
        // A folded panel stays folded on a small lift and reopens to 338
        // only after the same distance back up (byte 5,948).
        assert_eq!(response_height_for(40.0, -50.0, 987.0), 40.0);
        assert_eq!(response_height_for(40.0, -130.0, 987.0), 338.0);
        // A saved 40 is drawn and read back as folded, and a fold saves the
        // minimum rather than 40.
        assert_eq!(response_effective_height(40.0, 987.0), 40.0);
        assert_eq!(response_saved_height(40.0), 338.0);
        assert_eq!(response_saved_height(398.5), 398.5);
    }

    #[test]
    fn the_response_panel_opens_at_half_the_split_area() {
        // 987 pt window, 190 pt of chrome, half of 797 = 398.5; the original
        // stores that as initLastPaneSizePercentage .5.
        assert_eq!(response_default_height(987.0), 398.5);
        // An unset workspace (0) uses the 50% default, while the old fixed
        // 300 px is pulled up to the original's 338 px minimum.
        assert_eq!(response_effective_height(0.0, 987.0), 398.5);
        assert_eq!(response_effective_height(300.0, 987.0), 338.0);
        assert_eq!(response_effective_height(2_000.0, 987.0), 797.0);
    }

    #[test]
    fn the_response_divider_follows_a_full_pointer_travel() {
        // A 400 px upward drag really is 400 px taller (the old eager style
        // only moved one frame's worth, about 7 px).
        assert_eq!(response_height_for(300.0, -400.0, 987.0), 700.0);
        // Downward travel is symmetric until the 338 px minimum.
        assert_eq!(response_height_for(700.0, 400.0, 987.0), 338.0);
    }

    #[test]
    fn an_exported_environment_imports_as_an_environment_not_an_interface() {
        let doc = r##"{
  "format": "rustapi-environment",
  "version": 1,
  "name": "测试环境",
  "variables": [
    {"key": "baseUrl", "value": "https://api.example.com", "description": "接口根地址", "enabled": true},
    {"key": "token", "value": "abc", "description": "登录令牌", "enabled": false}
  ]
}"##;
        let outcome = crate::importer::import_text(doc).expect("environment parses");
        assert!(outcome.apis.is_empty());
        let environment = outcome.environment.expect("environment payload");
        assert_eq!(environment.name, "测试环境");
        assert_eq!(environment.vars.len(), 2);
        assert_eq!(environment.vars[0].key, "baseUrl");
        assert!(environment.vars[0].enabled);
        assert!(!environment.vars[1].enabled);

        let mut ws = seed::demo_workspace();
        let before = ws.environments.len();
        let (name, count, replaced) = apply_environment_to_workspace(&mut ws, &environment);
        assert_eq!((name.as_str(), count, replaced), ("测试环境", 2, false));
        assert_eq!(ws.environments.len(), before + 1);
        let active = ws.active_environment().expect("the import is active");
        assert_eq!(active.name, "测试环境");
        assert_eq!(active.base_url(), "https://api.example.com");
        let id = active.id;

        // Importing the same environment again updates it in place instead of
        // adding a second one with the same name.
        let (_, _, replaced) = apply_environment_to_workspace(&mut ws, &environment);
        assert!(replaced);
        assert_eq!(
            ws.environments
                .iter()
                .filter(|e| e.name == "测试环境")
                .count(),
            1
        );
        assert_eq!(
            ws.environments
                .iter()
                .find(|e| e.name == "测试环境")
                .map(|e| e.id),
            Some(id)
        );
    }

    #[test]
    fn a_reimport_without_examples_keeps_the_examples_the_person_had() {
        let mut ws = seed::demo_workspace();
        let first_id = ws.apis.first().expect("seeded api").id;
        {
            let api = ws.api_mut(first_id).expect("api");
            api.method = "GET".to_string();
            api.url = "{{baseUrl}}/kept".to_string();
            let mut response = ResponseDefinition::new(200, "成功");
            response
                .examples
                .push(ResponseExample::new("原来的示例", "{\n  \"ok\": true\n}"));
            api.responses = vec![response];
        }
        // A newer document describes the same endpoint but carries no example.
        let doc = r#"{
  "openapi": "3.0.1",
  "info": { "title": "Demo API", "version": "1" },
  "paths": { "/kept": { "get": { "summary": "kept", "responses": { "200": { "description": "ok" } } } } }
}"#;
        let outcome = crate::importer::import_text(doc).expect("parse");
        let mut preview = build_import_preview(&mut ws, outcome, "demo.json".to_string(), None);
        preview.create_new_module = false;
        preview.target_module = ws
            .folders
            .iter()
            .find(|f| f.id == ws.api(first_id).unwrap().folder)
            .map(|f| f.module)
            .unwrap_or_else(|| ws.modules.first().unwrap().id);
        let (_, _, updated, _) = apply_import_to_workspace(&mut ws, &preview);
        assert!(updated >= 1);
        let api = ws.api(first_id).expect("same interface");
        let response = api
            .responses
            .iter()
            .find(|r| r.status == 200)
            .expect("200 response");
        assert_eq!(response.examples.len(), 1);
        assert_eq!(response.examples[0].name, "原来的示例");
        assert_eq!(response.selected_body(), "{\n  \"ok\": true\n}");
    }

    #[test]
    fn the_preview_checkbox_flips_exactly_one_interface() {
        let mut ws = seed::demo_workspace();
        let outcome = crate::importer::import_text(DOC).expect("parse openapi");
        let mut preview = build_import_preview(&mut ws, outcome, "demo.json".to_string(), None);
        assert_eq!(preview.selected_count(), 2);
        // The checkbox handler the preview rows use.
        preview.toggle_candidate(1);
        assert_eq!(preview.selected_count(), 1);
        assert!(!preview.candidates[1].selected);
        assert!(preview.candidates[0].selected);
        // Ticking it again puts it back, and the folder header shows 2/2.
        preview.toggle_candidate(1);
        assert_eq!(preview.selected_count(), 2);
        let folder = preview.candidates[0].folder;
        assert_eq!(preview.folder_selected(folder), (2, 2));
        // The folder header unticks every row under it in one press.
        preview.toggle_folder(folder);
        assert_eq!(preview.selected_count(), 0);
        assert_eq!(preview.folder_selected(folder), (0, 2));
    }

    #[test]
    fn global_parameter_count_only_includes_rows_that_will_be_sent() {
        let mut api = ApiDef::empty(1, 1, "count");
        api.headers = vec![KvRow::new("X-Token", "interface", ""), {
            let mut row = KvRow::new("X-Off", "", "");
            row.enabled = false;
            row
        }];
        let globals = vec![
            GlobalParam::new("Header", "X-Token", "project", ""),
            GlobalParam::new("Header", "X-Off", "project-off", ""),
            GlobalParam::new("Header", "X-Extra", "extra", ""),
            {
                let mut off = GlobalParam::new("Header", "X-Muted", "muted", "");
                off.enabled = false;
                off
            },
        ];
        let effective = crate::http::effective_global_params(&api, &globals);
        // X-Token is shadowed by the interface row; X-Off replaces the
        // disabled row; X-Extra is new; X-Muted is disabled.
        assert_eq!(effective_row_count(&api.headers, &effective, "Header"), 3);
    }

    #[test]
    fn interface_global_overrides_apply_and_clear() {
        let mut api = ApiDef::empty(1, 1, "override");
        let globals = vec![GlobalParam::new("Header", "X-Token", "project", "")];
        assert_eq!(
            crate::http::effective_global_params(&api, &globals)[0].value,
            "project"
        );
        api.set_common_override("header", "X-Token", Some("local".into()), None);
        assert_eq!(
            crate::http::effective_global_params(&api, &globals)[0].value,
            "local"
        );
        api.set_common_override("Header", "X-Token", None, Some(false));
        assert!(!crate::http::effective_global_params(&api, &globals)[0].enabled);
        api.clear_common_override("Header", "X-Token");
        assert!(api.common_params.is_empty());
        assert_eq!(
            crate::http::effective_global_params(&api, &globals)[0].value,
            "project"
        );
    }

    #[test]
    fn unticked_import_candidates_are_not_written_to_the_workspace() {
        let mut ws = seed::demo_workspace();
        let outcome = crate::importer::import_text(DOC).expect("parse openapi");
        let mut preview = build_import_preview(&mut ws, outcome, "demo.json".to_string(), None);
        preview.create_new_module = true;
        preview.new_module_name = "只导入一个".to_string();
        // Two interfaces in the document; the person unticked the second one.
        assert_eq!(preview.candidates.len(), 2);
        preview.candidates[1].selected = false;
        let (_, created, updated, _) = apply_import_to_workspace(&mut ws, &preview);
        assert_eq!((created, updated), (1, 0));
        let module = ws
            .modules
            .iter()
            .find(|m| m.name == "只导入一个")
            .expect("module for the ticked interface");
        assert_eq!(ws.module_api_count(module.id), 1);
    }
}
