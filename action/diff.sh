#!/usr/bin/env bash
# Compare every changed diagram between the PR base and head commits.
# Writes rendered diffs to $RUNNER_TEMP/linkcraft-diff/out and the comment body
# to $RUNNER_TEMP/linkcraft-diff/comment.md.
set -euo pipefail
WORK="${RUNNER_TEMP:-/tmp}/linkcraft-diff"
rm -rf "$WORK" && mkdir -p "$WORK/old" "$WORK/new" "$WORK/out"
: "${LC_BASE:?run this action on pull_request events}"
: "${LC_HEAD:?run this action on pull_request events}"

for sha in "$LC_BASE" "$LC_HEAD"; do
  git cat-file -e "$sha^{commit}" 2>/dev/null \
    || git fetch --no-tags --quiet --depth=1 origin "$sha" \
    || git fetch --no-tags --quiet --depth=1 origin "+refs/pull/${LC_PR:?}/head"
done

read -r -a PATTERNS <<< "${LC_PATTERNS:-*.drawio *.mmd *.mermaid *.vsdx *.vdx}"
PAGE_ARGS=()
[[ -n "${LC_PAGE:-}" ]] && PAGE_ARGS=(--page "$LC_PAGE")

# Inline code for a path inside HTML (<summary>), where Markdown backticks do not render.
html_code() {
  local s="${1//&/&amp;}"
  s="${s//</&lt;}"
  s="${s//>/&gt;}"
  printf '<code>%s</code>' "$s"
}

{
  echo "<!-- linkcraft-diff -->"
  echo "### Diagram changes"
  echo
} > "$WORK/comment.md"

count=0
while IFS= read -r -d '' status; do
  old_path=""; new_path=""
  case "$status" in
    R*|C*) IFS= read -r -d '' old_path; IFS= read -r -d '' new_path ;;
    A) IFS= read -r -d '' new_path ;;
    D) IFS= read -r -d '' old_path ;;
    *) IFS= read -r -d '' old_path; new_path="$old_path" ;;
  esac
  shown="${new_path:-$old_path}"
  ext="${shown##*.}"
  [[ "$shown" == *.drawio.xml ]] && ext="drawio"
  count=$((count + 1))
  old_file=/dev/null; new_file=/dev/null
  if [[ -n "$old_path" ]]; then old_file="$WORK/old/$count.$ext"; git show "$LC_BASE:$old_path" > "$old_file"; fi
  if [[ -n "$new_path" ]]; then new_file="$WORK/new/$count.$ext"; git show "$LC_HEAD:$new_path" > "$new_file"; fi
  stem="$(printf '%s' "$shown" | tr -c 'A-Za-z0-9._-' '_')"
  note=""
  case "$status" in
    A) note=" (new file)" ;;
    D) note=" (deleted)" ;;
    R*) note=" (renamed from $(html_code "$old_path"))" ;;
  esac

  if linkcraft diff "$old_file" "$new_file" "${PAGE_ARGS[@]}" --json \
       --svg "$WORK/out/$stem.svg" --png "$WORK/out/$stem.png" > "$WORK/$count.json" 2> "$WORK/$count.err"; then
    summary="$(jq -r '.counts | "+\(.nodes_added + .links_added) −\(.nodes_removed + .links_removed) ~\(.nodes_changed + .links_changed)"' "$WORK/$count.json")"
    {
      echo "<details open><summary>$(html_code "$shown")$note &nbsp; $summary</summary>"
      echo
      linkcraft diff "$old_file" "$new_file" "${PAGE_ARGS[@]}" --markdown
      echo
      echo "</details>"
      echo
    } >> "$WORK/comment.md"
  else
    {
      echo "<details><summary>$(html_code "$shown") &nbsp; could not be compared</summary>"
      echo
      echo '```'
      head -c 2000 "$WORK/$count.err"
      echo '```'
      echo "</details>"
      echo
    } >> "$WORK/comment.md"
  fi
done < <(git diff -z --name-status -M "$LC_BASE" "$LC_HEAD" -- "${PATTERNS[@]}")

echo "changed-files=$count" >> "$GITHUB_OUTPUT"
cat "$WORK/comment.md" >> "$GITHUB_STEP_SUMMARY"
echo "Compared $count diagram file(s)"
