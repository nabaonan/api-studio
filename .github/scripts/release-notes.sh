#!/usr/bin/env bash
# Write the GitHub Release body and the CHANGELOG entry for one version.
#
# Usage:
#   release-notes.sh <version> <previous-tag> <owner/repo> <dist-dir> <body.md> <entry.md>
#
# The body contains a download table whose links point straight at the assets
# of this release, so a person can click a platform and get the file without
# opening the asset list first.
set -euo pipefail

VERSION="${1:?usage: release-notes.sh <version> <previous-tag> <owner/repo> <dist-dir> <body.md> <entry.md>}"
PREV="${2:-}"
REPO="${3:?owner/repo is required}"
DIST="${4:?dist directory is required}"
BODY="${5:?body path is required}"
ENTRY="${6:?entry path is required}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

export PREV_TAG="$PREV"
CHANGELOG="$(bash .github/scripts/changelog.sh)"
if [[ -z "$CHANGELOG" ]]; then
  CHANGELOG="首个版本，暂无提交记录。"
fi

SHA="$(git rev-parse HEAD)"
SHORT="$(git rev-parse --short=7 HEAD)"
DATE="$(date -u +%Y-%m-%d)"
BASE="https://github.com/$REPO/releases/download/v$VERSION"

{
  echo "## [v$VERSION] - $DATE"
  echo
  printf '%s\n' "$CHANGELOG"
} >"$ENTRY"

{
  echo "## RustAPI Studio v$VERSION"
  echo
  echo "> 由 GitHub Actions 自动构建与发布，对应提交 [\`$SHORT\`](https://github.com/$REPO/commit/$SHA)。"
  echo
  echo "### 下载"
  echo
  echo "| 平台 | 文件 | 直接下载 |"
  echo "| --- | --- | --- |"

  found=0
  while IFS= read -r file; do
    name="$(basename "$file")"
    case "$name" in
      *-macOS-arm64.dmg)
        label="macOS 14+（Apple 芯片）"
        ;;
      *-macOS-x64.dmg)
        label="macOS 14+（Intel）"
        ;;
      *-macOS-arm64.zip)
        label="macOS 14+（Apple 芯片，ZIP）"
        ;;
      *-macOS-x64.zip)
        label="macOS 14+（Intel，ZIP）"
        ;;
      *-macOS-universal.dmg)
        label="macOS 14+（Universal，Apple 芯片与 Intel）"
        ;;
      *-macOS-universal.zip)
        label="macOS 14+（ZIP 免安装）"
        ;;
      *-windows-*.zip)
        label="Windows 10/11（x86_64 便携版）"
        ;;
      *-linux-*.tar.gz)
        label="Linux（x86_64，GTK 4.14+）"
        ;;
      SHA256SUMS.txt)
        continue
        ;;
      *)
        continue
        ;;
    esac
    found=1
    printf '| %s | `%s` | [下载](%s/%s) |\n' "$label" "$name" "$BASE" "$name"
  done < <(find "$DIST" -type f | sort)

  if [[ "$found" -eq 0 ]]; then
    echo "| - | - | 没有找到构建产物 |"
  fi

  echo
  echo "SHA-256 校验和：[SHA256SUMS.txt]($BASE/SHA256SUMS.txt)"
  echo
  echo "### 更新内容"
  echo
  printf '%s\n' "$CHANGELOG" | sed 's/^### /#### /'

  echo
  echo "### 安装说明"
  echo
  echo "- **macOS**：下载 \`.dmg\`，把 RustAPI Studio 拖进「应用程序」。这是未公证的本地构建；如果系统提示无法验证，右键点应用选「打开」，或执行 \`xattr -dr com.apple.quarantine '/Applications/RustAPI Studio.app'\`。"
  echo "- **Windows**：解压 \`.zip\`，双击 \`rustapi-studio.exe\`。SmartScreen 提示时选择「更多信息 → 仍要运行」。"
  echo "- **Linux**：解压 \`.tar.gz\`，运行 \`./rustapi-studio\`，或执行包内 \`./install.sh\` 安装到当前用户。需要 GTK 4.14+。"
  echo
  echo "完整提交对比：[v$VERSION](https://github.com/$REPO/commits/v$VERSION)"
} >"$BODY"

echo "release-notes: wrote $BODY and $ENTRY"
