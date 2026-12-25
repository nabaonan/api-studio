# 行为与数值记录：返回状态、状态颜色与逐状态 Mock

本文件记录原版 Apifox 中「一个接口多种返回状态」的实际实现依据：先反编译主程序，
确认它只是 Electron 启动器；再反编译真正承载界面的渲染进程 bundle，找到状态标签、
状态颜色、状态短名和逐状态 Mock 地址的原始函数。下面每个数值都标出来源函数地址
（原生 Mach-O 用虚拟地址，JavaScript 用文件 + 字节偏移 + webpack 模块号）。

## 1. 反编译范围

### 1.1 原生主程序：10 个函数逐个读过

- 文件：`/Applications/Apifox.app/Contents/MacOS/Apifox`
- SHA-256：`4fe2b0606ea5acff7ceea047a3edc0a424ca597bae80359c0339e78a1bc54faa`
- 格式：Mach-O 64-bit arm64，69,200 字节，10 个函数，已 strip；11 个导入
  （8 个来自 `/usr/lib/libSystem.B.dylib`，3 个来自
  `@rpath/Electron Framework.framework/Electron Framework`）。
- 本机已开 Deep mode，但未安装 Ghidra，`native_function_pseudocode` 自动退回
  内置 clean-room lifter（每个返回都带 `deep_engine_unavailable`，明确写着
  “Ghidra isn't installed”）；下表是它的结果，没有把内置输出冒充成 Ghidra
  结果。对一个 10 函数的启动器来说足够精确。
- 2026-12-21 本轮再次 `core_target_open` 同一 SHA-256、69,200 字节的主程序，
  `native_functions_list` 仍为 **10** 个函数；`native_strings_find` 搜
  `setting`、`message`、`mock`、`status`、`port`、`response`、`apifox`、
  `environment`、`baseUrl`、`update`、`version` 全部 **0** 条，
  `native_strings_browse` 全文件仍只有 **2** 条字符串；
  `native_function_pseudocode` 对 10 个地址逐个调用并等齐结果，结论与下表
  完全一致。原生层没有新的接口、设置、消息或 Mock 业务值。
- 2026-12-25 本轮（代理协议 / SOCKS5）再次 `core_target_open` 同一
  SHA-256、**69,200** 字节的主程序：`native_functions_list` 仍是
  **10** 个函数；`native_strings_find` 用
  `proxy|bypass|setting|message|update|port|apifox` 搜 **0** 条；
  `native_function_pseudocode` 对 10 个地址（`0x1000005A8`、
  `0x100000608` 及 7 个导入桩、`0x1000006F8` 落在 `sub_100000608` 体内）
  逐个调用并等齐结果，仍只有 `entry` @ **0x1000005A8** 与
  `sub_100000608` @ **0x100000608** 有函数体。代理协议因此继续在渲染进程
  与主进程 bundle 里取证（见 §2.22）。
- 2026-12-25 再次复检（同日，SOCKS5 落地后）：`core_target_open` 同一
  SHA-256、**69,200** 字节；`native_functions_list` **10** 个；
  `native_strings_find` 以
  `setting|message|port|response|status|mock|apifox|environment|update|proxy|history|example`
  搜 **0** 条；`native_strings_browse` 仍只有
  `ELECTRON_RUN_AS_NODE` @ **0x1000007C4**、`/dev/null` @ **0x1000007D9**；
  `native_function_pseudocode` 逐个读完 `entry`、`sub_100000608` 与 7 个导入桩，
  分支与 §1.1 表一致。`src/main.rs` 的 stdio 保护仍按
  `fstat >= 0 跳过 / 仅 EBADF(9) / freopen("/dev/null","r"|"w")` 实现，
  `cargo build`、210 项库测试 + 1 项 bin 测试 + 全部集成测试通过。
  原生层无新增业务值；本轮业务值仍是 §2.22 的 `http|socks5` 与例外列表。

| 虚拟地址 | 函数 | 指令 / 大小 | 反编译结论 |
| --- | --- | --- | --- |
| `0x100000000` | `__mh_execute_header` | 0 / 0 | Mach-O 头符号，只有 `goto label_0`，不是可执行函数 |
| `0x1000005A8` | `entry` | 24 / 96 | 保存 argc/argv，先调 `sub_100000608`，再按 fuse + 环境变量选择 Electron 入口 |
| `0x100000608` | `sub_100000608` | 63 / 252 | 对 fd 0/1/2 做 `fstat`，`EBADF` 时 `freopen("/dev/null", …)` |
| `0x100000704` | `_ElectronInitializeICUandStartNode@stub` | 3 / 12 | 跳到 Electron Framework 的导入桩 |
| `0x100000710` | `_getenv@stub` | 3 / 12 | 跳到 libSystem 的 `getenv` |
| `0x10000071C` | `_ElectronMain@stub` | 3 / 12 | 跳到 Electron Framework 的 `ElectronMain` |
| `0x100000728` | `IsRunAsNodeEnabled@stub` | 3 / 12 | 跳到 `electron::fuses::IsRunAsNodeEnabled` |
| `0x100000734` | `_freopen@stub` | 3 / 12 | 跳到 libSystem 的 `freopen` |
| `0x100000740` | `___error@stub` | 3 / 12 | 跳到 libSystem 的 `__error`（errno 地址） |
| `0x10000074C` | `_fstat@stub` | 3 / 12 | 跳到 libSystem 的 `fstat` |

`entry` 的真实分支（0x1000005A8–0x100000604）：

1. `x19/x20` 保存 `argv/argc`，**0x1000005BC** `bl sub_100000608`；
2. **0x1000005C4** `bl IsRunAsNodeEnabled`，`cbnz w0` 只在 fence 返回非 0 时
   继续；返回 0 → 尾调用 `ElectronMain`（@ **0x10000071C**）；
3. **0x1000005DC** 取 `getenv("ELECTRON_RUN_AS_NODE")`；**0x1000005E8**
   `cbz x0`（空指针）或 **0x1000005F0** `cbz w8`（首字节为 0，即空字符串）
   → 仍走 `ElectronMain`；
4. 变量非空 → 尾调用 `ElectronInitializeICUandStartNode`
   （@ **0x100000704**）。

`sub_100000608` 建 0xA0 字节栈帧，把 `sp..sp+0x8F` 共 0x90 字节填 `0xAA`
（`movi v0.16b,#0xaa` 后 4 条 `stp q0,q0` + 1 条 `str q0`），依次 `fstat(0)`、
`fstat(1)`、`fstat(2)`；返回负值且 `errno == 9`（`EBADF`）时，用
`freopen("/dev/null", mode, stream)` 重定向。逐条地址：

| 规则 / 值 | 地址 |
| --- | --- |
| `fstat(0)` / `fstat(1)` / `fstat(2)` | **0x100000634 / 0x100000644 / 0x100000654** |
| 失败判断 `tbnz w0,#0x1f`（只看符号位） | **0x100000638 / 0x100000648 / 0x100000658** |
| `___error()` | **0x100000668 / 0x10000069C / 0x1000006D0** |
| 取 errno `ldr w8,[x0]` | **0x10000066C / 0x1000006A0 / 0x1000006D4** |
| `cmp w8,#0x9`（EBADF） | **0x100000670 / 0x1000006A4 / 0x1000006D8** |
| 非 EBADF 时 `b.ne` 跳过 | **0x100000674 / 0x1000006A8 / 0x1000006DC** |
| 载入 `__stdoutp` / `__stderrp` / `__stdinp` | **0x10000067C / 0x1000006B0 / 0x1000006E4**（GOT **0x100004010 / 0x100004008 / 0x100004000**） |
| `/dev/null` 的 `adr` | **0x100000684 / 0x1000006B8 / 0x1000006EC** |
| 模式 `"w"` 的 `adr` | **0x10000068C / 0x1000006C0**；模式 `"r"` @ **0x1000006F4** |
| `freopen` 调用 | **0x100000694 / 0x1000006C8 / 0x1000006FC** |

- fd 0（`__stdinp` @ GOT **0x100004000**）用 `"r"`（模式字节 @ **0x1000007E3**）；
- fd 1（`__stdoutp` @ GOT **0x100004010**）用 `"w"`（@ **0x1000007E5**）；
- fd 2（`__stderrp` @ GOT **0x100004008**）也用 `"w"`，没有第四个分支。

模式字节按原文件量过：`0x1000007D9` 起是 `/dev/null\0r\0w\0`
（`2f 64 65 76 2f 6e 75 6c 6c 00 72 00 77 00`），所以
**0x1000007E3** = `r`，**0x1000007E5** = `w`。

整个文件只有两个可读字符串，`native_xrefs_list` 的引用也已走完：

- `ELECTRON_RUN_AS_NODE` @ **0x1000007C4**，只被 `entry` 的 **0x1000005DC**
  引用一次；
- `/dev/null` @ **0x1000007D9**，只被 `sub_100000608` 的 **0x100000684 /
  0x1000006B8 / 0x1000006EC** 引用三次。

`native_function_callers_list` 显示 `sub_100000608` 只被 `entry` 在
**0x1000005BC** 调用，`address_taken = 0`，没有函数指针调用。

这是 Electron 在 macOS 上“从 Finder 启动、没有终端”的 stdio 保护。结论：
原版是 Electron 2.8.58 应用，主程序只负责启动 Electron 和修复被关闭的
stdio，没有接口、状态、示例、Mock、设置或消息逻辑；这些规则的地址在 §2 的
`app.asar` bundle 里。参考链是
`entry → ElectronMain → Electron Framework → app.asar/package.json 的 main →
dist/main/main.js → dist/renderer/*.js`。

**构建对应**：原生层唯一能落进重建版的规则是 stdio 保护。
`src/main.rs::stdio_repair_for(fd)` 按上表返回
fd 0 → `__stdinp` + `"r"`、fd 1 → `__stdoutp` + `"w"`、fd 2 →
`__stderrp` + `"w"`，其余 `None`；`guard_closed_stdio()` 在 `main()` 第一行
按 0→1→2 逐个 `fstat`，只处理 `EBADF`，再调 `freopen("/dev/null", mode,
stream)`，失败判断用 `fstat(…) >= 0` 跳过，对应 `tbnz w0,#0x1f`。详见 §3.7。

**逐轮复核记录**（同一 SHA-256，均为重新打开、重新调用工具，不转抄旧记录）：

| 日期 | 复核内容 | 结果 / 改动 |
| --- | --- | --- |
| 2026-12-18 | 10 个函数逐个 `native_function_pseudocode`；`native_strings_find` 搜业务词 | 只有 `entry`、`sub_100000608` 有真实函数体；业务字符串 0 条 |
| 2026-12-18 | 按 `native_bytes_find` 重量渲染/主进程 bundle 字节 | 修正旧记录偏移；发现并删除自造的 `/idMode`、`/mock` 前缀（§3.3） |
| 2026-12-19 | 再读 10 个函数 + 63 条指令；`native_xrefs_list` / `native_bytes_show` | 把 `fstat` 分支从 `== 0` 改成 `>= 0`（符号位测试）；补 `stdio_repair_for` 测试 |
| 2026-12-21 | 再读 10 个函数；搜 setting/message/mock/status/port/response/apifox/environment/baseUrl/update/version | 仍只有两个真实函数体、0 条业务字符串；没有新原生规则，构建已按 §3.7 对应 |
| 2026-12-21 | 本轮再次 `core_target_open`（同一 SHA-256 4fe2b060…54faa）并逐个 `native_function_pseudocode` 10 个地址；随后按 ASAR 头解包，`native_bytes_find` 复核 `HttpRequestBuilder.cjs`、zh-CN locale 与 92801/15460 | 原生层结论不变；据此修正 Body 全局参数只进 form 请求（§2.13.2），徽标改回原版“全”，补原版校验文案 |
| 2026-12-24 | 本轮再次 `core_target_open`（同一 SHA-256 4fe2b060…54faa）；`native_functions_list` 仍 10 个函数，`native_strings_find` 搜 `name`/`setting`/`message`/`port`/`apifox` 全 0，`native_function_pseudocode` 对 10 个地址逐个调用并等齐；再按 ASAR 头解出 4 个渲染 bundle，逐字节复核 §1.4 的常量 | 原生层仍只有两个真实函数体；复核中发现导入接口名的回退被写成了 `summary → operationId → path`，原版是 `summary ?? "METHOD path"`（§2.18），已按字节地址改正并补测试 |

### 1.2 业务函数（渲染进程 bundle）

以下偏移都按 `app.asar` 里解出的原始字节重新量过（文件开头的 `-*/` 也算在内；
早期记录少了这 3 个字节，已按原始文件修正）。本轮又用 `native_bytes_find` 复核
并改正了几处“模块起点/函数起点/表达式起点”混用的偏移：502594 模块 @ **44,035**、
`function d` @ **44,290**、`p.replace` @ **45,192**、`&${s}=${n}` @ **45,652**；
`index.0bd97205c9f6a349.js` 的 `M=Number("4523")` @ **143,534**；
`92801.9aa60961.async.js` 的 `substring(0,100)` @ **57,573**。

示例弹框的偏移也在这一轮按当前解包的字节重新量过：旧记录里的 `R` @ 60,684、
`D` @ 64,938 是上一版解包的读数；当前 `75562.4355bffa.async.js` 里 `R` 从
**60,648** 开始（`size:"720"` @ 60,809），`D` 从 **62,064** 开始。新版
`2527.4ac45ab4.async.js`（模块 751720）才带 `描述` 与 `OAS key` 字段，
`size:"720"` @ **17,743**。

| 作用 | 文件 | 模块号 | 函数/位置（字节偏移） |
| --- | --- | --- | --- |
| 状态颜色公式 | `dist/renderer/98772.7cf8225d.async.js` | 17951 | `f`（导出 `xj`）@ **115,749**；模块 @ 112,891 |
| 状态短名表 | 同上 | 195331 | `s`（导出 `UE`）@ **110,612**；模块 @ 110,397 |
| 文档返回响应卡片 | 同上 | 673976 | `eu` @ **45,103**，标签 `eh` @ **45,588** |
| 示例取值与 summary | `dist/renderer/92801.9aa60961.async.js` | 364035 | `getExampleValueAndSummary` 方法 @ **47,001**；`processSingleResponse` 方法 @ **56,910** |
| 示例展示名 | 同上 | 364035 | `"".concat(d||n)` @ **57,557**，`substring(0,100)` @ **57,573**（另见 58,627、59,239） |
| 响应导入（每个状态键） | 同上 | 364035 | `handleResponses` @ **60,087**（`Object.keys(e).forEach` @ 60,163，不筛 `default`）；`processSingleResponse` @ **56,898**；`isNaN(Number(t))?200:Number(t)` @ **57,329** |
| 附加响应扩展键 | 同上 | 364035 | `expendResponsesKey` @ **144,028** 生成 `x-apifox-additional-responses`（字面量 @ **144,065**）；数组项按 `statusCode` 再走 `processSingleResponse` |
| Swagger 2 转换调用点 | 同上 | 364035 | 识别 `swagger:"2.0"` 后调 `p.convertObj(o,{appNameLower:…,warnOnly:!0,patch:!0})` @ **161,347** |
| Swagger 2 → OpenAPI 3 转换 | `dist/renderer/77396.0094ec4c.async.js` | 203935 | `convertObj` @ **28,073**；`formData` 分支 @ **9,134**；默认 `application/x-www-form-urlencoded` @ **9,177**；`consumes` 含 multipart @ **9,229**；无 `consumes` 且有文件参数 → multipart @ **9,333 / 9,393** |
| Mock 表格逐状态行 | `dist/renderer/79800.a2ab59eb.async.js` | 450620 | `${A3}ResponseId` @ **5,971**；默认行 @ **7,015**；来源列 @ **7,075** |
| Mock 地址拼接 | 同上 | 502594 | 模块 @ **44,035**；`function d`（导出 `M`）@ **44,290** |
| 常量（apifox / 4523） | `dist/renderer/index.0bd97205c9f6a349.js` | 169508 | `A="apifox"` @ **143,278**，`M=Number("4523")` @ **143,534** |
| Mock 两个 base（m1 / m2） | 同上 | 169508 | `S` @ **602,982**（pathMode `…/m1/{projectId}-{version}-{service}`；idMode 字面量 @ **603,051**）；`T` @ **603,111**（自托管，idMode 字面量 @ **603,160**） |
| 响应摘要条（耗时/大小） | `dist/renderer/56760.806e386f.async.js` | 48791 | 模块 @ **8,347**；大小 @ **8,616**；`M` @ **8,693**；`K` @ **8,754**；耗时 @ **8,825**；`s` @ **8,870** |
| 响应体查看器的大小单位 | `dist/renderer/33800.12b6aa79.async.js` | 398340 | 模块 @ **14,579**；`en` @ **25,843**；`>=1048576` @ **25,871**；`${t}B` @ **25,947** |
| 50 MiB 显示上限 | 同上 + 模块 558654 | 558654 | 模块 @ **30,936**；`v=0x3200000` @ **33,345**；比较 @ **26,177**；文案 key @ **22,874** |
| 测试报告摘要条（不采用） | `dist/renderer/58688.b772290c.async.js` | 433758 | 模块 @ **6,827**；大小 @ **16,115**；耗时 @ **16,245** |
| 状态标签样式 | `dist/renderer/async_panel_specs.4b8ee90a.css` | — | `.responseTabs` @ 19,905 起 |
| 示例 Tabs 组件 | `dist/renderer/75562.4355bffa.async.js` | 443734 | `D` @ **62,064**；`F="responseExamples-NkMHc5"` @ 61,985；`tabBarGutter:2` @ 62,908；`actions-wrap` @ 63,492 |
| 示例弹框（旧版表单） | 同上 | 443734 | `R` @ **60,648**；`size:"720"` @ 60,809；`onFinish` 4 空格 @ 60,991；自动生成 4 空格 @ 60,370 |
| 示例弹框（新版字段） | `dist/renderer/2527.4ac45ab4.async.js` | 751720 | `X` @ **17,377**；`q` 表单 @ 12,321；`description` 字段 @ 16,060；`oasKey` @ 16,229；`Duplicate OAS key` @ 16,308；`size:"720"` @ 17,743 |
| 卡片标签高度令牌 | `dist/renderer/index.efe6d7b0.css` | — | `--ui-tabs-card-height:42px` @ **84,738**；`--ui-tabs-card-gutter:2px` @ 84,664 |

### 1.3 主进程 bundle 里与导出、端口有关的函数

`app.asar.unpacked/dist/main` 是主进程真正执行的 bundle（`main.js` →
`load-jsc('main.jsc')`；`server.local.js` → `load-jsc('server.local.jsc')`）。它是
Node/Electron 的 JavaScript，不是原生 Mach-O，所以下面仍用“文件 + 字节偏移”
标地址；这些偏移是本轮按原始文件重新量过的。

| 作用 | 文件 | 函数/位置（字节偏移） |
| --- | --- | --- |
| 应用名 / API 前缀 | `context-extend-factory.js` | `function i(){return"apifox"}` @ **264,904**；`function n(){return"Apifox"}` @ 264,876 |
| 本地 Mock 默认端口（主进程侧） | 同上 | `function s(){return Number(4523)}` @ **265,075**，字面量 `Number(4523)` @ **265,095** |
| 官方站点 | 同上 | `function o()` @ **264,987**，`"https://apifox.com"` @ **265,055** |
| 响应组件导出 | `local-server-impl.js` | `buildResponseComponent=e=>` @ **54,979**；示例键 ``oasKey||t.name||`example-${r+1}` `` @ **55,339 / 55,355** |
| 路径响应导出（本重建版用的形状） | 同上 | `convertResponses=(e,t=[]` @ **55,987**；``oasKey||`${r+1}` `` @ **56,633**；`oasExtensions||"{}"` @ **56,676**；单示例判断 `1!==m||a` @ **56,974** |
| 媒体类型示例注入 | 同上 | ``oasKey||`${t}` `` @ **53,470**；`oasExtensions||"{}"` @ 53,553 |
| 响应对象的 `toOAS` | 同上 | `toOAS({orderIndex:e=0...` @ **2,053,699**；状态键 `[String(s.code)]`、`x-apifox` 扩展 |
| 示例模型 | 同上 | `class i{id;name;data;responseId;description;oasKey;oasExtensions` @ **2,054,200**；`toOAS()` @ **2,054,478** |

这组函数补上了渲染进程里看不到的两条规则：

1. **默认端口 4523 不只在渲染进程里。** 主进程 `context-extend-factory.js` 的
   `function s(){return Number(4523)}` 在同一位置返回它，说明这是应用级常量，
   不是某个页面的局部值。
2. **导出的示例键有明确的回退顺序。** `convertResponses` 用
   `t.oasKey || String(序号)`（序号从 1 起）；`buildResponseComponent` 用
   `t.oasKey || t.name || "example-" + 序号`。两者都会把 `oasExtensions` 解析后
   展开到示例对象上（`...u` / `...oasExtensions`），再由 `summary`、`description`、
   `value` 覆盖，所以扩展键不能盖掉这三个字段。

### 1.4 2026-12-24：本轮原生复核与 ASAR 参考链

本轮的顺序与结果：

1. `core_target_open /Applications/Apifox.app/Contents/MacOS/Apifox`，仍为
   69,200 字节、SHA-256 `4fe2b060…54faa`。
2. `native_functions_list`：仍是 **10** 个函数（2 个真实函数体 + 7 个 12 字节
   导入桩 + `__mh_execute_header`）。
3. `native_strings_find`：`name`、`setting`、`message`、`port`、`apifox`
   各 **0** 条；`native_strings_browse` 全文件仍只有 `ELECTRON_RUN_AS_NODE`
   @ **0x1000007C4** 与 `/dev/null` @ **0x1000007D9**。原生层没有可用的
   名称、设置或消息常量。
4. `native_function_pseudocode`：对 **0x1000005A8 / 0x100000608 / 0x100000704 /
   0x100000710 / 0x10000071C / 0x100000728 / 0x100000734 / 0x100000740 /
   0x10000074C** 逐个调用并等齐；`0x100000000` 是头符号。结论与 §1.1 相同，
   唯一可落地的原生规则仍是 stdio 保护（§3.7）。
5. 按参考链 `entry → ElectronMain → Electron Framework → app.asar` 解包
   `Contents/Resources/app.asar`（414 MB，JSON 头 10,384,889 字节，数据从
   **10,384,908** 开始），取出 4 个渲染 bundle 按原始字节复核：

| 文件 | 本轮复核的地址 | 读到的值 |
| --- | --- | --- |
| `dist/renderer/98772.7cf8225d.async.js` | `f` @ **115,749**（旧记 115,752 晚 3 字节） | `Number(e)`；2xx 绿 / 3xx 蓝 / 4xx 金 / `>=500` 红 / 其余蓝 |
| 同上 | 短名表 @ **110,609**（MECHANICS 旧记 110,612 是 `s` 后第 3 字节） | 200 OK、201 Created、204 No Content、301 Moved Permanently、302 Found、304 Not Modified、400 Bad Request、401 Unauthorized、403 Forbidden、404 Not Found、405 Method Not Allowed、409 Conflict、422 Unprocessable Entity、429 Too Many Requests、500 Server Error、502 Bad Gateway、503 Service Unavailable |
| 同上 | 导入接口命名 @ **105,722** | `name` = `summary`，缺失时用“方法 + 空格 + 路径”；`operationId` 字段 @ **105,869**，单独保存（§2.18） |
| `dist/renderer/92801.9aa60961.async.js` | `getExampleValueAndSummary` @ **47,001**；`isNaN(Number(t))?200` @ **57,329**；`substring(0,100)` @ **57,573**；`handleResponses` @ **60,087**；`handleRequestBody` @ **53,652** | 与 §2.2、§2.10、§2.11 记录一致 |
| `dist/renderer/79800.a2ab59eb.async.js` | `function d` @ **44,290**；`replace(/\{[^{}]+\}/g,"1")` @ **45,192**；`qs.stringify` + `&apifoxResponseId` @ **45,652** | 与 §2.6 记录一致 |
| `dist/renderer/index.0bd97205c9f6a349.js` | `M=Number("4523")` @ **143,534**；idMode 的 `/m2/` 模板 @ **603,051** | 与 §2.6 记录一致 |

这轮唯一需要改构建的偏差是接口命名：旧代码把 `operationId` 当作第二回退，
原版没有这个分支，缺 `summary` 时直接用“方法 + 空格 + 路径”。§2.18 记录公式、
地址与测试。

## 2. 真实数值与规则

### 2.1 状态颜色（`xj`，模块 17951）

原版按状态码区间返回一组设计变量，而不是简单的“成功/失败”两种颜色：

```js
Number(code) >= 200 && < 300 -> green
             >= 300 && < 400 -> blue
             >= 400 && < 500 -> gold
             >= 500          -> red
             其它（含 1xx、非数字） -> blue
```

注意最后一条是 `t >= 500`，**没有上限**：599、600、999 都是红色；只有 1xx
和小于 200 的值落到最后的蓝色兜底。重建版原先写成 `500..=599`，6xx 会错误地
变成蓝色，本轮按 `f` @ 115,749 的最后一个分支改为 `500..=u16::MAX`。

`text` / `bg` / `border` 分别取对应色阶的 `-6` / `-1` / `-2`。从
`dist/renderer/index.efe6d7b0.css` 的 `[data-theme=light]` 与 `[data-theme=dark]`
读出的实际值：

| 色阶 | 文字（-6） | 浅色背景（-1） | 浅色边框（-2） | 深色背景 | 深色边框 |
| --- | --- | --- | --- | --- | --- |
| 2xx green | `#17B26A` | `#E3F6ED` | `#D1F0E1` | `#192C2C` | `#193E34` |
| 3xx blue | `#2E90FA` | `#E6F2FE` | `#D5E9FE` | `#1C283D` | `#1E3657` |
| 4xx gold | `#F79009` | `#FEF2E1` | `#FDE9CE` | `#342820` | `#4E361D` |
| 5xx red | `#F04438` | `#FDE9E7` | `#FCDAD7` | `#331F26` | `#4D2428` |

> 之前从截图像素取的 `#53AF71` / `#E99537` 是画面抗锯齿/压缩后的读数，不是原版
> 设计变量；上面这些值才是原版 CSS 中的变量值。

### 2.2 状态短名（`UE`，模块 195331）

标签文字是 `httpCode.shortNames[code] || 响应 description`：

```
200 OK                 201 Created            204 No Content
301 Moved Permanently  302 Found              304 Not Modified
400 Bad Request        401 Unauthorized       403 Forbidden
404 Not Found          405 Method Not Allowed 409 Conflict
422 Unprocessable Entity 429 Too Many Requests
500 Server Error       502 Bad Gateway        503 Service Unavailable
```

表里没有的代码（例如 202、423）直接显示该状态自己的 `description`；
`description` 也为空时只显示状态码。

### 2.3 状态标签的顺序与过滤（`eu` / `handleResponses`）

- 文档页的原始 OpenAPI 标签 `eu` @ **45,103** 取 `Object.keys(operation.responses)`，
  并过滤掉 `"default"`（`filter(e=>"default"!==e)` @ 45,206）；这一步只针对
  原始文档视图。
- JavaScript 对象的整数键按数值升序枚举，所以 `"200", "202", "400", "409", "423"`
  自然按数值排列；`"default"` 在文档页不生成标签。
- 只有一个状态时也照常显示。
- 导入到项目时走的是另一条路：`handleResponses` @ **60,087** 遍历**所有**键，
  但明确跳过 `x-apifox-additional-responses`（`expendResponsesKey` @ **144,028**
  由 `"x-" + "apifox" + "-additional-responses"` 生成）；该键是一个数组，数组里
  每个对象按自己的 `statusCode` 再走一遍 `processSingleResponse`。除此之外的键
  （只排除这一个扩展键）由 `processSingleResponse` @ **56,898**
  把非数字键写成 `code: isNaN(Number(t)) ? 200 : Number(t)` @ **57,329**。
  所以 `default`、`2XX` 这类键会变成一条 **200** 响应，而不是被丢掉；附加数组里
  的 423/202 则保留自己的状态码。之后按 `code` 升序稳定排序
  （`a.sort(function(e,t){"code"in …` @ 60,517）。
- 重建版的 `ResponseDefinition.status` 是 `u16`，本轮按导入路径把非数字键
  映射成 200（§3.4），因此 `default` 现在会作为 200 响应保留下来。

### 2.4 标签样式（`async_panel_specs.4b8ee90a.css`）

原文的文档页和编辑页都用 Ant Design 的**卡片式 Tabs**（`type:"card"`）：
文档页 `_.A` 在 `98772.7cf8225d.async.js` 的 `eu` @ **45,096**；编辑页
`ec` 在 `38929.0023261b.async.js` 的 `ec` @ **26,016**（模块 779437），
`<Tabs type="card" simpleTab borderPane>`。

| 规则 | 值 |
| --- | --- |
| `.responseTabs` | `margin-top: 4px` |
| `.responseTabLabel` | `display:flex; align-items:center; gap:4px` |
| `.responseCode` | `font-weight:600`（不随选中状态变化） |
| `.responseTabName` | `max-width:200px`，单行省略 |
| `.statusCodeTag` | `font-weight: var(--ui-font-weight-400)` |
| 编辑页 `.response__tab-name` | `max-width:250px` |
| `--ui-tabs-card-height` | `42px` |
| `--ui-tabs-card-gutter` | `2px` |
| `--ui-tabs-card-head-background` | `var(--ui-fill-3)` = 浅色 `#F2F3F5` |
| `--ui-tabs-card-active-color` | `var(--ui-text-color)` |
| `--ui-border-radius-base` | `8px` |
| 激活标签 | 底色 `var(--ui-component-background)`（白），下边框与内容同色，视觉上与下方面板连成一张卡片 |

原版标签的文字是「状态码 + 短名/说明」（`eh` @ **45,581** 的
`K.UE[e] || description`），但**这一版按用户要求只显示状态码**，短名表仍保留
在 `status_short_name` 里给 Mock 表使用。

高度本轮按令牌改成 **42px**（之前状态卡片 36、示例卡片 30，都没有用上
`--ui-tabs-card-height`）；间距仍是 2px。

### 2.7 编辑页的返回响应与示例（模块 779437 / 443734）

- 编辑页的返回响应面板与文档页共用卡片式状态标签：`200 202 400 409 423`，
  数值升序，`default` 不出现；标签右侧有「＋ 添加」。
- 每个状态下面是：`HTTP 状态码：` + 状态码输入 + `名称：` + 名称输入 +
  `内容格式：` + JSON/RAW 徽标 + media type 输入；再下一行是 `说明：`。
- 顺序为返回结构 → 示例 → 折叠的 `+ Headers`。原版把 Headers 放在示例之后
  并默认折叠（附件图 1/3 的 `+ Headers`、`+ OAS 扩展`）。
- 示例是第二层卡片标签（组件 `D` @ **62,064**，模块 443734）：
  `<Tabs type="card" DnDType="responseExampleTabs">`，`tabBarGutter:2`
  @ **62,908**；标签名是示例名，右侧 `+ 添加`；内容是该示例的 JSON。编辑/删除
  按钮在 `.actions-wrap`（绝对定位右上角，padding 16px，`action-dutwGI`
  24×24），悬停才显现；这一版把同样的铅笔/垃圾桶放在示例内容的右上角，悬停
  示例内容时淡入，点铅笔打开弹框。
- 示例弹框（组件 `R` @ **60,648**）：`size:"720"` @ **60,809**；标题
  `api.createResponseExampleModal.title` / `api.editResponseExampleModal.title`；
  字段为 `示例名称`、`示例值`（JsonEditor，行号 + 自动生成）、`OAS key`、可选的
  `+ 描述`，底部 `取消` / `确定`。`onFinish` 在 **60,991** 用
  `JSON.stringify(JSON.parse(data), null, 4)` 重新格式化，再 `name.trim()`。
- 当前解包里还有一版更完整的弹框：`2527.4ac45ab4.async.js`（模块 751720）的
  `X` @ **17,377**，同样是 `size:"720"`；表单 `q` @ **12,321** 把值字段叫
  `value`，并提供 `description`（@ 16,060）、`oasKey`（@ 16,229）、
  `oasExtensions` 三个可选块。`oasKey` 的 validator 在同一个响应的其他示例
  已使用该 key 时报 `Duplicate OAS key`（@ **16,308**）。

### 2.8 示例弹框的数值与规则

| 规则 | 值 | 来源 |
| --- | --- | --- |
| 弹框宽度 | **720px** | `75562` `size:"720"` @ 60,809；`2527` @ 17,743 |
| 标题 | 新建 `添加示例`，编辑 `修改示例` | locale (`api.createResponseExampleModal.title` / `api.editResponseExampleModal.title`)，`X` @ 17,377 的 mode 映射 |
| 名称字段 | `示例名称`，保存时 `trim()` | `R` onFinish @ 60,991；locale `responseExample.label.name` |
| 值字段 | `示例值`，JSON 编辑器，带行号与「自动生成」 | `R` autoGen @ 60,370；`2527` `q` 的 `P` 组件 |
| 保存缩进 | **4 空格**（不是文档页的 2 空格） | `R` onFinish @ 60,991 |
| 自动生成缩进 | **4 空格** | `R` autoGen @ 60,370 |
| OAS key | 可选；同一响应内不得重复，重复报 `Duplicate OAS key` | `2527` 字段 @ 16,229，validator @ 16,308 |
| OAS key 导入 | `examples` 映射的键存成 `oasKey`；显示名仍是 `summary \|\| key` | `92801` `processSingleResponse` @ **57,618** 压入 `{name,data,oasKey:n}` |
| OAS key 回显 / 导出 | 编辑弹框读 `oasKey` 原样回显；导出时按 `oasKey` → 示例名 → `example-N` 回退；单示例且无 OAS key 时写 `example` | `92801` @ 57,618；`local-server-impl.js` `buildResponseComponent` @ 54,979 与 `example-${r+1}` @ 55,355；locale `responseExample.oasKey.tips` |
| OAS 扩展 | 可选的 JSON 对象，导出时展开到示例对象上（`summary`/`description`/`value` 优先），导入时把所有 `x-` 键收回 | `local-server-impl.js` `convertResponses` @ 55,987，`oasExtensions` @ 56,676；`ResponseExample` @ 2,054,200；`2527` @ 16,420 |
| 单示例 + OAS key | 原版 `convertResponses` 的 `1!==m||a ? (m>1 && ...)` @ 56,974 在“只有一个示例且它带 key”时既不写 `example` 也不写 `examples`；重建版仍写出 `examples`，避免丢数据（已知有意差异） | `local-server-impl.js` @ 56,974 |
| OAS key 提示 | 「该值将在导入和导出 OpenAPI 文件时用作对应的字段名。」+ 示例 `examples: foo/bar` | locale `responseExample.oasKey.tips`；`2527` @ 11,974 |
| 示例 Tabs 间距 | **2px** | `D` `tabBarGutter:2` @ 62,908 |
| 示例按钮 | 24×24，绝对定位在内容右上角，`padding:16px` | `75562.06930afc.css` `.actions-wrap` / `.action-dutwGI` |
| 空示例文案 | `内容为空` | locale `responseExample.content.empty` |
| 删除确认文案 | 原版示例垃圾桶是 Popconfirm，标题复用 `api.deleteResponse.confirm` = `确定删除？ 确定后点击右上角保存按钮生效`；重建版每次删除都会立即保存，所以确认框写「确定删除这组示例？删除后无法恢复。」 | locale `api.deleteResponse.confirm`；`75562` `D` Popconfirm @ 63,900 |
| 删除入口 | 垃圾桶始终显示，只剩一个示例时也能删到空 | `75562` `D` @ 62,064；`z` 的 `$splice([w,1])` @ 63,900 没有数量判断 |
| 底部按钮 | `取消` / `确定` | `2527` `X` footer @ 17,870 起 |

本重建版把示例写在内联响应里，对应原版 `convertResponses` 的形状：每个示例的键
取 `oasKey`，没有 key 时先退回示例名，再退回 `example-N`（这是
`buildResponseComponent` 的最后一级，`local-server-impl.js` @ 55,355）；只有
一个示例且它没有 OAS key 时，仍按原版的 `example` 简写写出。`oasExtensions`
会先展开，再写 `summary` / `description` / `value`，与原版
`{...oasExtensions, summary, description, value}` 的顺序一致。

版本差异：旧版表单给 `name` 加了 `required`，新版 `q` 没有；重建版为了少一次
输入，名称为空时自动用「示例 N」。这一点在 §3.6 记为已知差异。

### 2.5 状态详情（`ep`）

选中一个状态后显示：

1. `状态码: {code}` 标签 + 内容类型徽标；
2. 响应 `description`（Markdown 渲染）；
3. `headers` 对象存在时，按 schema 生成一张只读表；
4. `content` 的 schema 生成只读字段树；
5. 示例按以下优先级取值，并用 **2 空格** 缩进 JSON：
   `content.example` → `content.examples` 第一项的 `value` →
   由 schema 生成（`skipReadOnly`）→ 空字符串。

文档本身没有示例、只有说明时，原版不会伪造一个“示例”；重建版为了每个标签都有
可看的返回结果，仍会按说明生成带「自动生成」标记的示例，这部分是重建版自己的
补充，不写回接口定义。

### 2.6 逐状态 Mock（模块 450620 / 502594）

原版 Mock 表按每个状态一行列出：

- 来源列：`接口响应`；
- 名称列：状态码 + 状态短名/说明；
- URL：`http://127.0.0.1:{port}/m1/{projectId}-{version}-{service}{path}`；
  非 `/` 开头的相对路径走 `…/m2/{projectId}-{version}-{service}/{api.id}`；
- 第一条接口响应不加查询参数；从第二条开始加
  `?apifoxResponseId={response.id}`；
- 响应组件来源的行始终加该参数。

地址拼接函数是 `d`（导出 `M`）@ **44,290**（模块 502594 从 **44,035** 开始）。它先选 base、再处理
条件、最后序列化查询串，源码顺序就是规则本身：

```js
let m = `${A3}ApiId`;                       // A3 = "apifox" -> "apifoxApiId"
let p = e.path.startsWith("/")
  ? `${mockBaseUrls[mockType].pathMode[serverId]}${e.path}`
  : `${mockBaseUrls[mockType].idMode[serverId]}/${e.id}`;
let u = {};
// mockConditions: query 条件并入 u；path 条件替换路径里的 {name}
p = p.replace(/\{[^{}]+\}/g, "1");          // 45,192，剩余模板一律替换成 "1"
if (e.hasPathConflict && e.identityPattern?.content.type === "methodAndPath")
  u = { [m]: e.id, ...u };                   // apifoxApiId 放在最前面
// cloudMock 再合并 restQueries
let h = qs.stringify(u);
if (responseId) h += `&apifoxResponseId=${responseId}`; // 45,652，单独取出，补在最后
if (h) p += `?${h}`;
```

由此得到可执行规则：

1. `path` 以 `/` 开头时走 pathMode base（`${pathModeBase}${path}`），否则走
   `${idModeBase}/${api.id}`。两个 base 都在
   `dist/renderer/index.0bd97205c9f6a349.js` 模块 169508：`S` @ **602,982**
   返回 `http://127.0.0.1:{port}/m1/{projectId}-{version}-{service}`，同一函数的
   idMode 字面量 @ **603,051** 返回 `…/m2/{projectId}-{version}-{service}`；
   自托管版本 `T` @ **603,111** 用变量 base，idMode 字面量 @ **603,160**。
   重建版原来对相对路径自己发明了 `/idMode/{id}`，本轮改成原版的
   `/m2/<module>/<api.id>`，Mock 服务也按 `/m2/` 里的接口 id 匹配路由；
2. query 条件按 `name=value` 并进查询对象；path 条件替换 `{name}`，带比较且
   不匹配时替换成空串；
3. 剩余 `{...}` 模板一律替换成 `"1"`；
4. `hasPathConflict && identityPattern.type === "methodAndPath"` 时，把
   `apifoxApiId=<api.id>` 放在查询对象最前面；
5. query identity 下，`apifoxResponseId` 被单独取出，先 `qs.stringify` 其余
   参数，再以 `&apifoxResponseId=<response.id>` 追加到最后；
6. 有查询串才拼 `?`；
7. 本地 Mock 默认端口 **4523**（`M=Number("4523")` @
   `dist/renderer/index.0bd97205c9f6a349.js` 143,534），端口可在设置中改；
   云端/自托管 Mock 只替换 base URL，路径规则相同。

注意：`apifoxResponseId` 的值是响应在数据库里的 **id**，不是状态码。重建版没有
持久响应 id，用状态码代替（同一接口内状态码唯一，见 §3.6）。

#### 2.6.1 Mock 表的行：无条件期望会隐藏第一条默认响应

生成这张表的组件在 `dist/renderer/79800.a2ab59eb.async.js` 的模块 **450620**，
它把「保存的 Mock 期望」和「接口响应」拼成同一张表：

- 每条期望行用**自己的条件**生成地址：
  `url:(0,h.M)({httpApi:a,mockConditions:n.conditions,…})` @ **6,356**；
  只要有一条期望的 `conditions` 为空，就置 `t = true`：
  `n.conditions&&0!==n.conditions.length||(t=!0)` @ **6,448**。
- 接口响应行在 `else if(!t||0!==l)` @ **6,910** 才加入：`l` 是响应序号，
  所以存在无条件期望时，**第 0 条默认响应整行不显示**（它永远轮不到）；
  第 1 条及以后仍显示。
- 第 1 条及以后的响应行、以及组件来源的响应行，都会带一条
  `location: Query, name: \`${A3}ResponseId\`, value: <response.id>`
  （@ **5,969** 拼出参数名，@ **6,938** 生成条件），再交给 `d` 放到最后；
  只有默认的第 0 条没有这个参数。

重建版对应在 `src/mock.rs`：

- `has_catch_all_expectation`：启用的期望里只要有一条没有条件行、或所有条件行的
  key 为空，就返回 true（重建版的“新建期望”默认留一行空条件，服务端匹配时
  空 key 本来就被忽略，效果等同原版的空数组）；
- `mock_row_is_listed(index, catch_all)`：`catch_all && index == 0` 时返回
  false；
- `src/app.rs` 的 `render_api_mock` 用这两个函数过滤 `mock_rows`，序号仍在过滤
  前 `enumerate`，所以被隐藏的是原第 0 条，后面的 `apifoxResponseId` 序号不变。

单元测试 `an_unconditional_expectation_hides_the_first_default_response` 钉住
这组分支。仍然的差异：重建版的期望表没有单独一列显示“期望自己的 Mock 地址”，
只影响显示；服务端选择期望响应的规则不变。

### 2.9 顶部环境切换器的回显（reference/picture-2.jpg）

原版把当前环境放在标签栏最右端：一个椭圆按钮，从左到右是地球图标、**当前环境
名称**和下拉箭头；点开后第一行是「选择环境」，下面逐个列出环境（当前项有勾选），
最后是「管理环境…」。参考图 `reference/picture-2.jpg` 的右上角可以读到
「开发环境」这个回显（另有图标与箭头）。也就是说，切换环境后，按钮必须立刻显示
**刚刚选中的那个环境名**，而不是保持旧名字或空白。

重建版原来的实现是：`env_switcher` 在标签栏第一次绘制时把
`active_environment().name` 取成一个普通 `String` 交给 `text(...)`。标签栏外层
的 `dynamic` 只订阅 `ctx.active`，而 `Stored::with` 按 NSH 的语义是
**untracked**（读取不建立订阅，见 nsh-core 0.7.2 `element/reactive.rs`
`Stored::with` → `with_untracked`）。因此切换环境时 `ctx.bump()` 只让订阅了
`rev` 的子树重画，按钮文字仍是旧值；若当时没有可读的名字，就留下一个只有图标和
箭头的空按钮。表现正是「顶部切换了环境之后，没有回显当前的环境」。

修复规则（`src/app.rs`）：

1. 按钮文字改成 `text(move || { ctx.rev.get(); active_environment_label(ctx) })`，
   读取 `rev` 建立订阅，切换后立即重算并重新排版宽度；
2. 名字统一经过 `environment_display_name`：没有环境 → `未选择环境`，名字为空白
   → `未命名环境`，保证按钮永远有字；
3. 鼠标悬停时用提示补充「当前环境：<名称>」；
4. 回归测试 `the_top_environment_chip_always_has_a_name` 覆盖两个兜底；
   `RUSTAPI_PREVIEW=envswitched` 会在启动约 0.9 s 后切到下一个环境，截图可复核
   （`shots/env-switched-before-fix.png` 仍是「测试环境」，
   `shots/env-switched-after-fix.png` 已变成「开发环境」）。

### 2.10 请求体：form-data 与 urlencoded（`handleRequestBody` / `schemaToBodyParameter`）

原版把一个操作的 `requestBody.content` 交给 `handleRequestBody`（模块 364035 @
**53,652**）决定请求体类型；内容键按媒体类型归类，而不是一律当 JSON：

| 内容键 | 原版类型 | 处理函数/位置 |
| --- | --- | --- |
| `multipart/form-data` | `FormData` | 分支 @ **54,528**，`schemaToBodyParameter(..., "form-data", ...)` @ **51,497** |
| `application/x-www-form-urlencoded` | `XWwwFormUrlencoded` | 分支 @ **54,813**，`schemaToBodyParameter(..., "", ...)` |
| `application/json` / `application/xml` / `application/x-msgpack` | `Json` / `Xml` / `MsgPack` | `p.contentType` 映射 @ 54,9xx |
| 没有 `content` 或只有 `raw` | `None` / `Raw` | @ 53,8xx |

`schemaToBodyParameter` 逐条读取 `schema.properties`（`$ref` 先解析）：

- **文件字段**：只有表单（`l === "form-data"`）且属性带 `format: "binary"` 时，
  类型才取 `File`。判断在 **52,106**（`"form-data"===l`）、**52,123**（`"format"in c`）、
  **52,138**（`"binary"===c.format`）、**52,159**（`s.hG.File`）。`type: "file"`
  是 Swagger 2 的写法，重建成同样处理。
- **对象/其他类型**：`$ref` 指向的对象取 `Object`；否则属性自己的 `type` 若在类型
  枚举里就照用（`Integer` / `Number` / `Boolean` / `Array` / `String` / `Object`）。
- **必填**：`required` 取顶层 `schema.required.includes(name)`（**52,847**），
  不是“有没有值”。
- **示例值**：依次取属性 `examples[0]`（**52,339**）、`example`（**52,418**）、
  `default`（**52,464**）；标量转成字符串，数组/对象保留结构化示例；都没有就
  留空。文件字段没有示例时也是空，等待用户点“选择文件”。

这与“formData 参数解析错误”的现象直接对应：旧导入器把 `multipart/form-data`
落进 `request_body_example`，用 JSON 采样生成 `{"file":"string"}` 并设成 JSON
请求体，文件字段因此既没有文件类型也没有选择器。重建版现在把该内容键导入为
`BodyMode::Multipart`，属性 `file` 成为类型 `file` 的行，`userId` 仍是 query 参数。

**Swagger 2 的 formData 先经过转换器。** 原版不是直接读 `in: formData`：识别到
`swagger: "2.0"` 后，`92801` 的转换函数在 **161,347** 调
`p.convertObj(o,{appNameLower:…,warnOnly:!0,patch:!0})`，实现是
`77396.0094ec4c.async.js` 的模块 **203935**（`convertObj` @ **28,073**）。它的
`formData` 分支 @ **9,134** 这样选媒体类型：

1. 先取 `application/x-www-form-urlencoded`（@ **9,177**）；
2. 操作的 `consumes` 含 `multipart/form-data` 时改取 multipart（@ **9,229**）；
3. 否则只有“完全没有 `consumes`，且同一操作里有 `type: file` 或
   `type: string` + `format: binary` 参数”才改取 multipart
   （参数判断 @ **9,333**，`consumes` 判断 @ **9,393**）。

转换器把 `type: file` 写成 `type: string` + `format: binary`（@ **10,447** 的
`("file"===a||"file"===e["x-s2o-originalType"])` 分支）；之后 `92801` 只对
`form-data` 内容键把 `binary` 标成 File（@ **52,138 / 52,159**）。因此
“有文件但 `consumes` 写了 `application/json`”在原版里仍落到 urlencoded，文件行
按普通文本处理；重建版按同一顺序判断，不再一律当 multipart（§3.4、§4 的新测试）。



### 2.11 请求体示例：`examples` 映射与“示例”标签（`handleRequestBody` / `handleOASExamples`）

原版把请求体里的示例分成两条路：媒体类型带 `examples` 映射时，**只**走
`handleOASExamples`（@ **55,500**）；没有映射时才走 `getRequestBodyExample`
（@ **53,317**），读 `media.example || media.default`、再退回 `schema.$ref` 的
示例。分支判断在 `if(D(I))` @ **55,342**，`I=k.examples` 在此前 @ **55,283**；
有映射时 `media.example` 被忽略。

`handleOASExamples` 的逐项规则（模块 364035，`92801.9aa60961.async.js`）：

| 规则 | 值 | 字节地址 |
| --- | --- | --- |
| 遍历 | `Object.entries(examples)`，保持文档顺序 | **56,078** |
| 先解析 | `resolveExample` 解析 `$ref`，取 `value/summary/description` | — |
| 标签名 | `(summary || 映射键).slice(0, 100)`，按 UTF-16 单位截断 | **56,611** |
| OAS key | 映射键本身，同样 `slice(0, 100)` | **56,626** |
| 描述 | 示例对象的 `description` | — |
| OAS 扩展 | 去掉 `value/summary/description` 后剩下的键，`JSON.stringify(..., null, 4)`；再并入 `{mediaType}` | **56,651** |
| 存法 | `requestBody.examples` 为数组；`type` 为 JSON/XML/msgpack 等 | **55,583** |
| 发送值 | 用例数据取 `examples[0].value`（打开的第一组） | **55,670** |

注意这里与响应示例不同：响应示例在 `processSingleResponse` 里写的是
`oasKey:n`（**57,618**，完整映射键，**不截断**），而请求体示例写的是
`oasKey:y`，`y` 是 `a.slice(0,100)`（**56,626**）。重建版的响应路径保留完整
键，请求体路径按 UTF-16 单位截到 100，两者分别由
`collect_media_examples` 与 `collect_request_body_examples` 实现。

参数（query/header/…）自己的示例顺序由 `getRequestBodyExample` 里的
`getExampleValueAndSummary(e, t.example || t.default, t.examples)` 给出
（`t.example||t.default` @ **53,403**）：先 `example`，再 `default`，然后
`examples` 映射的第一项；重建版按同一顺序补上了参数级 `examples`。

示例标签的界面值来自共享的 `RequestExampleTabs` 组件
（`59065.5fd5e038.async.js`）：只有一组时标题用 `api.label.example`，多组时用
`api.label.examples`，两者在中文语言包里都是 **“示例”**（@ **178,875**，组件
@ **6,103 / 6,276**）；标签间距 **2px**（@ **5,963**）；示例体预览最高
**400px**（@ **6,561**）；示例值为空时显示 **“内容为空”**（@ **6,694**）。
`examples` 映射的键就是导出时的字段名，所以重建版保留 `oas_key` 并在导出时
写回（§3.4）。

### 2.12 调试地址：前置 URL 与相对路径的拼接（`getRequestBaseUrl`）

原版的环境不把完整地址存进接口，而是给每个接口只存路径，发送时用环境的
“前置 URL”拼在前面。规则在渲染进程的
`dist/renderer/18375.66daf0bc.async.js`（模块 **501434**，函数 `l`，字节
**996**；同模块导出名 `getRequestBaseUrl`）：

| 条件 | 返回的前置 | 依据 |
| --- | --- | --- |
| 没有选择环境（`!environment`） | `""`（不拼接） | 函数首行 @ **996** |
| 路径以 `{{` 开头 | `""`（交给变量解析，不拼接） | `u.startsWith("{{")` |
| 路径以 `http://` 开头 | `""`（绝对地址原样使用） | `u.startsWith("http://")` |
| 路径以 `https://` 开头 | `""`（绝对地址原样使用） | `u.startsWith("https://")` |
| 其余（相对路径） | `environment.baseUrls[serverId]`，缺省取 `baseUrls.default` | `let{baseUrls:c={}}=l; ... c.default||""` |

`serverId` 先看接口自己的 `serverId`；接口没写时沿目录树向上找有
`serverId` 的目录（`getTargetFolder` 函数 `a` @ **441**、
`getTargetFolderServerId` 函数 `o` @ **723**），目录也没写时才用
`default`。这条链由同模块的 `checkInheritParent` 函数 `s` @ **410** 与
`checkExist` 函数 `i` @ **358** 判定。

本轮按原始字节重新量过：函数 `l` 的 `let l=` 在字节 **996**，判断
`if(!l||u&&(u.startsWith("{{")||…))` 在 **1,103**，`baseUrls:c` 在
**1,198**，`c[e]` 在 **1,218**、`return c[e]` 在 **1,223**，末尾的
`(s(e,d)&&(f=o(…)),i(f,d))?c[f]||"":c.default||""` 覆盖
**1,249–1,344**。`s(e,t)` 的含义是“serverId 为空**或**不在 `servers` 列表
里”，只有这种情况才向上找目录；`i(f,d)` 再判断最终 id 是否为有效服务。
因此“有效 serverId、但该服务没有 URL”返回空字符串，**不会**回退到
`default`；只有拿不到有效服务 id 时才用 `default`。重建版没有多服务模型，
只有环境级 `baseUrl`，这条多服务分支未实现（§3.6）。

因此“环境中已经配置了前缀、但发送时仍报地址必须以 `http://` 开头”只可能是
调用方没有把 `getRequestBaseUrl` 的返回值拼到路径前。原版函数的返回值只有
环境前缀，**路径本身不包含在返回值里**；调用方得到前缀后才与接口路径组成
最终地址。拼接本身是普通字符串相加：请求构建器在
`dist/offline/main/3498.js` 字节 **16,126** 处写的是
`i = \`${r || ""}${b}\``（`r` 是前缀，`b` 是替换过路径参数后的路径）；
没有 `httpFolderMap` 时的兜底分支还要求路径以 `/` 开头，才把
`environment.baseUrls.default` 拼在前面（同一段 `else if(this.environment&&b.startsWith("/"))`）。
原版不做斜杠去重，界面保证路径以 `/` 开头。

重建版此前把“前缀 + 路径”只用于显示（`resolve_prefixed_url`），发送走
`prepare_with` 时直接读接口的存储路径，所以带有前缀的界面上仍会把
`/third/v1/upload` 这样的相对路径交给 HTTP 客户端并报错。

### 2.13 前置 URL 的输入提示（`tz`）

环境设置里的“前置 URL”输入框会在两种情况下给出提示，函数 `tz` 在
`dist/renderer/11113.d597642f.async.js` 字节 **46,883**：

| 条件 | 提示 |
| --- | --- |
| 以 `/` 结尾（`e.endsWith("/")` @ **46,907**） | `preFixFormat.error.endWidthSlash`（locale 字节 **178,442**）：“建议前置 URL 不要斜杠（/）结尾；建议接口路径以斜杠（/）起始” |
| 主机名以 `.your-api-server.com` 结尾（正则 @ **46,954**；前缀常量 `.your-api-server.com` 在 `78203.e1fea0ed.async.js` @ **270,035**） | `preFixFormat.error.baseUrl`（locale 字节 **178,565**）：“请更换为您自己的服务器地址” |

`tz` 对“以 `/` 结尾”返回空字符串、对占位域名返回 `"warning"`，界面据此显示
对应的提示图标。它**不**校验协议；协议提示来自
`preFixFormat.error` / `preFixFormat.error.detail.http`（locale 字节
**178,115** / **178,187**）。“以 `/` 结尾会多一个斜杠”的前提正是 §2.12 的
纯字符串拼接，所以提示与拼接规则是一套。

### 2.13.1 全局参数如何合并到每个接口（本轮修复）

原版把“环境管理 → 全局参数”存为项目级 `commonParameters`，接口本身再存一份
`commonParameters`（只存相对项目默认的差异）。请求构建时两者按名字合并，
合并在 ASAR 的 `node_modules/@tarslib/base/lib/utils/merge-common-parameters.cjs`
（ASAR 文件起点 **318,062,111**）：

| 规则 | 文件内字节 / ASAR 字节 | 证据 |
| --- | --- | --- |
| 位置只有 header / body / cookie / query | 1,763 / **318,063,874** | `parameterTypes = ['header', 'body', 'cookie', 'query']` |
| 同名只保留第一个、空名字跳过 | 2,962 / **318,065,073** | `if (name && !existNames.has(name))` |
| 接口没有覆盖时用全局的 `defaultEnable` | 3,280 / **318,065,391**，赋值 3,944 / **318,066,055** | `enable = defaultEnable` |
| 接口覆盖了值就用接口值 | 4,502 / **318,066,613** | `newItem.defaultValue = apiParameter.value` |
| 用例还可以再覆盖值 / 启用 | 4,958 / **318,067,069** | `caseParameter.enable` |
| 接口自己的值 + 全局值一起看 | 3,780 / **318,065,891** | `apiParameter?.value !== undefined` |

合并后的参数再进入请求构建器
`node_modules/@tarslib/base/lib/collection-builders/HttpRequestBuilder.cjs`
（ASAR 起点 **319,482,121**）：

| 情形 | 行为 | 证据 |
| --- | --- | --- |
| 全局参数停用 | 不加入 | `mergeToParamDefinitions` @ 29,322 / **319,511,443**，`item.enable === false` @ 29,699 / **319,511,820** |
| 接口没有同名参数 | 新增 | `if (index === -1)` @ 30,036 / **319,512,157** |
| 接口有同名且已启用 | 保留接口值，不重复 | `if (disabled !== true) return` @ 30,228 / **319,512,349** |
| 接口有同名但被停用 | 用全局参数替换 | 同一处 `disabled` 分支 |
| Cookie | 按名字合并，接口 Cookie 优先 | `handleCookiePriority` @ 35,446 / **319,517,567** |

界面上的计数在 API 编辑页 chunk `dist/renderer/15460.5fb9c7d4.async.js`
（ASAR 起点 **13,367,852**）：模块 **923538** @ **13,449,033** 把
`commonParameters` 中已启用的行（`true===e.enable || 未设置且 defaultEnable`，
@ **13,449,665**）与环境参数的数量相加。接口保存时只留差异：模块 **686593**
@ **13,446,569** 在打开时把项目值合并进来并记 `originValue`，保存 helper
@ **13,447,059** 用 `isEqual(value, originValue)`（@ **13,447,348**）决定是否写
`value`，`enable`/`disabledFields` 同理。接口新建时 `commonParameters` 是四个
空数组（@ **13,444,356**）。

**重建版原来的问题**：全局参数只在发送前追加，接口的“参数 / 请求头 / Cookies”
页里完全看不到，也没有接口级覆盖，所以人看到“设置了但接口里没生效”；另外
Cookie 同名时会追加出两个同名值、Query 用朴素子串判断是否已存在。现在：

- `ApiDef` 新增 `common_params`，只存与项目默认不同的 `value` / `enable`
  （`app/src/model.rs`）。
- `effective_global_params`（`app/src/http.rs`）按上述规则去重并套用接口覆盖；
  HTTP、测试用例、测试套件与 WebSocket 握手都用它。
- 三个请求 tab 在表头下显示带“全”徽标的继承行（原版 `global.tag` 的写法，
  见 §2.13.2），值可直接改、可停用、可“恢复项目默认”；计数把实际会发送的
  继承行算进去；请求体页只在 form 请求上显示全局 Body 参数；旁边的“管理”
  打开环境管理的“全局参数”页。
- Cookie 按名字去重（接口自己的优先），Query 用解析后的查询键判断，避免
  `userid` 命中 `id` 这类误判。
- 测试：`http::tests` 覆盖去重、接口覆盖、同名 Cookie、Query 误判、Body
  覆盖；`tests/global_header_live.rs` 真发一次请求，检查 `X-Token` 覆盖值、
  被重新启用的 `X-Optional`、全局 Cookie 与全局 Query 都到线上。

### 2.13.2 Body 全局参数只进 form 请求（本轮按原始字节修正）

原生主程序的 10 个函数（§1.1，`entry` @0x1000005A8、`sub_100000608`
@0x100000608、7 个导入桩与 `__mh_execute_header`）没有 Body、全局参数或设置逻辑，
所以本节地址是 `app.asar` 渲染/主进程 bundle 的文件内字节。

`mergeCommonParameters` 会把 Body 类型也合并出来，但真正写进请求的是
`HttpRequestBuilder.cjs` 的 `bodyParameterDefinitions`，而只有 form-data 和
x-www-form-urlencoded 两个分支把它赋给 `requestBodyDefinition`；JSON/raw 分支
用接口自己的 `bodyData`。因此原版在 locale 里明确写了提示。本轮从 ASAR 头
重新解出 `app.asar`（414 MB）后，用 `native_bytes_find` 逐字节定位：

| 规则 / 文本 | 文件内字节 | 证据 |
| --- | --- | --- |
| 全局 Body 合并函数 | `HttpRequestBuilder.cjs` **0x73FB**（29,691） | `mergeToParamDefinitions` 的 5 处引用之一 |
| 函数体写入 `bodyParameterDefinitions` | **0x71EB / 0x90E4 / 0x94A8 / 0xBA4B / 0xBC74** | `bodyParameterDefinitions` 的 6 处引用 |
| form-data 分支使用合并结果 | **0x90E4**（37,092）/ **0x94A8**（38,056） | `case httpApi.HttpApiRequestBodyType.FormData` |
| urlencoded 分支使用合并结果 | **0xBA4B**（47,691）/ **0xBC74**（48,244） | `case httpApi.HttpApiRequestBodyType.XWwwFormUrlencoded` |
| 原版提示原文 | `locale.zh-CN...js` **0x4E458**（320,600） | `commonParameter.body.beginnerTips`：Body 类型的全局参数仅对 form-data 和 x-www-form-urlencoded 形式请求有效 |
| 全局行徽标 | `locale.zh-CN...js` **0x7127**（28,967） | `global.tag` = **全** |
| 徽标使用处 | `92801.9aa60961.async.js` **0x9853E**（623,934） | `fragment.isCommonParameter` 时渲染 success 色 tag，title 是问号图标 |
| 参数名校验 | `15460.5fb9c7d4.async.js` **0x1712D**（94,509） | `positionWithNotNull`；同名提示 `positionWithNoRepeat` = 存在同名参数，请修改 |

**重建版的改动**（`app/src/http.rs`、`app/src/app.rs`）：

- 删掉 `merge_global_body_params` 对 JSON 对象体的注入；`prepare_with` 只在
  `BodyMode::FormUrlEncoded | BodyMode::Multipart` 调
  `merge_global_form_body_params`。接口的 JSON/raw 原文不再被改写。
- 请求体页对非 form 请求不再列出“会合并”的全局 Body 值，改为显示原版提示
  “仅对 form-data 和 x-www-form-urlencoded 形式请求有效”和“当前请求体不会
  合并它们”；环境管理的 Body 页也显示同一句原文。
- 继承行徽标从自造的“全局”改成原版的 **全**（success 色），保留“项目全局
  参数，随每个请求发送”的悬停说明，避免单字看不懂。
- 全局参数设置页对空名字和同名行显示原版文案“参数名不能为空”“存在同名参数，
  请修改”，不再静默丢掉这一行。
- 测试：`body_global_does_not_touch_a_json_body` 断言 JSON 原文完全不变；
  `attaches_global_parameters_without_overwriting_interface_values` 改掉了旧的
  “JSON 也合并 trace”断言；urlencoded / multipart / 空表单三项测试保留。

### 2.14 关于页的版本与检查更新（About 版本组件 / updater locale）

原版“关于”页的版本区在渲染进程 bundle 里（ASAR 字节约 **97,59x,xxx** 的
About 组件，`checkingForUpdate` @ **97,596,120**、`AVAILABLE FOR DOWNLOAD` @
**97,596,154**）。版本行显示“当前版本 {version}”，右侧是一个主按钮：

| 状态 | 按钮文案 | 按钮行为 |
| --- | --- | --- |
| IDLE | 检查更新（`app.setting.menu.version.checkUpdate`） | 发起检查 |
| CHECKING FOR UPDATES | 检查更新中（`about.version.checkingForUpdate`） | disabled + loading |
| DOWNLOADING | 下载中（`about.version.downloading`） | disabled + loading |
| AVAILABLE FOR DOWNLOAD | 安装并重启（`about.version.installRestart`） | 下载并打开更新弹层 |
| DOWNLOADED / READY | 重启升级 / 更新并重启（`about.version.updateRestart`） | 安装 |
| IDLE from error | 检查更新 | 先弹错误提示，提示里有“去下载”链接 |

按钮带更新图标，`minWidth:124` 在组件里出现 **6** 次：ASAR
97,586,000+9,793=**97,595,793**、+10,052=**97,596,052**、
+10,367=**97,596,367**、+11,030=**97,597,030**、+11,352=**97,597,352**、
+11,683=**97,597,683**。新版本时版本行改成“发现新版本 {versionName}”
（`about.version.newVersionFound`）。更新弹层用 Ant Design `Progress`
（`percent` + `status:"active"`，组件在 ASAR 约 **84,92x,xxx**，
`downloadProgress` @ **84,922,274**）。

原版中文 locale 的对应文案（ASAR **105,232,000** 起的 about 段、**105,490,000**
起的 updater 段，逐字节命中）：

| key | 中文 |
| --- | --- |
| `app.setting.menu.version.currentVersion` | 当前版本 |
| `app.setting.menu.about.version.checkingForUpdate` | 检查更新中 |
| `app.setting.menu.about.version.downloading` | 下载中 |
| `app.setting.menu.about.version.toDownload` | 去下载 |
| `updater.alreadyNewestVersion` | 您现在使用的版本为最新版本（{appVersion}），无需更新 |
| `updater.checkingUpdate` | 正在检查更新... |
| `updater.downloadingTipWithVersion` | 发现新版本（{latestVersion}），正在下载中，请稍候... |
| `updater.goDownload` | 去下载 |
| `updater.updateCancelled` | 已取消更新 |
| `updater.useManualDownload` | 检查更新出错，请手动下载新版本 |

原版的更新源是 electron-updater 的 generic provider
（`Contents/Resources/app-update.yml`：`provider: generic`，URL 指向
`https://api.apifox.cn/api/v1/configs/client-updates/2.8.58/mac-arm64/`，
`updaterCacheDirName: apifox-updater`）。
本任务明确要求改成 **GitHub 的 Release**，所以重建版保留上表的版本区布局、
状态文案和百分比进度，数据源换成 GitHub。

### 2.14.1 原版更新器的真实实现（本轮按地址反编译）

本轮重新 `core_target_open` 主程序（SHA-256 **4fe2b060…54faa**，69,200 字节），
`native_functions_list` 仍是 **10** 个函数。`native_strings_find` 对
`update`、`version`、`release`、`download`、`github` 全部 **0** 条；全文件仍只有
`ELECTRON_RUN_AS_NODE` @ **0x1000007C4**、`/dev/null` @ **0x1000007D9**。
逐地址读完 10 个函数后仍然是同样的结论：

| 地址 | 函数 | 真实内容 |
| --- | --- | --- |
| **0x1000005A8** | `entry` | 先调 `sub_100000608`，再按 `IsRunAsNodeEnabled` + 非空 `ELECTRON_RUN_AS_NODE` 选 `ElectronMain` @ **0x10000071C** / `ElectronInitializeICUandStartNode` @ **0x100000704** |
| **0x100000608** | `sub_100000608` | `fstat(0/1/2)`；返回负且 `errno==9` 时 `freopen("/dev/null", "r"/"w")`，调用点 **0x100000694/6C8/6FC** |
| 其余 7 个 | 导入桩 | 12 字节 tail-call，无业务 |

**更新器不在原生层**：它在 `dist/main/vendors.js`（electron-updater + semver）和
`dist/main/main.jsc`（V8 字节码里的 IPC/菜单）中。逐字节读到的函数与值：

| 位置 | 字节偏移 | 规则 / 值 |
| --- | --- | --- |
| `vendors.js` `AppUpdater`（模块 **979387**） | **19,405,297** | `autoDownload=true`、`autoInstallOnAppQuit=true`、`allowPrerelease=false`、`allowDowngrade=false` 的默认值 |
| `isUpdateAvailable` | **19,409,574** | 最新版本必须能按 semver 解析；`semver.eq` → 无更新；`semver.gt` → 有更新；`semver.lt` 只在 `allowDowngrade` 时算更新 |
| 同函数里的等值判断 | **19,409,847** | `p.eq(t,a)||!await this.isStagingMatch(e)`：相等直接返回 false |
| `allowPrerelease=_(i)` | **19,406,669** | 当前版本的 `prerelease` 非空时自动允许预发布 |
| `_` 的定义 | **19,414,895** | `prerelease(e)` 非空且 `length>0` |
| 下载进度 `_transform` | **19,439,292** | `percent = transferred / grandTotal * 100`；`bytesPerSecond = Math.round(transferred / ((now-start)/1000))`；`nextUpdate = now + 1000`，即最多每秒发一次 |
| `DigestTransform(sha512)` | **19,435,653** | 下载流边写边算 SHA-512，`finish` 时 `validate()`，不匹配即失败 |
| `resolveFiles` 校验和检查 | **19,460,547** | 更新信息既无 `sha2` 也无 `sha512` 时报 `Update info doesn't contain nor sha256 neither sha512 checksum` |
| `GenericProvider`（模块 **994722**） | **19,450,106** | `getLatestVersion()` 读 `${baseUrl}/<channel>.yml`，404 → `ERR_UPDATER_CHANNEL_FILE_NOT_FOUND` |
| `getChannelFilePrefix` / `getChannelFilename` | **19,458,810 / 19,461,307** | 平台前缀 `-mac`（darwin）/ `-linux[-arch]` / 空（win32）；文件名 `${channel}.yml`，默认 channel 是 `latest` → macOS 上 **`latest-mac.yml`** |
| `MacUpdater` 的选包 | **19,422,162** | `findFile(t,"zip",["pkg","dmg"])`：macOS 更新包是 **.zip**，用 Squirrel.Mac 安装，不是 dmg |
| `main.jsc` `checkForUpdates` | **378,827** | 更新 IPC 的入口名 |
| `main.jsc` `Update.DownloadUpdate` | **379,407** | 下载 IPC |
| `main.jsc` `Update.UpdateQuitAndInstall` | **379,935** | 安装并重启 IPC |
| `main.jsc` `Update.UpdateCheck` | **380,546** | 检查 IPC（带 `explicit` 参数） |
| `main.jsc` `Update.SetAutoInstallOnAppQuit` | **381,183** | 退出时自动安装开关 |
| `main.jsc` `setUpdateUrl` / `provider` / `generic` | **381,961 / 382,002 / 382,022** | 运行时把更新源设为 generic provider |
| `main.jsc` `autoUpdateDuration` | **371,661 / 371,708** | 自动检查间隔字段（运行时值见下） |
| `main.jsc` `AutoDownload` / `AutoInstallOnAppQuit` | **370,545 / 370,125** | 更新器属性名 |
| `main.jsc` 菜单 `checkUpdate` / `currentVersionWithValue` | **259,533 / 259,457** | 菜单“检查更新”与 `Current Version : {version}` |
| `main.jsc` `isDisabledCheckUpdate` | **206,883** | 禁用自动检查的开关名 |
| `main.jsc` `APP_DEBUG_AUTO_UPDATER_FEED_URL` | **209,786** | 调试用更新源环境变量 |

原版运行日志（`~/Library/Application Support/Apifox/logs/all.log`）把运行时值也
钉死了：

- 更新对象带 `files`（`.zip` 在前、`.dmg` 在后，各自有 `sha512` 和 `size`）、
  `path` 指向 zip、`forceAutoUpdateVersion: "100.0.0"`、`autoUpdateDuration: 1`、
  `meta.severity: "high"`；事件是 `onUpdateAvailable` / `onStateChanged`。
- 自动检查是 `explicit: false`，**21:07:47 检查一次、22:07:47 再检查一次**，
  之后每小时一次；`autoUpdateDuration: 1` 就是 1 小时。启动后也会检查一次。
- 检查失败/无更新时状态回到 `IDLE` 且 `isUpdateNotAvailable: true`，界面只在
  用户打开关于页时显示“已是最新”。

### 2.14.2 重建版据此改了什么（本轮）

- **版本比较**：`src/update.rs` 的 `is_newer` 从“只比数字”改为完整的 semver
  优先级（可选 `v`、1–3 段数字、`-prerelease`、`+build` 忽略、数字标识符小于
  文本标识符、预发布短列表小于长列表）。这对应 `isUpdateAvailable` @
  **19,409,574** 的 `semver.eq/gt/lt`：`1.0.12` 现在大于 `1.0.12-beta.1`。
- **预发布通道**：`has_prerelease` 对应 `allowPrerelease=_(i)`；当前版本本身是
  预发布时，`api_url_for` 改请求 `/releases?per_page=1`（列表包含预发布），
  `parse_release` 也接受数组形式，其他情况仍请求 `/releases/latest`。
- **下载校验**：GitHub Release API 给每个 asset 公布
  `digest: "sha256:<hex>"`。`parse_release` 读它，`download(..., Some(sha256))`
  在 `.part` 文件收完后按 **1 MiB** 块算 SHA-256，匹配才改名；不匹配删除
  `.part` 并显示“更新包校验失败…”。这对应 `DigestTransform(sha512)` @
  **19,435,653** 与 `resolveFiles` @ **19,460,547** 的校验和要求（原版用 sha512，
  GitHub Release 只公布 sha256，所以算法换成 sha256）。
- **进度速度**：`Download::speed` 改成 `round(received / 已用秒数)`，与
  `bytesPerSecond` @ **19,439,292** 同一公式；百分比仍是
  `round(received/total*100)`。
- **自动检查**：`src/app.rs` 在普通启动后 3 秒检查一次，之后每 **60 分钟** 一次，
  跳过预览/截图运行；`RUSTAPI_UPDATE_AUTOCHECK=0` 关闭，`=1` 保留原来的
  350 ms 开发用检查。这对应日志里的每小时 `explicit:false` 检查与
  `autoUpdateDuration: 1`。
- **保留的差异**：数据源仍是 `api.github.com` 的 Release，而不是原版的
  `latest-mac.yml` generic 源；macOS 仍下载 **.dmg**（本仓库的 Release 没有
  zip，重建版也不做自动安装），原版下载 **.zip** 交给 Squirrel.Mac；原版的
  `forceAutoUpdateVersion` / `meta.severity` 强制更新字段没有实现。


### 2.15 调试页请求/响应分隔条（apiRunnerSplitPane）

原生主程序（§1.1）没有分隔条代码：本轮再次用 `core_target_open` 打开
`/Applications/Apifox.app/Contents/MacOS/Apifox`（SHA-256
`4fe2b060…54faa`，69,200 字节），`native_functions_list` 仍是 10 个函数，
`native_function_pseudocode` 逐个读完仍只有 `entry` @0x1000005A8 与
`sub_100000608` @0x100000608 有函数体；`native_strings_find` 对 setting /
response / 分隔 均为 0 条。分隔条在渲染进程的 webpack chunk 里：

| 东西 | 地址（文件 + chunk / 模块 + 字节） |
| --- | --- |
| 包装组件 `B`（导出 `Ay`） | `dist/renderer/37730.9de4f892.async.js`，chunk **37730**，module **853241**，函数体从 **1,158** 开始 |
| 默认方向 / 50% / 点 | 同文件 **2,706**：`initLastPaneSizePercentage:M=.5,showResizerDot:T=!0,...defaultDirection:B="horizontal"` |
| 布局初值 | 同文件 **2,821**：`layoutInits:F={colMinSize:100,rowMinSize:338,collapseSize:40,threshold:[.35,.5]}` |
| 传给底层分隔组件的 `minSize` | 同文件 **6,501**：`minSize:y||($?[F.rowMinSize,F.rowMinSize]:[F.colMinSize,F.colMinSize])` |
| 传给底层的折叠与阈值 | 同文件 **6,392** `collapse:[!0,!0]`、**6,459** `threshold:$?F.threshold[0]:F.threshold[1]`、**6,572** `fixedSize:P\|\|[F.collapseSize,F.collapseSize]` |
| 方向持久化 | 同文件 **1,624 / 1,654 / 1,681**：`apiRunner.layoutDirection` 只接受 `["vertical","horizontal","none"]`；`apiRunner.lastTabPaneSize` 存数字，NaN 丢弃 |
| 折叠后的占位条与展开 | 同文件 **3,706**（`collapsedCompRender` / 点击 `ea`）、**3,743** `n(i*M)` 即 `expand(size × .5)`、**4,211** `writing-mode:vertical-rl`、**4,289** `apiRunnerSplitPane.response` |
| 调试页调用点 | `dist/renderer/79267.4d713db6.async.js` **28,981** `fixedSize:[40,40],isShowSplitBtn:!tI`、**29,054** `initFixedSide:id\|\|ts?void 0:"right"`；没有传 `showResizerDot`，所以用默认 **true**，也没有传 `layoutInits`**
| 底层可拖分隔组件 | `dist/renderer/48579.82db8387.async.js`，chunk **48579**，module **298158**；`forwardRef` 从 **3,690** 起 |
| 组件默认值 | 同文件 **3,739–3,830**：`initSize:d,minSize:z=[100,100],fixedSize:w=[50,50],collapse:y=[!1,!1],threshold:b=.5` |
| 拖动换算 `K` | 同文件 **5,590**；阈值乘积 **5,646** `s=b*z[0],a=b*z[1]`；边界换算 **5,845** `_+=p=…clientY-t.top`（把边界对到指针，而不是累加位移） |
| 折叠与复位 | 同文件 **5,092** `collapse:e=>`、**5,226** `hidden:e=>`、**5,344** `reset:()=>`、**5,419** `expand:e=>` |
| 两个方向的折叠判定 | 同文件 **6,072** `y[0]&&!V&&o<0&&h>=s`（折叠上/左）、**6,148** `y[1]&&!V&&o>0&&h>=a`（折叠下/右） |
| 分隔条样式 | `dist/renderer/75562.06930afc.css`：`.split-pane__resizer--horizontal` @ **19,320**（`padding:5px 0;top:-5px`、`cursor:ns-resize`）、`--showDot` @ **19,491**（`padding:1px 0`）、本体 @ **20,141**（`height:1px`）、`--showDot` 本体 @ **20,544**（`height:4px`）、三点 @ **20,662**（`display:inline`）、悬停/拖动点色 @ **19,874**（`#d9d9d9`） |

**真实数值与规则**

- 两个窗格的最小尺寸：并排（`horizontal`）**100 px**（`colMinSize`）；上下
  （`vertical`）**338 px**（`rowMinSize`）。`minSize` 同时作用于两个窗格，所以
  上下布局时请求区和响应区都不能小于 338 px。
- 初始大小：`initLastPaneSizePercentage: .5`，即分隔容器高度的 **50%**；没有
  存过 `apiRunner.lastTabPaneSize` 时用它。
- 折叠尺寸：`collapseSize: 40`。折叠不是“拖到阈值以下”就发生，而是比较
  **指针离开被钳住的分隔线的距离**（`h=Math.abs(p)`，`p=clientY-t.top`）与
  `threshold × minSize`：上下布局 `threshold[0] = .35`、`minSize 338`，即
  **118.3 px**。指针在 338 px 下限之外再多走 **≥ 118.3 px** 时，被压缩的
  那一侧直接变 **40 px**（`fixedSize`），并触发 `onFixedSideChange`。
  重叠写法是 `_ = l + p`：边界跟着指针走，所以慢慢拖过下限后继续拖，
  指针与边界的距离会一直累加，最终也会触发折叠。
- 折叠后：包装组件把该窗格换成一个可点击的占位条（`collapsedCompRender`），
  点击 `expand(size × .5)` 回到分隔区的 **50%**；折叠侧保存在组件本地状态
  （`er`/`el`，`initFixedSide`），**不写** `apiRunner.lastTabPaneSize`。
  从折叠条上继续拖：指针反向走满同一个 **118.3 px** 时展开到 **338 px**
  （`o<0 && "right"===V && h>=a`）。
- 分隔条本身（`75562.06930afc.css`）：
  - 上下布局 `.split-pane__resizer--horizontal`：`padding:5px 0; top:-5px`，
    本体 1 px 高；命中区 **11 px**（5 + 1 + 5），跨在分隔线上。
  - **调试页用的是点样式**：调用点没有传 `showResizerDot`，默认 `true`，
    于是 resizer 变 `padding:1px 0`、本体 **4 px**，命中区 **6 px**
    （1 + 4 + 1），并在本体里显示一个 **1em** 的三点拖拽图标（`viewBox
    0 0 1024 1024`，模块 36414 / 210992）；点静止色
    `var(--ui-text-color-secondary)`，悬停/拖动 `#d9d9d9`。
  - 静止色 `var(--ui-table-border-color)`，悬停/拖动 `var(--ui-primary-base)`；
    `z-index:11`，悬停/拖动 `12`。
  - 并排布局是镜像：`width:1px; padding:0 5px; left:-5px`，光标 `ew-resize`。
- 方向默认 `horizontal`，但可切换 `vertical` / `none` 并持久化；`none` 时不再
  分栏，两段纵向排列。

> 更正：上一轮把“11 px”当成调试页的命中带。11 px 是 **关闭点样式**时的值；
> 调试页（79267）没有覆盖 `showResizerDot`，实际是 **6 px 命中带 + 4 px 本体 +
> 三点图标**。本轮按这一条改了实现与文档。

**重建版据此改了什么**

- `RESPONSE_MIN_H` = 原版上下布局的 `rowMinSize` **338 px**；
  `RESPONSE_INIT_PCT = 0.5`。
- 新增 `RESPONSE_COLLAPSED_H = 40`（`collapseSize`）、
  `RESPONSE_COLLAPSE_PCT = 0.35`、`RESPONSE_COLLAPSE_AT = 338 × .35 = 118.3`
  （阈值乘积）。
- `response_height_for()` 完全按原版的判定：指针越过 338 px 后，超出部分
  **≥ 118.3 px** 才折叠到 **40 px**；折叠状态下反向拖 **≥ 118.3 px** 展开到
  **338 px**；其余情况钳在 338 px。拖动起点、松手保存、双击复位都走这条公式。
- 折叠时不再画响应内容，改为 **40 px** 的「响应 · 点击展开」条；点击它按
  `expand(size × .5)` 回到 **50%**。折叠是临时视图状态：松手保存的是
  **338 px**（原版不写 `lastTabPaneSize`），重开应用不会停在 40 px 的缝里。
- 分隔条外观改成调试页的点样式：**4 px 本体 + 三点手柄**，静止用
  `--ui-table-border-color`，悬停/拖动本体用主色、点用 `#d9d9d9`。
- 保留的差异：`nsh_base::ResizeHandle` 的命中带固定 **9 px**（1 + 4×2），
  不能做成原版的 **6 px**（点样式）或 **11 px**（关点样式），所以命中带比
  点样式宽 3 px；拖动换算是 `start - drag_by`（累积位移），与原版“边界跟
  指针”在越过 338 px 之后等价，但没有实现“请求区也 338 px 下限”和向上
  折叠请求区；`RESPONSE_CHROME_H = 190` 是重建版给地址栏/标签栏留的自身值。

### 2.16 请求历史的本地保存上限与体积门槛（模块 382812）

原版把一条请求结果写进本地历史时走 `createLocalRequestHistory`：
`dist/renderer/49490.15d6add6.async.js` 模块 **382812**，函数名 @ asar 字节
**52,008,297**，`responseSize||0` @ **52,008,350**，`slice(499)` @ **52,008,479**。
按原始字节取出后用 `core_text_read` 复核（见 §4 本轮记录），源码是：

```js
async createLocalRequestHistory(e){
  let t=e.result.response.responseSize||0;
  if(t>2097152||t+JSON.stringify(e.detail).length>2097152)return!1;
  let r=await s();
  return r.length>=500&&await c(r.slice(499).map(e=>e.id)),
         await n(q(e)),!0
}
```

- **体积门槛 2 MiB**：`2097152` = 2 × 1024 × 1024。响应字节数
  `responseSize` 超过 2 MiB，或响应字节数 + 请求详情 JSON 的字符数超过
  2 MiB，就**不写**历史并返回 `false`；原版 UI 用 `requestHistory.oversize`
  （@ 105,753,304）提示“本次请求与响应内容过大，不会自动保存至‘请求历史’中”。
- **保留 500 条**：写入前若已有 `r.length >= 500` 条，先
  `bulkDelete(r.slice(499).map(e=>e.id))`，即删掉第 500 条及更旧的，再插入新行。
  列表查询 `queryLocalRequestHistoryList` 用 `.reverse().toArray()`，最新在前，
  所以稳定保持 **500** 条。
- 查询 `s()` 不带 `projectId`，所以这 500 条是**本机全部本地历史**的上限，
  不是每个项目各 500 条；团队历史另走服务端 `teamRequestHistoryList`。
- 历史只保存小于门槛的内容，避免本地库被大响应撑大。

**重建版据此改了什么**（本轮）：

- `src/model.rs` 新增 `MAX_LOCAL_HISTORY = 500`、`HISTORY_MAX_BYTES = 2_097_152`
  与 `history_entry_fits(entry)`：响应字节数 `entry.size`（即
  `ResponseData.size`）加 `sent` 快照 JSON 的字节数，超过 2 MiB 即拒绝。
- `State::add_history` 改为返回 `bool`：不满足体积门槛时不插入；插入后
  `truncate(500)`。原来是硬编码 `truncate(80)`，且没有体积门槛。
- 单接口发送完成但历史未保存时，调试页弹出与原版同义的提示
  “本次请求与响应内容过大，不会自动保存至「请求历史」中”（`ToastKind::Info`）。
- 用例/套件运行仍走同一个 `add_history` 门槛，但不额外弹提示，避免连续运行时
  盖住“测试用例运行完成”。

### 2.17 请求历史详情页：结构、默认页签与错误码（模块 41314 / 99488）

本轮先按地址重读了原生主程序（§1.1），再顺引用到渲染进程的请求历史详情页：
`dist/renderer/49490.15d6add6.async.js` 模块 **41314** 在 asar 字节
**14,265,367**（`default` 导出组件 `eG` @ **14,282,715**）；打开这个页签的
入口在模块 **752160** @ **51,929,220**（`n.bind(n,41314)` @ **51,929,192**，
`openTab` 的 key 由 `requestHistory` 加记录 id 组成）。

页面结构（按字节读出的 JSX）：

- **加载**：`await tu(a)`（本地）@ **14,269,596**、`await td(a,t)`（团队）
  @ **14,269,608**；把 `detail.url / detail.method / detail.responseId /
  detail.commonParameters / detail.parameterGroup / detail.securityScheme`
  写回表单 @ **14,269,702**，所以一条记录能完整复现当时的请求。
- **默认页签**：先 `useState(M.ParameterTabs.Params)` @ **14,268,010**；
  加载后若 `detail.requestBody.type` 存在且不为 `None`
  （`requestBody.type!==ee.yA.None` @ **14,269,881**），执行
  `tt(M.ParameterTabs.Body)` @ **14,269,912**。GET/无请求体停在参数页。
- **失败记录**：`tn({requestError:e})` @ **14,270,273** 把错误放进响应面板
  并清空 `e9`，响应面板显示错误而不是响应体。
- **头部**：接口名（有 `apiDetailId` 时是可点链接）、作者头像与名字、
  `runningAt` 文案（`{name}，运行于 {time}`，locale 区块 @ 105,752,923 的
  `requestHistory.runningAt`）与时间，时间读 `e3.runningAt`
  @ **14,278,605**。
- **分隔**：`fixedSize:[40,40]` @ **14,279,009**，与调试页共用
  `apiRunnerSplitPane` 的 338 px 下限和 50% 初始高度（§2.15）。
- **响应区**：记录未加载完时整块不渲染（`t2!==ei||!t1` @ **14,281,109**；
  `ei` 是“未加载”哨兵），加载完把保存的 `result` 交给响应面板（模块 711862）；
  请求错误由同一个面板的“请求错误”视图显示。响应面板“实际请求”页签的文案
  在 locale @ **105,369,999**。

**错误类型枚举**：模块 **99488** @ asar 字节 **102,362,839**（导出 `N`），
把错误类型映射成错误码（枚举值 @ **102,362,907–102,363,470**）：

| 类型 | 码 |
| --- | --- |
| connectAgentServerFailed | AGENT_SERVER_UNREACHABLE |
| resolveHostFailed | ENOTFOUND |
| connectLanFailed | ELANREFUSED |
| connectIpFailed | ETIMEDOUT |
| connectPortFailed | ECONNREFUSED |
| connectSystemProxyFailed | APP_BIZ_SYSTEM_PROXY_ERROR |
| connectCustomProxyFailed | APP_BIZ_CUSTOM_PROXY_ERROR |
| connectLocalMockFailed | CONNECT_LOCAL_MOCK_ERROR |
| cannotHasBodyInGetOrHead | CANNOT_HAS_BODY_IN_GET_OR_HEAD |
| chromeExpansionNotFound | CHROME_EXPANSION_NOT_FOUND |
| maxBodyLengthLimit | MAX_BODY_LENGTH_LIMIT |
| unknown | APP_BIZ_UNKNOWN_ERROR |
| cors | ERR_PM_CORS |
| mixedContent | ERR_PM_MIXED_CONTENT |

错误面板下方是 `apiText.response.error.help`“查看可能的原因及解决方案”
@ **105,380,455**，说明正文按类型取
`apiText.response.error.message.<CODE>`；面板标题是 `message.requestError`
“请求错误”。

**重建版据此改了什么**（本轮）：

- `RequestError` 新增 `code`（`#[serde(default)]`）：`code_for_kind` 只把有
  精确对应的四类映射成 `ECONNREFUSED` / `ENOTFOUND` / `ETIMEDOUT` /
  `ELANREFUSED`；TLS、连接重置、准备失败等重建版更细的分类留空，不冒充原版
  没有产生过的码（原版对不认识的类型才落到 `APP_BIZ_UNKNOWN_ERROR`）。
  发送失败与旧记录派生都会写入该字段。
- 历史详情头部改成“运行于 {时间}”，与原版 `requestHistory.runningAt` 一致
  （不带人名：重建版没有成员体系）。
- 打开一条成功记录时，若当时有请求体，默认落在“请求体”页签（原版
  `requestBody.type !== None → Body`）；没有请求体才落“请求参数”。失败记录
  仍默认“错误详情”，这是上一轮按用户反馈保留的有意差异。
- 错误详情页在分类、阶段旁边显示“错误码 ECONNREFUSED”等徽标，便于对照原版
  错误面板与文档。

### 2.18 导入接口的显示名（`98772`，模块 673976 附近）

OpenAPI 的每个 operation 被转换成内部接口对象时，原版在
`dist/renderer/98772.7cf8225d.async.js` 字节 **105,722** 处写：

- `name`：若 `summary` 是字符串（包括空串）就原样使用；否则回退到
  「方法 + 空格 + 路径」（如 `GET /pets`），`method` 是 `get/post/put/...`
  键，`path` 是 `paths` 的键（带前导 `/`，模板原样）。
  这里用的是 `??`，所以：
  - `summary` 是字符串（包括空串）→ 原样使用；
  - `summary` 缺失或为 `null` → `"GET /pets"` 这种“方法 空格 路径”；
- `operationId` 不参与命名，只作为接口对象自己的字段保存（同一对象的
  `operationId:e.operationId` @ **105,869**）；
- `description` 用 `e.description ?? ""`，`path`/`method` 直接取自键。

重建版此前写成 `summary → operationId → path`，比原版多了一档回退：一个只有
`operationId` 的 operation 会以 `listPets` 而不是 `GET /pets` 命名。现在按
`summary` 是否存在（JSON 字符串）分支，缺失时拼“方法 + 空格 + 路径”，并有
`importer::tests::openapi_operation_name_is_summary_else_method_and_path`
覆盖三种情况（有 summary、只有 operationId、summary 为空串）。

### 2.19 调试页响应摘要的耗时/大小与 50 MB 上限

原版调试页的“响应”摘要条把耗时和大小写成 `耗时 123 ms`、`大小 1.23 K`
（标签 `apiTestCase.report.timeConsume` / `TabSizeMap`，数值用绿色
`text-green-6`）。它是 `dist/renderer/56760.806e386f.async.js` 里的独立组件：

| 位置 | 字节偏移 |
| --- | --- |
| 模块 **48791** 起点 | **8,347** |
| 尺寸默认值 `o="0"` | **8,616** |
| `s.responseSize>=1048576?…toFixed(2)} M` | **8,693** |
| `…/1024).toFixed(2)} K` | **8,754** |
| `s.responseTime>1e3?…` | **8,825** |
| `…/1e3).toFixed(2)} s` | **8,870** |
| 标签 `apiTestCase.report.timeConsume`（耗时） | **9,076** |
| 标签 `apiTestCase.report.TabSizeMap`（大小） | **9,284** |

真实公式（`responseSize` 记为 `n`，`responseTime` 记为 `t`）：

- 大小：`n` 为 0 或缺失 → 字符串 **`0`**（不是 `0 B`）；
  `n >= 1048576` → `(n/1048576).toFixed(2) + " M"`；
  `n >= 1024` → `(n/1024).toFixed(2) + " K"`；否则 `n + " B"`。
  单位前**有一个空格**，阈值是 `>=`。
- 耗时：`t` 为 0 或缺失 → **空串**（原版只显示“耗时”标签、冒号后留白）；
  `t > 1000` → `(t/1000).toFixed(2) + " s"`；否则 `t + " ms"`。
  判断是严格的 `>1e3`，所以 **1000 ms 仍显示 `1000 ms`**，1001 ms 起显示
  `1.00 s`。

同一 .js 文件里还有响应体查看器的另一套单位（模块 **398340** @ **14,579**，
函数 `en` @ **25,843**）：

- `t = n > 0 ? n : 0`；`t >= 1048576` → `(t/1048576).toFixed(2) + "MB"`；
  `t >= 1024` → `(t/1024).toFixed(2) + "KB"`；否则 `t + "B"`。
  也就是 **`512B` / `1.23KB` / `1.23MB`，单位前没有空格**。
- 这是响应体工具栏（“响应大小”阈值提示、另存为文件）用的格式，与摘要条的
  `1.23 K` 故意不同，重建版按所在位置分别使用。

**50 MB 上限**：响应体查看器用常量模块 **558654**（同文件 @ **30,936**）
导出的 `Y`，`v=0x3200000` @ **33,345**：

```js
let v = 0x3200000;              // 52,428,800 = 50 MiB
O = isDesktop && (response.responseSize || 0) > A.Y && !buffer;
```

比较点是 `33800.12b6aa79.async.js` 字节 **26,177** 的
`(E.responseSize||0)>A.Y`；为真时不渲染响应体，显示 locale
`response.responseSizeThreshold`：**“返回响应超过 50MB 不显示”**
（同文件字节 **22,874** 引用该 key；`locale.zh-CN.afbdd220bc0b489d.js`
字节 **434,102** 的文案是“返回响应超过 50MB 不显示”，`locale.en-US…js`
同样有这条）。注意 `0x3200000` 是 **50 MiB**，
且判断是严格 `>`，所以正好 50 MiB 仍会显示。

**测试报告里的第三种写法**（只用于接口测试报告，不要混用）：
`dist/renderer/58688.b772290c.async.js` 模块 **433758** @ **6,827**，
大小公式 @ **16,115**、耗时 @ **16,245**：`0B` / `1.23M` / `1.23K` /
`1.23s` / `123ms`，单位前也没有空格。

**重建版此前的问题**：响应摘要写成 `123 ms · 1.2 KB`（空格 + 一位小数、
`KB/MB` 两位字母），没有 50 MB 规则；而且发送时只读 **4 MiB**
（`resp.take(4*1024*1024)`），超过 **1.5 MB** 的正文被截断并加提示，一份
3 MB 的 JSON 在原版能完整显示、在重建版却被截掉——这是真实偏差。

本轮据此把重建版改成：摘要条用 `耗时 123 ms · 大小 1.23 K`（0 时省略耗时、
大小显示 `0`），正文读取上限提到 **52,428,800 字节**，超过时不显示正文并显示
原版文案“返回响应超过 50MB 不显示”，见 §3.14。

### 2.20 通用设置 → 请求：超时、SSL 验证、重定向与无缓存头

原版主程序仍然只有 10 个函数、0 条 `setting`/`ssl`/`timeout` 字符串，
所以这些设置同样在渲染进程。桌面端与离线端（`dist/offline/renderer`）
各有一份同构的 zustand 存储，值一致，只是 key 前缀不同。

**存储与默认值**

| 设置 | 存储 key | 默认 | 位置（字节偏移） |
| --- | --- | --- | --- |
| 自动跟随重定向 | `GeneralOptions.followRedirects` | **true** | `92801.9aa60961.async.js` 模块 **856294** @ **466,686**，对象 @ **466,747**；离线 `index.d18a5355.js` @ **57,260/57,333** |
| 发送无缓存头 | `GeneralOptions.implicitCacheControl` | **false** | 同上 @ **466,747** |
| SSL 证书验证（运行器） | `LocalCertificate.EnabledSSLValidate` | **false** | `92801` 模块 **899473** @ **466,029**，键名 @ **466,153**，getter `l` @ **466,408**（`!!e&&JSON.parse(e)`，缺省 false）；离线 @ **57,949/58,388** |
| 请求超时时间 | `timeout`（桌面）/`common.timeout`（离线） | **空对象 `{}`** | `index.0bd97205c9f6a349.js` 模块 **496411** @ **510,323**，`P="timeout"` @ **511,797**，读写 `eq`/`eW` @ **516,460/516,523**；离线 @ **59,662/59,732** |

**设置页表单**（`9995.26ac0519.async.js` 的通用设置组件，@ **31,754**
的 `initialValues:{timeout:(0,eX.uN)(),requester:d}`）：

- 超时输入：`style:{width:155}`、`min:0`、**`max:0x7606924` = 123,758,884**、
  `placeholder:"300000"`、`addonAfter:"毫秒"`（@ **32,456**）。
- 校验：`isNumber(t) && t<=5e3 && 0!==t` 时把输入框标成 warning，提示
  **“请求超时时间设置过短”**（@ **32,269**）。它是警告，不阻止保存。
- 提示文案 **“0 为不限制超时时间，默认 300000 毫秒”**（@ **32,022**）。
- 四个开关就是上表的四个值；`发送无缓存头` 绑定
  `requester.implicitCacheControl`，`自动跟随重定向` 绑定
  `requester.followRedirects`。

**实际发送时**（`dist/offline/main/runner.js`）：

- 超时：`timeout:i.min([i.get(e,"timeout.request"),i.get(e,"timeout.global")])`
  @ **1,986,580**。`0` 表示不限制；两边都未设置时 `min` 得到
  `undefined`，也就是**不设超时**。这正是“提示写默认 300000、实际默认不限”
  的原因：`uN()` 从未写入过时返回空对象，表单只是显示 placeholder。
- 重定向：`followRedirects:i.get(e,"requester.followRedirects",!0)`
  @ **1,987,428**。
- 无缓存头：`t.implicitCacheControl||(j["cache-control"]=!0)`
  @ **1,979,663**。`j` 是“禁用的系统头”表；系统头清单在 @ **1,976,431**
  的 `[{key:"Accept",…},{key:"Cache-Control",value:"no-cache"},…]`，
  真正写入在 @ **1,984,910** 的 `o&&E(r,"Cache-Control","no-cache")`。
  所以打开时请求带 **`Cache-Control: no-cache`**，关闭时不带；
  用户自己写的同名头优先。
- SSL：应用层把 `strictSSL:(0,a.kx)()` 传给运行器（`92801` @ **1,480,677**），
  缺省 false 即**不校验证书**；设置页里显示“开”是另一个 key
  `enabledSSLCertificate`（`index` 模块 **496411** @ **518,269** 的 `tu`），
  两处默认并不一致，运行器以 `EnabledSSLValidate` 为准。
- 超时对象的来源：`timeout:(0,I.uN)()` @ **1,480,954**。

**易混点**：表单字段名是 `["timeout","request"]`（`9995` @ **31,754**
与离线 `172.aabe7f0f.js` @ **9,462**），所以“请求超时时间”存的是
`timeout.request`；运行器再与 `timeout.global`（场景/运行级覆盖）取较小值。


### 2.21 代理设置与「检查更新 / 下载」走系统代理（2026-12-25）

本轮按要求先复核原生主程序：`core_target_open` 打开
`/Applications/Apifox.app/Contents/MacOS/Apifox`（SHA-256
`4fe2b060…54faa`，69,200 字节），`native_functions_list` 仍是 **10** 个函数；
`native_strings_find` 对 `proxy|Proxy|update|download|更新|代理` **0 命中**，
`native_function_pseudocode` 读完后仍只有 `entry` @ **0x1000005A8** 与
`sub_100000608` @ **0x100000608** 有函数体。代理与更新同样不在原生层。

**原版代理设置的真实值**（渲染进程 `index.0bd97205c9f6a349.js` 模块
**496411**，函数 `eT` @ **102,264,592**）：

| 项 | 真实值 | 字节偏移 |
| --- | --- | --- |
| 存储 key | `proxySetting` / `proxySettingV2` | **102,264,592 / 102,264,676** |
| 默认 `default.type` | **`"none"`（不使用代理）** | `{type:"none"` @ **102,264,750** |
| 默认 `apiRequest` | `configType:"default"`，`type:"none"` | **102,264,958** |
| `system` 默认 | `authenticate:false, username:"", password:"", applyProxyEnvVar:false` | **102,264,794–102,264,890** |
| `custom` 默认 | `protocol:"http", protocols:["http","https"], host:"", port:undefined, bypass:""` | **102,264,890–102,265,039** |
| 代理模式选项 | `system` / `none` / `custom` | 表单 @ **97,579,837**；`applyProxyEnvVar` 复选框 @ **97,580,349** |
| 中文文案 | **代理模式** @ **105,231,938**、**使用系统代理** @ **105,231,985**、**不使用代理** @ **105,232,036**、**自定义**（同段） | locale.zh-CN |
| 默认代理配置说明 | **默认代理配置** @ **105,233,169**；“应用于所有联网服务，包括连接 Apifox 服务器和发送接口请求” @ **105,233,232** | locale.zh-CN |
| 环境变量优先项 | **使用 HTTP_PROXY、HTTPS_PROXY 和 NO_PROXY 环境变量** @ **105,233,887** | locale.zh-CN |
| 英文对照 | Use System Proxy @ **104,407,556**、Default Proxy Configuration @ **104,408,770**、Using HTTP_PROXY… @ **104,409,600** | locale.en |

注意原版有一处自相矛盾：表单说明写“默认使用系统代理配置”，但 `eT()` 的
缺省对象实际是 `type:"none"`。重建版没有接口请求的代理设置，行为等同
`none`（直连），与原版缺省一致；**检查更新与下载**则按本次要求单独走
系统代理，不受这个缺省影响。

**原版更新下载为什么绕过系统代理**：更新器在 `dist/main/vendors.js`
（electron-updater），不在原生层。主进程 bundle 里的代理读取代码只认环境变量
`HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY`（`ov="HTTPS_PROXY"` @ **195,694,872**，`NO_PROXY` @ **195,694,924**，
`oT()` 读 `process.env` @ **195,694,974/195,694,996**），并不读 macOS 的 SystemConfiguration 代理字典。系统级代理
（例如 127.0.0.1:7897）没有对应的环境变量时，检查可能因 Electron 的 net 栈
走系统代理而成功，下载却由 Node 的 http/https 直连而失败——与本次反馈
“检查到更新，下载就报错”一致。重建版不再重复这条链路。

**重建版实现**（`src/proxy.rs` + `src/update.rs`）：

1. `proxy::for_url(url)` 按目标 scheme 取代理：
   - 先读环境变量：HTTPS 用 `HTTPS_PROXY`/`https_proxy`，再 `ALL_PROXY`；
     HTTP 用 `HTTP_PROXY`/`http_proxy`，再 `ALL_PROXY`；
   - macOS 用 `/usr/sbin/scutil --proxy` 解析系统字典：HTTPS 取
     `HTTPSEnable/HTTPSProxy/HTTPSPort`，HTTP 取 `HTTPEnable/HTTPProxy/HTTPPort`；
   - Windows 解析 `reg query HKCU\…\Internet Settings` 的
     `ProxyEnable`/`ProxyServer`（支持 `https=…;http=…` 分协议写法）；
   - Linux 与 reqwest 的约定一致，只认环境变量。
2. `update_client(url)` 每次请求按 URL 建客户端：有代理就
   `reqwest::Proxy::all(proxy.url)`，没有就 `.no_proxy()` 直连；不再依赖
   reqwest 的隐式系统代理开关。检查（`check_latest`）与下载
   （`download_inner`）都走这一个函数，所以两条路一定一致。
3. 代理返回 **407** 时给出“系统代理要求身份验证”的明确错误；连接失败/超时
   的错误里带上实际使用的代理（例如“已通过系统代理 127.0.0.1:7897 连接”）。
4. 关于页的更新面板新增一行路由说明：有系统代理时显示
   **“检查更新与下载通过系统代理 127.0.0.1:7897 连接”**，没有时显示
   “未检测到系统代理，检查更新与下载直连 GitHub”。这行由
   `update_route_hint()` 生成，值来自 `proxy_label()`。

**验证**：

1. `tests/update_proxy_live.rs`：起一个只监听本机端口的 HTTP 代理，把更新
   接口指向 `http://update.test/v1`（该域名不可解析），发布 JSON 里的下载
   地址指向 `http://update.test/asset`。只有真正经过代理，检查和下载才能
   拿到 `v9.9.9` 与资产字节；测试同时断言代理确实收到了 `/v1` 与 `/asset`
   两个请求。`cargo test --all-targets` 全部通过。
2. `tests/update_system_proxy_live.rs`（`#[ignore]`，需联网）：**不设置任何
   代理环境变量**，只依赖本机系统代理。运行结果路由为
   `系统代理 127.0.0.1:7897`，检查到 `v1.0.18`，下载
   `RustAPI-Studio-1.0.18-macOS-universal.dmg` 共 **29,935,048** 字节，
   并与 GitHub 发布的 `sha256:fef9c35c…ee76` 校验一致，5.1 s 完成。这正是
   本次反馈“能检查到、下载报错”的链路，现在两步都走同一条系统代理。
3. 界面：`shots/proxy-about.png` 的 OCR 读到“检查更新与下载通过系统代理
   127.0.0.1:7897 连接”，且同一张图已是“新版本已下载完成，可以打开安装包”
   状态（真实下载完成后的面板），与本机 `scutil --proxy` 的 HTTPS 设置一致。
4. 还没检查过时（Idle）状态面板不展开，关于页在版本说明下也显示同一行路由，
   不用先点“检查更新”就能确认下一次检查与下载走的是哪条路；`UpdateView::new()`
   在启动时读一次系统代理，每次检查/下载结束再读一次，运行中改系统代理无需
   重启。

**仍未覆盖**：macOS 的 PAC（`ProxyAutoConfigEnable`）没有做 JavaScript
求值，PAC-only 配置会按“无代理”直连；系统代理需要认证时没有读取钥匙串
凭据，只报 407。这两项都写在 `src/proxy.rs` 的注释里，没有用猜测值补齐。
SOCKS-only 的系统配置已在本轮补上，见 §2.22。

### 2.22 代理服务器的协议：http 与 socks5，以及例外列表（本轮）

本轮按同一份原始字节复核代理表单，补上上一轮留下的 SOCKS 缺口。原版把
“代理服务器”做成 `协议://主机:端口`，协议只有两个选项：

| 项 | 真实值 | 文件 / 字节偏移 |
| --- | --- | --- |
| 代理协议下拉 | `options:[{value:"http",label:"http"},{value:"socks5",label:"socks5"}]` | `9995.26ac0519.async.js` 选项表 @ **54,183**，`socks5` 项 @ **54,221** |
| 代理模式 | `system` / `none` / `custom` | 同文件 @ **52,821**（`value:"system"`） |
| 例外列表标签 | 硬编码英文 **`Proxy Bypass`** | 同文件 @ **51,961** |
| 例外输入框 | 多行文本，占位取 `app.setting.menu.proxy.byPassAreaPlaceHolder` | 同文件 @ **52,195** |
| 例外中文占位 | **以英文逗号分隔的 IP 或域名，如：127.0.0.1,localhost,\*.example.com** | `locale.zh-CN.afbdd220bc0b489d.js` @ **68,786** |
| 例外英文占位 | IP or domain names are separated by commas, e.g. 127.0.0.1, localhost, \*.example.com. | `locale.en-US.e3105fb4594097b6.js` @ **69,572** |
| `custom` 默认对象 | `protocol:"http"`、`protocols:["http","https"]`、`host:""`、`port:void 0`、`bypass:""` | `index.0bd97205c9f6a349.js` @ **513,623 / 513,647 / 513,694** |
| `proxySettingV2` 读取 | `u.wc.get(u.YM.Common,"proxySettingV2",{})`，缺省回落到 `proxySetting` | 同文件 @ **513,467** |
| `apiRequest` 独立代理缺省 | `configType:"default"`、`type:"none"` | 同文件 @ **513,749** |

由此得到的三条规则（重建版按此实现）：

1. 代理地址 = `{custom.protocol}://{custom.host}:{custom.port}`，
   `protocol ∈ {http, socks5}`；`protocols` 决定哪些 scheme 走这个代理，
   缺省 `http` + `https` 都走。
2. `custom.bypass` 是**英文逗号分隔**的 IP / 域名列表，项可以写成
   `127.0.0.1`、`localhost`、`*.example.com`；命中的主机直连。
3. `type:"system"` 时由 Electron/Chromium 的 net 栈读系统设置，Apifox
   自己不解系统字典——这正是重建版要自己补的部分：它没有 Chromium 的
   net 栈可借，只能读 `scutil --proxy` / 注册表 / 环境变量。
   Chromium 的 SOCKS5 客户端把主机名交给代理解析（SOCKS5 的
   `DOMAINNAME`），所以重建版用 `socks5h://` 而不是 `socks5://`，避免在
   本机先做一次可能被污染或不可用的 DNS。

重建版据此的取值规则（`src/proxy.rs`）：

| 情况 | 结果 | 位置 |
| --- | --- | --- |
| 环境变量为 `socks5://` / `socks5h://` | 原样作为 SOCKS5 路由，`socks=true` | `parse_env_proxy` |
| macOS 只有 SOCKS 开启（`SOCKSEnable:1`） | `socks5h://SOCKSProxy:SOCKSPort` | `parse_scutil` |
| macOS 同时有本 scheme 的 HTTP(S) 条目 | 用该条目（HTTP 代理），SOCKS 只作回退 | `parse_scutil` |
| Windows `ProxyServer` 只有 `socks=…` | `socks5h://…` | `parse_reg_query` |
| 界面文案 | **系统代理 SOCKS5 127.0.0.1:7890**（HTTP 仍为“系统代理 …”） | `SystemProxy::description` |
| 例外列表 | 读环境 `NO_PROXY` / macOS `ExceptionsList` / Windows `ProxyOverride`，命中则直连 | `BypassList::matches` / `for_url` |

例外匹配的具体规则（与原版占位示例的写法一致）：`*` 全匹配；`<local>`
匹配不含点的主机名；`*.example.com`、`.example.com` 与裸 `example.com`
都匹配该域及其子域；条目可带 `:端口` 限定端口；比较前统一小写并去掉末尾
点。这一条尤其重要：`reqwest::Proxy::all(…)` 是“显式代理”，它自己**不会**
再读 `NO_PROXY`，所以上一轮改用显式代理后，原有 `NO_PROXY` 会失效——本轮
把例外判断放回 `for_url`，恢复了这个行为。

**没有照搬的部分**：原版的例外列表属于“自定义代理”表单，重建版没有自定义
代理的设置界面，所以只把同一套写法用在系统例外与 `NO_PROXY` 上；没有为了
对齐而新造一个设置页。`protocols` 多选项同理：重建版只区分 https/http 两个
入口，没有提供“只让 http 走代理”的开关。



## 3. 重建版据此做的改动

### 3.1 颜色令牌（`theme.json`）

新增 `status-success`、`status-info`、`status-warning`、`status-danger` 及各自的
`-bg`、`-border`，浅色/深色分别写入 §2.1 的十六进制值。

### 3.2 文档页（`src/app.rs`）

- `status_tone(status)`：按 §2.1 的区间返回 `text/bg/border`，替换原来的
  `<400 success / else warning` 两分法；3xx 现在是蓝色，5xx 是红色。
- `status_short_name(status)`：写入 §2.2 的短名表，Mock 地址表仍用它。
- `status_card_tabs`：卡片式状态标签，只显示状态码（用户要求，不再显示短名/
  说明），2px gutter、**42px 高**（`CARD_TAB_HEIGHT`，取自
  `--ui-tabs-card-height`）、8px 上圆角、未选中 `muted`、选中白色并与下方卡片
  连成一体；文档页和编辑页共用。示例卡片标签也改为 42px、2px 间距。
- 编辑页 `response_definition_editor` 只挂载当前选中的状态卡片；状态标签右侧
  「＋ 添加」新建响应。
- 示例区改成卡片标签 + 只读 JSON 预览；悬停示例标签条时右侧淡入铅笔/垃圾桶，
  铅笔打开 `Dialog::ResponseExample` 弹框，编辑名称、JSON、OAS key、描述和
  OAS 扩展。
  弹框宽 **720px**，保存和「自动生成」都用 **4 空格** 缩进
  （`mock::format_json_indented`），OAS key 与同一响应内其他示例重复时显示
  `Duplicate OAS key` 并拒绝保存；OAS 扩展不是 JSON 对象时显示
  `OAS 扩展必须是 JSON 对象` 并拒绝保存。
- 示例为空时文案改为原版的「内容为空」。
- `+ Headers` 移到示例下方并默认折叠。
- 状态详情标题改为带背景/边框的状态徽标，颜色取 `status_tone`。
- Mock 页的地址表改为逐状态一行：名称 = 状态码 + 短名，来源 = 接口响应，
  URL = `mock::mock_url_for_status(...)`。

### 3.3 Mock 服务（`src/mock.rs`）

- `MockRoute` 新增 `responses: Vec<MockResponse>`，每个状态保留自己的
  status/body/headers。
- 请求带 `?apifoxResponseId=<code>` 时优先返回对应状态；没有该参数时返回默认
  响应（保存的 Mock body / 首个 2xx 示例 / 生成数据）。
- 选中状态的响应头（`ResponseHeader.example` 非空）随响应一起返回。
- `mock_url_for_status`：第一条无 `apifoxResponseId`，之后按 §2.6 的顺序拼
  `apifoxApiId`（有冲突时）→ 接口自己的 query → `apifoxResponseId`，例如
  `?apifoxApiId=7&verbose=true&apifoxResponseId=409`。
- 新增 `split_api_url` / `replace_path_templates` / `split_mock_url`：
  - 接口 URL 里的 `?a=1` 不再被丢掉，会保留在 Mock 地址里；
  - `{id}` 等 path 模板替换成 `1`，因此模板化接口的 Mock 地址可以直接打开；
  - 不以 `/` 开头的 path 走 `/m2/<module-id>/<api.id>`（`d` @ 44,290 的 else
    分支 + `index` 的 idMode base @ 603,111），Mock 服务按接口 id 命中这条路由。
    本轮删除了早期自己发明的 `mock_url_by_id`（返回 `/mock/<id>`）和 Mock 服务的
    `/mock/` 路由：原版只有 `/m1/`（path mode）和 `/m2/`（id mode）两种地址，
    `d` 的 else 分支不会再产生第三种前缀。两个旧测试也改为请求 `/m2/m/7` 和
    `/m2/<module-id>/<api.id>`，不再把 `/mock/` 当作原版行为。
- 新增 `mock::path_conflict` + `mock_url_with_conflict`：同一 workspace 内若有
  另一个接口的 **method + path** 与当前接口相同（对应原版 `hasPathConflict` +
  `methodAndPath` identity），地址先加 `?apifoxApiId=<api.id>`，再按原版顺序把
  `apifoxResponseId` 放在最后（模块 502594 的规则，见 §2.6）。
- 新增 `has_catch_all_expectation` / `mock_row_is_listed`：启用且没有有效条件的
  期望会遮住第 0 条默认响应（§2.6.1，模块 450620 @ 6,448 / 6,910）。
  `render_api_mock` 在 `enumerate` 之后按原序号过滤，后面的
  `apifoxResponseId` 不受影响。
- 默认端口取 `mock::DEFAULT_PORT = 4523`（§2.6 的原版常量）。4523 被占用时
  `start_with_fallback` 改绑随机空闲端口，界面显示实际端口，不会卡在绑定失败。
- 逐状态示例优先用该状态自己的示例；只有说明时用
  `generated_response_body` 生成，与文档页共用同一函数。
- 端到端测试：同一路径下默认请求返回 200，`?apifoxResponseId=423` 返回 423、
  `Retry-After: 1` 和 `SESSION_BUSY` 响应体。

### 3.4 导入（`src/importer.rs`）

- `requestBody.content` 先按媒体类型分流（§2.10）：`multipart/form-data` 进
  `BodyMode::Multipart`、`application/x-www-form-urlencoded` 进
  `BodyMode::FormUrlEncoded`，其余仍走 JSON/原始示例。表单行逐条读
  `schema.properties`，`format: binary` / `type: file` 成类型 **file** 的行，
  顶层 `required` 落到行的必填，示例按 `examples[0]` → `example` → `default`
  取值，没有就留空。Swagger 2 的 `in: formData` 参数（`type: file` 或
  `type: array` + `items`）走同一套行构造；媒体类型按 §2.10 的转换器顺序决定
  （默认 urlencoded，`consumes` 含 multipart 或“无 consumes 且有文件参数”才
  multipart），不再默认 multipart。
- 导入所有状态键：数字键保留原值，`default`、`2XX` 等非数字键按原版
  `processSingleResponse` 的 `isNaN(Number(t)) ? 200 : Number(t)` @ 57,329
  写成 **200**，不再跳过（§2.3）。
- `x-apifox-additional-responses` 不再被当成一个非数字键（否则会多出一条空的
  200）。`handleResponses` @ 60,087 先跳过这个键，再把数组里每个对象的
  `statusCode`（数字或数字字符串）作为状态码导入，数组项本身作为响应对象；
  这与原版「先普通键、再附加数组、最后按 code 稳定排序」的顺序一致。
- 状态按数值升序稳定排序，第一个 2xx 作为默认 Mock/断言状态。
- 响应示例的展示名称取示例对象的 `summary`；没有 `summary`（或为空）时回退到
  `examples` 映射的键名，并截断到 **100** 个字符。原版渲染进程 bundle
  `dist/renderer/92801.9aa60961.async.js` 模块 364035 的
  `getExampleValueAndSummary` 方法 @ **47,001** 先解析示例的 `$ref`，summary 取
  “被引用对象的 summary，否则示例自己的 summary”；`processSingleResponse` 方法 @
  **56,910** 再用 `"".concat(d||n)` @ **57,557** / `substring(0,100)` @ **57,573** 生成
  `{responseId, name, data, oasKey}`。示例体优先取 `value`，`$ref` 先解析；
  该函数里的 JSON 缩进是 4 空格，文档响应体显示函数 `y` 用 2 空格。
- 导入时 `collect_media_examples` 也先 `resolve_ref`，因此 `$ref` 到
  `{summary, value}` 的示例同样能拿到 summary；`summary` 为空字符串时按原版
  `d||n` 的语义回退到键名。
- 截断按 JavaScript `substring(0, 100)` 的 **UTF-16 code unit** 计算
  （`utf16_prefix`），不是 Unicode 标量；BMP 外字符（emoji）算 2 个，
  所以 100 个 code unit 只保留 50 个 emoji。
- 示例的 `oasExtensions` 从示例对象里所有 `x-` 键收回（也接受显式的
  `oasExtensions` 文本），存成 JSON 字符串；导出时先展开扩展，再写
  `summary` / `description` / `value`，因此扩展不会覆盖这三个字段
  （`local-server-impl.js` `convertResponses` @ 55,987）。
- 请求体也保留命名示例：`examples` 映射存在时逐个建 `ResponseExample`
  （名称取 `summary`、回退映射键并截 UTF-16 100；`oas_key` 是映射键，按
  `a.slice(0,100)` @ 56,626 同样截到 **100** 个 UTF-16 单位；响应示例的
  `oasKey` 不截断。`description` 与 `x-` 扩展一并保存），`body_examples` 的
  第一项同时成为 `body`，因此打开接口就能看到第一组示例，调试发送的也是它。
  媒体类型带 `example`/`default` 而没有映射时，只作为普通 Body（无标签），
  与原版存 `example` 而不是单元素数组一致。参数自己的 `examples`
  映射取第一项填“示例值”，顺序是 `example` → `default` → `examples` → schema。
  编辑 Body 时当前示例同步改写；切换“示例”标签先把编辑写回旧示例，再载入新
  示例，不会丢改动；导出时 `examples` 映射写回 `summary/description/value`，
  键用 `oas_key`（§2.11）。
- 导出示例键按 `oas_key` → 示例名 → `example-N` 回退；只有一个示例且没有
  OAS key 时用 `example` 简写。原版 `convertResponses` 在没有 key 时直接用
  `String(序号)`，没有“示例名”这一级；重建版保留名称回退，是为了让人手写的
  示例在文件里仍然可读，这是有意差异（§3.6）。

### 3.5 入参示例的可见性（本轮修复）

Hermes 的 `/v1/responses` 文档在 `requestBody.content.application/json` 下带
**14** 个 `examples` 映射项。导入本身是正确的：落盘后的 `body_examples` 为 14 项，
名称取 `summary`（§2.11 的 `handleOASExamples` @ 55,500），第一项同时成为 `body`。
用户仍反馈“没有解析入参示例”，复查界面后确认是两个**显示**问题：

- 编辑页的“示例”条原来是单行 `flex_row`，外层没有滚动或换行。14 个标签
  （每个约 150–380px）总宽超过正文区，窗口只能看到前 6 个，后面的示例没有
  入口。原版 `RequestExampleTabs`（`59065.5fd5e038.async.js` @ 6,103 / 6,276）
  是独立标签组件，间距 2px（@ 5,963），不会把标签裁掉。重建版改成
  `flex_row().flex_wrap()`，并在左侧显示“示例 1/14”；示例描述（Hermes 的
  `description` 是一整段 curl）移到标签下方，限定 2 行，避免挤占标签宽度。
- 文档页的“请求体”只渲染 `api.body`，没有渲染 `body_examples`，所以导入 14 组
  后文档里只看得到第一组。现在文档页的 JSON 请求体上方复用同一个示例条，
  点标签切换 `select_body_example`，JSON 随选中项更新；请求体为空但有示例时
  显示原版文案“内容为空”。
- 导入预览的接口行新增“N 组入参示例”，导入完成后落在有内容的标签页
  （有请求体 → Body，有请求头 → Headers，否则 Params），避免落在空的
  Params 页让人以为没解析。

这不是新的数据规则：示例数量、名称、OAS key、第一项成为 Body、发送取当前示例，
全部沿用 §2.11；本轮只补齐了标签的换行、文档页入口和导入后的落点。

### 3.6 已知差异与限制

- 原版 `schemaToBodyParameter` 只遍历顶层属性：嵌套 `object` 属性是一行
  `Object`，示例值放该行；重建版的模型支持 `children`，所以导入时把嵌套属性
  展开成子行（对象按字段名、数组按元素）。发送时两种表示都会序列化成同一个
  JSON 值，编辑体验不同。Swagger 2 的 `formData` 媒体类型这一轮已按原版
  `swagger2openapi`（`77396` 模块 203935 @ **9,134–9,393**）逐字核对并改写，
  §2.10 的三个分支都有字节地址；它不再是推断值。
- 原版响应有数据库 id；重建版的 `ResponseDefinition` 没有持久 id，逐状态 Mock
  用**状态码**作为 `apifoxResponseId` 的值（同一接口内状态码唯一）。语义一致，
  值不同。
- 原版用 `qs.stringify` 对查询参数做 URL 编码；重建版保留接口 URL 里已有的
  query 原文，新增的 `apifoxApiId` / `apifoxResponseId` 只拼数字，没有做百分号
  编码。端口默认值、path 模板、参数顺序已按 §2.6 对齐；编码这一处仍是差异。
- 原版文档页把 `default` 键排除在标签之外，导入到项目时又把它当作 200；
  重建版只走导入路径，所以带 `default` 的文档现在会出现第二条 200 响应
  （与 `handleResponses` 一致），这是原版两条路径叠加后的结果。
- 主程序没有业务函数；本文件中的 JS 函数地址是“文件 + 字节偏移 + 模块号”，
  不是原生虚拟地址。原生部分记录真正存在的 10 个函数（§1.1）；渲染进程的
  业务函数在 §1.2，主进程的端口与导出函数在 §1.3。
- 原版深色主题的 `-1/-2` 背景/边框值来自 `[data-theme=dark]`；重建版的深色
  令牌按同一组值写入，但未逐像素比对。
- `OAS 扩展` 现在有字段、导入和导出，但输入框是单行文本（原版 `2527` 的
  `oasExtensions` @ 16,420 是 JSON 编辑器区），长对象编辑体验不如原版；保存前
  只校验“是 JSON 对象”，不校验键名是否以 `x-` 开头。OAS key 的导入、回显、
  导出和 ⓘ 提示已经补齐（§2.8）。
- 删除示例原来立即生效，这一轮改成先弹确认，确认后才删除并保存；垃圾桶在只剩
  一个示例时也显示，可以把示例删到空，与原版 `$splice` 一致。原版复用
  `api.deleteResponse.confirm` 的“确定后点击右上角保存按钮生效”，重建版每步
  都会保存，因此文案改成“确定删除这组示例？删除后无法恢复。”，不要求再点保存。
- 旧版表单要求名称必填，新版没有；重建版在名称为空时自动用「示例 N」，不阻断
  保存。这是重建版的便利处理，不是原版规则。
- 请求体的“示例”标签可以切换和直接编辑，但没有原版卡片右上角的“修改示例/
  删除示例”弹框和“+ 添加示例”按钮：示例来自 OpenAPI 的 `examples` 映射，切换
  后直接改 JSON 即可，新增/删除请改导入文件。响应示例仍有完整的弹框、确认删除
  与 OAS key 校验（§2.7、§2.8）。
- 原版“示例”标签只展示只读 JSON（编辑走弹框）；重建版把选中的示例直接放进
  可编辑 Body 区，输入即写回该示例。这是为纯 Rust 单窗口工作流做的有意简化，
  数据仍按 `examples[0..n]` 保存并原样导出。

### 3.7 启动时的 stdio 保护（`src/main.rs`）

原版 `entry` @ **0x1000005A8** 的第一件事是调用 `sub_100000608` @
**0x100000608**：对 fd 0/1/2 依次 `fstat`，返回 `-1` 且 `errno == 9`
（`EBADF`）时把该流重开到 `/dev/null`，stdin 用 `r`、stdout/stderr 用 `w`。
macOS 从 Finder 启动、没有终端时正是这种“描述符已关闭”的状态。重建版在
`main()` 的第一行调用 `guard_closed_stdio()`，按同一规则逐个 `fstat`；`EBADF`
时直接调用原版的 `freopen("/dev/null", mode, stream)`：`mode` 的 `r` 取自
**0x1000007E3**，`w` 取自 **0x1000007E5**，`stream` 分别是 GOT 里的
`__stdinp` @ **0x100004000**、`__stdoutp` @ **0x100004010**、`__stderrp` @
**0x100004008**，对应 `freopen` 调用点 **0x100000694 / 0x1000006C8 /
0x1000006FC**。失败判断按原版的符号位测试：`tbnz w0,#0x1f` @
**0x100000638 / 0x100000648 / 0x100000658**，所以重建版用
`fstat(…) >= 0` 跳过，而不是 `== 0`。

早期版本用 `open("/dev/null") + dup2`，只修复描述符；原版用 `freopen` 同时
修复 `FILE *` 对象本身，与本轮在 **0x1000006E4–0x100000700** 读到的
`__stdinp`/`__stdoutp`/`__stderrp` 取法一致，所以改成逐字对应。正常从终端
启动时 `fstat` 成功，不进入任何 `freopen` 分支，行为与之前相同；三个描述符
都关闭时仍能启动（见 §4）。

为避免这条映射再次在重构中漂移，`stdio_repair_for(fd)` 单独返回
`(FILE *, mode)`：fd 0 → `"r"`，fd 1/2 → `"w"`，其他 fd → `None`，直接对应
**0x1000006F4** 与 **0x10000068C/0x1000006C0** 的 `adr`。两个测试锁住它：

- `launcher_tests::closed_stdio_modes_follow_the_original`（`cargo test --bin
  apifox-studio`）检查这四个返回值；
- `tests/launcher_stdio_live.rs` 在子进程 `pre_exec` 里 `close(0..=2)`，再跑
  `--screenshot`，断言退出码 0、PNG 头正确且大于 1 KB。它模拟的正是
  `entry` → `sub_100000608` 在 Finder 启动时遇到的“三个 fd 都关了”的状态，
  防止以后有人把 `freopen` 改回只修描述符、或让启动依赖 stdout。

### 3.8 发送时的前置 URL 拼接（`src/http.rs` / `src/app.rs`）

新增 `http::resolve_request_url(raw, env)`：先按环境解析 `{{变量}}`；当结果以
`{{`、`http://`、`https://`（以及 `ws://`/`wss://`）开头时原样返回；只有相对
路径才读取环境的 `baseUrl`（`Environment::base_url`，与 `baseUrl`/`prefixUrl`/
`serverUrl`/“前置URL”同义），去掉末尾 `/` 后与路径拼成
`{base}/{path}`。`prepare_with` 用它生成最终地址，因此调试发送、自动化测试、
请求详情和 WebSocket 握手共用同一条规则。原版是纯拼接（§2.12），重建版额外
去掉前缀末尾的 `/`、给缺省路径补上开头的 `/`，正常输入下结果相同，对“前缀
末尾多了斜杠”或“路径漏了斜杠”的手填数据更宽容。错误提示也补上了排查方向：
当前环境没有前置 URL，或接口只填了路径时，会提示先去环境里填写。

没有前置 URL 时仍返回原相对路径并由原有校验报错（`rejects_relative_urls`），
这样不会把拼错的地址悄悄发出去；原版同样由调用方在得不到前缀时保留路径。

### 3.9 变量开头的路径与前置 URL 提示（本轮）

- `resolve_request_url` 现在先看**存储的原始路径**是否以 `{{`、`http://`、
  `https://` 开头（原版 `getRequestBaseUrl` 在变量替换之前判断，字节
  **1,103**）。以 `{{` 开头的路径不再因为变量恰好解析成相对片段而被悄悄拼上
  前缀；变量解析成绝对地址时结果不变（`{{baseUrl}}/users` 仍得到
  `https://…/users`）。新增 `http::tests::a_variable_path_is_never_prefixed`。
- 新增 `model::base_url_warning`，按 §2.13 的 `tz` 返回原版提示文本；环境页和
  设置里的“前置 URL”字段在末尾有 `/`、或仍是占位域名
  （`api.your-api-server.com` / `api.example.com`）时，用警告色显示。拼接仍按
  §3.8 去掉前缀末尾的 `/`、给缺省路径补 `/`，所以这条提示是建议，不改变发送
  结果。新增 `model::tests::base_url_warning_follows_the_original_tz`。

### 3.10 检查更新与软件内下载（本轮）

- 新模块 `src/update.rs`：`check_latest` 请求
  `https://api.github.com/repos/nabaonan/api-studio/releases/latest`
  （`User-Agent: RustAPI-Studio/<version>`，20 秒超时），解析 `tag_name`、
  `body`、`html_url` 和 `assets`；`pick_asset` 先按平台词（macos/windows/linux）
  加扩展名（.dmg/.zip/.tar.gz）选包，找不到再退回同扩展名的第一个。
  403/429 与 404 分别给出“频率限制”和“还没有发布版本”的中文提示。
- 版本比较 `is_newer`：完整 semver（§2.14.1）——可选 `v`、1–3 段数字、
  `-prerelease`（数字标识符按数值、文本按字典序、数字 < 文本）、`+build` 忽略；
  `1.0.12 > 1.0.12-beta.1`，`1.0.12-beta.10 > 1.0.12-beta.2`，`1.0 == 1.0.0`。
  当前版本本身是预发布时 `api_url_for` 改请求 `/releases?per_page=1`（含预发布）
  并解析数组，对应原版的 `allowPrerelease`。当前版本来自 `build.rs`：
  发布工作流把 `RUSTAPI_VERSION=<tag 版本>` 传进三个平台的构建，本地构建回退到
  `Cargo.toml` 的 `1.0.12`。GitHub 上最新是 `v1.0.12`，所以本机构建检查后显示
  “最新版本”，不会误报。
- 关于页 `about_settings` 的版本行显示 `RustAPI Studio` + `v<version>` 徽标 +
  “检查更新”按钮；下方按状态展开：检查中、已是最新（含上次检查时间）、
  发现新版本（可滚动的更新说明 + 查看更新日志 + 去下载）、下载中（轨道 +
  百分比 + 已下载/总计 + 速度 + 取消）、已下载（路径 + 打开安装包 +
  打开所在文件夹）、失败（原因 + 重试）。文案沿用 §2.14 的原版中文。
- 下载在 `reqwest` 的阻塞线程里进行，按 64 KiB 读、写 `.part` 临时文件，
  收到字节数写进 `Arc` 计数器；UI 每 120 ms 取一次快照，所以进度条不阻塞绘制。
  收到的字节数与 Release 给出的 `size` 不一致时不改名，并报“下载不完整”。
  Release API 给了 `digest: "sha256:<hex>"` 时，收完后按 1 MiB 块重算 SHA-256，
  不匹配就删除 `.part` 并报“更新包校验失败”，对应 §2.14.1 的
  `DigestTransform`。下载目录是应用数据目录下的 `updates/`，可用
  `RUSTAPI_UPDATE_DOWNLOAD_DIR` 覆盖（测试用）。完成后只打开安装包，不自动
  替换正在运行的程序（见 §4 的限制）。
- 自动检查：普通启动 3 秒后检查一次，之后每 60 分钟一次（原版日志的
  `autoUpdateDuration: 1` + 每小时 `explicit:false`）；下载中/已下载时跳过，
  预览与 `--screenshot` 运行不检查。检查状态只在设置窗口打开时重绘页面
  （§3.11），避免在编辑区打字时被重建打断。`RUSTAPI_UPDATE_AUTOCHECK=0` 关闭自动检查，
  `=1` 保留原来的 350 ms 开发用检查。
- 开发/核对用的环境变量（不设置时完全不影响用户）：
  `RUSTAPI_UPDATE_PREVIEW=checking|uptodate|available|downloading|downloaded|error`
  直接摆出对应界面；`RUSTAPI_UPDATE_AUTOCHECK=1` 启动后真检查一次（`=0` 关闭）；
  `RUSTAPI_UPDATE_AUTODOWNLOAD=1` 检查到新版本后自动开始下载；
  `RUSTAPI_UPDATE_API` 可指向本地假 GitHub 接口；`RUSTAPI_SHOT_DELAY_MS`
  调整截图前的等待时间。
- 与原版的差异：原版用 electron-updater 下载完可以“安装并重启”；本重建版
  只把安装包下载好并提供打开/定位，不自动安装。原版校验 `latest-mac.yml` 的
  **sha512** 并下载 **.zip** 交给 Squirrel.Mac；本仓库的 Release 只公布
  **sha256** digest、只构建 **.dmg**，所以校验算法与包型随发布方式调整。
  原版进度只有百分比，这里额外显示已下载/总计与速度。更新源按任务要求改为
  GitHub，而不是 Apifox 自己的更新服务。

### 3.12 全局参数在接口里可见、可覆盖（本轮修复）

- 模型：`ApiDef.common_params: Vec<CommonParamOverride>`，每行只有
  `location / name / value? / enable?`；`set_common_override` 在两项都为空时
  删除该行，`clear_common_override` 让接口重新跟随项目。
- 合并：`http::effective_global_params` 先按 (location, name) 去重（第一个
  非空名字生效），再套接口覆盖；空名字、未知位置忽略。所有发送路径
  （`send_request`、`run_case`、`run_all_cases`、套件、`connect_ws`）都先算
  这一份，再附加。
- 界面：`inherited_globals` 取“会被发送、且没有被接口启用行遮住”的全局行；
  `global_kv_row` / `global_query_row` 渲染成带“全”徽标的行，勾选与值输入
  写接口覆盖，`Refresh` 图标清除覆盖；`global_params_hint` 显示数量与
  “管理”入口，`editor_tabs` 的计数用 `effective_row_count`。
- 请求体：全局 Body 参数只在 form 请求的 Body 页顶部列出；urlencoded 与
  multipart 请求体按键合并，接口已有同名字段时保留接口值。JSON/raw 请求体
  保持接口原文（原版 `HttpRequestBuilder.cjs` 的 FormData /
  XWwwFormUrlencoded 分支才使用合并结果，见 §2.13.2）。
- Cookie：`cookie_name_in_headers` 先看接口自己的 Cookie 头，同名全局 Cookie
  不再追加；Query：`url_has_query_key` 用
  `url::form_urlencoded::parse` 比较解码后的键，避免子串误判。

### 3.11 输入框连续输入被自动保存打断（本轮修复）

- 人反馈：在输入框里连续打字，输入几个字符后不再进入。原版主程序没有这条
  逻辑（§1.1），所以只能从重建版自身查。
- 复现方法（全部在 app/ 内，临时探针已删除）：把原版工作区复制一份，用
  `RUSTAPI_WORKSPACE` 指向它，在 App 内用 `ElementRef` 聚焦“请求头”第一行的
  值输入框，按 120–300 ms 间隔调用 `insert_text`，同时打印模型值和
  `ElementRef::node()`。
- 实测：键盘焦点丢失与 **`ctx.bump()` 重建** 同时发生。自动保存计时器每 5 秒
  在 `dirty` 时调用 `save()` 后 `bump()`；重建把正在编辑的输入节点换成新节点
  （探针里 NodeId 2909 → 3147），新节点没有继承键盘焦点。探针继续
  `insert_text` 时平台端 `editor.editing()` 已为空，字符不再进入；由于旧节点
  被移除而不是失焦，`on_blur` 也不会触发。把自动保存的 `bump()` 去掉后，同一
  探针连续 15 次输入全部落进模型，节点号保持不变。
- 其他会重建编辑器、可能打断输入的来源一并处理：
  - Mock 服务原来在启动 2 秒后的定时器里首次 `start_mock()`，成功时
    `bump()`；现在在首帧之前启动，之后每 2 秒只同步路由，不再重建。
  - 启动 3 秒后的自动检查更新原来无条件 `bump()`；现在只有设置窗口打开时
    才重建，因为只有“关于”页显示这个状态。120 ms 的进度轮询同理。
  - 示例弹框的 OAS key / OAS 扩展输入框原来每敲一个字符 `bump()`，
    重复 key 与 JSON 错误提示依赖这次重建；现在提示改为
    `dynamic` 内的响应式读取，输入本身不再重建。
- 结论：自动保存照常每 5 秒写盘，只是不再重绘页面；“已保存”时间等下次真实
  交互时刷新。这不是原版行为，而是重建版对 NSH 重建模型的处理（§4 记录）。

### 3.13 请求历史的请求快照与错误详情（本轮修复）

**问题**：历史行只保存了方法、地址、状态、耗时和一句 `error`。发送失败时详情页只剩地址；
准备阶段的失败（地址为空、地址格式、请求头非法）连实际参数都没有，无法判断当时发出去的是什么。

**原版证据**（`/Applications/Apifox.app/Contents/Resources/app.asar`，zh-CN locale，静态读取，未运行原版）：

- 一条历史同时保存请求和响应：`requestHistory.share.description` @ **105,752,833**
  （“保存请求结果到云端”）；`requestHistory.oversize` @ **105,753,304**
  （“本次请求与响应内容过大，不会自动保存至‘请求历史’中”）。
- 本地上限 500 条：`requestHistory.guideTips` @ **105,753,537**
  （“我的请求历史会保留在本地，同一产品端最近发起的 500 条单接口请求记录会自动保存”）。
- 记录在详情页查看：`requestHistory.selectTips` @ **105,753,468**。
- 原版错误面板按“错误类型 / 可能的原因 / 解决方案”分段：`team.runner.detect.errorType`
  @ **105,554,778**、`possibleCauses` @ **105,387,865**。重建版沿用同样的信息层次
  （分类、根因链、排查建议），文案是重建版自拟，不是原版逐字文本。
- “请求参数”标签在 `app.asar` @ **105,372,210**、**105,376,515**。

**实现**（`src/model.rs` / `src/http.rs` / `src/app.rs`）：

- `model::SentRequest` 增加 `params: Vec<SentParam>`（`name`、`value`、`location=path|query`）、
  `cookies`、`body_mode`、`env`、`base_url`；`HistoryEntry` 增加 `sent` 与
  `error_detail: RequestError{kind,message,detail,hint,phase,elapsed_ms}`，都带
  `#[serde(default)]`，旧存档缺字段仍能读。
- `http::SentRequest::from_prepared(api, env, globals, req)`：Path 值取 `api.params` 中
  `{name}` 占位符并按环境变量替换；Query 以最终 URL 的 query 为准，因此全局参数、
  API-Key query 和路径替换后的结果都在里面。`from_api` 在准备失败、还没有
  `PreparedRequest` 时给出“本来要发”的参数/请求头/请求体快照。
- `http::send_prepared_detailed` 返回结构化 `RequestError`；旧的 `send_prepared` 保留原签名
  （返回 `headline()`），现有调用和测试不受影响。准备阶段错误经
  `RequestError::classify` 按文案归类；网络错误由 `send_failure` 按
  `reqwest::Error::source()` 链的根因归类，`detail` 保存整条链（逐行、去重），
  `message` 取链尾根因。
- 分类：连接被拒绝、域名解析失败、TLS 握手失败、网络不可达、连接被重置、请求超时、
  重定向失败、请求体发送失败、响应解码失败、请求头不合法、地址格式错误、
  缺少请求地址、文件读取失败、文件上传准备失败、请求任务失败。
- UI：历史列表只显示方法、名称、状态、地址与耗时，**不显示错误摘要**（§6 按附件
  截图修正）；详情页固定头部（方法/名称/状态/耗时/时间/最终 URL/环境/接口地址），页签
  **请求参数 / 请求头 / 请求体 / 错误详情**。失败记录点开默认进“错误详情”，
  成功记录默认进“请求参数”；在其他页签上方保留错误卡片（进入错误详情时不重复）。
  旧记录没有 `sent`/`error_detail` 时，从保存的 `error` 文案派生分类与建议，
  并明确提示“重新发送一次后可见完整内容”。
- 调试页“请求”页签也增加参数表；发送失败时“响应体”页签显示同一错误详情。

**常量与限制**：

- 历史上限已按 §2.16 的 `MAX_LOCAL_HISTORY` 改为 **500 条**（本机全部本地历史，
  与原版一致）；超过 **2 MiB** 的响应（响应字节 + 请求快照 JSON）不写入，
  单接口发送时提示“本次请求与响应内容过大…”。
- 单次响应最多读 4 MiB、展示截断 1.5 MiB（原有）。
- 错误分类依据错误链文本匹配，不是原版枚举；提示文案为重建版自拟。
- 旧记录只能从一句话派生，无法恢复当时真实的请求参数；页面会说明这一点。

**测试**：

- `http::tests::a_detailed_failure_names_the_phase_and_the_cause`
- `http::tests::prepare_failures_are_classified_with_a_hint`
- `http::tests::a_refused_connection_is_named_with_a_hint`
- `http::tests::error_causes_reach_the_root_cause`
- `http::tests::sent_request_lists_path_and_query_parameters`
- `http::tests::a_failed_relative_address_still_lists_its_query`
- `model::tests::an_old_history_row_reads_without_the_new_request_snapshot`
- `model::tests::an_old_failed_row_still_gets_a_kind_and_a_hint`
- `model::tests::a_failed_history_row_keeps_parameters_and_the_error_chain`
- `model::tests::the_history_store_keeps_the_newest_500_rows`
- `model::tests::a_row_over_two_mebibytes_is_not_saved`
- `model::tests::the_request_snapshot_counts_towards_the_two_mebibyte_limit`
- `app::tests::the_seeded_failed_history_row_explains_itself`
- `app::tests::an_old_failed_row_falls_back_to_its_saved_message`
- `app::tests::a_history_record_opens_on_the_tab_the_original_selects`
- `model::tests::a_failure_carries_the_originals_error_code_when_one_matches`

**本轮补充**（§2.17）：成功记录有请求体时默认打开「请求体」，没有才打开
「请求参数」；失败记录的 `RequestError.code` 按模块 99488 的枚举只映射四类，
错误详情显示“错误码 …”，头部时间改为“运行于 …”。

### 3.14 响应摘要的计时/大小与 50 MiB 规则（本轮）

按 §2.19 落地：

- `src/http.rs` 新增 `RESPONSE_MAX_BYTES = 0x3200_000`（**52,428,800**，
  50 MiB）、`response_is_oversize(declared, read)`、以及三个纯函数：
  `format_response_size`（摘要条：`0` / `512 B` / `1.23 K` / `1.23 M`）、
  `format_response_time`（`""` / `123 ms` / `1.23 s`，严格 `>1000`）、
  `format_body_size`（查看器：`512B` / `1.23KB` / `1.23MB`）。
  四个单元测试把阈值、小数位和单位前的空格钉住。
- 读取响应不再 `take(4 MiB)`、也不再在 1.5 MB 处截断：先看
  `Content-Length`，声明值超过 50 MiB 就不读正文；没有声明值或未超限时最多读
  `50 MiB + 1` 字节，读出超过 50 MiB 同样判为超限。这样一份 3 MB 的 JSON
  会完整显示，一份 60 MB 的响应和原版一样不渲染正文。
- `ResponseData` 新增 `#[serde(default)] oversize: bool`：超限时正文留空、
  `size` 记声明值（没有就记实际读到的字节），调试页和请求历史都显示
  “返回响应超过 50MB 不显示”，仍然保留状态码、响应头、耗时与大小。
- `src/app.rs` 删掉本地 `bytes()`，摘要文字改为
  `response_meta_text()`（`耗时 123 ms · 大小 1.23 K`，耗时为 0 时只写
  “大小 …”）；请求历史列表行写 `方法 · 大小 1.23 K`，大小优先取记录里
  保存的响应快照（旧记录两处数值不一致时以详情页为准）。
- 更新器下载的 `human_size()` 保持原样：那是下载进度条，不是响应摘要，
  没有跟着改成响应单位。

### 3.15 通用设置 → 请求真正生效（本轮）

按 §2.20 落地：

- `src/model.rs` 的 `Workspace` 新增四个带 serde 默认值的字段：
  `request_timeout_ms`（默认 **0 = 不限制**，与运行器的空 `timeout` 对象一致）、
  `ssl_validate`（默认 **false**）、`follow_redirects`（默认 **true**）、
  `send_no_cache`（默认 **false**）。旧工作区缺少这些键时按原版默认补齐。
  接口自己的 `timeout_ms` 默认从 30,000 改为 **0**，表示“跟随通用设置”。
- `src/http.rs` 新增 `RequestSettings`（从 `Workspace` 读取）和
  `effective_timeout(api_ms, settings_ms)`：两边都设置时取较小值，`0`
  表示不限制（对应运行器的 `_.min([timeout.request, timeout.global])`）。
  `PreparedRequest::with_settings` 把超时、重定向、SSL、无缓存头带进请求。
- 客户端按（是否跟随重定向，是否校验 SSL）缓存：`client_with(follow, ssl)`
  用 `Policy::limited(10)` 或 `Policy::none()`，并用
  `danger_accept_invalid_certs(!ssl)`。更新检查仍用永远校验、永远跟随的
  `client()`。
- `send_prepared_detailed` 在 `timeout_ms == 0` 时不调用 `.timeout(...)`
  （真正的“不限制”），`send_no_cache` 时在请求头没有 `Cache-Control`
  的情况下补上 `Cache-Control: no-cache`。
- `src/app.rs` 的“设置 → 通用”把原来的只读摘要换成四个真实控件：
  超时输入框（占位 300000、只收数字、上限 123,758,884、1–5000 ms 显示
  “请求超时时间设置过短”）、SSL 证书验证、自动跟随重定向、发送无缓存头。
  改动即时写入工作区，随 5 秒自动保存落盘。调试页右上角的“N ms 超时”
  也改为显示与通用设置合并后的有效值（0 时显示“不限制超时”）。
- UI 的请求等待上限 `request_guard_ms`：有超时时仍是“超时 + 8 秒”，
  不限制时放宽到 10 分钟，避免任务丢失后永远显示“发送中”。
- 未设置超时（0）时如果 10 秒建连上限触发，失败文案改为
  “在 10 秒内没有建立连接（请求未设置超时时间）”，排查建议指向
  “设置 → 通用 → 请求超时时间”，不再显示“在 0 ms 内…”。
- 测试：`tests/request_settings_live.rs` 真起本地服务验证
  （1）默认跟随 302、（2）关掉后拿到 302 本身、（3）打开后只有
  `Cache-Control: no-cache`、（4）手写同名头优先、（5）250 ms 超时真的
  超时；`http.rs` 的单元测试钉住 `effective_timeout` 的三种组合和客户端缓存。


## 4. 验证

- 本轮（通用设置 → 请求）反编译复核：`core_target_open` 重开 SHA-256
  **4fe2b060…54faa**、**69,200** 字节的 Apifox 主程序，
  `native_functions_list` 仍是 **10** 个函数，`native_strings_find` 对
  `setting|name|message` **0 条**；`native_function_pseudocode` 逐个读完
  **10** 个地址，仍只有 `entry` @ **0x1000005A8** 与 `sub_100000608`
  @ **0x100000608** 有函数体（其余 7 个是 12 字节导入桩，
  `__mh_execute_header` 是头符号）。所以设置规则在渲染进程：按引用定位到
  `92801.9aa60961.async.js` 的模块 **856294/899473**（`GeneralOptions`
  @ **466,747**、`LocalCertificate.EnabledSSLValidate` @ **466,153**，
  运行器 `strictSSL` @ **1,480,677**、`timeout` @ **1,480,954**）、
  `9995.26ac0519.async.js` 的表单（初始值 @ **31,754**、提示 @ **32,022**、
  警告 @ **32,269**、`max:0x7606924` @ **32,456**）、
  `index.0bd97205c9f6a349.js` 模块 **496411**（`P="timeout"` @ **511,797**）
  以及 `dist/offline/main/runner.js` 的
  `_.min([timeout.request, timeout.global])` @ **1,986,580**、
  `implicitCacheControl` 默认 @ **1,987,428**、系统
  `Cache-Control: no-cache` @ **1,976,431/1,984,910**。
- `cargo test`：**199** 项库测试 + 各集成测试通过（含新增
  `request_settings_live` 的 4 项：跟随/不跟随 302、无缓存头开关、
  手写同名头优先、250 ms 超时）；`--screenshot` 用
  `RUSTAPI_PREVIEW=settingsgeneral` 生成 3014×1974 的
  `shots/settings-general.png`，OCR 确认“请求超时时间 / 300000 / 毫秒 /
  SSL 证书验证 / 自动跟随重定向 / 发送无缓存头”与两条提示文案都在页面上。
- 本轮（响应摘要的耗时/大小与 50 MB 上限）反编译复核：`core_target_open`
  重开 SHA-256 **4fe2b060…54faa** 的
  `/Applications/Apifox.app/Contents/MacOS/Apifox`（**69,200** 字节），
  `native_functions_list` 仍为 **10** 个函数；`native_function_pseudocode`
  逐个读完 **10** 个地址：`entry` @ **0x1000005A8**（`sub_100000608`
  @ 0x1000005BC，`IsRunAsNodeEnabled` 后读 `getenv("ELECTRON_RUN_AS_NODE")`，
  空指针或空串走 `ElectronMain` @ **0x10000071C**，否则
  `ElectronInitializeICUandStartNode` @ **0x100000704**）与
  `sub_100000608` @ **0x100000608**（fstat 0/1/2，负值且 errno 9 时
  `freopen("/dev/null", "r"/"w")`）有真实函数体，其余 7 个是 12 字节导入桩。
  `native_strings_find` 对
  `setting|message|name|port|status|mock|response|apifox` **0 条**，
  `native_strings_browse` 全文件仍只有 `ELECTRON_RUN_AS_NODE` @
  **0x1000007C4** 与 `/dev/null` @ **0x1000007D9**，原生层没有响应摘要逻辑。
- 顺引用到渲染进程：`56760.806e386f.async.js` 模块 **48791** @ **8,347**
  的摘要条（大小 @ **8,616**，`M` 分支 @ **8,693**，`K` 分支 @ **8,754**，
  耗时 @ **8,825**，`s` 分支 @ **8,870**，耗时/大小标签 @ **9,076 / 9,284**）；
  `33800.12b6aa79.async.js` 模块 **398340** @ **14,579** 的 `en` @ **25,843**
  （`512B/1.23KB/1.23MB`），50 MB 比较 @ **26,177**，常量模块 **558654**
  @ **30,936** 的 `v=0x3200000` @ **33,345**；文案
  `response.responseSizeThreshold` @ **22,874**。三者与 locale 的
  “返回响应超过 50MB 不显示”互相印证。测试报告用的第三种写法在
  `58688.b772290c.async.js` 模块 **433758** @ **6,827**（@ **16,115 / 16,245**），
  已记录但不在重建版使用。
- 本轮改动后 `cargo fmt`、`cargo build` 通过；`cargo test --lib` **195** 项
  全过（新增 `http::tests::response_bar_sizes_match_the_original`、
  `response_bar_times_match_the_original`、`body_size_uses_the_viewer_units`、
  `responses_over_50_mib_are_refused`）。
- 未做：没有真的发一个 50 MB 响应（会拖慢测试），上限靠
  `response_is_oversize` 的纯函数测试与 `Content-Length` 分支覆盖。

- 本轮（请求历史详情页）反编译复核：`core_target_open` 重开 SHA-256
  **4fe2b060…54faa** 的 `/Applications/Apifox.app/Contents/MacOS/Apifox`
  （69,200 字节），`native_functions_list` 仍为 **10** 个函数；
  `native_function_pseudocode` 逐个读完 10 个地址（`entry` @ **0x1000005A8**、
  `sub_100000608` @ **0x100000608** 有真实函数体，其余 7 个是 12 字节导入桩），
  `native_strings_find` 对 `apifox|setting|message` **0 条**，原生层没有历史
  逻辑。顺引用到详情页模块 **41314** @ asar **14,265,367** 与错误枚举模块
  **99488** @ **102,362,839**，并用原始字节复核了 §2.17 的地址（Params
  **14,268,010**、Body **14,269,912**、`runningAt` **14,278,605**、
  `fixedSize` **14,279,009**、响应区 **14,281,109**、错误码
  **102,362,907–102,363,470**）。
- 改动后 `cargo fmt`、`cargo build` 通过；`cargo test` **190** 项库测试 +
  7 个集成测试二进制全过（新增
  `app::tests::a_history_record_opens_on_the_tab_the_original_selects` 与
  `model::tests::a_failure_carries_the_originals_error_code_when_one_matches`）。
- 截图核对（macOS Vision OCR）：`RUSTAPI_PREVIEW=history RUSTAPI_HISTORY_INDEX=0`
  显示“运行于 12-11 22:06:41”和“发送请求 错误码 ECONNREFUSED”；索引 4
  （POST 创建用户）默认落在“请求体”，索引 1（GET 获取用户列表）默认落在
  “请求参数”并列出 3 个 Query 参数。
- `rebuild_check`：build passed，app-screenshot passed（2782×1694，约 68% 相似），
  mechanics passed（132 个值，132 有来源，1 个估算）。

- 本轮（请求历史上限）反编译复核：`core_target_open` 重开 SHA-256
  **4fe2b060…54faa** 的 `/Applications/Apifox.app/Contents/MacOS/Apifox`（69,200
  字节），`native_functions_list` 仍为 **10** 个函数；用
  `native_function_pseudocode` 逐个读完 10 个地址（`entry` @ **0x1000005A8**、
  `sub_100000608` @ **0x100000608** 有真实函数体，其余 7 个是 12 字节导入桩，
  `__mh_execute_header` 是头部符号），`native_strings_find` 对
  `response|status|mock|setting|message|port|http|history|example` **0 条**，
  `native_strings_browse` 全文件仍只有 `ELECTRON_RUN_AS_NODE` @
  **0x1000007C4** 与 `/dev/null` @ **0x1000007D9**，所以历史规则不在原生层。
- 顺引用到渲染进程本地历史 store：`dist/renderer/49490.15d6add6.async.js`
  模块 **382812**，`createLocalRequestHistory` @ asar **52,008,297**、
  `responseSize||0` @ **52,008,350**、`slice(499)` @ **52,008,479**；
  从 asar 原字节 `dd` 出 900 字节（`/tmp/apifox-history-store-snippet.txt`，
  SHA-256 `2c95e756…29d4`）后用 `core_text_read` 复核，得到 §2.16 的两个值：
  **500 条**与 **2,097,152 字节**。
- 本轮改动后 `cargo fmt`、`cargo build` 通过；`cargo test --lib` **188 项**
  全过（含新增 3 项历史门槛测试）。
- 本轮更新器反编译：`core_target_open` 重开 SHA-256 **4fe2b060…54faa** 的
  `/Applications/Apifox.app/Contents/MacOS/Apifox`；`native_functions_list`
  仍为 **10** 个函数，`native_strings_find` 对 `update`、`version`、`release`、
  `download`、`github` 全部 **0** 条，`native_function_pseudocode` 对 10 个地址
  逐个返回（`entry` @ **0x1000005A8**、`sub_100000608` @ **0x100000608** 有真实
  函数体，其余 7 个是 12 字节导入桩）。Deep mode 已开但本机没装 Ghidra，
  伪代码由内置 lifter 给出；这两个函数只有几十条指令，结论已与
  `native_function_instructions_list` 对照。更新器实际在
  `dist/main/vendors.js` 与 `dist/main/main.jsc`，地址与值见 §2.14.1。
  更新器代码的 `native_bytes_find` 证据：`async isUpdateAvailable` @
  **19,409,574**、进度公式 @ **19,439,771 / 19,440,330**、校验和错误 @
  **19,460,547**、`getChannelFilename` @ **19,449,531** 等；主程序 IPC
  `Update.DownloadUpdate` @ **379,407**、`autoUpdateDuration` @ **371,661**。
  原版日志（`.../Apifox/logs/all.log`）显示 `autoUpdateDuration: 1`、
  `explicit: false`，21:07:47 与 22:07:47 各自动检查一次。
- 本轮改动验证：`cargo build` 通过；`cargo test` **154** 项库测试 + **1** 项
  bin 测试 + **5** 项集成测试全部通过。新增更新器测试：
  `semver_prerelease_precedence_matches_the_original`（1.0.12 > 1.0.12-beta.1、
  beta.10 > beta.2、rc > beta、build 忽略）、
  `a_prerelease_build_accepts_the_release_list_answer`（数组返回 + 预发布端点）、
  `sha256_file_matches_the_published_vector`（`abc` 的已知 SHA-256）、
  `download_accepts_the_published_digest` 与
  `download_rejects_a_digest_mismatch_and_keeps_no_file`（本地 HTTP 服务实测
  下载后校验、不匹配时不留文件）。原有 update 测试（解析/选包、错误对象、
  流式进度、取消）继续通过。
- 真实 GitHub 检查：`RUSTAPI_PREVIEW=settingsabout RUSTAPI_UPDATE_AUTOCHECK=1`
  运行后截图，OCR 读到“RustAPI Studio v1.0.12”“检查更新”
  “您现在使用的版本为最新版本（1.0.12），无需更新”“上次检查 21:05”，
  说明 semver 比较、Release 解析和关于页状态仍正常。
- 自动检查默认行为：普通窗口启动 3 秒后检查、之后每 3600 秒一次；预览
  （`RUSTAPI_PREVIEW`）与 `--screenshot` 跳过，避免截图和测试访问网络。
- `mechanics.json`：**92** 条，全部有来源、**0** 条 estimated；本轮新增
  digest 校验、原版更新清单/包型/间隔/IPC、原生层无更新器 5 条，改正版本
  比较与检查时机 2 条。
- 截图核对：用保存了 Hermes 14 组示例的工作区**副本**运行 `--screenshot`，
  OCR 确认编辑页和文档页都出现“示例 1/14”以及全部 14 个标签（换行成 3 行），
  导入预览的接口行显示“14 组入参示例”。副本与截图含用户接口数据，核对后已删除。
- 原生主程序复核：`core_target_open` 重开同一 SHA-256 的
  `/Applications/Apifox.app/Contents/MacOS/Apifox`；`native_functions_list` 仍是
  10 个函数，`native_strings_find` 对 `apifox|http|port|mock|status|setting|message|response|example|project|environment`
  全部 0 条，`native_function_pseudocode` 对 10 个地址逐个返回（entry 与
  sub_100000608 的具体分支见 §1.1）。结论与旧记录一致：业务数值在 `app.asar`
  的 bundle 里。
- `cargo build`：通过（本轮把 `src/main.rs` 的 `guard_closed_stdio` 改为原版的
  `freopen` 调用，见 §3.7）。
- stdio 保护实测：`sh -c 'exec 0<&- 1>&- 2>&-; ./target/debug/apifox-studio
  --screenshot /tmp/stdio-guard.png'` 退出码 0，PNG 正常生成（**518,691** 字节），
  说明三个描述符关闭时 `freopen` 确实把 `__stdinp/__stdoutp/__stderrp` 重开到了
  `/dev/null`，启动不会因写入而失败。改前用 `open+dup2` 也能启动（485,487
  字节），改后行为不变、调用与原版逐条一致。
- `cargo test`：**133** 项库测试 + 3 项集成测试通过。本轮新增/更新：
  `openapi_request_body_keeps_every_named_example`（§2.11：给定文档的三组请求体
  示例按 summary 命名、映射键成为 OAS key、第一组成 body，参数 `examples` 的
  第一项进示例值列，200/400 的响应示例各自保留）、
  `request_body_examples_with_the_same_value_keep_both_tabs`（同值不同键仍是两个
  标签）、`request_body_examples_are_written_to_the_media_examples_map`（导出写回
  `examples` 映射并往返导入）、`switching_request_body_examples_keeps_each_edit`
  与 `switching_examples_without_any_is_a_no_op`（切标签先保存旧示例、再载入新示例，
  越界选择收敛到最后一组）。原有测试：
  `openapi_multipart_binary_becomes_a_file_form_row`（§2.10：给定文档导入为
  form-data，`file` 行类型为 file、说明与必填正确）、
  `openapi_multipart_mixes_text_and_file_rows`（文本/文件/对象混合、`examples[0]`
  优先于 `example`、`multipart/form-data; boundary=…` 也识别）、
  `openapi_urlencoded_body_becomes_form_rows`（urlencoded 走表单行，`format: binary`
  不变成 file）、`swagger2_formdata_file_parameter_becomes_a_file_row`（Swagger 2
  `in: formData` + `type: file` + `consumes: multipart/form-data`）、
  `swagger2_formdata_without_consumes_and_without_file_is_urlencoded`（无
  `consumes`、无文件 → urlencoded，对应转换器默认分支）、
  `swagger2_formdata_without_consumes_but_with_file_is_multipart`（无 `consumes`
  但有文件 → multipart，对应转换器的例外分支）、
  `swagger2_formdata_with_non_multipart_consumes_stays_urlencoded`（`consumes`
  只有 JSON 时仍 urlencoded，文件按文本行处理），以及
  `tests/multipart_upload_live.rs`：真正起一个本地 HTTP 服务，把选中文件的字节
  作为 `file` part 发出去并检查服务端收到的 multipart 正文与文件名。
  `apifox_additional_responses_are_imported_not_mistaken_for_200`（§2.3 的
  `x-apifox-additional-responses` 按键跳过、数组项按 `statusCode` 导入，200/202/423
  三条响应顺序正确）、`status_tone_keeps_five_hundred_and_up_red`（§2.1 的
  `>= 500` 无上限）、`openapi_default_and_range_status_keys_become_200` 与
  `default_and_range_status_keys_become_200_responses`（§2.3 的非数字键 → 200）、
  `a_relative_path_uses_the_id_mode_address` 改为 `/m2/m/7`，并新增
  `the_id_mode_address_is_served_by_interface_id` 真正启动 Mock 服务请求
  `/m2/m/7`。原有的 4 空格保存/自动生成、OAS key 唯一性、逐状态 Mock 测试继续通过。
- 本轮重新反编译并复核了 §1.1.1 的 10 个原生函数和 6 组 bundle 字节地址；据此把
  `serves_mock_responses_by_path_and_id` 与 `workspace_links_return_generated_json`
  改为请求原版的 `/m2/...` 地址，删除了 `mock_url_by_id` 和 Mock 服务的 `/mock/`
  路由（原版没有这两个前缀）。`mock_mechanics_live` 仍按 `/m2/` 与
  `?apifoxResponseId=423` 实测通过。
- 三张预览截图重新生成：`shots/final-edit-2.png`（42px 状态/示例卡片）、
  `shots/final-modal3.png`（720px 弹框）、`shots/response-docs-2.png`；
  OCR 读到的弹框标题、字段、说明位置与 §2.7 一致。
- 截图实测（2× 像素）：`final-modal3.png` 里白色弹框从 x=722 到 2157，
  宽 1436px ≈ **718 CSS**（720 减去边框/圆角），与 `size:"720"` 一致；
  `final-edit-2.png` 里白色状态卡片从 y=416 开始、面板从 y≈500 开始，
  84px = **42 CSS**，与 `--ui-tabs-card-height` 一致。
- `tests/mock_mechanics_live.rs`：真正启动 `MockServer`，用 §2.6 生成的地址
  发请求，观察到默认地址返回 200、`?verbose=true&apifoxResponseId=423` 返回
  423 且带 `Retry-After: 1`；这是运行时测量，不只是源码字面值。
- `rebuild_check`（本轮）：构建、截图通过；`mechanics.json` **66** 条全部有来源、
  **0** 条 estimated（Swagger 2 这条本轮按转换器字节补上）。仍标记“行为未逐项
  测量”：源码字面值或自测不能证明构建逐项采用，运行时的
  `mock_mechanics_live` 已覆盖 Mock 这一组，其余行为尚未逐项测量。
- 本轮截图：`shots/bodyexamples.png`（3014×1974，2×，`RUSTAPI_PREVIEW=bodyexamples`）
  在同一请求体面板里 OCR 到“请求体 / 示例 / 重命名文件 / 重命名文件夹 /
  禁止重命名 SKILL.md / 第一组 JSON”；`shots/round-mechanics.png` 仍是默认文档页
  的回归截图。换新构建后仍能启动、绘制并写出文件，截图模式可用。
- 本轮修复前置 URL 拼接（§2.12 / §3.8）。新增 6 项库测试：
  `relative_path_gets_the_environment_prefix`（`https://api.test/` + `/users/{id}`
  → `https://api.test/users/42`，末尾斜杠不重复）、
  `relative_path_without_a_leading_slash_still_joins`（`/v1` + `posts?limit=5`）、
  `absolute_address_is_not_prefixed`（绝对地址不被环境改写）、
  `unresolved_variable_path_is_not_prefixed`（`{{missing}}/users` 保持原样并报错）、
  `prefix_can_itself_reference_a_variable`（`baseUrl={{origin}}/v1` 解析成
  `https://api.test/v1/users`）、`base_url_variable_still_resolves`
  （`{{baseUrl}}/users` 仍走变量路径）。另加 `tests/prefix_live.rs`：真正起本地
  TCP 服务，接口只存 `/users/7?expand=posts`、环境前置为
  `http://127.0.0.1:{port}/api/`，断言请求行是 `/api/users/7?expand=posts`，
  即修复后的地址确实上了线，而不只是内存里的字符串。
- `cargo test`：**139** 项库测试 + **4** 项集成测试全部通过。
- 本轮 `--screenshot shots/prefix-fix.png`：退出 0，写出 **529,571** 字节、
  3014×1974 的 PNG；OCR 仍能读到默认页的接口树、文档页和“开发环境”等元素，
  说明这次改动没有破坏首屏绘制。
- 本轮（再次按地址反编译后）复核：`core_target_open` 重开
  `/Applications/Apifox.app/Contents/MacOS/Apifox`（SHA-256 `4fe2b060…54faa`，
  69,200 字节），`native_functions_list` 10 个函数，`native_function_pseudocode`
  对 10 个地址逐个等齐；`native_strings_find` 只有 `ELECTRON_RUN_AS_NODE`
  与 `/dev/null` 两条字符串，`apifox|mock|setting|response|port` 全 0 条。
  指令级地址与模式字节见 §1.1.3。结论仍是：原生主程序没有接口、设置或消息
  逻辑，业务规则在 `app.asar` 的 bundle 里，不能伪造原生函数地址。
- 构建改动：把 `sub_100000608` 的 fd→(stream, mode) 映射抽成
  `src/main.rs::stdio_repair_for(fd)`（fd 0 = `__stdinp`+`r`，fd 1 =
  `__stdoutp`+`w`，fd 2 = `__stderrp`+`w`），`guard_closed_stdio()` 仍按
  0→1→2 探测、只处理 `EBADF` 并 `freopen("/dev/null", …)`；调用序列与原版
  **0x100000634/644/654 → 0x100000670/6A4/6D8 → 0x100000694/6C8/6FC** 一致。
- 新增测试：`launcher_tests::closed_stdio_modes_follow_the_original`（bin 单测）
  验证四个 fd 的映射；`tests/launcher_stdio_live.rs` 真的在 `pre_exec` 里
  `close(0..=2)` 后启动本程序的 `--screenshot`，断言退出码 0、PNG 头正确且
  大于 1 KB（实测 5.64 秒）。关掉三个 fd 的手工运行仍退出 0 并写出
  **529,417** 字节的 PNG。
- `cargo build`：通过。`cargo test`：**139** 项库测试 + **1** 项 bin 测试 +
  **5** 项集成测试全部通过（新增的 `launcher_stdio_live` 在内）。
- 本轮 `rebuild_check`：构建通过，3014×1974 截图通过（与
  `reference/picture-3.jpg` 约 68% 相似）；`mechanics.json` **70** 条全部有来源、
  **0** 条 estimated，但行为逐项测量仍标记为未完成（工具限制）。
- 本轮按任务要求重新反编译主程序：`core_target_open` 重开同一 SHA-256 的
  `/Applications/Apifox.app/Contents/MacOS/Apifox`；`native_functions_list`
  仍是 10 个函数；`native_strings_find` 对 `apifox|setting|message|environment|baseUrl|http`
  全部 0 条；`native_function_pseudocode` 对 10 个地址逐个等齐（`entry`
  0x1000005A8 与 `sub_100000608` 0x100000608 是仅有的两个真实函数体，其余 7 个
  导入桩 + `__mh_execute_header`）。原生层没有“前置 URL”实现，按引用跟进
  `app.asar` 才拿到 §2.12/§2.13。
- 本轮重新从 ASAR 取出原始 bundle 复核字节：`18375.66daf0bc.async.js`
  （2,280 字节）里 `let l=` @ **996**、`if(!l||u` @ **1,103**、`baseUrls:c` @
  **1,198**、`return c[e]` @ **1,223**、末尾三目 @ **1,249–1,344**；
  `3498.js`（22,588 字节）里 `i=` @ **16,126**；`11113.d597642f.async.js` 里
  `function tz(` @ **46,883**、`endsWith("/")` @ **46,907**、占位域正则 @
  **46,954**；locale 的 `endWidthSlash` @ **178,442**、`baseUrl` @ **178,565**。
- 构建改动：`resolve_request_url` 增加原版“先看原始路径”的判断（`{{` 开头的
  路径不再被变量解析后的相对片段带去前缀），`model::base_url_warning` 按 `tz`
  在环境页和设置里显示原版提示文本；两处都有单元测试，见 §3.9。
- `cargo build`：通过。`cargo test`：**141** 项库测试 + **1** 项 bin 测试 +
  **5** 项集成测试全部通过（含新增的 `a_variable_path_is_never_prefixed` 与
  `base_url_warning_follows_the_original_tz`）。
- 本轮 `rebuild_check`：构建通过，3014×1974 截图通过（与
  `reference/picture-3.jpg` 约 68% 相似）；`mechanics.json` 现有 **72** 条、
  **72** 条有来源、**0** 条 estimated；行为逐项测量仍标为未完成（工具限制）。

- 本轮检查更新（§2.14/§3.10）：`native_bytes_find` 在从 ASAR 取出的
  locale/组件片段里逐字节命中 `app.setting.menu.about.version.checkingForUpdate`
  @0x1aa4、`minWidth:124` 六处（0x2641/0x2744/0x287f/0x2b16/0x2c58/0x2da3）、
  `checkingForUpdate` @0x2788、`AVAILABLE FOR DOWNLOAD` @0x27aa、
  `您现在使用的版本为最新版本（{appVersion}），无需更新` @0x10fc、
  `updater.updateCancelled` @0x1147。原件片段只临时解出到 `/tmp`，没有拷进 app/。
- `cargo build`：通过。`cargo test`：**149** 项库测试 + **1** 项 bin 测试 +
  **5** 项集成测试全部通过（新增 update 模块 8 项：解析/选包、错误对象、版本比较、
  状态映射、Markdown 摘要、文件名、真实流式下载进度、取消）。
- 真 GitHub 检查：`RUSTAPI_UPDATE_AUTOCHECK=1` + About 预览运行截图，OCR 到
  “您现在使用的版本为最新版本（1.0.12），无需更新”“上次检查 20:45”，说明
  网络请求、JSON 解析和版本比较都走通。
- 软件内下载：用本地假 GitHub 接口（`RUSTAPI_UPDATE_API`）返回 v9.9.9 和
  8 MiB 资源，`RUSTAPI_UPDATE_AUTODOWNLOAD=1` 运行截图：
  - 下载中：OCR 到“正在下载 …（16%）”“1.31 MB / 8.00 MB · 417.4 KB/s”“取消”，
    目录里只有 `.part` 文件；
  - 下载完成：8,388,608 字节文件按资源名落盘，界面显示“新版本已下载完成”、
    路径、“打开安装包 / 打开所在文件夹 / 查看更新日志”。
- 版本注入：`RUSTAPI_VERSION=9.9.9` 重新构建后，关于页 OCR 到
  “RustAPI Studio v9.9.9”，去掉该变量重建又回到 v1.0.12，说明发布流水线
  能把 tag 版本带进二进制。
- 本轮 `rebuild_check`：构建通过，3014×1974 截图通过（与
  `reference/picture-3.jpg` 约 68% 相似）；`mechanics.json` 现有 **86** 条、
  **86** 条有来源、**0** 条 estimated；行为逐项测量仍标为未完成（工具限制）。
- 未完成/限制：下载完成后不自动安装（§3.10）；GitHub 匿名检查有 60 次/小时的
  频率限制，界面会提示稍后再试；私有仓库需要额外鉴权，当前公开仓库可用；
  Windows/Linux 的下载与“打开/定位”命令只有 cfg 分支，未在真机验证。

- 本轮全局参数修复的证据与验证：
  - 按 ASAR 头解析 `app.asar`，把 `merge-common-parameters.cjs`
    （文件起点 **318,062,111**）、`HttpRequestBuilder.cjs`
    （**319,482,121**）和 API 编辑页 `15460.5fb9c7d4.async.js`
    （**13,367,852**）的模块/字节地址写入 §2.13.1；每条规则都有文件内字节与
    ASAR 字节两个位置，避免再把不同解包版本的偏移混用。
  - `cargo test`：165 项库测试（含 26 项 `http::tests`）与 7 项集成测试通过；
    `tests/global_header_live.rs` 新增 `interface_overrides_and_global_cookies_reach_the_wire`，
    在真实 TCP 连接上检查 `X-Token` 的接口覆盖值、被接口重新启用的
    `X-Optional`、全局 Cookie 与全局 Query 都出现在请求行/请求头里。
  - 截图/OCR 验证（本模型无图片输入，只能 OCR）：用一份含
    Header/Cookie/Query/Body 全局参数的工作区副本
    （`shots/ws-globals.json`，`RUSTAPI_WORKSPACE` 指过去），分别以
    `RUSTAPI_PREVIEW=globals` / `globalscookies` / `globalsparams` 截图；
    OCR 到“全局参数 · 2 项”“platform-token 全局 {{apikey}}”
    “X-Client 全局 RustAPI-Studio”“session 全局 abc123”以及“管理”，
    说明继承行、徽标、改值入口和计数都已在界面上。
  - `mechanics.json` 新增 10 条全局参数规则（共 **103** 条，全部有来源、
    0 条 estimated）。限制：只做了项目级全局参数，没有复刻原版的
    “环境参数”第二套集合；全局 Body 只在 urlencoded 与 multipart 请求体里按键合并；
    原版图片仍只能 OCR，无法做像素级比对。

## 4. 调试页「响应」区分隔条（2026-12-21 修复，实现记录）

原版调试页在请求编辑区与响应区之间有一条可拖动的水平分隔条；参考图
`attachments/picture-98.png` 里拖动时原版显示「响应区高度 306 px」的读数。
重建版此前有两个问题，已用真实鼠标事件复现：

- 面板高度在渲染时用 `px(height)` 读一次，signal 变化不会重算样式，所以
  必须靠 `ctx.bump()` 整页重建才能看到新高度；
- `on_drag_move` 每次移动都 `bump()`，整棵子树（包括 `ResizeHandle`）被重建，
  拖拽 responder 在第一次移动后就丢了。用 1440×900 pt 的屏幕从分隔条向上
  拖 163 pt，读数只从 300 变成 **307 px**（约一帧 7 px），松手后读数仍在，
  说明 `drag_end` 也没有收到。

修复（`app/src/app.rs`）：

| 规则 | 值 | 来源 |
| --- | --- | --- |
| 高度样式 | 在 `move \|\| px(response_height_clamped(ctx))` 闭包里读 signal，只重算这一条样式 | `response_panel` |
| 拖动中的重建 | 不再 `bump()`；拖拽句柄保持挂载，整段位移都收到 | `response_resizer` / `on_drag_move` |
| 最小高度 | **338 px**（原版上下布局 `rowMinSize`） | `RESPONSE_MIN_H`；§2.15，37730 module 853241 @ 2,821 / 6,501 |
| 初始/复位高度 | 分隔区高度的 **50%**，且不低于 338 px | `response_default_height`；§2.15，37730 @ 2,706（`initLastPaneSizePercentage: .5`） |
| 为地址栏和请求编辑器预留 | **190 px**（900 pt 窗口最高 710 px） | `RESPONSE_CHROME_H`（重建版自身值） |
| 抓握条 | 调试页点样式：**4 px 本体 + 三点手柄**（每点 2 px），本体静止主题线色、悬停/拖动主色 | `response_resizer` / `grip_dot`；§2.15，CSS 20,544 / 20,662 / 19,874、79267 调用点未关点样式 |
| 双击恢复默认 | 位移 < **3 px** 且两次点击间隔 < **350 ms** | `on_drag_end` |

本轮在渲染 bundle 里定位到了原来的分隔条组件（§2.15）：上下布局的
`rowMinSize` 是 **338 px**、初始比例 **50%**、折叠尺寸 **40 px**、阈值
**.35/.5**。上一轮把命中带写成 **11 px**（1 px 线 + 5 px 两侧），那是
`showResizerDot=false` 的值；调试页调用点（79267）没有覆盖该属性，默认
`true`，实际命中带是 **6 px**（1 px padding + 4 px 本体 + 1 px padding）
并显示三点图标。`RESPONSE_CHROME_H = 190` 仍是重建版自己为地址栏和请求
编辑器留的高度，不是原版数值。

### 4.1 40 px 折叠与点样式（2026-12-22，按 §2.15 落地）

上一轮只做了 338 px 下限和 50% 初值，原版的 **40 px 折叠**、**118.3 px
折叠阈值**和**三点手柄**没有实现。本轮按地址重读了原生程序（仍只有
`entry` 与 `sub_100000608` 有函数体）和渲染 bundle，补上：

| 规则 | 值 | 来源 |
| --- | --- | --- |
| 折叠尺寸 | **40 px** | `RESPONSE_COLLAPSED_H`；37730 @ 2,821 `collapseSize:40` |
| 折叠阈值 | `threshold[0] .35 × rowMinSize 338` = **118.3 px** | `RESPONSE_COLLAPSE_AT`；48579 @ 5,646 `s=b*z[0],a=b*z[1]`、@ 6,148 `h>=a` |
| 折叠判定 | 指针在 338 px 下限外再走 **≥ 118.3 px** → 40 px | `response_height_for`；48579 @ 5,845 边界跟指针 |
| 折叠后展开 | 反向拖 **≥ 118.3 px** → 338 px；点占位条 → **50%** | 48579 @ 5,948；37730 @ 3,743 `expand(size × .5)` |
| 折叠条 | **40 px** 高，内容「响应 · 点击展开」 | `response_collapsed_strip`；37730 @ 3,706 |
| 折叠持久化 | 折叠是视图状态，保存 **338 px** | `response_saved_height`；37730 @ 1,654 只存 `lastTabPaneSize` |
| 手柄 | **4 px 本体 + 三点**；静止线色，悬停/拖动主色 / `#d9d9d9` | `response_resizer` / `grip_dot`；79267 @ 28,981（点样式默认开）、CSS 20,544 / 20,662 / 19,874 |
| 命中带 | `ResizeHandle` 固定 **9 px**，原版点样式 **6 px**、关点样式 **11 px** | 差异保留（§2.15） |

单元测试：`the_response_divider_stops_at_its_limits`（长距离下拖变成 40）、
`the_response_folds_only_once_the_pointer_passes_the_original_threshold`
（100 px 不折、130 px 折、折叠后 50 px 不展、130 px 展开）、
`the_response_panel_opens_at_half_the_split_area`（保存的 40 读回折叠、
折叠保存 338）。`cargo test --lib` 通过 173 项；截图预览
`RUSTAPI_PREVIEW=responsecollapsed` 实际渲染出 40 px 的占位条，
`responseresize` 渲染出 4 px 主色本体与三个白点。

上一轮 `mechanics.json` 的 3 条 estimated 分隔条记录已替换为有来源的 338 /
50% 数值；本轮再修正命中带并新增折叠触发距离、折叠条、调试页配置等条目。

## 5. 地址栏只显示接口路径（2026-12-24，按附件截图修正）

附件 `attachments/picture-99.png`（调试）与 `attachments/picture-100.png`（编辑）
是重建版的真实截图，OCR 读数：

| 页面 | 修改前地址栏 | 依据 |
| --- | --- | --- |
| 调试 | 前缀芯片 `http://192.168.5.9/agentic`，输入框 `http://127.0.0.1:8647/api/hermes/skills` | picture-99，地址栏 y≈0.850 |
| 编辑 | 输入框 `http://127.0.0.1:8647/api/hermes/skills`，无前缀芯片 | picture-100，地址栏 y≈0.783 |

要求：调试时输入框不应再显示 `127.0.0.1` 前缀，而应直接显示接口地址
`/api/hermes/skills`；编辑模式也不要显示环境的前缀信息。

规则（`app/src/app.rs`）：

| 规则 | 值 | 来源 |
| --- | --- | --- |
| 显示的地址 | 绝对地址只显示 scheme/host 之后的路径，含 `?query` 与 `#fragment` | `address_path` / `split_absolute_address` |
| 调试页环境芯片 | 保留，仍显示当前环境的前置 URL（照片里是 `http://192.168.5.9/agentic`） | `address_bar` 的 `prefix_display` |
| 编辑页 | 没有环境芯片，只有 `/api/hermes/skills` | `address_bar` 的 `else` 分支 |
| 文档页路径行 | 与地址栏一致，只显示路径 | `render_api_docs` 的 `path_display` |
| 改路径后的存储 | 保留导入时的协议 + 主机，只替换路径（`http://127.0.0.1:8647/api/hermes/skills/other`） | `store_address_path` |
| 粘贴完整地址 | 以粘贴的绝对地址为准 | `store_address_path` 的首个分支 |
| `{{变量}}` 地址 | 原样保存，交给变量解析 | 同上 |
| 发送目标 | 不变：绝对地址仍直接请求它自己的主机；环境前缀只用于相对路径 | `http.rs::resolve_request_url`（§2.12） |

这是重建版自己的显示适配：原版把接口只存成路径（§2.12），而重建版在导入的
OpenAPI server 与当前环境不同的时候会保留完整地址（
`import_keeps_its_own_server_when_the_environment_is_elsewhere`）。因此地址栏
把这段完整地址折回路径显示，编辑时再把原主机接回去。

验证：

- `cargo test --lib`：172 项通过，其中新增 5 项地址栏测试；
- `editing_the_shown_path_keeps_the_imported_server` 同时断言发送仍解析为
  `http://127.0.0.1:8647/api/hermes/skills/other`，不会改用环境前缀；
- 用 `testdata/address-bar.json`（Hermes 接口 + 192.168 环境前缀）分别以
  `RUSTAPI_PREVIEW=runmode`、`params` 截图：调试栏显示
  `http://192.168.5.9/agentic` 芯片 + `/api/hermes/skills`，编辑栏只显示
  `/api/hermes/skills`。

发送目标按原版的服务选择规则保持不变：原版按接口/目录的 `serverId` 选服务
（§2.12 `getTargetFolderServerId`），导入文档的服务器与当前环境不同时，请求
仍走该服务器；重建版用绝对地址代替这条固定服务。因此本次只改显示，环境
前置 URL 只对相对路径生效。

## 6. 请求历史左侧不再显示错误详情（2026-12-24，按附件截图修正）

附件 `attachments/picture-102.png` 是重建版的真实截图。OCR 读数（左栏 x≈0.09–0.28）：

| 位置 | 修改前 | 依据 |
| --- | --- | --- |
| 左侧历史行 | 方法 + 名称 + 状态，地址下一行再显示 2 行红色 `× 连接失败：error sending request for url …`，然后才是时间与耗时 | picture-102，行高被错误文本撑成 4 行（y≈0.745 / 0.736 / 0.722） |
| 右侧详情 | 已完整显示「错误详情」页签、分类、排查建议、原始错误链 | picture-102，x≈0.30–0.75，y≈0.78–0.56 |

要求：左侧列表不要显示详细错误信息，错误只在右侧详情显示。

实现（`app/src/app.rs::history_list`）：

- 删除列表行的错误块（`history_error_line` 的 2 行红色文本与 `icons::Close` 图标）；
- 行内保留 **方法标签、接口名称、失败/状态码徽标、地址、时间、耗时**，失败行仍有红色
  「失败」徽标，一眼可分辨；
- 右侧 `render_history` 完全保留错误卡片、`错误详情` 页签与 `history_failure_view` 的
  分类 / 排查建议 / 原始错误链；失败记录点开仍默认进「错误详情」；
- `history_error_line` 仍用于默认页签与详情页标题，不再参与列表绘制。

验证：

- `cargo build` 通过；
- `RUSTAPI_PREVIEW=history RUSTAPI_HISTORY_TAB=params` 截图
  `app/shots/history-left-clean.png`，OCR 左栏只剩方法、名称、地址、状态与时间，
  不含任何 `连接失败` / `error sending request` 文本；右栏仍有完整错误详情；
- `cargo test --lib` 全部通过（列表行为不加单元断言，避免把 UI 布局写死）。

## 7. 界面骨架与浅色配色实测（2026-12-24，按 reference 图逐像素测量）

原图 `reference/picture-1..5.jpg` 都是 3014×1974 像素（2× 截屏，逻辑 1507×987）。
本轮用像素边界扫描与区域均值测量骨架，而不是凭肉眼估计：

| 量 | 原图（picture-3） | 重建版修改前 | 重建版修改后 |
| --- | --- | --- | --- |
| 左侧导航栏右边界 | x=137（逻辑 px） | 104 | **137** |
| 目录树右边界 / 内容左边界 | x=408 | 380 | **413**（137 + 276） |
| 导航栏底色（区域均值） | `(236,237,241)` ≈ `#ECEDF1` | `(250,250,251)` | **`(238,239,243)`** |
| 内容区底色（区域均值） | `(250,250,252)` ≈ `#FAFAFC` | `(245,246,248)` | **`(248,249,250)`** |
| 顶栏区域均值 | `(249,250,250)` | `(241,243,247)` | `(239,241,244)`（顶栏含标签与描边，未单独改） |

做法与依据：

- 边界用列方向颜色跳变检测（相邻像素通道差 >24 且跳变后 6 px 保持）在 y=120/300/500/700/900
  多次取样，原图稳定给出 56 / 137 / 408 三条竖线；56 是原版最左侧图标轨的右边界，137 是
  导航列右边界，408 是目录树与内容的分界。
- 底色取各面板矩形缩放为 1×1 后的均值；原版内容区几乎是纯白偏冷 `(250,250,252)`，
  导航列是蓝灰 `(236,237,241)`，重建版原先整体偏灰 `#F6F7F9`、导航列接近纯白。
- 因此把 `theme.json` 浅色令牌改为 `background = #FAFAFC`、`sidebar = #ECEDF1`，
  `rail()` 宽度 104 → 137；深色令牌未动。
- 用 377×247 灰度平均绝对差与 picture-3 比较：改前 13.34，改配色后 12.54，
  再改导航栏宽度后 **11.95**。（只是一种客观近似，不等同 Craft Anything 的相似度算法。）
- 仍然不同：原版 0–56 还有一条独立图标轨，137–408 的目录树配色/行高与本版不完全一致，
  顶栏缺少原版「主窗口 / 智能体」这层窗口标签；这些没有本轮依据，不臆造。
