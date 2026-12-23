#!/bin/bash
# Tests the image from outside, as a user of Docker sees it.
#
#   docker build --file image/Dockerfile --tag depaper .
#   image/test/run.sh [image] [test...]
#
# Without names, all tests run. It works with a server on another machine too,
# because it opens no port and mounts no folder. In the end it removes what it
# made.
#
# The scripts in single quotes run in a container.
# shellcheck disable=SC2016
set -euo pipefail
cd "$(dirname "$0")"

image=${1:-depaper}
shift || true
tests=("$@")
run=depaper-image-test-$$
home=/usr/src/paperless
password=$(openssl rand -hex 20)
secret=$(openssl rand -hex 32)

compose() {
    DEPAPER_IMAGE=$image SECRET=$secret PASSWORD=$password \
        docker compose --file compose.yaml --project-name "$run-compose" --progress quiet "$@"
}

cleanup() {
    compose down --volumes 2>&1
    docker ps --all --quiet --filter "label=run=$run" | while read -r id; do
        docker rm --force --volumes "$id"
    done
    docker volume ls --quiet --filter "label=run=$run" | while read -r name; do
        docker volume rm "$name"
    done
} >/dev/null
trap cleanup EXIT

fail() {
    echo "FAILED: $*" >&2
    exit 1
}

equal() { # what, expected, found
    [ "$2" = "$3" ] || fail "$1 is \"$3\" and not \"$2\""
}

contains() { # text, part
    [[ $1 == *"$2"* ]] || fail "\"$2\" is not in: $1"
}

# The empty variables are what a compose file passes on for missing values.
start() { # name, options...
    local name=$run-$1
    shift
    docker run --detach --name "$name" --label "run=$run" \
        --env PAPERLESS_SECRET_KEY="$secret" --env PAPERLESS_ADMIN_USER=admin \
        --env PAPERLESS_ADMIN_PASSWORD="$password" --env PAPERLESS_URL= "$@" "$image" >/dev/null
}

log() { # name
    docker logs "$run-$1" 2>&1
}

healthy() { # name
    local status
    for _ in $(seq 120); do
        status=$(docker inspect --format '{{.State.Status}} {{.State.Health.Status}}' "$run-$1")
        case $status in
        "running healthy") return ;;
        running*) sleep 1 ;;
        *) break ;;
        esac
    done
    log "$1" >&2
    fail "$1 is not healthy: $status"
}

inside() { # name, command...
    local name=$run-$1
    shift
    docker exec "$name" "$@"
}

volume() { # name
    docker volume create --label "run=$run" "$run-$1" >/dev/null
}

# A shell as root that sees a volume in /files, without the start of Depaper.
shell() { # volume, script
    docker run --rm --label "run=$run" --volume "$run-$1:/files" --entrypoint bash "$image" \
        -c "$2"
}

status_of() { # name, address, options of curl...
    local name=$1 address=$2
    shift 2
    inside "$name" curl --silent --output /dev/null --write-out '%{http_code}' "$@" "$address"
}

# The user IDs, the group IDs, the other groups and the rights of the server.
user_of() { # name
    inside "$1" bash -c '
        for process in /proc/[0-9]*; do
            if tr "\0" " " <$process/cmdline | grep -q "^/usr/local/lib/depaper/depaper serve"; then
                awk "/^Uid:/ { uid = \$2 \" \" \$3 \" \" \$4 \" \" \$5 }
                    /^Gid:/ { gid = \$2 \" \" \$3 \" \" \$4 \" \" \$5 }
                    /^Groups:/ { groups = \$2 }
                    /^CapEff:/ { print uid \", \" gid \", \" groups \", \" \$2 }" \
                    $process/status
            fi
        done'
}

test_starts_without_a_network_and_stops() {
    start offline --network none
    healthy offline
    equal "the start page" 200 "$(status_of offline http://localhost:8000/ --location)"
    local api=http://localhost:8000/api/documents/
    equal "the API" 200 "$(status_of offline "$api" --user "admin:$password")"
    equal "the API without a user" 401 "$(status_of offline "$api")"
    equal "the owner" paperless:paperless \
        "$(inside offline stat --format %U:%G $home/data/depaper.sqlite3)"
    equal "the mode of the keys" 700 "$(inside offline stat --format %a $home/.gnupg)"
    contains "$(inside offline cat /proc/1/cmdline | tr '\0' ' ')" tini
    contains "$(inside offline sh -c 'cat /proc/[0-9]*/cmdline | tr "\0" "\n"')" \
        /usr/local/lib/depaper/depaper

    local before=$SECONDS
    docker stop "$run-offline" >/dev/null
    [ $((SECONDS - before)) -lt 10 ] || fail "the stop took $((SECONDS - before)) seconds"
    equal "the exit code" 0 "$(docker inspect --format '{{.State.ExitCode}}' "$run-offline")"
    docker start "$run-offline" >/dev/null
    healthy offline
    equal "the API after a restart" 200 "$(status_of offline "$api" --user "admin:$password")"
}

test_signs_in_and_shows_the_interface() {
    start web
    healthy web
    # The sign-in form is for browsers, so this reads its hidden field.
    local answer
    answer=$(inside web bash -c '
        address=http://localhost:8000/accounts/login/
        form=$(curl --silent --fail --cookie-jar /tmp/cookies "$address")
        token=$(sed -n "s/.*name=\"csrfmiddlewaretoken\" value=\"\([^\"]*\)\".*/\1/p" <<<"$form")
        curl --silent --fail --location --cookie /tmp/cookies --cookie-jar /tmp/cookies \
            --header "Referer: $address" --data-urlencode "csrfmiddlewaretoken=$token" \
            --data-urlencode "login=$1" --data-urlencode "password=$2" \
            --write-out "%{url_effective}" "$address"
    ' - admin "$password")
    contains "$answer" '<div id="root">'
    contains "$answer" 'http://localhost:8000/dashboard'
}

test_maps_the_user() {
    volume media
    volume export
    # The link leads out of the archive. Nobody may use it to get the file.
    shell media 'mkdir -p documents/a /files/documents/a; cd /files; echo x >documents/a/b.pdf
        touch right; chown 1234:2345 right; ln -s /etc/shadow link; ln /files/right hard'
    start mapped --env USERMAP_UID=1234 --env USERMAP_GID=2345 \
        --volume "$run-media:$home/media" --volume "$run-export:$home/export"
    healthy mapped
    equal "the number of files of others" 0 \
        "$(inside mapped find $home /tmp/paperless ! -uid 1234 -o ! -gid 2345 | wc -l | tr -d ' ')"
    equal "the owner of a file outside" 0 "$(inside mapped stat --format %u /etc/shadow)"
    equal "the user of the server" "1234 1234 1234 1234, 2345 2345 2345 2345, 2345, 0000000000000000" \
        "$(user_of mapped)"
    equal "the name of the user" "uid=1234(paperless) gid=2345(paperless) groups=2345(paperless)" \
        "$(inside mapped gosu paperless id)"
    contains "$(log mapped)" "belong to 1234:2345 now"

    # The second start has nothing to change.
    docker restart "$run-mapped" >/dev/null
    healthy mapped
    equal "the number of messages about $home/media" 1 \
        "$(log mapped | grep "belong to 1234:2345" | grep -c "$home/media")"

    # Many systems of storage devices use IDs that the image has already.
    start known --env USERMAP_UID=33 --env USERMAP_GID=100
    healthy known
    equal "the owner" 33:100 "$(inside known stat --format %u:%g $home/data/depaper.sqlite3)"
}

test_starts_quickly_with_many_files() {
    volume many
    shell many 'cd /files; mkdir -p documents/originals; cd documents/originals
        for folder in $(seq 100); do
            mkdir $folder; (cd $folder; seq -f "%g.pdf" 1000 | xargs touch)
        done; chown -R 1000:1000 /files'
    local time
    time=$(docker run --rm --label "run=$run" --volume "$run-many:$home/media" \
        --entrypoint bash "$image" -c '
            start=$(date +%s%3N)
            /usr/local/lib/depaper/depaper prepare-folders
            echo $(($(date +%s%3N) - start))')
    echo "    100,000 files with the right owner: $time ms"
    [ "$time" -lt 5000 ] || fail "the look at 100,000 files took $time ms"
}

test_goes_on_if_an_owner_cannot_change() {
    volume fixed
    shell fixed 'touch /files/a.pdf'
    start fixed --volume "$run-fixed:$home/consume:ro"
    healthy fixed
    contains "$(log fixed)" "cannot be given to 1000:1000, for example \"$home/consume\""
}

test_starts_without_root() {
    volume own
    # Docker gives an empty volume the owner of the folder in the image.
    shell own 'touch /files/not-empty; chown --recursive 1234:2345 /files'
    start own --user 1234:2345 --read-only --cap-drop ALL --security-opt no-new-privileges \
        --tmpfs /tmp --volume "$run-own:$home/data" --volume "$run-own:$home/media"
    healthy own
    equal "the owner" 1234:2345 "$(inside own stat --format %u:%g $home/data/depaper.sqlite3)"
    equal "the user of a command" 1234 "$(inside own id -u)"
    contains "$(inside own manage_superuser 2>&1)" "admin"
}

test_starts_with_a_read_only_system() {
    start fixed-system --read-only --tmpfs /tmp --env USERMAP_UID=1234
    healthy fixed-system
    equal "the owner" 1234:1000 \
        "$(inside fixed-system stat --format %u:%g $home/data/depaper.sqlite3)"
    contains "$(inside fixed-system manage_superuser 2>&1)" "admin"
}

test_listens_where_the_settings_say() {
    start other --env PAPERLESS_PORT=8123
    healthy other
    equal "the other port" 200 "$(status_of other http://localhost:8123/ --location)"
    equal "the port over IPv4" 200 "$(status_of other http://127.0.0.1:8123/healthz \
        --header 'Host: localhost')"

    start service --env PAPERLESS_PORT=tcp://10.0.0.5:8000
    healthy service
    equal "the usual port" 200 "$(status_of service http://localhost:8000/ --location)"
    contains "$(log service)" "PAPERLESS_PORT has the address of a service of Kubernetes"

    # The kernel of this container refuses IPv6.
    start old --security-opt seccomp=without-ipv6.json
    healthy old
    contains "$(log old)" "listening on 0.0.0.0:8000"
}

test_reads_secret_files() {
    volume secrets
    # Docker Compose mounts such a file with the owner and the mode of the host.
    shell secrets "echo $secret >/files/key; chmod 400 /files/key"
    start secrets --volume "$run-secrets:/run/secrets:ro" --env PAPERLESS_SECRET_KEY= \
        --env PAPERLESS_SECRET_KEY_FILE=/run/secrets/key
    healthy secrets
    equal "the user of the server" 1000 "$(user_of secrets | cut -d " " -f 1)"
    if log secrets | grep --quiet "$secret"; then fail "the log has the key"; fi
}

test_runs_commands() {
    volume data
    local options=(--rm --label "run=$run" --env "PAPERLESS_SECRET_KEY=$secret"
        --env "PAPERLESS_ADMIN_PASSWORD=$password" --volume "$run-data:$home/data")
    # Before the first start of the server, in a folder of root.
    shell data 'chown root /files'
    contains "$(docker run "${options[@]}" "$image" manage_superuser 2>&1)" "created"
    equal "the owner of the database" 1000 "$(shell data 'stat --format %u /files/depaper.sqlite3')"
    equal "another program" "$home/src 0" "$(docker run "${options[@]}" "$image" \
        bash -c 'echo "$PWD $(id -u)"' 2>/dev/null)"

    start commands --volume "$run-data:$home/data"
    healthy commands
    local output
    output=$(docker exec --workdir / "$run-commands" document_exporter ../export 2>&1) &&
        fail "a missing command succeeded"
    contains "$output" "issues/142"
    output=$(inside commands depaper dbshell 2>&1) && fail "an unknown command succeeded"
    contains "$output" "no command \"dbshell\""
    contains "$(inside commands createsuperuser --help)" "Usage: depaper createsuperuser"
    # A command of root leaves no file that the server cannot write to.
    inside commands manage_superuser 2>/dev/null
    equal "the files of root" "" "$(inside commands find $home -user root)"
}

test_takes_the_place_in_a_compose_file() {
    # The databases start at the same time as Depaper, which waits for them.
    compose up --detach --wait --wait-timeout 180 || {
        compose logs --no-color sqlite postgres mariadb >&2
        fail "an installation is not healthy"
    }
    local name code
    for name in sqlite postgres mariadb; do
        code=$(compose exec --no-TTY "$name" curl --silent --output /dev/null \
            --write-out '%{http_code}' --user "admin:$password" \
            http://localhost:8000/api/documents/)
        equal "the API with $name" 200 "$code"
    done
    equal "the owner of the volume" 1001:1001 \
        "$(compose exec --no-TTY sqlite stat --format %u:%g $home/data/depaper.sqlite3)"
}

test_tells_what_is_wrong() {
    start wrong --env USERMAP_UID=somebody --env PAPERLESS_PORT=web
    equal "the exit code" 1 "$(docker wait "$run-wrong")"
    contains "$(log wrong)" 'USERMAP_UID is "somebody"'
    contains "$(log wrong)" 'PAPERLESS_PORT is "web"'
}

test_opens_files_with_qpdf_in_a_privileged_container() {
    # Ubuntu 26.04 has an AppArmor profile for /usr/bin/qpdf, which reaches such
    # a container. It refuses this name.
    start privileged --privileged
    healthy privileged
    inside privileged qpdf --empty /tmp/work.tmp
}

test_has_the_tools_and_their_licenses() {
    docker run --rm --label "run=$run" --entrypoint bash "$image" -c '
        set -euo pipefail
        fail() { echo "FAILED: $*" >&2; exit 1; }
        for tool in bash curl file gosu ptah qpdf tesseract; do
            path=$(PATH=/usr/local/lib/depaper:$PATH command -v $tool) || fail "$tool is missing"
            if ldd "$path" 2>&1 | grep "not found"; then fail "$tool misses a library"; fi
        done
        [ "$(tesseract --list-langs | tail -n +2 | sort | tr "\n" " ")" = \
            "deu eng fra ita osd spa " ] || fail "wrong languages"
        [ "$(qpdf --show-crypto)" = native ] || fail "qpdf uses other cryptography"
        [ -f /usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf ] || fail "no font"

        # docs/decisions/document-engines.md: these need a yes of the owner.
        for package in gpg libjbig0 ghostscript ocrmypdf poppler-utils unpaper pngquant; do
            if dpkg --status "$package" >/dev/null 2>&1; then fail "$package is in the image"; fi
        done

        cd /usr/share/licenses/depaper
        for file in README.txt LICENSE rust.txt rust-library.html web/packages.md \
            pdfium/LICENSE ptah/LICENSE qpdf/LICENSE.txt debian.txt; do
            [ -s "$file" ] || fail "$file is missing"
        done
        dpkg-query --show --showformat "\${Package}\n" | while read -r package; do
            [ -s "/usr/share/doc/$package/copyright" ] || fail "$package has no license text"
        done
    '
    docker run --rm --label "run=$run" "$image" depaper --version >/dev/null 2>&1
}

if [ ${#tests[@]} = 0 ]; then
    while read -r name; do
        tests+=("$name")
    done < <(declare -F | sed -n 's/^declare -f test_//p')
fi
for name in "${tests[@]}"; do
    echo "$name"
    "test_$name"
done
echo "All ${#tests[@]} tests passed."
