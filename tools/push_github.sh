#!/usr/bin/env bash
# Initialize the repository and push to GitHub. The push needs an authenticated
# token; run `gh auth login` first, or set a GITHUB_TOKEN environment variable.
set -euo pipefail
cd "$(dirname "$0")/.."

REMOTE="${REMOTE:-https://github.com/XueGaoCat/OpPhilon.git}"

if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    git init
fi
git config user.name  "OpPhilon"       || true
git config user.email "op@philon.local" || true

git add .
if git diff --cached --quiet; then
    echo "Nothing to commit."
else
    git commit -m "OpPhilon: desktop + Android/iOS cross-compilation, AssetsPack and Phira skin packs"
fi

git remote remove origin 2>/dev/null || true
git remote add origin "$REMOTE"
git branch -M main

if git ls-remote --exit-code "$REMOTE" >/dev/null 2>&1; then
    echo "Remote exists; pushing."
    git push -u origin main
else
    echo "Cannot reach $REMOTE (needs authentication or the repo does not exist)."
    echo "Run: gh auth login  (or export GITHUB_TOKEN=...) then re-run this script."
    exit 1
fi
