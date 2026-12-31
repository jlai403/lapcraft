#!/usr/bin/env bash
set -euo pipefail

all=0
range=""
base="origin/main"

while [ "$#" -gt 0 ]; do
  case "$1" in
    --all)
      all=1
      ;;
    --range)
      shift
      range="${1:-}"
      ;;
    --base)
      shift
      base="${1:-}"
      ;;
    *)
      printf 'usage: %s [--all] [--range <revspec>] [--base <ref>]\n' "$0" >&2
      exit 2
      ;;
  esac
  shift
done

cd "$(dirname "$0")/.."

if [ "$all" -eq 1 ]; then
  files=$(git ls-files)
elif [ -n "$range" ]; then
  files=$(git diff --name-only "$range")
else
  if ! git rev-parse --verify --quiet "$base" >/dev/null; then
    base=HEAD
  fi
  merge_base=$(git merge-base HEAD "$base" 2>/dev/null || printf '%s' "$base")
  files=$({ git diff --name-only "$merge_base"; git ls-files --others --exclude-standard; } | sort -u)
fi

matches() {
  printf '%s\n' "$files" | grep -Eq "$1"
}

if [ -z "$files" ]; then
  printf 'No changed files to check.\n'
  exit 0
fi

if matches '^(tools/|\.githooks/|\.github/workflows/android\.yml$)'; then
  printf '\n== Tools ==\n'
  while IFS= read -r file; do
    bash -n "$file"
  done < <(find tools -name '*.sh' -type f)
  if command -v shellcheck >/dev/null 2>&1; then
    find tools -name '*.sh' -type f -print0 | xargs -0 shellcheck --exclude=SC1087,SC2086
  else
    printf 'shellcheck is required to check tools scripts\n' >&2
    exit 1
  fi
  find tools -name '*.py' -type f -print0 | xargs -0 -n1 python3 -m py_compile
fi

if matches '^(blood/|conformance/|\.github/workflows/blood\.yml$)'; then
  printf '\n== Blood ==\n'
  ./blood/ci.sh
  ./blood/jni/build.sh host /tmp/lapcraft-blood-host
fi

if matches '^(android/|blood/|\.github/workflows/android\.yml$)'; then
  printf '\n== Android ==\n'
  if [ -z "${ANDROID_HOME:-}" ] && [ -d /opt/android-sdk ]; then
    export ANDROID_HOME=/opt/android-sdk
  fi
  (
    cd android
    ./gradlew :core:test :community:test :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
  )
fi

if matches '^(desktop/|blood/|conformance/|docs/branding/launcher-icon-master\.jpg$|\.github/workflows/desktop\.yml$)'; then
  printf '\n== Desktop ==\n'
  (
    cd desktop
    cargo fmt --all -- --check
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo test --locked --workspace
  )
fi

if matches '^(api/|\.github/workflows/api\.yml$)'; then
  printf '\n== API ==\n'
  (
    cd api
    bun install --frozen-lockfile
    bun audit
    bun run typecheck
    BETTER_AUTH_SECRET=test-secret-at-least-32-characters-long RESEND_API_KEY=ci-placeholder bun run env:check
    bun run lint:boundaries
    bun run test
  )
fi

if matches '^(web/|\.github/workflows/api\.yml$)'; then
  printf '\n== Web ==\n'
  (
    cd web
    bun install --frozen-lockfile
    bun audit
    bun run verify
    bun run test
  )
fi

if matches '^(site/|tools/site-assets\.sh$|\.github/workflows/site\.yml$)'; then
  printf '\n== Site ==\n'
  (
    cd site
    bun install --frozen-lockfile
    bun audit
    bun run verify
    bun run test
  )
fi
