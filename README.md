# RustAPI Studio

用纯 Rust 复刻 Apifox 核心体验的原生 API 工作台。界面基于
[Native Shell (NSH)](https://crates.io/crates/nsh-core) 与 Rust 编写，
一套代码同时运行在 macOS、Windows 和 Linux 上。

## 已有功能

- **接口管理**：目录 / 模块树、接口增删改、请求方法与路径、参数、Header、Body 编辑。
- **导入导出**：OpenAPI / Swagger、Postman、cURL、Apifox 等格式的导入，OpenAPI 导出。
- **真实请求**：基于 `reqwest` 发送 HTTP 请求，支持查询参数、Header、JSON / 表单 / 原始
  Body、超时与环境变量，响应头、状态码、耗时与响应体展示。
- **环境与变量**：多环境、前置 URL、项目级变量与接口路径变量替换。
- **数据模型**：JSON 示例自动推导字段树，模型复用与引用。
- **Mock 服务**：内置 `tiny_http` 服务，按模块 ID + 路径匹配，支持保存示例与期望
  （条件匹配、优先级、自定义响应），并提供可直接打开的 Mock 地址。
- **WebSocket**：连接、发送、接收消息与会话状态展示。
- **自动化测试**：测试用例、断言、运行结果与历史记录。

## 构建与运行

```bash
# 开发构建
cargo build

# 运行
cargo run

# 测试
cargo test
```

无头截图（用于与设计稿比对）：

```bash
cargo run -- --screenshot shots/now.png
```

窗口尺寸可通过 `RUSTAPI_SIZE=1440x900` 指定。

## 项目结构

| 路径 | 说明 |
| --- | --- |
| `src/app.rs` | 应用状态、导航与各页面装配 |
| `src/ui.rs` | 颜色令牌、图标与基础控件 |
| `src/model.rs` | 工作区数据模型与持久化 |
| `src/importer.rs` / `src/exporter.rs` | 接口导入与导出 |
| `src/http.rs` | HTTP 请求执行 |
| `src/mock.rs` | Mock 服务与期望匹配 |
| `src/ws.rs` | WebSocket 会话 |
| `theme.json` | 主题令牌 |
| `testdata/` | 导入测试数据 |
| `*.test.tsx` | NSH 界面自动化测试 |
