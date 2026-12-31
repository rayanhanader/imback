#!/bin/bash
# Installs or updates imback in ~/.local, from the latest release. Starts nothing the first time.
set -euo pipefail

main() {
  [ "$(uname)" = Darwin ] || { echo "imback only works on macOS." >&2; exit 1; }
  local from="${IMBACK_FROM:-https://github.com/rayanhanader/imback/releases/latest/download}"
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  cd "$tmp"
  curl -fsSL "$from/imback-macos.zip" -o imback-macos.zip
  curl -fsSL "$from/imback-macos.zip.sha256" -o imback-macos.zip.sha256
  shasum -a 256 -c imback-macos.zip.sha256 >/dev/null
  unzip -q imback-macos.zip imback
  # The same certificate as every release. Its key is not on GitHub's download page.
  codesign --verify --strict -R '=identifier "io.github.rayanhanader.imback" and certificate leaf = H"288e196cde90ca5cdfe34388e6b543eaa1dd6581"' imback
  ./imback --version

  local service="$HOME/Library/LaunchAgents/io.github.rayanhanader.imback.plist"
  if [ -f "$service" ]; then
    ./imback install   # an update: it was already running
    echo "Updated."
    return
  fi
  mkdir -p "$HOME/.local/opt/imback" "$HOME/.local/bin"
  mv -f imback "$HOME/.local/opt/imback/imback"
  ln -sf "$HOME/.local/opt/imback/imback" "$HOME/.local/bin/imback"
  "$HOME/.local/bin/imback" init
  case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) echo "To find it, run: echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ~/.zshrc, then open a new terminal." ;;
  esac
  echo "Next: imback check, then imback install."
}

main
