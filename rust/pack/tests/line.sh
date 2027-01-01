#!/usr/bin/env bash
# line.sh PACKS WORK sh|ps: the line of INSTALL-<system>.md as it is pasted, with the folder PACKS for GitHub: into an empty folder without git, whose name has a blank and
# letters that are not ASCII; then with everything that can go wrong on the way. Each time something is wrong nothing is installed.
# ps: in a PowerShell that runs no scripts at all, and knows the constrained language only: as strict as Windows can be set.
set -u
packs=$1; work=$2; kind=$3; bad=0
[ -e "$work" ] && { echo "$work is there already"; exit 64; }
mkdir -p "$work"; packs=$(cd "$packs" && pwd); work=$(cd "$work" && pwd); archive=$(cd "$packs" && ls dw-*.tar.gz)
case $kind in ps) line=$(grep '^curl.exe ' "$packs"/INSTALL-*.md) ;; *) line=$(grep '^curl ' "$packs"/INSTALL-*.md) ;; esac
[ -n "$line" ] || { echo "no line for $kind"; exit 64; }
native() { if command -v cygpath >/dev/null; then cygpath -m "$1"; else printf '%s' "$1"; fi; }
url=$(printf '%s' "$line" | grep -o 'https://[^ ;]*')
case $url in "https://github.com/"*"/releases/download/v"*".tar.gz") echo "ok   the address: $url" ;; *) echo "FAIL the address: $url"; bad=1 ;; esac
run() { # FROM PROJECT [HASH]
  to="file:///$(native "$1" | sed 's|^/||')/${archive}"; this=${line/"$url"/$to}  # the bash of a Mac (3.2) would keep quotes that stand in there
  [ -z "${3:-}" ] || this=$(printf '%s' "$this" | sed "s/[0-9a-f]\{64\}/$3/")
  cd "$2" || return 99
  if [ "$kind" = ps ]; then powershell.exe -NoProfile -ExecutionPolicy Restricted -Command "\$ExecutionContext.SessionState.LanguageMode='ConstrainedLanguage'; $this" 2>&1
  else bash -c "$this" 2>&1; fi
}
nothing() { [ ! -e "$1/DIRECTOR/dw" ] && [ -z "$(ls -A "$1" | grep -v '^DIRECTOR$')" ]; }
say() { if [ "$1" = ok ]; then echo "ok   $2"; else echo "FAIL $2: $said"; bad=1; fi; }

good="$work/good 專案"; mkdir "$good"; said=$(run "$packs" "$good"); rc=$?
if [ $rc = 0 ] && [ -f "$good/DIRECTOR/dw/current" ] && printf '%s' "$said" | grep -q 'DW_INSTALL: '; then say ok "into an empty folder: $(printf '%s' "$said" | grep 'DW_INSTALL: ' | cut -c1-120)"; else say no "into an empty folder (exit $rc)"; fi
spare=$(ls "$good/DIRECTOR/dw/spare/dw-care"* "$good/DIRECTOR/get/"*/dw-care* 2>/dev/null | head -1)
echo "     left of the download: $(cd "$good/DIRECTOR" && find get -type f 2>/dev/null | tr '\n' ' ')${spare:+}"

for what in gone half other empty; do
  from="$work/from-$what"; project="$work/p-$what"; mkdir "$from" "$project"; cp "$packs/$archive" "$from/"
  case $what in
    gone) mv "$from/$archive" "$from/x" ;;
    half) head -c 1000000 "$packs/$archive" > "$from/$archive" ;;
    other) printf x >> "$from/$archive" ;;
    empty) : > "$from/$archive" ;;
  esac
  said=$(run "$from" "$project"); rc=$?
  if [ $rc != 0 ] && nothing "$project" && [ -z "$(ls -d "$project"/DIRECTOR/get/dw-* 2>/dev/null)" ]; then say ok "$what: not even unpacked (exit $rc)"; else say no "$what (exit $rc)"; fi
done

# a program that does not start, in an archive whose hash is right: refused is as good as broken for what has to follow
from="$work/start"; project="$work/s"; mkdir "$from" "$project"; tar xzf "$packs/$archive" -C "$from"; top=$(ls "$from")
for exe in "$from/$top"/dw "$from/$top"/dw.exe "$from/$top"/dw-care "$from/$top"/dw-care.exe; do [ -f "$exe" ] && { head -c 300000 "$exe" > "$from/x"; cat "$from/x" > "$exe"; }; done
(cd "$from" && tar czf "$archive" "$top"); sum=$({ sha256sum "$from/$archive" 2>/dev/null || shasum -a 256 "$from/$archive"; } | cut -c1-64)
said=$(run "$from" "$project" "$sum"); rc=$?
if [ $rc != 0 ] && nothing "$project"; then say ok "the program does not start: nothing installed (exit $rc)"; else say no "the program does not start (exit $rc)"; fi
[ $bad = 0 ] && echo "LINE: OK $kind" || echo "LINE: FAIL $kind"; exit $bad
