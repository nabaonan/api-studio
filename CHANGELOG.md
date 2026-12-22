# 更新日志

本文件由 GitHub Actions 在每次发布时自动更新；最新版本与下载链接见 [Releases](https://github.com/nabaonan/api-studio/releases)。

<!-- releases -->

## [v1.0.14] - 2026-12-22

### 新功能

- 全局参数在接口里显示为可覆盖的继承行（`5c2b650`）

### 其他

- v1.0.14（`f70b710`）
- v1.0.13 [skip release]（`93f2d4b`）


## [v1.0.13] - 2026-12-19

### 新功能

- verify the installer, follow the prerelease channel and check hourly（`e1bc9df`）
- check GitHub releases and download in-app with progress（`fc2fa89`）

### 修复

- match the original base-URL path predicate and field tips（`43d2034`）

### 其他

- v1.0.12 [skip release]（`a7cabe8`）


## [v1.0.12] - 2026-12-18

### 修复

- 接口相对路径自动拼接环境前置地址（`cbc5acf`）

### 其他

- v1.0.11 [skip release]（`5c5141b`）


## [v1.0.11] - 2026-12-18

### 新功能

- 请求体多组命名示例、表单请求体与环境文件导入（`37f737d`）

### 修复

- 无终端启动时守护可能关闭的标准流（`3e82a5c`）

### 其他

- v1.0.10 [skip release]（`f1cd181`）


## [v1.0.10] - 2026-12-17

### 新功能

- 多状态响应、逐状态 Mock 与空项目工作区（`ce4c192`）

### 其他

- v1.0.9 [skip release]（`2b9c532`）


## [v1.0.9] - 2026-12-17

### 新功能

- 请求 Cookie 编辑与参数占位修复（`5e556ee`）

### 修复

- 全局参数随请求发送，并新增请求详情（`59128dc`）

### 其他

- v1.0.8 [skip release]（`f991dc5`）


## [v1.0.8] - 2026-12-16

### 新功能

- 外观主题设置与接口目录方法对齐（`daac19f`）

### 修复

- 截图模式默认使用浅色外观（`ae347b1`）

### 其他

- v1.0.6 [skip release]（`e097201`）


## [v1.0.6] - 2026-12-16

### 新功能

- 环境右键管理、环境导出与代码语法高亮（`de2d6c5`）

### 其他

- v1.0.5 [skip release]（`8df37be`）


## [v1.0.5] - 2026-12-16

### 新功能

- 自动化测试用例支持五段请求编辑与多种 Body 写法（`2ae1e28`）
- 初版 RustAPI Studio —— 纯 Rust 复刻 Apifox 核心功能（`38ea8c4`）

### 修复

- 截图使用与设计稿一致的窗口尺寸，macOS 包去除 AppleDouble 文件（`496d654`）

### 其他

- 仓库已公开，触发首次自动发布（`45915ba`）
- 合并 macOS 为单个通用包任务，新增双击打包脚本与账单排错说明（`06b9255`）
- Intel macOS 也在 Apple 芯片 runner 上交叉编译（`1b7b8bd`）
- macOS 改用原生 Apple 芯片与 Intel 两台 runner（`682247c`）
- 三平台自动构建、版本号、changelog 与 Release 下载页（`25b9870`）

