#!/bin/sh
# Renders every scene (crates/sloppy-app/src/scenes.rs) headless (offscreen, no window) to PNGs, on fixture data.
# Usage: scripts/snap.sh [OUT] [extra Rune flags...]   (default OUT: target/snaps; OUT is relative to the repo)
# Extra flags are Rune's (--theme light, --scale 1).
# Around a UI change: `scripts/snap.sh target/snaps/before`, the change, `scripts/snap.sh target/snaps/after`,
# then look at the stills that differ. A view with no scene isn't covered: add one.
# Needs the GPU, so it doesn't run inside a sandbox that withholds Metal.
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/snaps}
[ $# -gt 0 ] && shift
mkdir -p "$out"
cargo build --quiet -p sloppy-app
bin=target/debug/sloppy-code
# never the real HOME (prefs, ~/.claude, git config), as scripts/check.sh
HOME=$(mktemp -d "${TMPDIR:-/tmp}/sloppy-snap-home.XXXXXX")
export HOME
# One second in (the page's loads have landed: headless, each frame waits for them, `Bridge::wait`) and at rest.
still() { # NAME [flags...]
  name=$1; shift
  "$bin" --fixture "$@" --snap "$out/$name.png" --at 1 >/dev/null 2>&1
}
still default "$@"
for scene in $("$bin" --list-scenes); do
  [ "$scene" = default ] && continue
  still "$scene" --scene "$scene" "$@"
done
# States a press away, by script (Rune's README, "Agent tooling"): the whole overview, its long comment clamped
# and then shown whole.
still pr-threads --scene pr --size 1440x1700 "$@"
still pr-comment-expanded --scene pr --size 1440x1700 --script scripts/snap/show-more.json "$@"
# a comment's delete confirmation, from its menu (the long comment is the one the fixture lets you delete)
still pr-comment-delete --scene pr --size 1440x1700 --script scripts/snap/delete-comment.json "$@"
# the guide dialog, open from the Guides button
still guide-dialog --scene pr --script scripts/snap/guide-dialog.json "$@"
# the diff's comment card, open from its count bubble
still pr-diff-card --scene pr-diff --script scripts/snap/open-card.json "$@"
# a new comment being written on a line of the diff (the fixture viewer's avatar is no real image: a blank disc)
still pr-diff-composer --scene pr-diff --script scripts/snap/comment-composer.json "$@"
# `@` in it: the menu over the card, as wide and as round, in the overlay layer over its chips
still pr-diff-mention --scene pr-diff --script scripts/snap/comment-mention.json "$@"
# ⌘F: the search button in the view toolbar widened into the find field, and its matches marked
still pr-diff-find --scene pr-diff --script scripts/snap/find.json "$@"
# ⌘F in the guide beside the chats panel, scrolled: the field in the toolbar, clear of the stuck step title
still pr-guide-find --scene pr-guide --script scripts/snap/guide-find.json "$@"
# View ▸ Unified, Long lines ▸ Wrap, in a window narrow enough that the fixture's lines wrap (the script's keys
# are the switches' `auto_id`s, a hash of their labels: they change when a label does). Later than the rest, once
# the menu has closed
"$bin" --fixture --scene pr-diff --size 760x700 --script scripts/snap/wrap.json "$@" \
  --snap "$out/pr-diff-wrap.png" --at 2.5 >/dev/null 2>&1
# `:`, the command palette over the diff's actions, narrowed by "hunk" (Shift-; is `:`; a script names the key)
still pr-diff-palette --scene pr-diff --script scripts/snap/palette.json "$@"
# ⌃h: the keyboard in the sidebar, ringed, and `j` there on to the next file
still pr-diff-sidebar-pane --scene pr-diff --script scripts/snap/sidebar-pane.json "$@"
# a narrow window's rail, opened: its header over the view toolbar
still pr-diff-rail-open --scene pr-diff --size 900x700 --script scripts/snap/rail-open.json "$@"
# the session's branch picker, open
still agents-switch --scene agents-session --script scripts/snap/switch-branch.json "$@"
# the agent's commands and skills, from a `/` starting the reply
still agents-slash --scene agents-session --script scripts/snap/slash-commands.json "$@"
# all of them, scrolled to the tenth by ↓
still agents-slash-scrolled --scene agents-session --script scripts/snap/slash-scrolled.json "$@"
# further into a message: only the skills, which the model loads from there
still agents-slash-skills --scene agents-session --script scripts/snap/slash-skills.json "$@"
# two images pasted into the reply (the app's icon stands in for a screenshot), waiting over the field
still agents-images --scene agents-session --script scripts/snap/paste-images.json "$@"
# and sent: over the message, at the right
still agents-images-sent --scene agents-session --script scripts/snap/send-images.json "$@"
# an image pasted into the chats panel's new chat, its button beside the pickers
still pr-guide-chat-images --scene pr-guide --script scripts/snap/chat-images.json "$@"
# `/` in the chats panel's new chat: skills only
still pr-guide-chat-slash --scene pr-guide --script scripts/snap/chat-slash.json "$@"
# the worktree's terminal in the right-hand panel (⌘J), beside a session and beside a diff
still agents-terminal --scene agents-session --script scripts/snap/terminal.json "$@"
still pr-diff-terminal --scene pr-diff --script scripts/snap/terminal.json "$@"
# a flow started from the factory's overview: its spec to approve, then approved (the fake has it built, checked
# and reviewed at once, a finding left). Later than the rest: the script's typing takes its time
"$bin" --fixture --scene factory --script scripts/snap/factory-flow.json "$@" \
  --snap "$out/factory-flow.png" --at 5.5 >/dev/null 2>&1
still factory-states-tall --scene factory-states --size 1440x2000 "$@"
"$bin" --fixture --scene factory --script scripts/snap/factory-ready.json "$@" \
  --snap "$out/factory-ready.png" --at 7 >/dev/null 2>&1
# expanded into the page's place: later than the rest, once the panel is in, pressed and the page has gone
for scene in agents-session pr-diff; do
  "$bin" --fixture --scene "$scene" --script scripts/snap/terminal-wide.json "$@" \
    --snap "$out/$scene-terminal-wide.png" --at 2.5 >/dev/null 2>&1
done
echo "snap: $(ls "$out"/*.png | wc -l | tr -d ' ') stills in $out"
