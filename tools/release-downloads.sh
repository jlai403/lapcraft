#!/usr/bin/env bash
# Daily release download counts for the LapCraft GitHub releases.
#
# GitHub only reports the current download_count per release asset: the preview
# job clobbers preview-latest on every push and old previews are pruned, so the
# history has to be captured here. .github/workflows/metrics.yml appends a
# snapshot to downloads.csv on the unprotected `metrics` branch every day.
#
#   fetch              print today's rows for every release asset, as csv
#   merge <csv>        fold stdin rows into <csv>, replacing today's rows
#   summary <csv>      cumulative and today's new downloads, by channel
#   --self-test        offline checks of merge and summary
#
# METRICS_TZ sets the day boundary (default America/Edmonton). METRICS_DATE
# overrides the date itself and exists for the self-test only.
set -euo pipefail

REPO=${REPO:-jlai403/lapcraft}
METRICS_TZ=${METRICS_TZ:-America/Edmonton}
NAME_RE='^[A-Za-z0-9._-]{1,64}$'
HEADER='date,tag,asset,downloads'

die() { printf 'release-downloads: %s\n' "$*" >&2; exit 1; }

today() { printf '%s\n' "${METRICS_DATE:-$(TZ=$METRICS_TZ date +%F)}"; }

usage() {
  cat <<'EOF'
usage: release-downloads.sh <command>

  fetch              print today's release download counts as csv rows
  merge <csv>        fold stdin rows into <csv>, replacing today's rows
  summary <csv>      print cumulative and today's new downloads by channel
  --self-test        run offline checks
EOF
}

# Tag and asset names come from our own pipeline. Anything outside the expected
# shape is refused, which also keeps a leading =, +, - or @ out of the csv.
check_name() {
  [[ $1 =~ $NAME_RE ]] || die "unexpected name: $1"
}

check_row() {
  local line=$1 date tag asset count
  IFS=, read -r date tag asset count <<<"$line"
  [[ $date =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || die "bad date in row: $line"
  check_name "$tag"
  check_name "$asset"
  [[ $count =~ ^[0-9]+$ ]] || die "bad count in row: $line"
}

cmd_fetch() {
  local date tag asset count
  command -v gh >/dev/null 2>&1 || die 'gh is not installed'
  date=$(today)
  # $t is a jq binding, not a shell variable.
  # shellcheck disable=SC2016
  gh api --paginate "repos/$REPO/releases?per_page=100" \
    --jq '.[] | select(.draft | not) | .tag_name as $t | .assets[] | [$t, .name, .download_count] | @tsv' |
    while IFS=$'\t' read -r tag asset count; do
      check_name "$tag"
      check_name "$asset"
      [[ $count =~ ^[0-9]+$ ]] || die "non-numeric count for $tag $asset: $count"
      printf '%s,%s,%s,%s\n' "$date" "$tag" "$asset" "$count"
    done
}

# Rewrites the whole file so a second run on the same day cannot double-count:
# a row on stdin replaces the row with the same tag and asset. Rows for today
# that the input does not mention are kept, so a truncated snapshot cannot
# erase the rest of the day.
cmd_merge() {
  [ $# -eq 1 ] || die 'merge needs exactly one path'
  local file=$1 date incoming old keep out line
  date=$(today)
  incoming=$(mktemp)
  old=$(mktemp)
  keep=$(mktemp)
  out=$(mktemp)

  cat >"$incoming"
  [ -s "$incoming" ] || die 'merge got no rows'
  while IFS= read -r line; do
    check_row "$line"
  done <"$incoming"

  if [ -f "$file" ]; then
    tail -n +2 "$file" >"$old"
    awk -F, -v d="$date" '
      NR == FNR { seen[$2 "," $3] = 1; next }
      $1 != d || !(($2 "," $3) in seen) { print }
    ' "$incoming" "$old" >"$keep"
  fi

  {
    printf '%s\n' "$HEADER"
    cat "$keep" "$incoming" |
      awk -F, 'NF == 4 { row[$1 "," $2 "," $3] = $0 }
               END { for (k in row) print row[k] }' |
      sort
  } >"$out"

  mv "$out" "$file"
  rm -f "$incoming" "$old" "$keep"
}

# Cumulative is the highest count ever seen for a (tag, asset) pair, so a
# clobbered asset that drops to zero and a pruned release that disappears never
# subtract. Today's new downloads are that maximum minus the previous maximum.
cmd_summary() {
  [ $# -eq 1 ] || die 'summary needs exactly one path'
  local file=$1
  [ -f "$file" ] || die "no such file: $file"
  awk -F, -v today="$(today)" '
    function channel(a) {
      if (a == "LapCraft-preview.apk") return "preview"
      if (a == "LapCraft.apk" || a ~ /-release\.apk$/) return "stable"
      if (a == "latest.json") return "manifest"
      if (a ~ /-debug\.apk$/) return "legacy"
      return "other"
    }
    NR == 1 { next }
    NF != 4 { next }
    {
      key = $2 SUBSEP $3
      ch[key] = channel($3)
      if (!(key in peak) || $4 + 0 > peak[key]) peak[key] = $4 + 0
      if ($1 < today && (!(key in prev) || $4 + 0 > prev[key])) prev[key] = $4 + 0
      if ($1 == today && (!(key in now) || $4 + 0 > now[key])) now[key] = $4 + 0
    }
    END {
      for (k in peak) {
        c = ch[k]
        total[c] += peak[k]
        base = (k in prev) ? prev[k] : 0
        cur = (k in now) ? now[k] : base
        if (cur > base) fresh[c] += cur - base
      }
      printf "%-10s %8s %8s\n", "channel", "total", "today"
      apk = 0
      n = split("preview stable legacy manifest other", order, " ")
      for (i = 1; i <= n; i++) {
        c = order[i]
        if (!(c in total)) continue
        printf "%-10s %8d %8d\n", c, total[c], fresh[c]
        if (c != "manifest" && c != "other") apk += total[c]
      }
      printf "%-10s %8d %8d\n", "downloads", apk, fresh["preview"] + fresh["stable"] + fresh["legacy"]
    }
  ' "$file"
}

cmd_self_test() {
  local dir csv out lines
  dir=$(mktemp -d)
  csv=$dir/downloads.csv

  METRICS_DATE=2026-11-29
  cmd_merge "$csv" <<'EOF'
2026-11-29,v0.2.1,LapCraft-preview.apk,5
2026-11-29,v0.2.1,latest.json,2
EOF

  METRICS_DATE=2026-11-30
  cmd_merge "$csv" <<'EOF'
2026-11-30,v0.2.1,LapCraft-preview.apk,9
2026-11-30,v0.2.2,LapCraft-preview.apk,1
2026-11-30,v0.2.1,latest.json,0
EOF

  # Same day again: today's block is replaced, not appended.
  cmd_merge "$csv" <<'EOF'
2026-11-30,v0.2.1,LapCraft-preview.apk,9
2026-11-30,v0.2.2,LapCraft-preview.apk,1
2026-11-30,v0.2.1,latest.json,0
EOF
  lines=$(wc -l <"$csv")
  [ "$lines" -eq 6 ] || die "self-test: merge is not idempotent ($lines lines, want 6)"

  # v0.2.1 is pruned before this snapshot; its last count has to survive.
  METRICS_DATE=2026-12-01
  cmd_merge "$csv" <<'EOF'
2026-12-01,v0.2.2,LapCraft-preview.apk,3
EOF
  unset METRICS_DATE

  out=$(cmd_summary "$csv")
  value() { awk -v c="$1" -v col="$2" '$1 == c { print $col }' <<<"$out"; }
  [ "$(value preview 2)" = 12 ] || die "self-test: preview total $(value preview 2), want 12"
  [ "$(value preview 3)" = 2 ] || die "self-test: preview today $(value preview 3), want 2"
  [ "$(value manifest 2)" = 2 ] ||
    die "self-test: manifest total $(value manifest 2), want 2 (a reset must not lower it)"

  if printf '%s\n' '2026-12-01,=cmd,LapCraft.apk,1' | cmd_merge "$csv" >/dev/null 2>&1; then
    die 'self-test: unsafe tag name was accepted'
  fi
  if printf '' | cmd_merge "$csv" >/dev/null 2>&1; then
    die 'self-test: an empty snapshot was accepted'
  fi

  # A truncated snapshot must not erase the rest of the day.
  METRICS_DATE=2026-12-01
  local partial=$dir/partial.csv
  printf '%s\n' '2026-12-01,v0.2.2,LapCraft-preview.apk,3' | cmd_merge "$partial"
  printf '%s\n' '2026-12-01,v0.2.9,LapCraft.apk,4' | cmd_merge "$partial"
  grep -q 'v0.2.2,LapCraft-preview.apk,3' "$partial" ||
    die 'self-test: a partial snapshot erased an existing row'
  unset METRICS_DATE

  printf '%s\n' "$out"
  printf 'self-test: ok\n'
  rm -rf "$dir"
}

case "${1:-}" in
  fetch) cmd_fetch ;;
  merge) shift; cmd_merge "$@" ;;
  summary) shift; cmd_summary "$@" ;;
  --self-test) cmd_self_test ;;
  *) usage; exit 2 ;;
esac
