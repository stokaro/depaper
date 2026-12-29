#!/bin/sh
# No daemon. Use the actual Compose parser, then record how the wizard would start a server.
set -eu
context=${1:?Pass a Docker context for compose config}
cd "$(dirname "$0")"
here=$PWD
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for system in sqlite postgres mariadb; do
    for office in '' -office; do
        file="$system$office.yaml"
        docker --context "$context" compose --env-file /dev/null -p test -f "$file" config > "$work/rendered"
        grep -q 'PAPERLESS_SECRET_KEY_FILE:' "$work/rendered"
        if [ -n "$office" ]; then enabled=true; else enabled=false; fi
        grep -q "PAPERLESS_TIKA_ENABLED: \"$enabled\"" "$work/rendered"
        for folder in data media consume export; do
            grep -q "target: /usr/src/paperless/$folder$" "$work/rendered"
        done
        if [ "$system" != sqlite ]; then
            grep -q 'PAPERLESS_DBPASS_FILE:' "$work/rendered"
            grep -q "image: $system:" "$work/rendered"
        fi
    done
done

cat > "$work/docker" <<'EOF'
#!/bin/sh
set -eu
[ "$1" = --context ] && [ "$2" = trial ] || exit 7
case "$3" in
    compose|image) ;;
    context) echo unix:///trial.sock; exit 0 ;;
    *) exit 7 ;;
esac
printf '%s\n' "$*" >> "$CALLS"
case "$*" in *createsuperuser*) exit "${FAIL_ACCOUNT:-0}";; esac
EOF
chmod +x "$work/docker"
export PATH="$work:$PATH" CALLS="$work/calls"
cd "$work"
wizard() { sh "$here/install.sh" trial "$@"; }
defaults() {
    # Address, port, time zone, database, office, OCR, UID, GID, folders, account, email.
    printf '\n\n\n\n\n\n\n\n\n\n\ny\n'
}
defaults | wizard first
test -s first/compose.yaml
test -s first/.env
grep -qx '[*]' first/.gitignore
grep -q DEPAPER first/.env
if grep -Eiq 'password|superuser|admin|secret' first/.env; then exit 1; fi
grep -q 'run --rm webserver createsuperuser' calls
grep -q 'up .*--wait' calls
cp first/.env original
cp calls before
printf 'n\n' | wizard first/
cmp original first/.env
cmp calls before
{ printf 'y\n'; defaults; } | wizard first/
test -f first-*/.env
cmp original first/.env

# mkdir follows physical components. cd must enter that same directory.
mkdir -p real/child archive
ln -s real/child link
printf 'keep\n' > archive/.env
defaults | wizard link/../archive
grep -qx keep archive/.env
test ! -e archive/compose.yaml
test -s real/archive/compose.yaml
grep -q 'run --rm webserver depaper migrate' calls
defaults | wizard second
if cmp -s first/.env second/.env; then exit 1; fi

: > calls
if defaults | FAIL_ACCOUNT=1 wizard third; then exit 1; fi
if grep -q ' up ' calls; then exit 1; fi
printf '127.0.0.1\n8765\nEurope/Berlin\nmariadb\ny\ndeu+eng\n1010\n1011\n\npat\n\ny\n' | wizard fourth
grep -q 8765 fourth/.env
grep -q 'deu+eng' fourth/.env
cmp "$here/mariadb-office.yaml" fourth/compose.yaml
printf '\n\n\n\n\neng+chi_tra\n\n\ny\n\n\nscans\n\n\n\ny\n' | wizard local
test -d local/scans
grep -qx 'DEPAPER_DOWNLOAD=chi-tra' local/.env
for id in u g; do
    number=$(id -"$id")
    if [ "$number" = 0 ]; then number=1000; fi
    grep -iqx "DEPAPER_${id}ID=$number" local/.env
done
: > calls
if printf '\n0\n' | wizard invalid; then exit 1; fi
test ! -e invalid
test ! -s calls
HOME=$work
export HOME
defaults | wizard
test -s "$HOME/depaper/.env"
echo "All six configurations and the installation prompts passed."
