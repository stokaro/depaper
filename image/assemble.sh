#!/bin/sh
# Adds to the folder of the image what no other stage has: the C library, the data
# of the system, the user, and the other names of the programs.
#
#   image/assemble.sh <folder> <file for the versions>
#
# It runs in Alpine Linux. Its packages have no license texts, so this has a note
# for two of them, and image/licenses/system has the text of musl.
set -eu

image=$1
versions=$(realpath "$2")
licenses=$image/usr/share/licenses/depaper

cd "$image"
# Some archives have files that belong to other numbers or that a group can
# change, and only root can read what the build has downloaded.
chown -R 0:0 .
chmod -R u=rwX,go=rX .
mkdir -p dev etc/ssl/certs proc root run sys tmp usr/lib usr/local/sbin var/tmp
chmod 700 root
chmod 1777 tmp var/tmp
ln -s bin usr/sbin
for folder in bin lib sbin; do ln -s "usr/$folder" "$folder"; done
ln -s /run var/run

cp /lib/ld-musl-*.so.1 usr/lib/
cp -r /usr/share/zoneinfo usr/share/
cp -L /etc/ssl/certs/ca-certificates.crt etc/ssl/certs/
ln -s certs/ca-certificates.crt etc/ssl/cert.pem

# The home of the user has the folders of the archive in it. The home itself stays
# with root: otherwise the user could replace a folder in it with a link, or write
# `paperless.conf`, and the next start as root would follow that.
cat >etc/passwd <<END
root:x:0:0:root:/root:/bin/bash
paperless:x:1000:1000::/usr/src/paperless:/bin/bash
nobody:x:65534:65534:nobody:/nonexistent:/usr/bin/false
END
cat >etc/group <<END
root:x:0:
paperless:x:1000:
nogroup:x:65534:
END
# Nobody signs in with a password here.
for user in root paperless nobody; do echo "$user:*::0:::::"; done >etc/shadow
chmod 600 etc/shadow
mkdir -p usr/src/paperless/src
for folder in data media consume export .gnupg; do
    mkdir "usr/src/paperless/$folder"
    chown 1000:1000 "usr/src/paperless/$folder"
done
chmod 700 usr/src/paperless/.gnupg

# The program looks at the name that somebody calls it by.
for name in depaper convert_mariadb_uuid createsuperuser document_archiver document_consumer \
    document_create_classifier document_exporter document_fuzzy_match document_importer \
    document_index document_llmindex document_renamer document_retagger document_sanity_checker \
    document_thumbnails mail_fetcher manage_superuser prune_audit_logs python3; do
    ln -s ../lib/depaper/depaper "usr/local/bin/$name"
done

# Several programs have the same names. The first one that comes here wins.
names() { # program names...
    program=$1
    shift
    for name in "$@"; do
        [ -e "usr/bin/$name" ] || [ -L "usr/bin/$name" ] || ln -s "$program" "usr/bin/$name"
    done
}
names dash sh
names gzip gunzip zcat
names grep egrep fgrep
names diffutils cmp diff
names apt-get apt
# shellcheck disable=SC2046 # Each word is a name.
names coreutils $(usr/bin/coreutils --list)
# shellcheck disable=SC2046
names toybox $(usr/bin/toybox)

mkdir -p "$licenses/system"
ln -s /usr/local/lib/depaper/web/licenses "$licenses/web"
cat >"$licenses/system/tzdata.txt" <<END
The files in /usr/share/zoneinfo come from the time zone database of IANA, which
is in the public domain: https://www.iana.org/time-zones
END
cat >"$licenses/system/ca-certificates.txt" <<END
/etc/ssl/certs/ca-certificates.crt has the certificates of the program of Mozilla.
The list is under the Mozilla Public License 2.0, https://mozilla.org/MPL/2.0/.
Its source is certdata.txt of https://hg.mozilla.org/projects/nss. The script that
makes the file from it is a part of curl, under the license of curl.
END

version() { apk list --installed "$1" | sed "s/^$1-//; s/ .*//"; }
cat >"$versions" <<END
musl $(version musl) https://musl.libc.org
tzdata $(version tzdata) https://www.iana.org/time-zones
ca-certificates $(version ca-certificates-bundle) https://gitlab.alpinelinux.org/alpine/ca-certificates
END
