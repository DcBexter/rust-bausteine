#!/usr/bin/env bash
# Sucht in jeder Cargo.lock der öffentlichen Repos nach bekannten Schwachstellen (RustSec) und endet mit 1, wenn es eine gibt.
# Neue Repos sind von selbst dabei. Private lässt es aus, das Protokoll kann jeder lesen.
# Aufruf: bash ablauf/audit.sh [<Repo>[@<Stand>] …], ohne Angabe alle. Braucht gh und cargo-audit.
set -euo pipefail

owner=${GITHUB_REPOSITORY_OWNER:-DcBexter}
summary=${GITHUB_STEP_SUMMARY:-/dev/null}
tmp=$(mktemp -d)
lock=$tmp/Cargo.lock

if [ $# -gt 0 ]; then
  repos=$(printf '%s\n' "$@")
else
  repos=$(gh api --paginate "users/$owner/repos?per_page=100" \
    --jq '.[] | select((.private or .archived or .fork) | not) | "\(.name)@\(.default_branch)"')
fi

checked=0 bad=0
printf '| Repo | Datei | Ergebnis |\n| --- | --- | --- |\n' >> "$summary"
while read -r entry; do
  repo=${entry%%@*} ref=HEAD
  if [[ $entry == *@* ]]; then ref=${entry#*@}; fi
  # GitHub kürzt sehr lange Listen. Dann könnte eine Cargo.lock fehlen, ohne dass es auffällt
  files=$(gh api "repos/$owner/$repo/git/trees/$ref?recursive=1" \
    --jq 'if .truncated then error("Liste der Dateien gekürzt") else .tree[].path | select(test("(^|/)Cargo\\.lock$")) end')
  while read -r file; do
    if [ -z "$file" ]; then continue; fi
    gh api "repos/$owner/$repo/contents/$file?ref=$ref" -H 'Accept: application/vnd.github.raw' > "$lock"
    checked=$((checked + 1))
    echo "::group::$repo $file"
    result='nichts gefunden'
    if ! cargo audit --file "$lock" < /dev/null 2>&1 | tee "$tmp/protokoll"; then
      bad=$((bad + 1))
      # Der Exit-Code sagt es nicht: Auch eine unlesbare Datenbank endet mit 1
      if grep -qE 'vulnerabilit(y|ies) found' "$tmp/protokoll"; then result='**Schwachstelle**'; else result='**nicht geprüft**, Fehler'; fi
    fi
    echo '::endgroup::'
    if [ "$result" != 'nichts gefunden' ]; then
      echo "::error::$repo, $file: ${result//\*/}, Einzelheiten im Protokoll"
    fi
    echo "| $repo | \`$file\` | $result |" >> "$summary"
  done <<< "$files"
done <<< "$repos"

echo "$checked Dateien, davon $bad mit Schwachstelle oder Fehler"
# Ohne eine einzige Datei stimmt etwas mit der Suche nicht
[ "$checked" -gt 0 ] && [ "$bad" -eq 0 ]
