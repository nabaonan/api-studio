# RustAPI Studio

用纯 Rust 复刻 Apifox 核心体验的原生 API 工作台。界面基于
[Native Shell (NSH)](https://crates.io/crates/nsh-core) 与 Rust 编写，
一套代码同时运行在 macOS、Windows 和 Linux 上。

## 下载

最新版本与安装包在 **[Releases](https://github.com/nabaonan/api-studio/releases)**。
每次推送到 `main`，GitHub Actions 会自动构建 macOS 通用包（Apple 芯片与 Intel
通用）、Windows 和 Linux 安装包，生成版本号与 changelog，并把每个平台的下载链接
直接写在 Release 说明里，点一下就能下载。

> **GitHub Actions 提示「账单 / 付款失败」时任务不会启动。** 私有仓库的构建会消耗
> 账号的付费额度，两种解决办法任选一种：
>
> 1. **把仓库改为公开**（推荐，公开仓库的标准构建免费）：仓库页面 →
>    Settings → General → 页面最下方 Danger Zone → Change visibility → Public。
>    改完再推送一次代码，发布流程就会自动跑完。
> 2. 打开 GitHub 的 **Billing & plans** 页面，更新付款方式或提高 spending limit。
>
> 不想等 GitHub，也可以直接双击 `scripts/打包应用.command`，在本机编译并生成
> `dist/` 里的安装包。

## 已有功能

- **团队与项目**：团队 → 项目 → 模块三级结构；顶部「项目」下拉可在任意页面切换项目，
  项目首页可创建团队、创建项目、编辑团队 / 项目设置，每个项目独立保存自己的模块、接口、
  环境、测试与历史。
- **接口管理**：目录 / 模块树、接口增删改、请求方法与路径、参数、Header、Cookie、Body 编辑；
  目录树右边缘可拖动调整宽度，重复导入同一接口时按「方法 + 路径」覆盖，不重复创建。
  目录里的方法类型最多四个字符（DELETE 显示为 DEL，PATCH / OPTIONS 显示为
  PAT / OPT），方法列固定宽度、左对齐，因此不同类型的接口名称都从同一列开始；
  接口详情页仍显示完整的方法类型。
- **导入导出**：OpenAPI / Swagger、Postman、cURL、Apifox 等格式的导入，OpenAPI 导出。
- **真实请求**：基于 `reqwest` 发送 HTTP 请求，支持查询参数、Header、Cookie（编辑页的 Cookies 标签会合并成一个 Cookie 请求头）、JSON / 表单 / 原始
  Body、超时与环境变量，响应头、状态码、耗时与响应体展示。
- **环境与变量**：多环境、前置 URL；「环境管理」分「全局变量 / 全局参数 / 环境」三栏。
  全局变量在所有环境下共享，调试时先读当前环境、没有同名变量再读全局；全局参数
  （Header / Cookie / Query / Body）随每个请求一起发送，每一行都有「启用」开关，
  停用后不再附加，接口自己的同名值优先。调试区的「请求」标签显示实际发出的方法、
  地址、请求头与请求体，能直接看到全局参数有没有带上；发送成功后响应栏还会显示
  「全局参数 N 项已带上」，点一下就能查看请求头。中文等非 ASCII 的请求头值也会
  原样发送，不再被静默丢弃。WebSocket 握手同样会带上全局参数。
  新建环境后立即弹出命名框，也可以随时右键环境（左侧列表、环境页标题或环境管理
  列表）选择重命名、复制、导出为 JSON、设为当前环境或删除；删除前会二次确认。
- **变量引用**：编辑参数、请求头、请求体时，把鼠标移到输入框上，右侧会浮现一个
  变量图标；点击它可从环境变量或全局变量中挑选并插入 `{{变量名}}`，调试发送时按
  当前环境解析，值里还可以再引用其他变量。读取变量的弹框支持右上角关闭。
- **数据模型**：JSON 示例自动推导字段树，模型复用与引用；示例数据统一按两空格缩进显示。
- **Mock 服务**：内置 `tiny_http` 服务，按模块 ID + 路径匹配，支持保存示例与期望
  （条件匹配、优先级、自定义响应），并提供可直接打开的 Mock 地址。Mock 响应体与
  期望返回体使用带行号的 JSON 语法高亮编辑器；新建期望时可一键自动生成示例，
  也可以从右侧「示例数据」下拉直接选接口的响应示例、当前 Mock 响应或最近调试响应。
- **WebSocket**：连接、发送、接收消息与会话状态展示。
- **自动化测试**：测试用例按「全部 / 正向 / 负向 / 边界值 / 安全性 / 其他」分组，
  每个用例可选分组，支持断言、逐个运行、全部运行、运行结果与历史记录。新建和编辑
  用例在右侧抽屉里完成，切换分组只会筛选列表，不会关闭正在填写的用例。抽屉按
  Params / Body / Headers / Cookies / Auth 分成可切换的请求部分，每一部分都能添加
  参数；Body 和编辑模式一样提供 none / form-data / x-www-form-urlencoded / JSON /
  XML / Text / Binary / GraphQL / msgpack 多种写法，表单类型可逐项选择。用例的请求
  地址、参数、请求头、Cookie、表单值和请求体都支持 `{{变量}}` 引用，运行时会带上
  用例自己的 Body 类型、认证和 Cookie。
- **生成请求代码**：调试栏的代码按钮打开两栏「生成代码」窗口：左侧是 C / C++ / Go /
  HTTP / JavaScript / PHP / Ruby / R / Dart / Shell / Java / Swift / Python / C# /
  Objective-C / OCaml 列表，右侧用标签切换 cURL、cURL-Windows、Httpie、wget、
  PowerShell 等写法，并按接口的方法、地址、请求头与请求体生成代码，可一键复制。
  代码按所选语言做语法高亮：关键字、类型、字符串、数字、注释、函数名、
  变量与属性使用不同颜色，浅色和深色主题各有一套配色。
- **外观与主题**：设置里可以切换「跟随系统 / 浅色 / 深色」，主题色提供经典蓝、靛青、青碧、松绿、琥珀、玫瑰、紫罗兰、石墨八种，界面风格提供默认、圆润、紧凑三种，字体大小可从 60% 调到 140%。选好之后按钮、链接、高亮和文字配色立即更新，并保存在工作区里，下次打开直接生效。「通用」和「关于」是从设置窗口打开的独立弹层，右上角的关闭只收起当前弹层并回到设置，不会把整个设置关掉；底部「完成」才会关闭设置。
- **Mock**：只有本机内置的「本地 Mock」，按需求暂时去掉了云端和自托管选项。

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

窗口尺寸可通过 `RUSTAPI_SIZE=1440x900` 指定。截图时还可以用
`RUSTAPI_THEME=dark|light|system`、`RUSTAPI_ACCENT=teal`、`RUSTAPI_STYLE=rounded`
和 `RUSTAPI_FONT_SCALE=1.2` 临时指定外观，方便逐个主题比对。

## 打包与发布

本地打 macOS 包（生成 `.app` 与 `.dmg`）。
不想敲命令的话，直接在 Finder 里双击 `scripts/打包应用.command` 即可：

```bash
cargo build --release
bash scripts/package-macos.sh 1.0.1
```

Windows（PowerShell）与 Linux：

```powershell
cargo build --release
./scripts/package-windows.ps1 -Version 1.0.1
```

```bash
cargo build --release
bash scripts/package-linux.sh 1.0.1
```

### 自动发布流程

`main` 分支每次推送都会触发 `.github/workflows/release.yml`：

1. 版本号 = `Cargo.toml` 的主次版本 + 工作流运行序号，例如 `1.0.7`，标签为 `v1.0.7`；
2. 三个平台包并行构建：macOS 只用一个任务同时编译 Apple 芯片与 Intel 并合成
   通用二进制，只产出一份 dmg；Windows 产出 zip 便携版，Linux 产出 tar.gz
   （含桌面图标和安装脚本）。macOS 构建按 10 倍计费，合并后每次发布只占一份
   macOS 额度；
3. 根据上一个标签到当前提交的 commit 自动生成分组 changelog（新功能 / 修复 /
   性能优化 / 其他）；
4. 创建 GitHub Release，标题只显示版本号（例如 `v1.0.7`），附上校验和，并在说明里列出各平台**可直接点击下载**的链接；
5. 把这一版 changelog 写回 `CHANGELOG.md`。

也可以在 Actions 页面手动点「Run workflow」发布。

## 项目结构

| 路径 | 说明 |
| --- | --- |
| `src/app.rs` | 应用状态、导航与各页面装配 |
| `src/ui.rs` | 颜色令牌、图标与基础控件 |
| `src/theme.rs` | 亮色 / 暗色 / 跟随系统、主题色、界面风格与字号 |
| `src/model.rs` | 工作区数据模型与持久化 |
| `src/codegen.rs` | 生成代码窗口的语言、变体与代码模板 |
| `src/importer.rs` / `src/exporter.rs` | 接口导入与导出 |
| `src/http.rs` | HTTP 请求执行 |
| `src/mock.rs` | Mock 服务与期望匹配 |
| `src/ws.rs` | WebSocket 会话 |
| `theme.json` | 主题令牌 |
| `testdata/` | 导入测试数据 |
| `*.test.tsx` | NSH 界面自动化测试 |
| `scripts/` | macOS / Windows / Linux 打包脚本 |
| `.github/workflows/release.yml` | 自动版本、构建、Release 与 changelog 流水线 |
| `CHANGELOG.md` | 由流水线在发布时自动更新的更新日志 |
