#!/usr/bin/env bash
set -euo pipefail

# Cross-platform incremental publisher for GitHub Release assets and SHA256SUMS.txt.
# Usage:
#   Upload mode:         bash .github/scripts/publish-release-assets.sh <tag> <commit_sha> <assets_dir>
#   Checksums-only mode: bash .github/scripts/publish-release-assets.sh --checksums-only <tag>

usage() {
  echo "Usage:" >&2
  echo "  $0 <tag> <commit_sha> <assets_dir>" >&2
  echo "  $0 --checksums-only <tag>" >&2
  exit 1
}

if command -v sha256sum >/dev/null 2>&1; then
  HASH_CMD=(sha256sum)
elif command -v shasum >/dev/null 2>&1; then
  HASH_CMD=(shasum -a 256)
else
  echo "Error: neither sha256sum nor shasum found on PATH." >&2
  exit 1
fi

MODE="upload"
TAG=""
COMMIT_SHA=""
ASSETS_DIR=""

if [[ "${1:-}" == "--checksums-only" ]]; then
  if [[ "$#" -ne 2 ]]; then
    usage
  fi
  MODE="checksums-only"
  TAG="$2"
else
  if [[ "$#" -ne 3 ]]; then
    usage
  fi
  TAG="$1"
  COMMIT_SHA="$2"
  ASSETS_DIR="$3"
fi

if [[ -z "$TAG" ]]; then
  echo "Error: tag must not be empty." >&2
  exit 1
fi

list_assets() {
  gh release view "$TAG" --json assets \
    --jq '[.assets[].name | select(. != "SHA256SUMS.txt")] | sort | join("\n")' \
    | tr -d '\r'
}

if [[ "$MODE" == "upload" ]]; then
  if [[ -z "$COMMIT_SHA" ]]; then
    echo "Error: commit_sha must not be empty in upload mode." >&2
    exit 1
  fi
  if [[ ! -d "$ASSETS_DIR" ]]; then
    echo "Error: assets directory does not exist: $ASSETS_DIR" >&2
    exit 1
  fi

  files=()
  while IFS= read -r file_path; do
    [[ -n "$file_path" ]] && files+=("$file_path")
  done < <(find "$ASSETS_DIR" -maxdepth 1 -type f | sort)

  if [[ "${#files[@]}" -eq 0 ]]; then
    echo "Error: no regular files found in $ASSETS_DIR" >&2
    exit 1
  fi

  # Race-safe release creation across parallel OS jobs.
  if ! gh release view "$TAG" >/dev/null 2>&1; then
    gh release create "$TAG" --target "$COMMIT_SHA" --title "$TAG" --generate-notes \
      || gh release view "$TAG" >/dev/null 2>&1
  fi

  echo "Uploading ${#files[@]} asset(s) to release $TAG..."
  gh release upload "$TAG" "${files[@]}" --clobber
fi

work_dir=""
cleanup() {
  if [[ -n "$work_dir" && -d "$work_dir" ]]; then
    rm -rf "$work_dir"
  fi
}
trap cleanup EXIT

max_attempts=3
for attempt in $(seq 1 "$max_attempts"); do
  if [[ -n "$work_dir" && -d "$work_dir" ]]; then
    rm -rf "$work_dir"
  fi
  work_dir="$(mktemp -d)"

  assets_raw="$(list_assets)"
  asset_names=()
  if [[ -n "$assets_raw" ]]; then
    while IFS= read -r name; do
      [[ -n "$name" ]] && asset_names+=("$name")
    done < <(printf '%s\n' "$assets_raw")
  fi

  if [[ "${#asset_names[@]}" -eq 0 ]]; then
    echo "No non-SHA256SUMS.txt assets found on release $TAG; nothing to hash."
    exit 0
  fi

  echo "Regenerating SHA256SUMS.txt for $TAG (attempt $attempt/$max_attempts)..."
  for name in "${asset_names[@]}"; do
    gh release download "$TAG" --dir "$work_dir" --clobber --pattern "$name"
  done

  (
    cd "$work_dir"
    LC_ALL=C "${HASH_CMD[@]}" -- "${asset_names[@]}" > SHA256SUMS.txt
  )

  gh release upload "$TAG" "$work_dir/SHA256SUMS.txt" --clobber

  assets_after="$(list_assets)"
  if [[ "$assets_after" == "$assets_raw" ]]; then
    echo "SHA256SUMS.txt updated for $TAG with ${#asset_names[@]} asset(s)."
    exit 0
  fi

  echo "Release asset list changed concurrently on $TAG; retrying..."
  if [[ "$attempt" -lt "$max_attempts" ]]; then
    sleep 2
  fi
done

echo "Warning: release $TAG asset list continued changing after $max_attempts attempts; finalize-checksums will perform a final pass." >&2
exit 0
