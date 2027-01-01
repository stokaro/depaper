#!/usr/bin/env bash
# Looks for known weaknesses in the software of an image, and fails for a serious one.
#
#   tools/known-weaknesses.sh <file of cargo xtask sbom>...
#
# Grype compares the list with public databases on this computer and sends nothing of it
# away. image/accepted-weaknesses.yaml has the findings that do not count, with reasons.
set -euo pipefail

version=0.124.0
root=$(cd "$(dirname "$0")/.." && pwd)
directory=$root/target/grype-$version
case $(uname -sm) in
"Linux x86_64") platform=linux_amd64 sum=eac3d7bfde660dcf286c32da3e470e1dd957fe5fe31bf4b32967587b35fb28fe ;;
"Linux aarch64") platform=linux_arm64 sum=aa47fcf12b17facbb55c7d620ce2eb819e2bc4a2fd3f1b5a67c416532cb5f145 ;;
"Darwin arm64") platform=darwin_arm64 sum=0b7a3ebc5060c8b5d45c3f888c8d51c7d07b722326618c4bd3b1cfcffc5ed2e8 ;;
*) echo "There is no checksum for $(uname -sm)" >&2; exit 1 ;;
esac
if [[ ! -x $directory/grype ]]; then
    mkdir -p "$directory"
    curl --fail --silent --show-error --location --retry 5 --output "$directory/grype.tar.gz" \
        "https://github.com/anchore/grype/releases/download/v$version/grype_${version}_$platform.tar.gz"
    echo "$sum  $directory/grype.tar.gz" | shasum -a 256 -c - >/dev/null
    tar -xzf "$directory/grype.tar.gz" -C "$directory" grype
    rm "$directory/grype.tar.gz"
fi
export GRYPE_CHECK_FOR_APP_UPDATE=false
# Without a file of its own, Grype reads one from the working directory or the home.
echo "{}" >"$directory/nothing.yaml"
look() { "$directory/grype" --config "$1" --fail-on high --quiet "sbom:$2"; }

# The old parts here have serious weaknesses. If Grype does not find one of them, its data
# or this list is wrong, and then its silence about an image says nothing.
while read -r name number reference; do
    case $reference in
    cpe:*) kind=SECURITY type=cpe23Type ;;
    *) kind=PACKAGE-MANAGER type=purl ;;
    esac
    cat >"$directory/old.json" <<END
{"spdxVersion": "SPDX-2.3", "dataLicense": "CC0-1.0", "SPDXID": "SPDXRef-DOCUMENT",
 "name": "old", "documentNamespace": "https://example.org/old",
 "creationInfo": {"created": "2027-01-01T00:00:00Z", "creators": ["Tool: test"]},
 "packages": [{"SPDXID": "SPDXRef-Old", "name": "$name", "versionInfo": "$number",
  "downloadLocation": "NOASSERTION", "filesAnalyzed": false,
  "externalRefs": [{"referenceCategory": "$kind", "referenceType": "$type",
   "referenceLocator": "$reference"}]}]}
END
    status=0
    look "$directory/nothing.yaml" "$directory/old.json" >/dev/null 2>&1 || status=$?
    if [[ $status != 2 ]]; then
        echo "Grype does not find the known weaknesses of $name $number, it ended with $status" >&2
        exit 1
    fi
done <<'END'
openssl-src 111.10.0+1.1.1g pkg:cargo/openssl-src@111.10.0+1.1.1g
golang.org/x/crypto v0.16.0 pkg:golang/golang.org/x/crypto@v0.16.0
lodash 4.17.11 pkg:npm/lodash@4.17.11
openssl 3.5.0-r0 pkg:apk/alpine/openssl@3.5.0-r0?distro=alpine-3.25
stdlib 1.22.0 pkg:golang/stdlib@1.22.0
curl 7.80.0 cpe:2.3:a:haxx:curl:7.80.0:*:*:*:*:*:*:*
sqlite 3.38.0 cpe:2.3:a:sqlite:sqlite:3.38.0:*:*:*:*:*:*:*
END

for list in "$@"; do
    echo "Known weaknesses in $list:"
    status=0
    look "$root/image/accepted-weaknesses.yaml" "$list" || status=$?
    case $status in
    0) ;;
    2)
        echo "A serious weakness is known. Update the part, or give the reason in" \
            "image/accepted-weaknesses.yaml why nobody can use it here." >&2
        exit 1
        ;;
    *)
        echo "Grype could not read the list, it ended with $status" >&2
        exit 1
        ;;
    esac
done
