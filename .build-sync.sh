#!/bin/bash
# usage: .sync.sh <token> <branch> — fetch branch from GitHub and check it out
cd ~/AltShim || exit 1
GIT_TOKEN="$1" git fetch --quiet "https://x-access-token:$1@github.com/iBlazeX/AltShim.git" "+$2:build" || exit 1
git checkout --quiet -B build FETCH_HEAD
git reset --hard --quiet FETCH_HEAD
git log --oneline -1
