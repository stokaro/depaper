#!/bin/bash
# Collects the license texts of the Go modules in a program. The program itself
# has the list of its modules with their checksums.
#
#   tools/go-licenses.sh <program> <file>
#
# It needs Go and the network. It fails if a module has no text or another
# checksum than the program says.
set -euo pipefail

program=$(realpath "$1")
output=$(realpath "$(dirname "$2")")/$(basename "$2")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# A go.mod in the working directory would change what `go mod download` does.
mkdir "$work/empty" "$work/texts"
cd "$work/empty"

# A line with "=>" replaces the module before it.
go version -m "$program" | awk -F "\t" '
    $2 == "dep" { if (line) print line; line = $3 "@" $4 " " $5 }
    $2 == "=>" { line = $3 "@" $4 " " $5 }
    END { print line }
' >"$work/modules"

# The program contains it too, and it has known weaknesses like every module.
library=$(go version "$program" | sed -n 's/.*: go\([0-9][0-9.]*\).*/\1/p')
[ -n "$library" ] || { echo "The program does not name its version of Go." >&2; exit 1; }

value() { sed -n "s/^\t\"$1\": \"\(.*\)\",\{0,1\}$/\1/p" <<<"$answer"; }

# The network can fail for a moment. The answer has the reason then.
download() { # module
    local try
    for try in 1 2 3 4 5; do
        if answer=$(go mod download -json "$1"); then return; fi
        echo "Try $try to get $1 failed: $(value Error)" >&2
        [ "$try" = 5 ] || sleep $((try * 2))
    done
    return 1
}

while read -r module sum; do
    download "$module"
    if [ -z "$sum" ] || [ "$(value Sum)" != "$sum" ]; then
        echo "$module does not have the checksum in the program." >&2
        exit 1
    fi
    found=no
    while read -r file; do
        # Other licenses, such as the MPL, name the GPL only inside a sentence.
        if grep -Eq "^\s*GNU (LESSER |AFFERO |LIBRARY )?GENERAL PUBLIC LICENSE\s*$" "$file"; then
            echo "$module has a license of GNU in ${file##*/}. The image must not contain it." >&2
            exit 1
        fi
        name=$(sha256sum "$file" | cut -c1-64)
        cp "$file" "$work/texts/$name"
        echo "$module" >>"$work/texts/$name.modules"
        found=yes
    done < <(find "$(value Dir)" -maxdepth 1 -type f \( -iname "licen[cs]e*" -o -iname "copying*" \
        -o -iname "copyright*" -o -iname "notice*" -o -iname "patents*" \) | sort)
    if [ $found = no ]; then
        echo "$module has no license text." >&2
        exit 1
    fi
done <"$work/modules"

{
    echo "The Go modules in the program $(basename "$program")"
    echo
    echo "\"go mod download <module>\" gets the source of a module, with the name and the"
    echo "version as they are here."
    echo
    cut -d " " -f 1 "$work/modules"
    line=$(printf "=%.0s" $(seq 78))
    printf "\n%s\n%s\n%s\n\n" "$line" "the standard library of Go $library" "$line"
    cat "$(go env GOROOT)/LICENSE"
    for modules in "$work"/texts/*.modules; do
        printf "\n%s\n%s\n%s\n\n" "$line" "$(cat "$modules")" "$line"
        cat "${modules%.modules}"
    done
} >"$output"
echo "$(wc -l <"$work/modules") modules"
