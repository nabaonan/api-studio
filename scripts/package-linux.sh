#!/usr/bin/env bash
# Pack the Linux binary with its desktop entry, icon and a small installer.
#
# Usage: scripts/package-linux.sh <version> [binary] [output-dir]
set -euo pipefail

VERSION="${1:?usage: package-linux.sh <version> [binary] [output-dir]}"
BINARY="${2:-target/release/apifox-studio}"
OUT_DIR="${3:-dist}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ ! -x "$BINARY" ]]; then
  echo "package-linux: no executable at $BINARY" >&2
  exit 1
fi

STAGE="$ROOT/build/RustAPI-Studio-$VERSION-linux-x86_64"
rm -rf "$STAGE"
mkdir -p "$STAGE" "$OUT_DIR"

cp "$BINARY" "$STAGE/rustapi-studio"
strip "$STAGE/rustapi-studio" 2>/dev/null || true
if [[ -f Assets/icon.png ]]; then
  cp Assets/icon.png "$STAGE/rustapi-studio.png"
fi

cat > "$STAGE/rustapi-studio.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=RustAPI Studio
Comment=Native API workspace: interfaces, import/export, mock, WebSocket and automated tests
Exec=rustapi-studio
Icon=rustapi-studio
Terminal=false
Categories=Development;Utility;
StartupNotify=true
DESKTOP

cat > "$STAGE/install.sh" <<'INSTALL'
#!/usr/bin/env bash
# Install RustAPI Studio for the current user (~/.local).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
prefix="${PREFIX:-$HOME/.local}"
install -Dm755 "$here/rustapi-studio" "$prefix/bin/rustapi-studio"
if [[ -f "$here/rustapi-studio.png" ]]; then
  install -Dm644 "$here/rustapi-studio.png" \
    "$prefix/share/icons/hicolor/1024x1024/apps/rustapi-studio.png"
fi
install -Dm644 "$here/rustapi-studio.desktop" \
  "$prefix/share/applications/rustapi-studio.desktop"
echo "已安装到 $prefix/bin/rustapi-studio，重新登录后可从应用菜单打开。"
INSTALL
chmod +x "$STAGE/install.sh"

cat > "$STAGE/README.txt" <<'README'
RustAPI Studio（Linux x86_64）

运行要求
  - GTK 4.14 或更新版本（Ubuntu 24.04、Fedora 40 等自带）
  - 如果无法启动，请安装：sudo apt install libgtk-4-1

直接运行
  ./rustapi-studio

安装到当前用户（推荐）
  ./install.sh
  然后从应用菜单打开 RustAPI Studio，或运行 ~/.local/bin/rustapi-studio

卸载
  rm ~/.local/bin/rustapi-studio
  rm ~/.local/share/applications/rustapi-studio.desktop
README

TARBALL="$OUT_DIR/RustAPI-Studio-$VERSION-linux-x86_64.tar.gz"
rm -f "$TARBALL"
tar -C "$ROOT/build" -czf "$TARBALL" "$(basename "$STAGE")"

echo "package-linux: wrote $TARBALL"
