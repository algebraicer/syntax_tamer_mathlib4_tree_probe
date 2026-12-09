#!/bin/bash
# Generates the ground truth: Lean's syntax trees (CMD lines of lean/dump_tree.lean) for every .lean file
# of one package. No time limit. Resumable: files that already have an output are skipped.
#
# usage: make_truth.sh <package> <package-root> <out-dir> [jobs]
#   package       label, e.g. Mathlib, aesop, batteries
#   package-root  directory that contains the package's .lean files (for Mathlib: <mathlib>/Mathlib)
#   out-dir       output directory; trees go to <out-dir>/<package>/<relative path>.txt
# env: LEAN_MATHLIB (Mathlib root, used for LEAN_PATH), LEAN_BIN (lean binary, default: lean)
set -u
pkg=$1; root=$2; out=$3; jobs=${4:-1}
: "${LEAN_MATHLIB:?LEAN_MATHLIB is not set}"
LEAN_BIN=${LEAN_BIN:-lean}
here="$(cd "$(dirname "$0")/.." && pwd)"
lp="$LEAN_MATHLIB/.lake/build/lib/lean"
for d in "$LEAN_MATHLIB"/.lake/packages/*; do [ -d "$d/.lake/build/lib/lean" ] && lp="$lp:$d/.lake/build/lib/lean"; done
export LEAN_PATH="$lp"
mkdir -p "$out/$pkg"
list="$out/$pkg.files.txt"
( cd "$root" && find . -name '*.lean' -not -path './.lake/*' | sed 's|^\./||' | sort ) > "$list"
total=$(wc -l < "$list")
echo "$pkg: $total files"
one() {
  rel=$1
  dst="$out/$pkg/$rel.txt"
  [ -s "$dst" ] && { echo "SKIP $rel"; return; }
  mkdir -p "$(dirname "$dst")"
  tmp="$dst.tmp"
  "$LEAN_BIN" --run "$here/lean/dump_tree.lean" "$root/$rel" 2>/dev/null | grep '^CMD ' > "$tmp"
  if [ -s "$tmp" ]; then mv "$tmp" "$dst"; echo "OK   $rel"; else rm -f "$tmp"; echo "FAIL $rel"; echo "$rel" >> "$out/$pkg.failures.txt"; fi
}
export -f one; export pkg root out here LEAN_BIN
tr '\n' '\0' < "$list" | xargs -0 -n1 -P "$jobs" bash -c 'one "$0"'
ok=$(find "$out/$pkg" -name '*.txt' | wc -l)
echo "$pkg: done, trees=$ok / $total, failures=$( [ -f "$out/$pkg.failures.txt" ] && wc -l < "$out/$pkg.failures.txt" || echo 0 )"
