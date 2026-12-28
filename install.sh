#!/usr/bin/env bash
# AI Engineering Orchestrator — one-line install (Linux/macOS), OpenCode-style:
#   curl -fsSL https://raw.githubusercontent.com/yanders007/ai-engineering-orchestrator/main/install.sh | bash
# Downloads the prebuilt Rust binary from GitHub Releases. No Python, no pip.
set -euo pipefail
REPO="yanders007/ai-engineering-orchestrator"
DEST="${ORCHESTRATOR_INSTALL_DIR:-$HOME/.local/bin}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)  TARGET="x86_64-unknown-linux-gnu" ;;
  Darwin-arm64)  TARGET="aarch64-apple-darwin" ;;
  Darwin-x86_64) TARGET="x86_64-apple-darwin" ;;
  *) echo "Unsupported platform. Build from source:" >&2
     echo "  cargo install --git https://github.com/$REPO orchestrator-cli" >&2; exit 1 ;;
esac

echo "==> Downloading orchestrator ($TARGET) from GitHub Releases"
mkdir -p "$DEST"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
if ! curl -fsSL "https://github.com/$REPO/releases/latest/download/orchestrator-$TARGET.tar.gz" \
      -o "$TMP/orchestrator.tar.gz"; then
  echo "No release binary yet. Build from source:" >&2
  echo "  cargo install --git https://github.com/$REPO orchestrator-cli" >&2; exit 1
fi
tar -xzf "$TMP/orchestrator.tar.gz" -C "$TMP"
install -m 0755 "$TMP/orchestrator" "$DEST/orchestrator"
echo "Done: $DEST/orchestrator"
case ":$PATH:" in *":$DEST:"*) ;; *) echo "Add to PATH: export PATH=\"$DEST:\$PATH\"" ;; esac
echo "Try: orchestrator --help"
