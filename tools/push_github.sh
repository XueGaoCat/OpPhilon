#!/usr/bin/env bash
# Run from any directory. Authentication uses Git, gh or GITHUB_TOKEN.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ -f Cargo.toml && -f .gitignore ]] || { echo "Missing project root or .gitignore" >&2; exit 1; }
[[ -e .git ]] || git init -b master
branch=$(git branch --show-current)
[[ -n "$branch" ]] || { echo "Check out a branch before pushing" >&2; exit 1; }

if url=$(git remote get-url --push origin 2>/dev/null); then
    if [[ -n "${REMOTE:-}" && "$REMOTE" != "$url" ]]; then
        echo "Existing origin differs from REMOTE. Check git remote -v before pushing." >&2
        exit 1
    fi
else
    url=${REMOTE:-https://github.com/XueGaoCat/OpPhilon.git}
    git remote add origin "$url"
fi

git add -A -- .
if git diff --cached --quiet; then
    echo 'Nothing to commit.'
else
    [[ $? == 1 ]] || exit 1
    git commit -m "${MESSAGE:-OpPhilon: update sources and mobile builds}"
fi

auth=()
if [[ "$url" == https://github.com/* ]]; then
    if [[ -n "${GITHUB_TOKEN:-}" ]]; then
        basic=$(printf 'x-access-token:%s' "$GITHUB_TOKEN" | base64 | tr -d '\r\n')
        export OPPHILON_GIT_AUTH="Authorization: Basic $basic"
        auth=(--config-env=http.https://github.com/.extraheader=OPPHILON_GIT_AUTH)
    elif command -v gh >/dev/null; then
        auth=(-c 'credential.https://github.com.helper=!gh auth git-credential')
    fi
fi
git "${auth[@]}" push -u origin "$branch"
