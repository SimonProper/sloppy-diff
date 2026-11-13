#!/bin/sh
# owner: D8-WP1 — 80 §9.6 the fake `claude` CLI (tests never run the real one).
# Records `pwd -P`, then argv (NUL-separated; `args` appears atomically, after `cwd`), writes `stderr`
# and plays back `events`, then appends every stdin line to `input` and answers control requests: initialize with `init` (default {}), stop_task with
# an error, the rest with success. Optional files: `kill_self`, `quit` (exit code, before reading stdin),
# and after stdin's EOF (marked by `eof`): `hang` (sleep) or `ignore_term` (sleep that ignores SIGTERM).
S="$(dirname "$0")"
: > "$S/args.tmp"
for a in "$@"; do printf '%s\0' "$a" >> "$S/args.tmp"; done
pwd -P > "$S/cwd"
mv "$S/args.tmp" "$S/args"
if [ -f "$S/stderr" ]; then cat "$S/stderr" >&2; fi
if [ -f "$S/events" ]; then cat "$S/events"; fi
if [ -f "$S/kill_self" ]; then kill -KILL $$; fi
if [ -f "$S/quit" ]; then exit "$(cat "$S/quit")"; fi
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$S/input"
  case "$line" in
  *'"type":"control_request"'*)
    id="$(printf '%s\n' "$line" | sed 's/.*"request_id":"\([^"]*\)".*/\1/')"
    case "$line" in
    *'"subtype":"initialize"'*)
      body="$(cat "$S/init" 2>/dev/null || printf '{}')"
      printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":%s}}\n' "$id" "$body" ;;
    *'"subtype":"stop_task"'*)
      printf '{"type":"control_response","response":{"subtype":"error","request_id":"%s","error":"No such task"}}\n' "$id" ;;
    *)
      printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s"}}\n' "$id" ;;
    esac ;;
  esac
done
: > "$S/eof"
if [ -f "$S/ignore_term" ]; then trap '' TERM; exec sleep 30; fi
if [ -f "$S/hang" ]; then exec sleep 30; fi
