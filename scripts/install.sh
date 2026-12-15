#!/usr/bin/env bash
# Local user install: binary + rofi .desktop + Hyprland float rule.
# No root. Idempotent. Backs up the Hyprland rules file before appending.
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

BIN_SRC="target/release/taskmgr"
if [ ! -x "$BIN_SRC" ]; then
  echo "install: building release binary first" >&2
  cargo build --release --locked
fi

BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share/applications}"
mkdir -p "$BIN_DIR" "$APP_DIR"
install -m 0755 "$BIN_SRC" "$BIN_DIR/taskmgr"
install -m 0644 packaging/taskmgr.desktop "$APP_DIR/taskmgr.desktop"
echo "installed: $BIN_DIR/taskmgr"
echo "installed: $APP_DIR/taskmgr.desktop (rofi finds it by name: Task Manager)"

RULES="$HOME/.config/hypr/UserConfigs/user_window_rules.lua"
if [ -f "$RULES" ]; then
  if grep -q 'taskmgr-float' "$RULES"; then
    echo "hyprland: taskmgr float rule already present"
  else
    cp "$RULES" "$RULES.bak-taskmgr-$(date +%s)"
    cat >> "$RULES" <<'LUA'

-- taskmgr-float (added by TaskManager install.sh; safe to delete this block)
apply_window_rule({
  name = "taskmgr-float",
  match = {
    class = "^(taskmgr)$",
  },
  float = true,
  size = "1150 720",
  center = true,
})
LUA
    echo "hyprland: appended float rule to $RULES (backup alongside); reload with: hyprctl reload"
  fi
else
  echo "hyprland: no $RULES found, skipping window rule"
  echo 'Add a float rule for class ^(taskmgr)$ in your Hyprland config.'
fi
echo "done. Launch from rofi: Task Manager"
