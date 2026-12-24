#!/bin/sh
# Record the README demo (demo.tape) -> demo.gif, demo.mp4, demo.png.
# Runs on a throwaway copy of the demo project with a throwaway lazyide
# config, so neither the project nor your own settings and autosaves change.
# Needs: vhs, git, perl, and a demo project (DEMO_PROJECT, default
# ~/demo-project) with uncommitted changes in src/models/user.rs.
set -eu
cd "$(dirname "$0")"

SRC="${DEMO_PROJECT:-$HOME/demo-project}"
if [ ! -f "$SRC/src/models/user.rs" ]; then
    echo "demo project not found at $SRC (set DEMO_PROJECT)" >&2
    exit 1
fi

cargo build --release

WORK=$(mktemp -d)
AGENT_PID=
cleanup() {
    [ -z "$AGENT_PID" ] || kill "$AGENT_PID" 2>/dev/null || true
    rm -rf "$WORK"
}
trap cleanup EXIT

# The folder name shows in the files header, so keep it "demo-project"
export DEMO_DIR="$WORK/demo-project"
mkdir "$DEMO_DIR"
(cd "$SRC" && tar --exclude ./target -cf - .) | (cd "$DEMO_DIR" && tar -xf -)
git -C "$DEMO_DIR" checkout -q -- src/handlers/users.rs

# Demo settings: One Dark Pro, narrow file pane, no wrap, minimap on
export XDG_CONFIG_HOME="$WORK/config"
mkdir -p "$XDG_CONFIG_HOME/lazyide"
printf '%s\n' '{"theme_name":"One Dark Pro","files_pane_width":28,"word_wrap":false,"minimap":true}' \
    > "$XDG_CONFIG_HOME/lazyide/state.json"

# Stand-in for a coding agent: once the tape marks the diff baseline, edit
# the open file on disk. lazyide reloads it, and the diff shows only this edit.
(
    until git -C "$DEMO_DIR" rev-parse -q --verify refs/worktree/lazyide/baseline >/dev/null 2>&1; do
        sleep 0.1
    done
    sleep 0.8
    perl -0pi -e '
        s/(    pub fn display_label)/    pub fn is_staff(&self) -> bool {\n        matches!(self, UserRole::Admin | UserRole::Member)\n    }\n\n$1/;
        s/"Guest Access"/"Guest"/;
        s/d=identicon/d=retro&s=128/;
    ' "$DEMO_DIR/src/models/user.rs"
) &
AGENT_PID=$!

vhs demo.tape

echo "Done! Output: demo.gif + demo.mp4 + demo.png"
