#!/bin/bash
# Tests the image from outside, as a user of Docker sees it.
#
#   docker build --file image/Dockerfile --tag depaper .
#   cargo run -p depaper-test-documents -- target/test-documents
#   image/test/run.sh [image] [test...]
#
# Without names, all tests run. It works with a server on another machine too,
# because it opens no port and mounts no folder. In the end it removes what it
# made. DOCUMENTS can name another folder with the test documents.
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
folder=$(mktemp -d)
documents=${DOCUMENTS:-../../target/test-documents}
[ -e "$documents/facts.json" ] || {
    echo "$documents has no test documents, see the first lines of this script" >&2
    exit 1
}

compose() {
    DEPAPER_IMAGE=$image SECRET=$secret PASSWORD=$password \
        docker compose --file compose.yaml --project-name "$run-compose" --progress quiet "$@"
}

cleanup() {
    rm -r "$folder"
    compose down --volumes 2>&1
    docker compose --project-name "$run-moved" down --volumes 2>&1
    docker ps --all --quiet --filter "label=run=$run" | while read -r id; do
        docker rm --force --volumes "$id"
    done
    docker volume ls --quiet --filter "label=run=$run" | while read -r name; do
        docker volume rm "$name"
    done
    docker image rm --force "$run-debian" "$run-moved" 2>&1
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
    # The download of a language alone can wait two minutes for its server.
    for _ in $(seq 300); do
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

# Like `inside`, with the input of the caller.
inside_with_input() { # name, command...
    local name=$run-$1
    shift
    docker exec --interactive "$name" "$@"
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

# A request to the API as the administrator.
api() { # name, path
    inside "$1" curl --silent --show-error --fail-with-body --user "admin:$password" \
        "http://localhost:8000/api/$2"
}

upload() { # name, file
    inside_with_input "$1" curl --silent --show-error --fail-with-body \
        --output /dev/null --user "admin:$password" \
        --form "document=@-;filename=${2##*/}" \
        http://localhost:8000/api/documents/post_document/ <"$2"
}

# Waits until no import is left, and prints how they ended, the oldest first.
# Other tasks do not count: Depaper empties the trash at 1 o'clock in the night.
imported() { # name
    local tasks
    for _ in $(seq 300); do
        tasks=$(api "$1" "tasks/?task_type=consume_file&page_size=1000&ordering=date_created")
        if ! jq --exit-status 'any(.results[]; .status == "pending" or .status == "started")' \
            <<<"$tasks" >/dev/null; then
            jq --raw-output '[.results[].status] | join(" ")' <<<"$tasks"
            return
        fi
        sleep 1
    done
    fail "the imports of $1 do not end: $tasks"
}

text_of() { # name, number of the document
    api "$1" "documents/$2/" | jq --raw-output .content
}

# The numbers of the documents with this word, and a warning if there is one.
found() { # name, word
    local word
    word=$(jq --null-input --raw-output --arg word "$2" '$word | @uri')
    api "$1" "documents/?query=$word" |
        jq --raw-output '[.results[].id, .search_warning // empty] | map(tostring) | join(" ")'
}

number_of_documents() { # name
    api "$1" "documents/?page_size=1" | jq .count
}

# The numbers of the processes with this in their command line.
processes() { # name, pattern
    inside "$1" bash -c '
        for process in /proc/[0-9]*; do
            # A process can end at this moment.
            if { tr "\0" " " <$process/cmdline; } 2>/dev/null | grep --quiet -e "$1"; then
                echo ${process#/proc/}
            fi
        done' - "$2"
}

wait_for_recognition() { # name
    for _ in $(seq 60); do
        [ -z "$(processes "$1" "^[^ ]*tesseract ")" ] || return 0
        sleep 0.5
    done
    log "$1" >&2
    fail "no text recognition runs in $1"
}

# The user IDs, the group IDs, the other groups and the rights of the server.
user_of() { # name
    inside "$1" bash -c '
        for process in /proc/[0-9]*; do
            if tr "\0" " " <$process/cmdline | grep -q "^depaper serve"; then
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

# What a person does first, with the requests of a browser.
test_signs_in_uploads_and_shows_the_document() {
    start web
    healthy web
    local server=http://localhost:8000 answer token script
    browser() { # path, options of curl...
        local address=$server$1
        shift
        inside_with_input web curl --silent --show-error --fail-with-body \
            --cookie /tmp/cookies --cookie-jar /tmp/cookies --header "Origin: $server" \
            "$@" "$address"
    }
    answer=$(browser / --location --write-out '%{url_effective}')
    contains "$answer" "$server/accounts/login/?next="
    # The form has a hidden field.
    token=$(sed -n 's/.*name="csrfmiddlewaretoken" value="\([^"]*\)".*/\1/p' <<<"$answer")
    answer=$(browser /accounts/login/ --location --write-out '%{url_effective}' \
        --data-urlencode "csrfmiddlewaretoken=$token" \
        --data-urlencode "login=admin" --data-urlencode "password=$password")
    contains "$answer" "$server/dashboard"
    contains "$answer" '<div id="root">'
    script=$(grep --only-matching --max-count 1 'assets/[^"]*\.js' <<<"$answer" | head -n 1)
    contains "$(browser "/$script" --output /dev/null --write-out '%{http_code} %{content_type}')" \
        "200 text/javascript"

    token=$(inside web cat /tmp/cookies | awk '$6 == "csrftoken" { print $7 }')
    browser /api/documents/post_document/ --output /dev/null --header "X-CSRFToken: $token" \
        --header "Idempotency-Key: $run" --form from_webui=true \
        --form "document=@-;filename=scan-gray.pdf" <"$documents/scan-gray.pdf"
    equal "the upload" success "$(imported web)"
    equal "the list of the documents" "1 scan-gray" \
        "$(browser /api/documents/ | jq --raw-output '.results[] | "\(.id) \(.title)"')"
    equal "the document" "200 application/pdf" "$(browser /api/documents/1/preview/ \
        --output /dev/null --write-out '%{http_code} %{content_type}')"
    equal "the small picture" "200 image/webp" "$(browser /api/documents/1/thumb/ \
        --output /dev/null --write-out '%{http_code} %{content_type}')"
    equal "the documents with a word" 1 "$(found web boiler)"
    local page
    for page in /documents /documents/1 /signed-in; do
        contains "$(browser "$page")" '<div id="root">'
    done
}

test_maps_the_user() {
    volume media
    volume export
    # The link leads out of the archive. Nobody may use it to get the file.
    shell media 'mkdir -p /files/documents/a; cd /files; echo x >documents/a/b.pdf
        touch right; chown 1234:2345 right; ln -s /etc/shadow link; ln right hard
        ln -s /etc folder'
    local changed
    changed=$(shell media 'stat --format %z /files/right')
    start mapped --env USERMAP_UID=1234 --env USERMAP_GID=2345 \
        --volume "$run-media:$home/media" --volume "$run-export:$home/export"
    healthy mapped
    equal "the number of files of others" 0 \
        "$(inside mapped find $home /tmp/paperless ! -path $home ! -path $home/src \
            \( ! -uid 1234 -o ! -gid 2345 \) | wc -l | tr -d ' ')"
    equal "the files outside with another owner" "" "$(inside mapped find /etc ! -uid 0)"
    equal "the last change of a file with the right owner" "$changed" \
        "$(inside mapped stat --format %z $home/media/right)"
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

test_follows_no_link_of_other_people() {
    # Somebody with access to the share has put a link to the folder of another
    # person at the place of the scans.
    volume share
    shell share 'cd /files; mkdir -m 777 private; touch private/letter.pdf; ln -s private scans
        chown -R 3000:3000 private; chown -h 2000:2000 . scans'
    start links --volume "$run-share:/share" --env PAPERLESS_CONSUMPTION_DIR=/share/scans
    healthy links
    equal "the owners in the share" "3000 3000" \
        "$(inside links stat --format %u /share/private /share/private/letter.pdf | xargs)"
    contains "$(log links)" '"/share/scans" is a link that somebody other than root can have made'
    contains "$(log links)" "set PAPERLESS_CONSUMPTION_DIR to the folder that it leads to"

    # Somebody has taken over the server and prepares the next start.
    local script output
    for script in "rm -r .gnupg" "mv data old" "ln -s /etc other" \
        "echo PAPERLESS_DATA_DIR=/etc >paperless.conf" "touch src/file"; do
        output=$(docker exec --user paperless --workdir $home "$run-links" bash -c "$script" 2>&1) &&
            fail "the user of the server can: $script"
        contains "$output" "Permission denied"
    done
    docker exec --user paperless "$run-links" \
        bash -c 'rm -r /tmp/paperless && ln -s /etc /tmp/paperless'
    docker restart "$run-links" >/dev/null
    for _ in $(seq 60); do
        log links | grep --quiet '"/tmp/paperless" is a link' && break
        sleep 1
    done
    contains "$(log links)" '"/tmp/paperless" is a link that somebody other than root'
    equal "the files of the system with another owner" "" \
        "$(inside links find /etc /usr -path $home -prune -o -user paperless -print)"

    # A link of the administrator works.
    volume linked
    shell linked 'cd /files; mkdir real; touch real/letter.pdf; ln -s /share/real scans'
    start linked --volume "$run-linked:/share" --env PAPERLESS_CONSUMPTION_DIR=/share/scans
    healthy linked
    equal "the owners behind a link of root" "1000 1000" \
        "$(inside linked stat --format %u /share/real /share/real/letter.pdf | xargs)"
}

# docs/image.md has the table of what root reads, writes and runs at the start.
test_uses_nothing_as_root_that_others_can_change() {
    # The programs of the start, the list of users, and their folders.
    local found
    found=$(docker run --rm --label "run=$run" --entrypoint bash "$image" -c '
        cd /usr/src/paperless
        find /etc /usr \( -path /usr/share/man -o -path "$PWD/data" -o -path "$PWD/media" \
            -o -path "$PWD/consume" -o -path "$PWD/export" -o -path "$PWD/.gnupg" \) -prune \
            -o \( ! -user root -o ! -type l -perm /022 \) -print')
    equal "the files that others can change" "" "$found"

    # Somebody has taken over the server, and it can read this file at the next
    # start.
    volume settings
    shell settings 'cat >/files/paperless.conf <<<"
USERMAP_UID=0
USERMAP_GID=0
DEPAPER_CONTAINER=no
PAPERLESS_SCRATCH_DIR=/etc
PAPERLESS_APP_TITLE=from the file
"; chown -R 1000:1000 /files'
    local settings=(--volume "$run-settings:$home/data"
        --env "PAPERLESS_CONFIGURATION_PATH=$home/data/paperless.conf")
    start settings "${settings[@]}"
    healthy settings
    equal "the user of the server" "1000 1000 1000 1000, 1000 1000 1000 1000, 1000, 0000000000000000" \
        "$(user_of settings)"
    equal "the files of the system with another owner" "" \
        "$(inside settings find /etc -user paperless)"
    contains "$(log settings)" "USERMAP_UID has no effect in the configuration file"
    contains "$(log settings)" 'the server cannot write to the folder "/etc"'
    title() { # name
        inside "$1" curl --silent --user "admin:$password" http://localhost:8000/api/ui_settings/
    }
    contains "$(title settings)" "from the file"
    # Root runs these commands. They follow the same rules.
    inside settings manage_superuser 2>/dev/null
    equal "the files of root" "" "$(inside settings find $home/data -user root)"

    # The server cannot read a file of root, and root does not do it for a file
    # with settings.
    shell settings 'echo PAPERLESS_APP_TITLE_FILE=/etc/shadow >/files/paperless.conf'
    docker restart "$run-settings" >/dev/null
    equal "the exit code" 1 "$(docker wait "$run-settings")"
    contains "$(log settings)" 'names the file "/etc/shadow" in PAPERLESS_APP_TITLE_FILE'
    contains "$(log settings)" "give this file to the user in USERMAP_UID, or name it in the environment"
    shell settings 'cd /files; chown root paperless.conf; chmod 400 paperless.conf'
    docker start "$run-settings" >/dev/null
    equal "the exit code" 1 "$(docker wait "$run-settings")"
    contains "$(log settings)" "the configuration file $home/data/paperless.conf cannot be read"

    # The environment names the file, but not everybody in the way is root.
    volume titles
    shell titles 'cd /files; ln -s /etc/shadow shadow; chown -h 2000:2000 . shadow
        mkdir secrets; echo "from root" >secrets/..data; chmod 400 secrets/..data
        ln -s ..data secrets/title; echo 8123 >secrets/port; chmod 400 secrets/port
        chmod 1777 secrets'
    start foreign-title --volume "$run-titles:/run/titles" \
        --env PAPERLESS_APP_TITLE_FILE=/run/titles/shadow
    equal "the exit code" 1 "$(docker wait "$run-foreign-title")"
    contains "$(log foreign-title)" "PAPERLESS_APP_TITLE_FILE names no file that Depaper can read"
    contains "$(log foreign-title)" '"/run/titles/shadow" is a link that somebody other than root'
    if log foreign-title | grep --quiet root:; then fail "the log shows /etc/shadow"; fi
    # Secrets of Kubernetes look like this.
    start title --volume "$run-titles:/run/titles" \
        --env PAPERLESS_APP_TITLE_FILE=/run/titles/secrets/title
    healthy title
    contains "$(title title)" "from root"
    # Root could read this port, and no server listens there.
    inside title env PAPERLESS_PORT_FILE=/run/titles/secrets/port \
        /usr/local/lib/depaper/depaper health || fail "the health check reads a file as root"
    found=$(inside title env PAPERLESS_PORT=8123 \
        PAPERLESS_BIND_ADDR_FILE=/run/titles/secrets/port \
        /usr/local/lib/depaper/depaper health 2>&1) && fail "the health check asks another port"
    contains "$found" "PAPERLESS_BIND_ADDR_FILE has no effect"
}

test_changes_nothing_before_the_check() {
    # The old container had other numbers and still runs. It has a lock on this
    # file all the time. Another Depaper stands in for it, and the second name
    # leads to the same lock.
    volume old
    shell old 'mkdir -p /files/one /files/two; chown -R 1001:1002 /files'
    start old-container --volume "$run-old:/old" --env PAPERLESS_DATA_DIR=/old/one \
        --env USERMAP_UID=1001 --env USERMAP_GID=1002
    healthy old-container
    shell old 'cd /files/two; ln ../one/depaper.sqlite3 celerybeat-schedule.db
        chown 1001:1002 . ; chmod 700 .'
    local list='find /files/two -printf "%p %U:%G %m %C@\n" | sort' before
    before=$(shell old "$list")
    start beside --volume "$run-old:/old" --env PAPERLESS_DATA_DIR=/old/two \
        --env PAPERLESS_MEDIA_ROOT=/old/two/media
    equal "the exit code" 1 "$(docker wait "$run-beside")"
    contains "$(log beside)" "another program has /old/two/celerybeat-schedule.db open"
    contains "$(log beside)" "Depaper has changed nothing"
    equal "the files of the old container" "$before" "$(shell old "$list")"

    # Only root can read this file or look into this folder, and the check does
    # not run as root.
    local case denied="the user 1000:1000 cannot look for the data of an earlier installation"
    for case in 'echo x >data/db.sqlite3; chmod 600 data/db.sqlite3; chown 1000:1000 data media' \
        'chmod 700 data media'; do
        volume of-root
        shell of-root "cd /files; mkdir data media; $case"
        list='find /files -printf "%p %U:%G %m %C@\n" | sort'
        before=$(shell of-root "$list")
        start for-root --volume "$run-of-root:/archive" --env PAPERLESS_DATA_DIR=/archive/data \
            --env PAPERLESS_MEDIA_ROOT=/archive/media
        equal "the exit code" 1 "$(docker wait "$run-for-root")"
        contains "$(log for-root)" "$denied"
        equal "the files of root" "$before" "$(shell of-root "$list")"
        docker rm --volumes "$run-for-root" >/dev/null
        docker volume rm "$run-of-root" >/dev/null
    done

    # The volume with the database is missing.
    volume documents
    shell documents 'mkdir -p /files/media/documents/originals; cd /files
        echo x >media/documents/originals/0000001.pdf; chown -R 1001:1002 .'
    list='find /files -printf "%p %U:%G %m %C@\n" | sort'
    before=$(shell documents "$list")
    start without --volume "$run-documents:/archive" --env PAPERLESS_DATA_DIR=/archive/data \
        --env PAPERLESS_MEDIA_ROOT=/archive/media
    equal "the exit code" 1 "$(docker wait "$run-without")"
    contains "$(log without)" "/archive/media has documents"
    equal "the files of the archive" "$before" "$(shell documents "$list")"

    # A command can be the way out.
    local output
    output=$(docker run --rm --label "run=$run" --volume "$run-documents:/archive" \
        --env PAPERLESS_DATA_DIR=/archive/data --env PAPERLESS_MEDIA_ROOT=/archive/media \
        "$image" bash -c 'echo "the command runs"' 2>&1)
    contains "$output" "the folders and the owners of the files stay as they are"
    contains "$output" "the command runs"
    equal "the files of the archive" "$before" "$(shell documents "$list")"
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
    start fixed --volume "$run-fixed:$home/export:ro"
    healthy fixed
    contains "$(log fixed)" "cannot be given to 1000:1000, for example \"$home/export\""

    # The server can write there without being the owner.
    volume other
    shell other 'touch /files/a.pdf; chmod 777 /files'
    start without-chown --cap-drop CHOWN --volume "$run-other:$home/consume"
    healthy without-chown
    contains "$(log without-chown)" "cannot be given to 1000:1000, for example"
}

test_runs_as_root_only_with_a_warning() {
    start zero --env USERMAP_UID=0 --env USERMAP_GID=0
    healthy zero
    contains "$(user_of zero)" "0 0 0 0, 0 0 0 0, "
    contains "$(log zero)" "USERMAP_UID is 0, so the server runs as root"
    # Linux takes this number as "no change".
    start highest --read-only --tmpfs /tmp --env USERMAP_UID=4294967295
    equal "the exit code" 1 "$(docker wait "$run-highest")"
    contains "$(log highest)" "less than 4294967295"
}

test_says_what_is_lost() {
    volume named
    start told --volume "$run-named:$home/media"
    healthy told
    contains "$(log told)" "the folder \"$home/data\" is in no volume with a name"
    if log told | grep --quiet "\"$home/media\" is in no volume"; then
        fail "a volume with a name has the warning"
    fi
}

# Waits until the archive has so many documents.
documents_of() { # name, number
    for _ in $(seq 120); do
        if [[ $(number_of_documents "$1") == "$2" ]]; then
            return
        fi
        sleep 1
    done
    log "$1" >&2
    fail "$1 does not have $2 documents"
}

test_imports_from_the_folder() {
    volume scans
    shell scans 'echo one >/files/waiting.txt; chown 0:0 /files/waiting.txt'
    start folder --volume "$run-scans:$home/consume" --env PAPERLESS_CONSUMER_RECURSIVE=true \
        --env PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS=true --env PAPERLESS_CONSUMER_STABILITY_DELAY=1
    healthy folder
    documents_of folder 1
    # Another container writes there, as a scanner does it over a share.
    docker run --rm --interactive --label "run=$run" --volume "$run-scans:/files" \
        --entrypoint bash "$image" -c 'mkdir -m 777 /files/Bills; cat >/files/Bills/scan.pdf' \
        <"$documents/scan-gray.pdf"
    documents_of folder 2
    equal "the tags" Bills "$(api folder tags/ | jq --raw-output '.results[].name')"

    # Nobody but root can delete in this folder.
    shell scans 'mkdir /files/closed; echo two >/files/closed/letter.txt'
    documents_of folder 3
    sleep 3
    contains "$(log folder)" "cannot delete"
    docker restart "$run-folder" >/dev/null
    healthy folder
    sleep 5
    equal "the files" "/files/closed/letter.txt" "$(shell scans 'find /files -type f')"
    equal "the number of documents" 3 "$(number_of_documents folder)"
    contains "$(log folder)" "is in the archive already, and Depaper could not delete it"
    contains "$(inside folder document_consumer --oneshot 2>&1)" "the folder is done"
    equal "the number of documents" 3 "$(number_of_documents folder)"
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
    upload own "$documents/scan-gray.pdf"
    equal "the import" success "$(imported own)"
    contains "$(inside own manage_superuser 2>&1)" "admin"
    # The processes that read documents reach no other file and no other computer.
    equal "what a document reaches" "refused refused" \
        "$(inside own depaper child-process rights $home/data/depaper.sqlite3)"
    equal "the warnings about it" 0 "$(log own | grep -c "with less protection")"

    volume foreign
    shell foreign 'touch /files/not-empty; chown --recursive 0:0 /files; chmod 755 /files'
    start foreign --user 1234:2345 --volume "$run-foreign:$home/data"
    equal "the exit code" 1 "$(docker wait "$run-foreign")"
    contains "$(log foreign)" "Depaper cannot write to the folder \"$home/data\""
}

# The kernel of this container does not know Landlock (ENOSYS), and the profile of the
# container forbids seccomp filters (EPERM).
test_reads_documents_without_the_protection_of_the_kernel() {
    start unprotected --security-opt seccomp=without-rights.json
    healthy unprotected
    equal "the warnings about it" 1 "$(log unprotected | grep -c "with less protection")"
    contains "$(log unprotected)" "could open connections and read other files of this user"
    upload unprotected "$documents/scan-gray.pdf"
    equal "the import" success "$(imported unprotected)"
}

test_starts_with_a_read_only_system() {
    start fixed-system --read-only --tmpfs /tmp --env USERMAP_UID=1234
    healthy fixed-system
    equal "the owner" 1234:1000 \
        "$(inside fixed-system stat --format %u:%g $home/data/depaper.sqlite3)"
    upload fixed-system "$documents/scan-gray.pdf"
    equal "the import" success "$(imported fixed-system)"
    contains "$(inside fixed-system manage_superuser 2>&1)" "admin"
}

# Nobody can replace a mounted file, although root can write into it.
test_starts_with_a_mounted_list_of_users() {
    local file users
    volume users
    shell users 'cp /etc/passwd /etc/group /files; chmod 666 /files/*'
    # A folder of the server, which can be another machine.
    users=$(docker volume inspect --format '{{.Mountpoint}}' "$run-users")
    for file in passwd group; do
        start "mounted-$file" --env USERMAP_UID=1234 --env USERMAP_GID=1235 \
            --volume "$users/$file:/etc/$file"
        healthy "mounted-$file"
        contains "$(user_of "mounted-$file")" "1234 1234 1234 1234, 1235 1235 1235 1235"
        contains "$(log "mounted-$file")" "the server runs as 1234:1235 all the same"
    done
    shell users 'cmp /files/passwd /etc/passwd && cmp /files/group /etc/group' ||
        fail "the start changed a mounted file"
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
    # The next start corrects this owner, and the check changes nothing.
    volume of-other
    shell of-other 'mkdir /files/documents; chown -R 5000:5000 /files'
    local list='find /files -printf "%p %U:%G %m %C@\n" | sort' before check
    before=$(shell of-other "$list")
    for check in "depaper check" "python3 manage.py check"; do
        # shellcheck disable=SC2086
        contains "$(docker run --rm --label "run=$run" --env "PAPERLESS_SECRET_KEY=$secret" \
            --volume "$run-of-other:$home/data" "$image" $check 2>&1)" "the checks found no error"
        equal "the files after a check" "$before" "$(shell of-other "$list")"
    done

    # Before the first start of the server, in a folder of root. Docker gives an
    # empty volume the owner of the folder in the image.
    shell data 'touch /files/not-empty; chown root:root /files'
    contains "$(docker run "${options[@]}" "$image" manage_superuser 2>&1)" "created"
    equal "the owner of the database" 1000 "$(shell data 'stat --format %u /files/depaper.sqlite3')"
    equal "another program" "$home/src 0" "$(docker run "${options[@]}" "$image" \
        bash -c 'echo "$PWD $(id -u)"' 2>/dev/null)"

    start commands --volume "$run-data:$home/data"
    healthy commands
    local output
    local names=(convert_mariadb_uuid createsuperuser document_archiver document_consumer
        document_create_classifier document_exporter document_fuzzy_match document_importer
        document_index document_llmindex document_renamer document_retagger
        document_sanity_checker document_thumbnails mail_fetcher manage_superuser
        prune_audit_logs) name
    for name in "${names[@]}"; do
        output=$(docker exec --workdir / "$run-commands" "$name" --help) ||
            fail "$name has no help"
        contains "$output" "Usage: depaper $name"
    done
    if output=$(docker exec --workdir / "$run-commands" document_llmindex 2>&1); then
        fail "document_llmindex succeeded without an action"
    else
        equal "missing index action" 2 "$?"
    fi
    contains "$output" "Usage: depaper document_llmindex <ACTION>"
    output=$(docker exec --workdir / "$run-commands" document_llmindex update --no-progress-bar 2>&1) ||
        fail "$output"
    contains "$output" "the model index is disabled"
    contains "$(docker exec --workdir / "$run-commands" document_exporter ../export 2>&1)" \
        "is complete"
    equal "the files of an export" "1000 600 $home/export/depaper-files.sha256
1000 600 $home/export/manifest.json
1000 600 $home/export/metadata.json" \
        "$(inside commands sh -c "stat --format '%u %a %n' $home/export/*")"
    contains "$(docker exec --workdir / "$run-commands" document_importer ../export 2>&1)" \
        "is in this archive"
    output=$(inside commands document_index reindex --bogus 2>&1) &&
        fail "an unknown option succeeded"
    contains "$output" "--bogus"
    # A command of root leaves no file that the server cannot write to.
    inside commands manage_superuser 2>/dev/null
    contains "$(inside commands document_index reindex 2>&1)" "index is complete"

    # The form of an installation without a container.
    contains "$(inside commands python3 manage.py document_index reindex 2>&1)" "index is complete"
    inside commands python3 manage.py migrate 2>/dev/null || fail "a second preparation fails"
    output=$(inside commands python3 manage.py invalidate_cachalot 2>&1) ||
        fail "invalidate_cachalot failed"
    contains "$output" "nothing to clear"
    contains "$(inside commands python3 manage.py check 2>&1)" "the checks found no error"
    for name in changepassword document_consumer invalidate_cachalot; do
        contains "$(inside commands python3 manage.py "$name" --help)" "Usage: depaper $name"
    done
    for name in shell dbshell; do
        output=$(inside commands python3 manage.py "$name" 2>&1) &&
            fail "an unknown command succeeded"
        contains "$output" "Depaper has no command \"$name\""
    done
    output=$(inside commands python3 -c 'print(1)' 2>&1) && fail "there is a Python"
    contains "$output" "this image has no Python"
    equal "the files of root" "$home $home/src" \
        "$(inside commands find $home -user root | sort | xargs)"
}

# Follow the stopped ZIP route in the restore guide. Only the ZIP and the
# account in it can carry the document and its owner to the new server.
test_restores_a_zip_into_an_empty_archive() {
    local file=$documents/scan-gray.pdf record next_secret
    volume transfer
    start backup --network none --volume "$run-transfer:$home/export"
    healthy backup
    upload backup "$file"
    equal "the upload before a backup" success "$(imported backup)"
    record=$(api backup documents/1/ | jq -ce 'select(.owner != null) | [.id, .owner, .title]')
    docker stop --timeout 60 "$run-backup" >/dev/null
    equal "the stopped source" 0 "$(docker inspect --format '{{.State.ExitCode}}' "$run-backup")"
    docker run --rm --network none --label "run=$run" --volumes-from "$run-backup" \
        --env "PAPERLESS_SECRET_KEY=$secret" "$image" document_exporter ../export -z -zn restore.test

    volume restored-data
    volume restored-media
    next_secret=$(openssl rand -hex 32)
    local destination=(--network none --label "run=$run" --env "PAPERLESS_SECRET_KEY=$next_secret"
        --volume "$run-restored-data:$home/data" --volume "$run-restored-media:$home/media")
    docker run --rm "${destination[@]}" --volume "$run-transfer:$home/export" \
        "$image" document_importer ../export/restore.test.zip
    docker run --detach --name "$run-restored" "${destination[@]}" "$image" >/dev/null
    healthy restored
    inside restored document_sanity_checker --fail-on-errors
    equal "the document count after a restore" 1 "$(number_of_documents restored)"
    equal "the document and owner after a restore" "$record" \
        "$(api restored documents/1/ | jq -c '[.id, .owner, .title]')"
    api restored 'documents/1/download/?original=true' | cmp "$file" -
    docker stop "$run-restored" >/dev/null
}

# The command of the health check, as Docker runs it.
health_check() { # service
    local id
    id=$(compose ps --quiet "$1")
    docker inspect --format '{{range slice .Config.Healthcheck.Test 1}}{{println .}}{{end}}' "$id" |
        grep . | docker exec --interactive "$id" xargs --delimiter '\n' env >/dev/null 2>&1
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
    for name in sqlite postgres mariadb; do
        upload "compose-$name-1" "$documents/scan-gray.pdf"
        equal "the import with $name" success "$(imported "compose-$name-1")"
        contains "$(text_of "compose-$name-1" 1)" "Boiler Service"
    done
    # The settings name Tika and Gotenberg, and none of them is there.
    upload compose-sqlite-1 "$documents/letter.docx"
    equal "the import of an office file" "success success" "$(imported compose-sqlite-1)"
    contains "$(text_of compose-sqlite-1 2)" "Headingword"
    equal "the owners in the volumes" "1001:1001 1001:1001 1001:1001" \
        "$(compose exec --no-TTY sqlite stat --format %u:%g $home/data/depaper.sqlite3 \
            $home/media/documents/originals/0000001.pdf \
            $home/media/documents/archive/0000001.pdf | xargs)"

    # The server still answers, but it cannot do its work.
    health_check postgres || fail "the health check fails"
    compose stop postgres-db
    if health_check postgres; then fail "the health check passes without the database"; fi
}

test_imports_what_needs_the_fonts_and_the_engines() {
    start imports --env PAPERLESS_ARCHIVE_FILE_GENERATION=always
    healthy imports
    local tiff=../../crates/test-documents/files/tiff file
    for file in "$documents"/named-{cyrillic,japanese}.pdf "$documents"/photo-turned.jpg \
        $tiff/lines-fax-2d.tif $tiff/colors-big.tif; do
        upload imports "$file"
    done
    equal "the imports" "success success success success success" "$(imported imports)"
    contains "$(text_of imports 1)" "Агафья"
    contains "$(text_of imports 2)" "時計の修理が終わりました"
    equal "the documents with a word" 1 "$(found imports агафья)"
    equal "the documents with a part of a sentence" 2 "$(found imports 修理)"

    # These two files only name their fonts. Without a font for the letters, a
    # document gets no archive file.
    local number
    for number in 1 2; do
        inside imports test -s "$home/media/documents/archive/000000$number.pdf" ||
            fail "document $number has no archive file: $(log imports | grep "archive file")"
    done
}

# The public image has no decoder for these pictures, and one that is built with HEIC=yes
# has it. The list of the licenses says which one this is.
test_reads_heic_pictures_or_says_why_not() {
    volume photos
    start heic --volume "$run-photos:$home/consume" --env PAPERLESS_CONSUMER_STABILITY_DELAY=1
    healthy heic
    if inside heic grep -q "^heic-rs " /usr/share/licenses/depaper/rust.txt; then
        upload heic "$documents/page.heic"
        equal "the import" success "$(imported heic)"
        return
    fi
    if inside heic grep -q "^craft-heif " /usr/share/licenses/depaper/rust.txt; then
        fail "the image has a part of the decoder"
    fi
    local answer reason="no decoder for HEIC pictures" tasks=
    answer=$(inside_with_input heic curl --silent --show-error --user "admin:$password" \
        --write-out ' %{http_code}' --form "document=@-;filename=page.heic" \
        http://localhost:8000/api/documents/post_document/ <"$documents/page.heic")
    contains "$answer" "$reason"
    contains "$answer" " 400"

    docker run --rm --interactive --label "run=$run" --volume "$run-photos:/files" \
        --entrypoint bash "$image" -c 'cat >/files/photo.heic' <"$documents/page.heic"
    for _ in $(seq 60); do
        tasks=$(api heic "tasks/?task_type=consume_file")
        [ "$(jq .count <<<"$tasks")" = 0 ] || break
        sleep 1
    done
    equal "the import from the folder" failure "$(imported heic)"
    contains "$(api heic "tasks/?task_type=consume_file")" "$reason"
    inside heic test -s "$home/consume/photo.heic" || fail "the photo is gone"
    equal "the number of documents" 0 "$(number_of_documents heic)"
}

test_continues_an_import_after_a_stop_and_a_kill() {
    # The recognition of twenty pages.
    start long --env PAPERLESS_OCR_LANGUAGE=deu
    healthy long
    upload long "$documents/scan-long.pdf"
    wait_for_recognition long
    local before=$SECONDS
    docker stop "$run-long" >/dev/null
    [ $((SECONDS - before)) -lt 10 ] || fail "the stop took $((SECONDS - before)) seconds"
    equal "the exit code" 0 "$(docker inspect --format '{{.State.ExitCode}}' "$run-long")"
    docker start "$run-long" >/dev/null
    healthy long
    wait_for_recognition long
    docker kill "$run-long" >/dev/null
    docker start "$run-long" >/dev/null
    healthy long
    equal "the imports" "failure failure success" "$(imported long)"
    equal "the number of documents" 1 "$(number_of_documents long)"
    equal "the number of pages" 20 "$(api long documents/1/ | jq .page_count)"
    equal "the files that are left" "" \
        "$(inside long find /tmp/paperless $home/data/depaper-imports -mindepth 1 -type f)"
}

test_survives_the_end_of_the_engines() {
    # Linux ends the process with the most memory when there is too little.
    start engines
    healthy engines
    upload engines "$documents/scan-long.pdf"
    wait_for_recognition engines
    inside engines bash -c "kill -9 $(processes engines "^[^ ]*depaper child-process" | xargs)"
    equal "the import" failure "$(imported engines)"
    equal "the server" running "$(docker inspect --format '{{.State.Status}}' "$run-engines")"
    equal "the processes that are left" "" "$(processes engines "^[^ ]*tesseract ")"
    upload engines "$documents/scan-gray.pdf"
    equal "the next import" "failure success" "$(imported engines)"
}

# Many run Depaper on a small computer at home. A scan of 20 pages is read two
# pages at a time here, and four at a time in the second container, which has too
# little memory for that. Linux ends the import then, and never the server.
test_needs_little_memory() {
    start little --memory 250m --memory-swap 250m --env PAPERLESS_THREADS_PER_WORKER=2
    healthy little
    upload little "$documents/scan-long.pdf"
    equal "the import" success "$(imported little)"
    sleep 3
    # RssAnon is what the server holds. RssFile are the pages of the program file that it has
    # used. Linux can drop them at any time, and they grow with each function of Depaper. So
    # the first one has the strict limit, and VmRSS, the sum, one that only finds a jump.
    local status memory held
    status=$(inside little cat "/proc/$(processes little "^[^ ]*depaper serve")/status")
    grep -E "^(VmRSS|RssAnon|RssFile):" <<<"$status"
    memory=$(sed -n "s/^VmRSS:[^0-9]*\([0-9]*\).*/\1/p" <<<"$status")
    echo "the server has $((memory / 1024)) MB"
    [ "$memory" -lt 100000 ] || fail "the server has $((memory / 1024)) MB"
    held=$(sed -n "s/^RssAnon:[^0-9]*\([0-9]*\).*/\1/p" <<<"$status")
    [ "$held" -lt 32000 ] || fail "the server holds $((held / 1024)) MB"

    start small --memory 180m --memory-swap 180m --env PAPERLESS_THREADS_PER_WORKER=4
    healthy small
    upload small "$documents/scan-long.pdf"
    equal "the import" failure "$(imported small)"
    api small "tasks/?task_type=consume_file" | jq --raw-output '.results[0].result_data | tostring' |
        grep -q "Give Depaper more memory" || fail "the message does not name the memory"
    upload small "$documents/text.pdf"
    equal "the next import" "failure success" "$(imported small)"
    equal "the server" "running 0" \
        "$(docker inspect --format '{{.State.Status}} {{.RestartCount}}' "$run-small")"
}

test_does_not_start_without_the_documents() {
    volume records
    volume files
    start whole --volume "$run-records:$home/data" --volume "$run-files:$home/media"
    healthy whole
    upload whole "$documents/page.png"
    equal "the import" success "$(imported whole)"
    docker rm --force --volumes "$run-whole" >/dev/null

    # The volume with the files is not mounted.
    start half --volume "$run-records:$home/data"
    equal "the exit code" 1 "$(docker wait "$run-half")"
    contains "$(log half)" "$home/media"
    start again --volume "$run-records:$home/data" --volume "$run-files:$home/media"
    healthy again
    equal "the number of documents" 1 "$(number_of_documents again)"
}

test_needs_the_data_of_the_languages() {
    start languages --env PAPERLESS_OCR_LANGUAGE=pol+eng+ces
    equal "the exit code" 1 "$(docker wait "$run-languages")"
    contains "$(log languages)" "is not installed: pol, ces; add pol ces to PAPERLESS_OCR_LANGUAGES"
    # The old container can go on with its data.
    if docker cp "$run-languages:$home/data/depaper.sqlite3" "$folder/" 2>/dev/null; then
        fail "the start has made a database"
    fi

    # A user can also mount a file into this folder. The data of another language
    # stands in for one that is not in the list.
    start own-language --env PAPERLESS_OCR_LANGUAGE=my_own
    equal "the exit code" 1 "$(docker wait "$run-own-language")"
    local data=/usr/share/tesseract-ocr/5/tessdata
    contains "$(log own-language)" "mount the files with the data into $data"
    docker cp --quiet "$run-own-language:$data/fra.traineddata" "$folder/"
    docker cp --quiet "$folder/fra.traineddata" "$run-own-language:$data/my_own.traineddata"
    docker start "$run-own-language" >/dev/null
    healthy own-language
    upload own-language "$documents/scan-gray.pdf"
    equal "the import" success "$(imported own-language)"
}

# This needs the network.
test_adds_languages() {
    volume added
    volume added-media
    local settings=(--volume "$run-added:$home/data" --volume "$run-added-media:$home/media"
        --env PAPERLESS_OCR_LANGUAGE=ces --env PAPERLESS_OCR_MODE=force) text name
    # It gives up after two minutes, and the other containers do their work meanwhile.
    start without-network --network none --env PAPERLESS_OCR_LANGUAGES=pol
    # Docker gives an empty volume the owner of the folder in the image.
    for name in added added-media; do
        shell $name 'touch /files/file; chown -R 1234:2345 /files'
    done
    start adding "${settings[@]}" --user 1234:2345 \
        --env PAPERLESS_OCR_LANGUAGES="ces tur chi-tra eng nonsense"
    healthy adding
    contains "$(log adding)" "are no languages of Tesseract, and they are not used: nonsense"
    contains "$(log adding)" "getting the data of Tesseract for the language chi-tra"
    if log adding | grep --quiet "the language eng"; then fail "a language of the image is new"; fi
    # The recognition reads a picture of the page.
    upload adding "$documents/named-czech-short.pdf"
    equal "the import" success "$(imported adding)"
    text=$(text_of adding 1)
    contains "$text" "Příloha"
    contains "$text" "běžné zboží"
    docker rm --force --volumes "$run-adding" >/dev/null

    # The files are still there, and nothing asks the network again.
    start added --network none "${settings[@]}" --env PAPERLESS_OCR_LANGUAGES="ces chi-tra"
    healthy added
    if log added | grep --quiet "getting the data"; then fail "the download runs again"; fi

    equal "the exit code" 1 "$(docker wait "$run-without-network")"
    contains "$(log without-network)" "cannot get the language pol yet, the next try is in 1 s: curl: (6)"
    contains "$(log without-network)" "cannot get the language pol of PAPERLESS_OCR_LANGUAGES"
}

test_runs_own_scripts() {
    volume scripts
    volume secrets-of-scripts
    shell secrets-of-scripts "echo $secret >/files/key; chmod 400 /files/key"
    shell scripts '
        cat >/files/10-first <<"END"
[[ $PAPERLESS_SECRET_KEY == "$EXPECTED" ]] && echo "$(id -un) in $PWD has the key"
[ -s ../data/depaper.sqlite3 ] && echo "the database is ready"
curl --silent http://localhost:8000/ || echo "the server is not ready"
exit 3
END
        echo "manage_superuser
KEY='"$secret"' apt-get install something; echo \"the end: \$?\"" >/files/20-second.sh
        printf "set -e\ngrep nothing /etc/hostname\necho never\n" >/files/30-third
        mkdir /files/sub
        echo "echo a file in a subfolder" >/files/sub/00-no.sh
        chmod -R go-w /files'
    start scripts --volume "$run-scripts:/custom-cont-init.d:ro" --env "EXPECTED=$secret" \
        --volume "$run-secrets-of-scripts:/run/secrets:ro" --env PAPERLESS_SECRET_KEY= \
        --env PAPERLESS_SECRET_KEY_FILE=/run/secrets/key
    healthy scripts
    contains "$(log scripts)" "Python file processors installed by these scripts have no effect"
    local part
    for part in "root in $home/src has the key" "the database is ready" "the server is not ready" \
        'the script "/custom-cont-init.d/10-first" failed, exit status: 3; the start goes on' \
        '20-second.sh" may not work in this image, because of line 2: `apt-get`' \
        "error: this image has no packages of Debian" "the end: 1" \
        "  grep nothing /etc/hostname" "/30-third:2: errexit" \
        'the script "/custom-cont-init.d/30-third" failed, exit status: 1; the start goes on'; do
        contains "$(log scripts)" "$part"
    done
    if log scripts | grep --quiet "a file in a subfolder"; then fail "a subfolder counts"; fi
    if log scripts | grep --quiet "$secret"; then fail "the log has a part of a script"; fi

    shell scripts 'chmod 777 /files'
    start open-scripts --volume "$run-scripts:/custom-cont-init.d:ro"
    healthy open-scripts
    contains "$(log open-scripts)" "the scripts in /custom-cont-init.d do not run, because others may"
    if log open-scripts | grep --quiet "running the script"; then fail "a script has run"; fi
}

# The usual commands of scripts give the same output as those of Debian.
test_runs_the_scripts_of_debian() {
    docker build --quiet --build-arg "DEPAPER=$image" --label "run=$run" --tag "$run-debian" \
        ../debian >/dev/null
    local script from
    for script in scripts/*.sh; do
        for from in "$image" "$run-debian"; do
            docker run --rm --interactive --label "run=$run" --entrypoint timeout "$from" \
                60 bash <"$script" >"$folder/${from##*/}.txt" 2>&1 ||
                fail "$script ends with $? in $from: $(tail "$folder/${from##*/}.txt")"
        done
        diff "$folder/${image##*/}.txt" "$folder/$run-debian.txt" ||
            fail "$script has another output than in Debian"
    done

    # The shells alone, with the same tools. docs/image.md has the differences.
    docker create --name "$run-shells" --label "run=$run" --entrypoint /bin/bash "$run-debian" -c '
        set -e
        cd /shells
        ./compare.sh image/bash /bin/bash bash-differences.txt
        ./compare.sh image/dash /bin/dash dash-differences.txt' >/dev/null
    cp -r shells "$folder/shells"
    mkdir "$folder/shells/image"
    docker create --name "$run-programs" --label "run=$run" "$image" >/dev/null
    for script in bash dash; do
        docker cp --quiet "$run-programs:/usr/bin/$script" "$folder/shells/image/$script"
    done
    docker cp --quiet "$folder/shells" "$run-shells:/"
    docker start --attach "$run-shells" || fail "the shells differ from Debian in another way"
}

# The log names the line before the script runs, because the script never ends.
test_names_the_line_where_a_script_waits() {
    volume waiting
    shell waiting '
        printf "echo first\nexec > >(tee /tmp/log)\necho second\n" >/files/10-log.sh
        chmod -R go-w /files'
    start waiting --volume "$run-waiting:/custom-cont-init.d:ro"
    local line='10-log.sh" may not work in this image, because of line 2: `exec`' found=
    for _ in $(seq 100); do
        found=$(log waiting)
        [[ $found != *"$line"*"$line"* ]] || break
        sleep 1
    done
    [[ $found == *"$line"*"running the script"*"running for a minute"*"$line"* ]] ||
        fail "the line and the way out are not in the log twice: $found"
}

# The steps of docs/image.md: an installation with documents and with a script
# that waits for ever in this image goes on with the image on Debian.
test_moves_to_the_image_on_debian() {
    local container=moved-webserver-1 part source=$PWD/../debian
    local moved=(docker compose --progress quiet --project-name "$run-moved"
        --file "$folder/compose.yaml")
    volume own-scripts
    cat >"$folder/compose.yaml" <<END
services:
  webserver:
    image: $image
    environment:
      PAPERLESS_SECRET_KEY: $secret
      PAPERLESS_ADMIN_USER: admin
      PAPERLESS_ADMIN_PASSWORD: $password
    volumes:
      - data:$home/data
      - media:$home/media
      - consume:$home/consume
      - export:$home/export
      - scripts:/custom-cont-init.d:ro
volumes:
  data:
  media:
  consume:
  export:
  scripts:
    name: $run-own-scripts
    external: true
END
    "${moved[@]}" up --detach
    healthy $container
    upload $container "$documents/text.pdf"
    equal "the import" success "$(imported $container)"
    shell own-scripts '
        cat >/files/10-package.sh <<"END"
exec > >(tee /tmp/log)
echo "bc says $(echo "6 * 7" | bc)"
for try in 1 2 3; do apt-get update && apt-get install --yes hello && break; done
hello
END
        chmod -R go-w /files'

    part=$(awk '/^### /{ here = /^### The image on Debian$/ }
        here && /^```$/ { exit }
        here && is_yaml { print }
        here && /^```yaml$/ { is_yaml = 1 }' ../../docs/image.md)
    replace() { # text in the documentation, value for this test
        contains "$part" "$1"
        part=${part/"$1"/"$2"}
    }
    # In CI, GitHub has the commit that is tested here.
    [ -z "${GITHUB_SHA:-}" ] ||
        source="https://github.com/stokaro/depaper.git#$GITHUB_SHA:image/debian"
    replace "https://github.com/stokaro/depaper.git#main:image/debian" "$source"
    replace "image: depaper-debian" "image: $run-moved"
    replace "DEPAPER: depaper" "DEPAPER: $image"
    replace 'PACKAGES: ""' "PACKAGES: bc"
    echo "$part" >"$folder/debian.yaml"
    "${moved[@]}" --file "$folder/debian.yaml" up --detach --build
    healthy $container
    contains "$(log $container)" "bc says 42"
    contains "$(log $container)" "Hello, world!"
    if log $container | grep --quiet "may not work in this image"; then
        fail "the image on Debian has a warning"
    fi
    upload $container "$documents/scan-gray.pdf"
    equal "the imports" "success success" "$(imported $container)"
    equal "the number of documents" 2 "$(number_of_documents $container)"
}

test_tells_what_is_wrong() {
    start wrong --env USERMAP_UID=somebody --env PAPERLESS_PORT=web
    equal "the exit code" 1 "$(docker wait "$run-wrong")"
    contains "$(log wrong)" 'USERMAP_UID is "somebody"'
    contains "$(log wrong)" 'PAPERLESS_PORT is "web"'

    # Everything at once, before the first change.
    volume read-only
    start mistakes --volume "$run-read-only:$home/consume:ro" --env PAPERLESS_SECRET_KEY= \
        --env PAPERLESS_TIME_ZONE=Mars/Olympus --env PAPERLESS_OCR_MODE=always \
        --env PAPERLESS_OCR_LANGUAGE=xyz --env PAPERLESS_AUDIT_LOG=true
    equal "the exit code" 1 "$(docker wait "$run-mistakes")"
    local part
    for part in PAPERLESS_SECRET_KEY 'PAPERLESS_TIME_ZONE is "Mars/Olympus"' \
        'PAPERLESS_OCR_MODE is "always"' "not installed: xyz; mount" \
        "the folder \"$home/consume\" is read-only" "or correct PAPERLESS_CONSUMPTION_DIR" \
        "look for a spelling mistake: PAPERLESS_AUDIT_LOG"; do
        contains "$(log mistakes)" "$part"
    done
    if docker cp "$run-mistakes:$home/data/depaper.sqlite3" "$folder/" 2>/dev/null; then
        fail "the start has made a database"
    fi

    # Root creates only folders that the environment names itself, and the user
    # of the server cannot write to /srv. The check says it as the start does.
    volume elsewhere
    shell elsewhere 'cd /files; echo /srv/archive >place
        echo PAPERLESS_DATA_DIR=/srv/archive >paperless.conf; chmod 644 *'
    local output source command
    for source in PAPERLESS_DATA_DIR_FILE=/settings/place \
        PAPERLESS_CONFIGURATION_PATH=/settings/paperless.conf; do
        for command in check serve; do
            output=$(docker run --rm --label "run=$run" --env "PAPERLESS_SECRET_KEY=$secret" \
                --volume "$run-elsewhere:/settings:ro" --env "$source" "$image" \
                depaper "$command" 2>&1) && fail "$command accepts a folder that nobody creates"
            contains "$output" "does not exist; create it, or mount it there, or correct PAPERLESS_DATA_DIR"
            contains "$output" "only a folder that its environment names in PAPERLESS_DATA_DIR itself"
        done
    done

    # A command has the same checks.
    output=$(docker run --rm --label "run=$run" --env PAPERLESS_OCR_LANGUAGE=xyz \
        "$image" document_index reindex 2>&1) && fail "a command works without the language"
    contains "$output" "not installed: xyz; mount"
}

test_starts_without_a_broker() {
    # Nobody answers at this address, and the password is not in the log.
    start broker --env PAPERLESS_REDIS="redis://:$password@does-not-exist:6379" \
        --env PAPERLESS_REDIS_PREFIX=archive
    healthy broker
    equal "the lines about the broker" 1 "$(log broker | grep --count "message broker")"
    if log broker | grep --quiet "$password"; then fail "the log has the password"; fi
    upload broker "$documents/scan-gray.pdf"
    equal "the import" success "$(imported broker)"
}

test_opens_files_with_qpdf_in_a_privileged_container() {
    # Ubuntu 26.04 has an AppArmor profile for /usr/bin/qpdf, which reaches such
    # a container. It refuses this name.
    start privileged --privileged
    healthy privileged
    inside privileged qpdf --empty /tmp/work.tmp
    upload privileged "$documents/scan-gray.pdf"
    equal "the import" success "$(imported privileged)"
}

test_has_the_tools_and_their_licenses() {
    docker run --rm --label "run=$run" --entrypoint bash "$image" -c '
        set -euo pipefail
        fail() { echo "FAILED: $*" >&2; exit 1; }
        for tool in awk bash curl date diff file find gosu grep gunzip gzip id ps ptah qpdf sed sh \
            stat tar tesseract tini xargs ZXingReader; do
            path=$(PATH=/usr/local/lib/depaper:$PATH command -v $tool) || fail "$tool is missing"
        done
        [ "$(tesseract --list-langs | tail -n +2 | sort | tr "\n" " ")" = \
            "deu eng fra ita osd spa " ] || fail "wrong languages"
        [ "$(qpdf --show-crypto)" = native ] || fail "qpdf uses other cryptography"
        [ "$(ZXingReader -version)" = "ZXingReader 2.3.0" ] || fail "wrong barcode reader"

        # The build compares the texts with image/license-texts.txt.
        cd /usr/share/licenses/depaper
        for file in README.txt versions.txt web/packages.md; do
            [ -s "$file" ] || fail "$file is missing"
        done
        # A heading of two lines and a list are followed by the texts.
        for part in "rust.txt tokio" "rust.txt sqlx" "rust-tools.txt uu_grep" \
            "rust-tools.txt uu_ls" "ptah/modules.txt github.com/hashicorp/hcl/v2" \
            "ptah/modules.txt github.com/go-sql-driver/mysql"; do
            [ "$(grep -c "^${part#* }[ @]" "${part% *}")" -ge 2 ] || fail "${part#* } has no text"
        done
        [ "$(grep -c "^==========" rust.txt)" -gt 100 ] || fail "rust.txt has too few texts"
        # C code inside of Rust packages.
        grep -q "K.Kosako" rust-tools.txt || fail "the text of Oniguruma is missing"
        grep -q "Daan Leijen" rust.txt || fail "the text of mimalloc is missing"

        # The build compares each file with image/parts.txt. Nothing came later.
        cut -f 1 files.txt | sort >/tmp/listed
        find / -xdev -type f ! -path "/proc/*" ! -path "/sys/*" ! -path "/tmp/*" ! -path "/run/*" \
            ! -path "/usr/src/paperless/*" | sed "s|^/||" | sort >/tmp/found
        # The container runtime writes the first group, and the check the last two.
        grep -vxE "etc/(hosts|hostname|resolv.conf)|[.]dockerenv|dev/console|usr/share/licenses/depaper/(files|versions).txt" \
            /tmp/found >/tmp/own
        diff /tmp/listed /tmp/own || fail "files.txt is not the list of the files"
        if cut -f 3 files.txt | grep -E "GPL" | grep -v "WITH GCC-exception-3.1"; then
            fail "a part is under the GPL"
        fi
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
