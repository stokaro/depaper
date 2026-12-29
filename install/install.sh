#!/bin/sh
# A new archive. Never take over an existing directory, volume or database.
set -eu
umask 077
unset CDPATH
source_dir=$(cd -P "$(dirname "$0")" && pwd -P)
context=${1:?Usage: sh install/install.sh DOCKER_CONTEXT [NEW_DIRECTORY]}
destination=${2:-$HOME/depaper}
case $destination in /*) ;; *) destination=$PWD/$destination ;; esac

fail() { printf '%s\n' "$1" >&2; exit 1; }
ask() {
    printf '%s [%s] ' "$1" "$2" >&2
    IFS= read -r answer || fail "No answer. Installation stopped."
    printf '%s' "${answer:-$2}"
}
confirmed() {
    case $1 in
        y|Y|yes|Yes) return 0 ;;
        n|N|no|No) return 1 ;;
        *) fail "Please answer yes or no." ;;
    esac
}
number() {
    case $1 in ''|0*|*[!0-9]*) fail "Expected a positive whole number." ;; esac
    [ "${#1}" -le 10 ] && [ "$1" -le "$2" ] || fail "The largest permitted value is $2."
}
engine() { docker --context "$context" "$@"; }

# mkdir and cd must follow symbolic links and .. in the same order.
leaf=$(basename "$destination")
case $leaf in /|.|..) fail "Choose a new directory." ;; esac
parent=$(cd -P "$(dirname "$destination")" && pwd -P) || fail "No such parent directory."
destination=$parent/$leaf

# A fresh project name also separates volumes in directories with the same base name.
suffix=$(od -An -N12 -tx1 /dev/urandom | tr -d ' \n')
[ "${#suffix}" -eq 24 ] || fail "Could not choose a new project name."
project=depaper-$suffix
if [ -e "$destination" ] || [ -L "$destination" ]; then
    echo "$destination exists. It will stay as it is."
    if ! confirmed "$(ask "Install beside it in $destination-$suffix?" n)"; then exit 0; fi
    destination=$destination-$suffix
fi

echo "Use invented documents only. The server is still in development."
address=$(ask "IPv4 address on the Docker host to listen on" 127.0.0.1)
printf '%s\n' "$address" | awk -F '[.]' '
    NF != 4 { exit 1 }
    { for (i = 1; i <= 4; i++) if ($i !~ /^[0-9]+$/ || $i ~ /^0[0-9]/ || $i > 255) exit 1 }
' || fail "Expected an IPv4 address."
port=$(ask "Port" 8000)
number "$port" 65535
zone=$(ask "Time zone, for example Europe/Prague" UTC)
case $zone in *[!A-Za-z0-9_+/-]*|/*) fail "Invalid time zone." ;; esac
system=$(ask "Database (sqlite, postgres or mariadb)" sqlite)
case $system in sqlite|postgres|mariadb) ;; *) fail "Unknown database." ;; esac
office=no
if confirmed "$(ask "Read office files?" y)"; then office=yes; fi
languages=$(ask "OCR languages, for example eng+deu" eng)
case $languages in *[!A-Za-z0-9_+/]*|+*|*+|*++*) fail "Invalid OCR language list." ;; esac
download=$(awk -v wanted="$languages" '
    { code[$2] = $1 }
    END {
        count = split(wanted, names, "[+]")
        for (i = 1; i <= count; i++) {
            name = names[i]
            if (!(name in code)) exit 1
            if (name !~ /^(eng|deu|fra|ita|spa)$/) {
                printf "%s%s", space, code[name]
                space = " "
            }
        }
    }
' "$source_dir/../apps/depaper/src/languages.txt") || fail "Unknown OCR language."
uid=$(id -u)
gid=$(id -g)
if [ "$uid" = 0 ]; then uid=1000; fi
if [ "$gid" = 0 ]; then gid=1000; fi
uid=$(ask "User ID in the container" "$uid")
gid=$(ask "Group ID in the container" "$gid")
number "$uid" 2147483647
number "$gid" 2147483647
data=data media=media consume=consume export_dir=export
folder() {
    name=$(ask "New subfolder for $1" "$1")
    case $name in [.-]*|*[!A-Za-z0-9_.-]*|parts|compose.yaml) fail "Choose a simple folder name." ;; esac
    printf './%s' "$name"
}
if confirmed "$(ask "Use new folders in $destination instead of Docker volumes? Requires a local engine." n)"; then
    case $(engine context inspect "$context" --format '{{.Endpoints.docker.Host}}') in
        unix://*) ;;
        *) fail "With a remote engine, keep the default Docker volumes." ;;
    esac
    data=$(folder data)
    media=$(folder media)
    consume=$(folder consume)
    export_dir=$(folder export)
    [ "$(printf '%s\n' "$data" "$media" "$consume" "$export_dir" | tr '[:upper:]' '[:lower:]' | sort -u | wc -l)" -eq 4 ] ||
        fail "Each folder must have a different name."
fi
account=$(ask "First administrator" admin)
email=$(ask "Email address (optional)" "")
image=${DEPAPER_IMAGE:-depaper:local}
case $image in -*|*[!a-zA-Z0-9._:/-]*) fail "Invalid local image name." ;; esac
cat <<EOF
New installation in $destination
Docker context $context, image $image
Listen on $address:$port, time zone $zone
Database $system, office files $office, OCR $languages
User ID $uid, group ID $gid
Data $data, media $media, imports $consume, exports $export_dir
Administrator $account $email
EOF
case $address in 127.*) ;; *) echo "Other computers may reach this address over unencrypted HTTP." ;; esac
confirmed "$(ask "Install?" n)" || exit 0

if ! engine image inspect "$image" >/dev/null 2>&1; then
    echo "Building $image from this checkout."
    engine build --file "$source_dir/../image/Dockerfile" --tag "$image" "$source_dir/.."
fi
mkdir "$destination"
cd -P "$destination"
printf '*\n' > .gitignore
cp -R "$source_dir/parts" .
file=$system
if [ "$office" = yes ]; then file=$system-office; fi
cp "$source_dir/$file.yaml" compose.yaml
if [ "$data" != data ]; then mkdir "$data" "$media" "$consume" "$export_dir"; fi

# A shell variable would win over the answers in .env.
unset DEPAPER_IMAGE DEPAPER_ADDRESS DEPAPER_PORT DEPAPER_ZONE DEPAPER_OCR DEPAPER_DOWNLOAD
unset DEPAPER_UID DEPAPER_GID DEPAPER_DATA DEPAPER_MEDIA DEPAPER_CONSUME DEPAPER_EXPORT
cat > .env <<EOF
COMPOSE_PROJECT_NAME=$project
DEPAPER_IMAGE=$image
DEPAPER_ADDRESS=$address
DEPAPER_PORT=$port
DEPAPER_ZONE=$zone
DEPAPER_OCR=$languages
DEPAPER_DOWNLOAD=$download
DEPAPER_UID=$uid
DEPAPER_GID=$gid
DEPAPER_DATA=$data
DEPAPER_MEDIA=$media
DEPAPER_CONSUME=$consume
DEPAPER_EXPORT=$export_dir
EOF

compose() { engine compose -p "$project" --file compose.yaml --env-file .env "$@"; }
compose config --quiet
# Compose run leaves the port closed. The command itself reads the password
# twice from the terminal. It never passes through the installer.
compose run --rm webserver depaper migrate
compose run --rm webserver createsuperuser --username="$account" --email="$email"
compose up -d --wait
if [ "$address" = 0.0.0.0 ]; then address=127.0.0.1; fi
echo "Open http://$address:$port/ on the Docker host and sign in as $account."
