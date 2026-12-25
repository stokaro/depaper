#!/bin/sh
# The packages of other projects in the server, for `image/Dockerfile`.
#
#   dependencies.sh build    compiles them, and leaves only what the next steps need
#   dependencies.sh times    makes Cargo see which of them are up to date
set -eu

sources=$CARGO_HOME/git
packages=$CARGO_HOME/registry

# Other packages contain these two, see `[patch]` in Cargo.toml. Cargo takes a file
# as changed if it is newer than the last build, and each checkout gives all files a
# new time. So a file with the content of the last build gets an old time here, and
# every other file gets the time of now.
own_files() {
    find crates/last-font crates/sheet-pdf crates/processing/fonts -type f -exec sha256sum {} +
}

times() {
    own_files | while read -r sum file; do
        if grep -qxF "$sum  $file" target/own-files 2>/dev/null; then
            touch -d "2000-01-01 00:00" "$file"
        else
            touch "$file"
        fi
    done
}

# Cargo needs of a repository only the commit, if the files are there. ArcForge has
# 900 MB of pictures, and the repositories have everything once more.
keep_sources() {
    rm -rf "$sources/db"
    for files in "$sources"/checkouts/*/*; do
        commit=$(git -C "$files" rev-parse HEAD)
        if ! grep -qF "#$commit\"" Cargo.lock; then
            rm -rf "$files"
            continue
        fi
        git -C "$files" cat-file commit "$commit" >/tmp/commit
        repository=$sources/db/$(basename "${files%/*}")
        [ -d "$repository" ] || git init --quiet --bare "$repository"
        rm -rf "$files/.git" "$files/screenshots"
        git init --quiet "$files"
        # Without a name for the commit in the repository, Cargo gets a newer one
        # complete, and not only the difference.
        for place in "$repository" "$files/.git"; do
            git --git-dir "$place" hash-object -t commit -w --stdin </tmp/commit >/dev/null
        done
        git -C "$files" update-ref --no-deref HEAD "$commit"
    done

    awk -F '"' '/^name = / { name = $2 } /^version = / { print name "-" $2 ".crate" }' \
        Cargo.lock >/tmp/packed
    for file in "$packages"/cache/*/*.crate; do
        grep -qxF "${file##*/}" /tmp/packed || rm "$file"
    done
}

# Fails here if a source is missing, and not in each build that uses the result.
check() {
    rm -rf "$packages/src"
    cargo tree --offline --locked --package depaper --edges normal,build >/dev/null
    # Cargo unpacks the packages again, with the same times.
    rm -rf "$packages/src"
}

case $1 in
times)
    times
    ;;
build)
    times
    cargo build --release --locked --package depaper
    # The packages of Depaper itself were empty here.
    rm -rf target/release/build/depaper*
    own_files >target/own-files
    keep_sources
    check
    ;;
esac
