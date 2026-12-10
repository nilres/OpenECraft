#!/usr/bin/env bash
# Prints the build ID of the working tree of the repository: it keys the open cache of project
# folders (crates/openecraft-core/src/store/cache.rs). The commit; changed tracked files and
# untracked files git does not ignore add a hash of the changes, the names of the untracked
# files and their hashes, so that a build of other code never takes the ID of a commit.
# Nothing without git or outside a repository (a build without an ID keeps no cache).
# installer/windows/build.ps1 and installer/mcp/build.py work it out the same way.
#
#   bash installer/build-id.sh
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
commit="$(git -C "$root" rev-parse HEAD 2>/dev/null)" || exit 0
untracked="$(git -C "$root" ls-files --others --exclude-standard)"
if ! git -C "$root" diff --quiet HEAD -- || [ -n "$untracked" ]; then
    changes="$({
        git -C "$root" diff --binary HEAD --
        if [ -n "$untracked" ]; then
            printf '%s\n' "$untracked"
            printf '%s\n' "$untracked" | git -C "$root" hash-object --stdin-paths
        fi
    } | git -C "$root" hash-object --stdin)"
    commit="$commit-dirty-$changes"
fi
echo "$commit"
