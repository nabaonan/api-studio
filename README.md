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
  环境、测试与历史。没有接口（甚至没有模块）的项目也能直接进入：进入后显示项目概览、
  左侧模块树和「新建接口 / 导入接口」，第一次新建接口时会自动补一个默认模块；首次启动
  和清空后的工作区不会再自动灌入示例项目或示例接口。
- **接口管理**：目录 / 模块树、接口增删改、请求方法与路径、参数、Header、Cookie、Body 编辑；
  目录树右边缘可拖动调整宽度，重复导入同一接口时按「方法 + 路径」覆盖，不重复创建。
  请求体选择 JSON 时用带语法高亮的代码编辑器编辑，键、字符串、数字和字面量分色显示；
  导入 OpenAPI 时保留请求体里的多组命名示例，Body 区以「示例」标签切换，切换或
  编辑都不会丢掉其它示例，发送使用当前示例，导出时按 OAS key 写回 `examples`
  映射；示例较多时标签自动换行，文档页的「请求体」也带同一组示例标签，不再只显示
  第一组；参数自己的 `examples` 也会取第一项填进「示例值」列；导入预览会在接口
  右侧标出「N 组入参示例」，导入完成后直接落在有内容的标签页（请求体、请求头或
  参数），不会停在空的参数页；
  组件库里的「响应组件」「鉴权组件」等分组可以点击标题收起或展开，与「接口」「数据模型」
  「组件库」三个分区的折叠方式一致。
  目录里的方法类型最多四个字符（DELETE 显示为 DEL，PATCH / OPTIONS 显示为
  PAT / OPT），方法列固定宽度、左对齐，因此不同类型的接口名称都从同一列开始；
  接口详情页仍显示完整的方法类型。
- **多种返回状态**：一个接口可以定义任意多个返回状态（例如 200 / 202 / 400 / 401 /
  409 / 423），每个状态有自己的说明、响应头、返回结构和多组示例。导入 OpenAPI 时
  会保留文档里的全部数字状态（`default` 与 `2XX` 这类范围键不生成标签）。
  文档页和编辑页都用卡片式标签切换状态，标签上只写状态码（200 / 401，不带
  描述文字），2px 间距、8px 上圆角，未选中是浅灰卡片，选中的白色卡片与下面
  的面板连成一体。状态颜色按区间取原版设计变量：2xx 绿、3xx 蓝、4xx 金、5xx 红；
  点哪个状态就显示哪个状态的 Headers、Body 返回结构和示例。
  文档只写了说明、没有响应体时，会按说明生成一份带「自动生成」标记的示例，避免
  点开是空白。编辑页可逐状态修改状态码、名称、内容类型、说明和响应头；返回结构
  可直接编辑，示例以同样的卡片标签排列，鼠标划过示例内容时右上角淡入编辑/删除按钮，
  点编辑打开「修改示例」弹框（720px 宽，与原版一致），在里面写示例名称、
  示例值（带行号的 JSON 编辑器，可自动生成）、OAS key、描述与 OAS 扩展；
  保存和自动生成按原版用 4 空格缩进，OAS key 与同一响应内的其他示例重复时
  会提示且不保存，OAS 扩展不是 JSON 对象时也不保存。
  导入 OpenAPI 时会保留 `examples` 里的键作为示例的 OAS key，打开弹框时原样
  回显；导出时再把这个键写回 `examples` 的字段名，没有 key 时依次退回示例名和
  `example-N`。示例对象里的 `x-` 键会收进 OAS 扩展，导出时展开到示例对象上，
  且不会覆盖 `summary`、`description`、`value`。OAS key 旁的 ⓘ 用原版文案
  解释这一用途。删除示例前会先弹确认，不再直接删除；只剩一个示例时也能删。
  导出 OpenAPI 时全部状态一起写回。
- **导入导出**：OpenAPI / Swagger、Postman、cURL、Apifox 等格式的导入，OpenAPI 导出。
  OpenAPI 里的响应示例按示例的 `summary` 命名展示；没有 `summary` 时用示例的键名，
  名称最多保留 100 个字符。
  OpenAPI 3 的 `multipart/form-data` 与 `application/x-www-form-urlencoded` 请求体会
  转成表单行，`format: binary` 的字段是文件选择行，选中文件后发送的是真实文件内容；
  Swagger 2 的 `in: formData` 参数按 `consumes` 判断是表单还是 multipart。
  本应用「导出环境」生成的 JSON 再导入时会还原为一个环境（不是一条空路径接口），
  同名环境按名称合并变量。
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
  （条件匹配、优先级、自定义响应）。Mock 地址表按每个返回状态一行列出（名称、来源、
  URL）：第一条接口响应不加参数，之后的地址带 `?apifoxResponseId=<状态码>`，打开
  哪个地址就返回哪个状态的状态码、响应头和响应体；同一 method + path 有多个接口时，
  地址先带 `?apifoxApiId=<接口 ID>`，与原版一致。Mock 响应体与期望返回体使用带
  行号的 JSON 语法高亮编辑器；新建期望时可一键自动生成示例，也可以从右侧「示例数据」
  下拉直接选接口的响应示例、当前 Mock 响应或最近调试响应。
- **WebSocket**：连接、发送、接收消息与会话状态展示。
- **自动化测试**：测试用例按「全部 / 正向 / 负向 / 边界值 / 安全性 / 其他」分组，
  每个用例可选分组，支持断言、逐个运行、全部运行、运行结果与历史记录。新建和编辑
  用例在右侧抽屉里完成，切换分组只会筛选列表，不会关闭正在填写的用例。抽屉按
  Params / Body / Headers / Cookies / Auth 分成可切换的请求部分，每一部分都能添加
  参数；Body 和编辑模式一样提供 none / form-data / x-www-form-urlencoded / JSON /
  XML / Text / Binary / GraphQL / msgpack 多种写法，表单类型可逐项选择。用例的请求
  地址、参数、请求头、Cookie、表单值和请求体都支持 `{{变量}}` 引用，运行时会带上
  用例自己的 Body 类型、认证和 Cookie。运行结果按 JSON 缩进展开，键、字符串、数字
  和字面量分色高亮；结果较多时在结果框内滚动，不挤占用例表单。
- **调试响应区**：拖动响应面板的上边缘即可调整高度（向上变高、向下变矮）。
  分隔线上有一条短抓手，命中区域比细线更宽，鼠标移上去整条线变成主题色，
  拖动时中央会实时显示「响应区高度 N px」；双击分隔线恢复默认高度。
  高度会保存在工作区里，下次打开保持不变。
- **生成请求代码**：调试栏的代码按钮打开两栏「生成代码」窗口：左侧是 C / C++ / Go /
  HTTP / JavaScript / PHP / Ruby / R / Dart / Shell / Java / Swift / Python / C# /
  Objective-C / OCaml 列表，右侧用标签切换 cURL、cURL-Windows、Httpie、wget、
  PowerShell 等写法，并按接口的方法、地址、请求头与请求体生成代码，可一键复制。
  代码按所选语言做语法高亮：关键字、类型、字符串、数字、注释、函数名、
  变量与属性使用不同颜色，浅色和深色主题各有一套配色。
- **检查更新**：设置 → 「关于」的版本号旁可以直接「检查更新」，向
  [GitHub Releases](https://github.com/nabaonan/api-studio/releases) 查询最新版本。
  有新版本时显示版本号、更新说明和「去下载」；点「去下载」就在软件内下载当前
  系统的安装包，下载区显示百分比、已下载 / 总计、速度与「取消」，完成后可以
  「打开安装包」或「打开所在文件夹」。已是最新时显示“您现在使用的版本为最新版本”。
  检查失败、GitHub 限流或没有对应平台的安装包都会给出中文提示，不会静默失败。
  版本号在发布构建时取自 tag（`RUSTAPI_VERSION`），本地构建用 `Cargo.toml`
  的版本，因此本机源码构建不会被误报为旧版本。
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
| `src/update.rs` | 检查 GitHub Release、版本比较与软件内下载 |
| `src/ws.rs` | WebSocket 会话 |
| `theme.json` | 主题令牌 |
| `testdata/` | 导入测试数据 |
| `*.test.tsx` | NSH 界面自动化测试 |
| `scripts/` | macOS / Windows / Linux 打包脚本 |
| `.github/workflows/release.yml` | 自动版本、构建、Release 与 changelog 流水线 |
| `CHANGELOG.md` | 由流水线在发布时自动更新的更新日志 |
