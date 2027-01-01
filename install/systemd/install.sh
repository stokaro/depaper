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
export LC_ALL=C PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

fail() {
    echo "install.sh: $*" >&2
    exit 1
}

account=paperless
units=/usr/local/lib/systemd/system
package=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)

[ "$#" -le 1 ] || fail "expected at most one folder"
home=${1:-/opt/paperless}
case $home in
/*) ;;
*) fail "the home must be an absolute path" ;;
esac
# Depaper finds its folders from the real path of the program.
home=$(readlink -m -- "$home")
# The path becomes a part of the service file.
case $home in
/ | *[!A-Za-z0-9/._-]*) fail "the home must have only letters, digits, '.', '_' and '-' in its path" ;;
/home | /home/* | /root | /root/* | /run | /run/* | /tmp | /tmp/* | /var/tmp | /var/tmp/*) fail "the service cannot see $home; choose a folder such as /opt/paperless" ;;
esac
[ "$(id -u)" = 0 ] || fail "run this as root"
[ -d /run/systemd/system ] || fail "systemd does not run on this system"
for file in program/depaper program/ptah systemd/depaper.service systemd/depaper.socket build.txt; do
    [ -f "$package/$file" ] || fail "$file is missing beside this script; unpack the whole archive"
done
chmod 755 "$package/program/depaper" "$package/program/ptah"
version=$("$package/program/depaper" --version 2>&1) ||
    fail "the program does not start: $version
It needs the loader of musl (package musl on Debian and Ubuntu) and $(sed -n 's/^Platform //p' "$package/build.txt")."

# A program of another version leaves no file behind, so its folder goes as a
# whole. First look for what is not from this script.
program=$home/program
if [ -e "$program" ] || [ -L "$program" ]; then
    [ ! -L "$program" ] && [ -f "$program/depaper" ] ||
        fail "$program is not the program folder of Depaper; choose another home"
    foreign=$(
        find "$program" ! -user root -print
        find "$program" -mindepth 1 -maxdepth 1 \
            ! -name depaper ! -name ptah ! -name libpdfium.so ! -name web -print
    )
    [ -z "$foreign" ] || fail "these files in $program are not from Depaper, and an update would delete them. Move them first:
$(echo "$foreign" | sort -u | head -n 5)"
fi

# Without a configuration this is a new installation. If files of another one are
# here, a new key would make a part of them unreadable.
is_new=yes
for file in "$home/paperless.conf" /etc/paperless.conf /usr/local/etc/paperless.conf; do
    # A link can lead to a disk that is not there now.
    if [ -e "$file" ] || [ -L "$file" ]; then is_new=; fi
done
if [ -n "$is_new" ]; then
    for folder in data media consume; do
        [ ! -e "$home/$folder" ] || [ -z "$(ls -A "$home/$folder")" ] ||
            fail "$home/$folder has files, but there is no $home/paperless.conf. Put the configuration of this installation there first"
    done
fi

if ! getent passwd "$account" >/dev/null; then
    if getent group "$account" >/dev/null; then group=--gid=$account; else group=--user-group; fi
    useradd --system "$group" --home-dir "$home" --no-create-home --shell /usr/sbin/nologin "$account"
    echo "Created the account $account for the service."
fi

# In a folder of its own, the service could give root another program during this
# script. So the folder belongs to root, and its group is the one of the service. The
# rights of everybody else stay as they are.
mkdir -p "$home"
before=$(stat -c '%U:%G %a' "$home")
owner=${before%%:*}
if [ "$owner" != root ]; then
    # Usually the old installation runs as the owner, and an own unit can name it.
    chown "root:$(id -gn "$owner")" "$home"
    chmod g+rx,g-w,o-w "$home"
    echo "The folder $home belongs to root now. Before, it had the owner and the mode $before. The folders in it keep their owners."
    if [ "$owner" != "$account" ]; then
        echo "The service runs as $account. If your files belong to $owner, let it run as $owner: systemctl edit depaper.service"
    fi
else
    chmod go-w "$home"
    runuser -u "$account" -- test -x "$home" ||
        fail "the account $account cannot open $home ($before). Give it the right, for example with chmod o+x $home"
fi

stage=$(mktemp -d "$home/.depaper-install.XXXXXX")
running=
clean_up() {
    if [ ! -e "$program" ] && [ -d "$stage/old" ]; then mv "$stage/old" "$program"; fi
    rm -rf "$stage"
    # Only after a failure, because the last step empties it.
    if [ -n "$running" ]; then
        echo "install.sh: the update has not ended. Starting$running again." >&2
        # shellcheck disable=SC2086 # The names of the two units have no spaces.
        systemctl start $running
    fi
}
trap clean_up EXIT
trap 'exit 1' HUP INT TERM
cp -R "$package/program" "$stage/program"
chown -R root:root "$stage/program"
find "$stage/program" -type d -exec chmod 755 {} +
find "$stage/program" -type f -exec chmod 644 {} +
chmod 755 "$stage/program/depaper" "$stage/program/ptah"

if [ -n "$is_new" ]; then
    for folder in data media consume; do
        install -d -o "$account" -g "$account" -m 700 "$home/$folder"
    done
    key=$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')
    (
        umask 077
        printf '%s\n' \
            '# The settings are in docs/settings.md. Keep a copy of this key: without it,' \
            '# nobody can read the stored passwords of mail accounts any more.' \
            "PAPERLESS_SECRET_KEY=$key" >"$stage/paperless.conf"
    )
    chown "root:$account" "$stage/paperless.conf"
    chmod 640 "$stage/paperless.conf"
    # The last step. After an interruption, the next run begins again.
    mv "$stage/paperless.conf" "$home/paperless.conf"
    echo "Created $home/paperless.conf with a new key, and the folders data, media and consume."
fi

# A socket that stays active would start the service again.
for unit in depaper.socket depaper.service; do
    case $(systemctl show --property ActiveState --value "$unit") in
    active | activating | reloading) running="$running $unit" ;;
    esac
done
if [ -n "$running" ]; then echo "Stopping$running. This can take some minutes."; fi
systemctl stop depaper.socket depaper.service 2>/dev/null || true
for unit in depaper.socket depaper.service; do
    case $(systemctl show --property ActiveState --value "$unit") in
    inactive | failed) ;;
    *) fail "$unit does not stop, nothing has changed" ;;
    esac
done
if [ -e "$program" ]; then mv "$program" "$stage/old"; fi
mv "$stage/program" "$program"

mkdir -p "$units"
for unit in depaper.service depaper.socket; do
    sed "s|/opt/paperless|$home|g" "$package/systemd/$unit" >"$units/$unit"
    chmod 644 "$units/$unit"
    if [ -e "/etc/systemd/system/$unit" ]; then
        echo "/etc/systemd/system/$unit replaces $units/$unit. Remove it, or keep it up to date yourself." >&2
    fi
done
systemctl daemon-reload
# What an interrupted run has left.
find "$home" -maxdepth 1 -type d -user root -name '.depaper-install.??????' ! -path "$stage" -exec rm -rf {} +

echo "Installed $version in $program."
for folder in data media consume; do
    [ -d "$home/$folder" ] ||
        echo "There is no folder $home/$folder. Create it for the account of the service, unless the configuration names another one."
done
if [ -n "$running" ]; then
    started=$running
    running=
    # shellcheck disable=SC2086 # The names of the two units have no spaces.
    systemctl start $started
    echo "Started$started again."
else
    echo "The service does not run. Start it with: systemctl enable --now depaper.service"
fi
