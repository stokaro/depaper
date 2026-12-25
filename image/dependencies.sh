#!/bin/sh
# The packages of other projects in the server, for `image/Dockerfile`.
#
#   dependencies.sh build    compiles them, and leaves only what this build uses
#   dependencies.sh times    makes Cargo see which of them are up to date
#
# The build can begin with the result of an older one. Cargo decides then what it
# compiles again. Nothing of the older build stays that this one does not use, so
# the result has the same files with and without it, and does not grow.
set -eu

build=target/release/build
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

# Compares what is left with what Cargo itself names. A mistake above would only
# make each later build slow, and nobody would see it. So the build stops here if a
# source is missing, a package has fewer libraries than versions, or a file of a
# result is gone.
check() {
    rm -rf "$packages/src"
    cargo tree --offline --locked --package depaper --edges normal,build --prefix none \
        --format "{p}" >/tmp/tree
    # Without the packages of Depaper itself, and without the sign for a repetition.
    grep -v "^depaper" /tmp/tree | sed 's/ (\*)$//' | sort -u >/tmp/expected
    cut -d ' ' -f 1 /tmp/expected | uniq -c >/tmp/versions
    while read -r versions name; do
        # A macro is a library that the compiler loads. A build script and its result
        # have folders of their own, without a library.
        libraries=$(find "$build/$name" -path "*/out/lib*" \( -name "*.rlib" -o -name "*.so" \) |
            sed 's|/[^/]*$||' | sort -u | wc -l)
        if [ "$libraries" -lt "$versions" ]; then
            echo "$name has $versions versions and $libraries libraries" >&2
            exit 1
        fi
    done </tmp/versions
    # One version can have several libraries, with different features.
    grep -o "\"/[^\"]*/$build/[^\"]*" /tmp/units | tr -d '"' | sort -u >/tmp/files
    while read -r file; do
        case $file in */"$build"/depaper*) continue ;; esac
        if [ ! -e "$file" ]; then
            echo "$file is gone" >&2
            exit 1
        fi
    done </tmp/files
    echo "kept $(wc -l </tmp/expected) packages"
    # Cargo unpacks the packages again, with the same times.
    rm -rf "$packages/src"
}

case $1 in
times)
    times
    ;;
build)
    times
    cargo build --release --locked --package depaper \
        --message-format json-render-diagnostics >/tmp/units
    grep -o "/$build/[^/\"]*/[0-9a-f]*" /tmp/units >/tmp/used
    # The packages of Depaper itself were empty here.
    for unit in "$build"/*/*; do
        case $unit in "$build"/depaper*) rm -rf "$unit" && continue ;; esac
        grep -qxF "/$unit" /tmp/used || rm -rf "$unit"
    done
    own_files >target/own-files
    keep_sources
    check
    ;;
esac
