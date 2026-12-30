#!/bin/sh
set -eu

keep=${LAPCRAFT_TARGET_KEEP:-3}
case "$keep" in
  "" | *[!0-9]*)
    echo "invalid LAPCRAFT_TARGET_KEEP: $keep" >&2
    exit 2
    ;;
esac
if [ "$keep" -lt 1 ]; then
  echo "LAPCRAFT_TARGET_KEEP must be at least 1" >&2
  exit 2
fi

script_dir=$(cd "$(dirname "$0")" && pwd)
desktop_dir=$(cd "$script_dir/.." && pwd)
target_dir=${CARGO_TARGET_DIR:-$desktop_dir/target}
case "$target_dir" in
  /*) ;;
  *) target_dir=$(pwd)/$target_dir ;;
esac

if [ -d "$target_dir" ]; then
  if command -v flock >/dev/null 2>&1; then
    exec 9>"$target_dir/.lapcraft-prune.lock"
    flock 9
  fi

  removed=0

  for build_dir in "$target_dir"/*/build; do
    [ -d "$build_dir" ] || continue
    for package_dir in "$build_dir"/*; do
      [ -d "$package_dir" ] || continue
      kept=0
      for entry in $(ls -1t "$package_dir"); do
        [ -d "$package_dir/$entry" ] || continue
        kept=$((kept + 1))
        if [ "$kept" -gt "$keep" ]; then
          rm -rf "$package_dir/$entry"
          removed=$((removed + 1))
        fi
      done
      find "$package_dir" -type f -name '*.tmp*' -exec rm -f {} + 2>/dev/null || true
    done
  done

  for inc_dir in "$target_dir"/*/incremental; do
    [ -d "$inc_dir" ] || continue
    prefixes=$(ls -1 "$inc_dir" | sed 's/-[^-]*$//' | sort -u)
    for prefix in $prefixes; do
      kept=0
      for entry in $(ls -1t "$inc_dir"); do
        case "$entry" in
          "$prefix"-*) ;;
          *) continue ;;
        esac
        [ -d "$inc_dir/$entry" ] || continue
        kept=$((kept + 1))
        if [ "$kept" -gt "$keep" ]; then
          rm -rf "$inc_dir/$entry"
          removed=$((removed + 1))
        fi
      done
    done
  done

  if [ "$removed" -gt 0 ]; then
    echo "Pruned $removed old target directories (kept newest $keep per crate)."
  fi
fi

cd "$desktop_dir"
if [ "$#" -eq 0 ]; then
  set -- build
fi
exec cargo "$@"
