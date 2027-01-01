#!/bin/sh
# Installs Depaper as a systemd service, or replaces the program of an
# installation by the one beside this file. Run it as root:
#
#   ./install.sh [<home of the installation>]
#
# The home is /opt/paperless, as in many installations of paperless-ngx. The
# script never changes an existing paperless.conf and never touches the folders
# data, media and consume of an existing installation.
set -eu
umask 022
export LC_ALL=C

fail() {
    echo "install.sh: $*" >&2
    exit 1
}

account=paperless
units=/usr/local/lib/systemd/system
package=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
home=${1:-/opt/paperless}

[ "$#" -le 1 ] || fail "expected at most one folder"
# The path becomes a part of the service file.
case $home in
/*[!A-Za-z0-9/._-]* | [!/]* | */../* | */.. | *//* | */)
    fail "the home must be an absolute path of letters, digits, '.', '_' and '-', without a '/' at the end"
    ;;
esac
[ "$(id -u)" = 0 ] || fail "run this as root"
[ -d /run/systemd/system ] || fail "systemd does not run on this system"
for file in program/depaper program/ptah systemd/depaper.service systemd/depaper.socket build.txt; do
    [ -f "$package/$file" ] || fail "$file is missing beside this script; unpack the whole archive"
done

# A program of another version leaves no file behind, so the folder changes as a
# whole. What does not belong to root is not from this script.
program=$home/program
if [ -e "$program" ] || [ -L "$program" ]; then
    [ ! -L "$program" ] && [ -f "$program/depaper" ] ||
        fail "$program is not the program folder of Depaper; choose another home"
    foreign=$(find "$program" ! -user root -print | head -n 5)
    [ -z "$foreign" ] || fail "these files in $program are not from Depaper, and an update would delete them. Move them first:
$foreign"
fi

# Without a configuration this is a new installation. If files of another one are
# here, a new key would make a part of them unreadable.
is_new=
if [ ! -e "$home/paperless.conf" ] && [ ! -e /etc/paperless.conf ] && [ ! -e /usr/local/etc/paperless.conf ]; then
    is_new=yes
    for folder in data media consume; do
        [ ! -e "$home/$folder" ] ||
            fail "$home/$folder exists, but there is no $home/paperless.conf. Put the configuration of this installation there first"
    done
fi

mkdir -p "$home"
new=$home/program.new
old=$home/program.old
if [ ! -e "$program" ] && [ -d "$old" ]; then
    # An earlier run ended between the two renames below.
    mv "$old" "$program"
fi
rm -rf "$new" "$old"
cp -R "$package/program" "$new"
chown -R root:root "$new"
find "$new" -type d -exec chmod 755 {} +
find "$new" -type f -exec chmod 644 {} +
chmod 755 "$new/depaper" "$new/ptah"
if ! version=$("$new/depaper" --version 2>&1); then
    rm -rf "$new"
    fail "the program does not start: $version
It needs the loader of musl (package musl on Debian and Ubuntu) and $(sed -n 's/^Platform //p' "$package/build.txt")."
fi

if ! getent passwd "$account" >/dev/null; then
    useradd --system --user-group --home-dir "$home" --no-create-home \
        --shell /usr/sbin/nologin "$account"
    echo "Created the account $account for the service."
fi
if [ -n "$is_new" ]; then
    key=$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')
    (
        umask 077
        printf '%s\n' \
            '# The settings are in docs/settings.md. Keep a copy of this key: without it,' \
            '# nobody can read the stored passwords of mail accounts any more.' \
            "PAPERLESS_SECRET_KEY=$key" >"$home/paperless.conf"
    )
    chown "root:$account" "$home/paperless.conf"
    chmod 640 "$home/paperless.conf"
    for folder in data media consume; do
        install -d -o "$account" -g "$account" -m 700 "$home/$folder"
    done
    echo "Created $home/paperless.conf with a new key, and the folders data, media and consume."
fi

# A socket that stays active would start the service again.
running=
for unit in depaper.socket depaper.service; do
    case $(systemctl show --property ActiveState --value "$unit") in
    active | activating | reloading) running="$running $unit" ;;
    esac
done
systemctl stop depaper.socket depaper.service 2>/dev/null || true
! systemctl --quiet is-active depaper.service || fail "the service does not stop, nothing has changed"
if [ -e "$program" ]; then mv "$program" "$old"; fi
mv "$new" "$program"
rm -rf "$old"

mkdir -p "$units"
for unit in depaper.service depaper.socket; do
    sed "s|/opt/paperless|$home|g" "$package/systemd/$unit" >"$units/$unit"
    chmod 644 "$units/$unit"
    if [ -e "/etc/systemd/system/$unit" ]; then
        echo "/etc/systemd/system/$unit replaces $units/$unit. Remove it, or keep it up to date yourself." >&2
    fi
done
systemctl daemon-reload
echo "Installed $version in $program."
if [ -n "$running" ]; then
    # shellcheck disable=SC2086 # The names of the two units have no spaces.
    systemctl start $running
    echo "Started$running again."
else
    echo "Start it with: systemctl enable --now depaper.service"
fi
