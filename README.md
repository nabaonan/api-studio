# RustAPI Studio

纯 Rust 编写的原生 API 工作台，复刻 Apifox 最常用的接口管理、调试、Mock 与自动化测试流程。
不套 Electron 外壳，macOS / Windows / Linux 共用一套代码。

[下载安装](#下载安装) · [三步上手](#三步上手) · [更新日志](CHANGELOG.md) · [机制与实测记录](MECHANICS.md)

![接口文档页：左侧接口树，右侧接口说明、参数与响应示例](docs/screenshots/interface-docs.png)

## 功能一览

- **接口管理**：团队 → 项目 → 模块 → 目录，多标签页；「文档 / 编辑」双视图，参数、Header、
  Cookie、Body、鉴权、断言集中编辑，改动自动保存。
- **真实调试**：发送真实 HTTP 请求，支持 JSON / 表单 / multipart / 原始 Body、Cookie、超时和
  `{{变量}}`；状态码、响应头、耗时与响应体分栏展示，最近 500 条请求可回看。
- **环境与变量**（[界面](docs/screenshots/environments.png)）：多环境与前置 URL，全局变量和
  Header / Cookie / Query / Body 全局参数按接口继承，可单独改值或停用。
- **自动化测试**：用例按正向 / 负向 / 边界值 / 安全性分组，支持断言、单个运行与全部运行；
  测试场景可串联多个接口批量执行，并保留运行结果。
- **本地 Mock**：应用内启动 Mock 服务，每个接口生成可直接打开的地址，按返回状态和期望条件
  返回不同响应，无需另起服务。
- **导入导出**：OpenAPI / Swagger、Postman、cURL、Apifox 导入，OpenAPI 导出；导入前先预览，
  自动生成模块、数据模型和多组请求体示例。
- **其它**：数据模型、组件库、WebSocket、16 种语言的请求代码生成、浅色 / 深色主题与 8 种主题色。

## 界面速览

| 接口编辑 | 导入预览 |
| --- | --- |
| 参数、请求体、请求头、Cookies、断言分栏编辑。 | 先预览再导入，自动建模块、模型与示例。 |
| ![接口编辑页](docs/screenshots/interface-editor.png) | ![OpenAPI 导入预览](docs/screenshots/import-preview.png) |

| 自动化测试 | 本地 Mock |
| --- | --- |
| 用例分组管理，场景批量运行，结果逐条保留。 | 每个接口一条地址，按状态返回响应。 |
| ![自动化测试场景](docs/screenshots/automation-tests.png) | ![本地 Mock 服务](docs/screenshots/local-mock.png) |

## 三步上手

1. **建项目**：首次打开是空工作台（已有一个默认团队），点「新建项目」；要分团队时再点「新建团队」。
2. **进接口**：项目页点「导入接口」选 OpenAPI / Postman / cURL 文件，或点「新建接口」手填方法和路径。
3. **跑起来**：在接口页点「调试」真实发送；点「保存为用例」进入自动化测试；在「Mock」里复制地址即可联调。

> 截图里的示例项目只用于演示。正常启动不会塞入示例数据，你的工作区保存在本机。

## 下载安装

最新版本在 [Releases](https://github.com/nabaonan/api-studio/releases)，每次推送 `main`
会自动构建三个平台：

| 平台 | 文件 | 安装 |
| --- | --- | --- |
| macOS | `.dmg`（Apple 芯片与 Intel 通用） | 打开后把应用拖进「应用程序」 |
| Windows | `.zip` 便携版 | 解压后双击 `rustapi-studio.exe` |
| Linux | `.tar.gz` | 解压后运行 `./rustapi-studio`，或 `./install.sh` 安装到应用菜单 |

macOS 首次打开若被系统拦截，右键应用 →「打开」即可。Linux 需要 GTK 4.14 或更新版本。

## 从源码构建

需要 Rust 1.97 或更新。

```bash
cargo build          # 编译
cargo run            # 运行
cargo test           # 单元测试与集成测试
```

无头截图（与设计稿比对用）：

```bash
cargo run -- --screenshot shots/now.png
```

<details>
<summary>截图与打包的更多参数</summary>

窗口尺寸用 `RUSTAPI_SIZE=1440x900` 指定。截图时可临时覆盖外观：
`RUSTAPI_THEME=dark|light|system`、`RUSTAPI_ACCENT=teal`、`RUSTAPI_STYLE=rounded`、
`RUSTAPI_FONT_SCALE=1.2`。

本机打包：

```bash
cargo build --release
bash scripts/package-macos.sh 1.0.1      # macOS
bash scripts/package-linux.sh 1.0.1      # Linux
./scripts/package-windows.ps1 -Version 1.0.1   # Windows
```

macOS 也可以直接双击 `scripts/打包应用.command`。推送到 `main` 后，
GitHub Actions 会生成版本号、分组 changelog、三个平台安装包和校验和并创建 Release。

</details>

## 项目结构

| 路径 | 说明 |
| --- | --- |
| `src/app.rs` | 状态、导航与页面装配 |
| `src/ui.rs` / `src/theme.rs` | 颜色令牌、控件、主题与字号 |
| `src/model.rs` | 工作区数据模型与持久化 |
| `src/importer.rs` / `src/exporter.rs` | 接口导入与导出 |
| `src/http.rs` | HTTP 请求执行 |
| `src/mock.rs` | Mock 服务与期望匹配 |
| `src/ws.rs` | WebSocket 会话 |
| `src/codegen.rs` | 请求代码生成 |
| `src/update.rs` | 检查更新与应用内下载 |
| `testdata/` | 导入测试数据 |

## 说明

本项目是独立的非官方实现，与 Apifox 无关联，未使用其图标或界面素材。
接口格式与交互尽量对齐原版，规则和字节级依据记录在 [MECHANICS.md](MECHANICS.md)。
