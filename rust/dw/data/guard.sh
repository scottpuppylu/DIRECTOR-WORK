#!/bin/sh
# guard.sh PLATFORM gate|other CHECK [MORE...] : the same as guard.cmd, for macOS, Linux and git's own hooks
LC_ALL=C; export LC_ALL
platform=$1 kind=$2 check=$3
shift 3
case $0 in *[/\\]*) here=${0%[/\\]*};; *) here=.;; esac; root=$here
[ -f "$root/current" ] || { [ -f "$here/../current" ] && root=$here/..; }
cur= prev=
if [ -f "$root/current" ]; then { IFS= read -r cur; IFS= read -r prev; } <"$root/current"; fi
cr=$(printf '\r'); cur=${cur%"$cr"} prev=${prev%"$cr"}
# A damaged file that starts with text would be run by sh as a script, so look at its first bytes (Windows, Linux, macOS) before starting it.
ask() {
  case $1 in ''|-|*/*|.*) return 127;; esac
  p=$root/versions/$1/dw; [ -f "$p" ] || p=$p.exe
  m=; { IFS= read -r m <"$p"; } 2>/dev/null
  case $m in MZ*|?ELF*) ;; *) n=$(printf '\317\372\355\376'); o=$(printf '\312\376\272\276'); case $m in "$n"*|"$o"*) ;; *) return 127;; esac;; esac
  v=$1; shift
  "$p" hook --platform "$platform" --kind "$kind" --check "$check" -- "$@"
}
for v in "$cur" "$prev"; do
  ask "$v" "$@"; c=$?
  case $platform:$c in *:0|*:2|dsh:1) exit $c;; esac
done
note() { echo "$(date '+%Y-%m-%d %H:%M:%S') $platform $check DW_CANNOT_START $1" >>"$root/not_checked.txt"; } 2>/dev/null
waits="deleting, throwing away changes, pushing, secret files and DW's own files wait. Reading, editing code, git add and git commit work."
if [ "$kind" != gate ]; then [ "$platform" = agy ] && echo '{}'; exit 0; fi
if [ "$platform" = dsh ]; then
  note stopped; echo "[NOT_CHECKED] Not done: DW cannot start, so $waits Repair:" >&2; cat "$here/repair.txt" >&2 2>/dev/null; exit 2; fi
t=$(cat)
stop() {
  if [ "$platform" = agy ]; then echo "{\"decision\":\"deny\",\"reason\":\"[NOT_CHECKED] Not done: $1\"}"; exit 0; fi
  echo "[NOT_CHECKED] Not done: $1" >&2; [ -z "$2" ] || cat "$here/repair.txt" >&2 2>/dev/null; exit 2
}
case $t in *'"tool_name"'*|*'"toolCall"'*) ;; *) stop "DW stopped half way and the action could not be read. Run it again.";; esac
list=stop_words_posix.txt
if printf '%s' "$t" | grep -q -e '"tool_name" *: *"Write"' -e '"tool_name" *: *"Edit"' -e '"tool_name" *: *"MultiEdit"' -e '"tool_name" *: *"NotebookEdit"' -e '"tool_name" *: *"apply_patch"' -e '"name" *: *"write_to_file"' -e '"name" *: *"write_file"' -e '"name" *: *"edit_file"' -e '"name" *: *"replace_file_content"' -e '"name" *: *"multi_replace_file_content"'; then list=own_files_posix.txt; fi
# a line break inside the action is written \n: what follows it is a word of its own, so look at both forms
c=2; if [ -r "$here/$list" ]; then { printf '%s' "$t" | tr -d '\r'; echo; printf '%s' "$t" | tr -d '\r' | sed 's/\\[nrt]/ /g'; echo; } 2>/dev/null | grep -iqf "$here/$list" 2>/dev/null; c=$?; fi
# 1 = the list was read and nothing in it is there; anything else (found, or no list, or no grep) stops
if [ $c -ne 1 ]; then note stopped; stop "DW cannot start, so $waits Repair: the line in DIRECTOR/dw/repair.txt" more; fi
note went-on
if [ "$platform" = agy ]; then echo '{"decision":"allow","reason":"[NOT_CHECKED] DW cannot start; nobody checked this. Only the worst actions are stopped now. Repair: the line in DIRECTOR/dw/repair.txt"}'; exit 0; fi
mkdir "$root/told_cannot_start" 2>/dev/null || exit 0
echo '{"systemMessage":"[NOT_CHECKED] DW cannot start; only the worst actions are stopped now. Repair: the line in DIRECTOR/dw/repair.txt","hookSpecificOutput":{"hookEventName":"PreToolUse","additionalContext":"[NOT_CHECKED] DW cannot start; nobody checks what you do now, only the worst actions are stopped. Repair: run the line in DIRECTOR/dw/repair.txt"}}'
exit 0
