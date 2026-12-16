#!/usr/bin/env bash
# 双击运行：编译 RustAPI Studio，并在 dist 文件夹里生成可直接安装的磁盘映像。
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

trap 'echo; read -r -p "出错了，按回车键关闭这个窗口。" || true' ERR

VERSION="$(grep -m1 '^version = ' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
case "$(uname -m)" in
  arm64)  ARCH_LABEL="arm64" ;;
  x86_64) ARCH_LABEL="x64" ;;
  *)      ARCH_LABEL="$(uname -m)" ;;
esac

echo "RustAPI Studio $VERSION"
echo "正在编译，第一次需要几分钟，请保持这个窗口打开…"
echo

cargo build --release --locked
bash scripts/package-macos.sh "$VERSION" target/release/apifox-studio dist "$ARCH_LABEL"

echo
echo "打包完成。磁盘映像已经放在 dist 文件夹里："
ls -1 dist | sed 's/^/  /'
open dist
echo
read -r -p "按回车键关闭这个窗口。"
