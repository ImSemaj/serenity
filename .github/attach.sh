#!/usr/bin/env bash
# Adds files to the release for this tag. The release is usually published by hand on GitHub, which is what creates the tag.
# Usage: attach.sh <update list> <files...>
set -euo pipefail

if [ "v$(node -p 'require("./package.json").version')" != "$GITHUB_REF_NAME" ]; then
  echo "::error::The tag $GITHUB_REF_NAME doesn't match the version in package.json."
  exit 1
fi

list=$1
shift
gh release view "$GITHUB_REF_NAME" > /dev/null 2>&1 || gh release create "$GITHUB_REF_NAME" --title "Serenity ${GITHUB_REF_NAME#v}" --generate-notes
gh release upload "$GITHUB_REF_NAME" "$@" --clobber
# Last, because Serenity offers an update as soon as this one is there.
gh release upload "$GITHUB_REF_NAME" "$list" --clobber
