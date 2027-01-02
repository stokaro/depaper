# The container image

The image has everything that one installation needs: the server with its web interface, Ptah for the database, and the engines that read documents. It is made to take the place of the image of paperless-ngx v3.6.3 in an existing compose file: change the name of the image, and leave the volumes, the ports, the user and the settings as they are.

**No image is published yet** ([#63](https://github.com/stokaro/depaper/issues/63)), and Depaper is in development. Do not use it as the only place for real documents. Make a backup before you try it with a copy of an existing installation, see [the takeover](decisions/takeover.md). [What does not work yet](migration.md#what-does-not-work-yet) has the list of missing functions.

The first start takes over the data of an installation with SQLite, PostgreSQL or MariaDB, and Depaper goes on with the same system.

## Build and start

For a new archive, the [Compose installer](install.md) offers a guided setup and six ready configurations.

Follow [the first scan](first-steps.md#start-with-an-empty-archive) to build the image from a checkout, keep the secret key and start a local test with two fresh volumes. To work with an existing archive, follow the [migration guide](migration.md) instead.

The build works for `linux/amd64` and `linux/arm64`, each on a machine of its kind. It needs Docker Engine 28 or later: the builder of older versions calls itself by a name that one of the download servers refuses, and then stops with `digest mismatch`. Allow 30 GB of disk space.

The arm64 image was tried on 2027-01-01 on an emulated machine with the processor of a Raspberry Pi 4 (Cortex-A72, four cores, 4 GB of memory, Debian 13). It imported a scan, found its text and gave the original back. Nobody has tried it on the device itself yet, so its speed there is not known.

On amd64, a download has 166 MB, and the image on Debian needs about 40 MB more. `docker images` shows 613 MB, because Docker with its new storage counts the packed and the unpacked layers together. About 160 MB of the unpacked files are Depaper itself, half of it for [office files](imports.md#office-files), and about 150 MB are Ptah. [#339](https://github.com/stokaro/depaper/issues/339) is about a smaller program.

## Identify a build

Both CI image jobs build the commit they checked out. To try the same build locally, run these commands from the repository root. Set `context` to the Docker context for the build.

```sh
bash image/build.sh "$context" --load --tag depaper:test
docker --context "$context" image inspect --format '{{json .Config.Labels}}' depaper:test
sh image/test/labels.sh "$context" depaper:test > software.txt
```

The script uses the files committed at `HEAD`. Edits in the working directory stay out of the image. A direct `docker build` still lets you try local edits.

| OCI label | What to check |
| --- | --- |
| `org.opencontainers.image.source` | The Depaper repository |
| `org.opencontainers.image.revision` | The full commit ID. For a pull request, CI builds the test merge. |
| `org.opencontainers.image.version` | The workspace version, also in `depaper --version` and the image inventory |
| `org.opencontainers.image.licenses` | MIT for Depaper. Bundled software has its own licenses in `/usr/share/licenses/depaper/`. |

Several development commits can have the same version. Use the revision to tell them apart. Labels describe a build. They do not authenticate its publisher.

To check a build without running it, open the CI run in GitHub Actions. The
image jobs keep `software-amd64` and `software-arm64` as artifacts for seven
days. Each has the inventory as a text and as an [SPDX](https://spdx.dev) file
for other programs. These are inventories of test builds. Check the job result separately.

The text has these parts.

The first three lines give the revision, local image ID and platform.
Then come the [build images](#update-a-build-image) from that revision.
CI uses these defaults. If you override a build argument locally, the list
still shows the defaults. The versions list gives the version and source
of each part. In the file list, look up a path such as
`usr/local/bin/tesseract` to see the components and
licenses of that file. The check compares both entries for Tesseract with
the program in the image. Full license texts stay in the image.

## Check a release

There is no release yet. Each one will have a signature that names the workflow and the tag it comes from. Nobody keeps a key for it. To check the image, use [Cosign](https://docs.sigstore.dev/cosign/system_config/installation/) 3, here for the version 0.3.1:

```sh
cosign verify ghcr.io/stokaro/depaper:0.3.1 \
    --certificate-identity https://github.com/stokaro/depaper/.github/workflows/release.yml@refs/tags/v0.3.1 \
    --certificate-oidc-issuer https://token.actions.githubusercontent.com
```

`0.3`, `latest` and the other names lead to the same image as the full version, so the same command works with them. The image `edge` comes from `.github/workflows/edge.yml@refs/heads/main`.

For the files of a release, check the signature of the list of checksums, and then the files with this list:

```sh
cosign verify-blob SHA256SUMS --bundle SHA256SUMS.sigstore.json \
    --certificate-identity https://github.com/stokaro/depaper/.github/workflows/release.yml@refs/tags/v0.3.1 \
    --certificate-oidc-issuer https://token.actions.githubusercontent.com
sha256sum --check --ignore-missing SHA256SUMS
```

`tools/check-release.sh v0.3.1 <folder>` in a checkout does both. The [maintainers' page](releasing.md#version-numbers) explains the names of the image.

## What stays the same

| | |
| --- | --- |
| Volumes | `/usr/src/paperless/data`, `/usr/src/paperless/media`, `/usr/src/paperless/consume`, `/usr/src/paperless/export` |
| Working directory | `/usr/src/paperless/src` |
| Port | 8000, or the one in `PAPERLESS_PORT` or `GRANIAN_PORT` |
| User | `paperless` with the IDs 1000, or those in `USERMAP_UID` and `USERMAP_GID` |
| Own scripts | `/custom-cont-init.d`, with the names `bash`, `sh`, `curl` and `gosu`, see [own scripts](#own-scripts) |
| Fonts | Liberation and Droid Sans Fallback for PDF files that do not contain their fonts, and for office files. Carlito and Caladea take the place of Calibri and Cambria in [office files](imports.md#office-files). PDF files, scans and texts do not use them. A logo in the format SVG can, as it can use every font here. |
| Text recognition | Tesseract with English, German, French, Italian and Spanish, and more with `PAPERLESS_OCR_LANGUAGES` |
| Barcodes in OCR zones | ZXingReader 2.3.0. Outside the image, the Debian 13 package is `zxing-cpp-tools`. |

## What is missing

- The image has no `apt-get` and no Python. If your scripts need them, build [the image on Debian](#the-image-on-debian).
- Some settings have [no effect](settings-without-effect.md), because Depaper does not have the part that they are for. The log of the start names those that you use.
- The image omits `gpg` (GPL). Only [decryption of incoming mail](mail.md#encrypted-mail) needs a separate installation.
- The image cannot read [HEIC pictures](#heic-pictures), the usual format of photos on an iPhone.

## HEIC pictures

**The image refuses HEIC pictures. Send a photo as JPEG or PDF, or build an image that reads them.** HEIC uses the video format HEVC. Patents can matter for whoever hands out a program that decodes HEVC, and the license of a decoder does not cover them. This question is open. So the public image and the [Linux packages](linux.md), which are made from it, have no decoder.

- An upload is refused, and the answer says why.
- A file in the consumption folder stays there, and a failed task has the reason.
- A HEIC file in a mail is not imported. The log of the mail names it.
- HEIC documents that are in the archive already stay as they are, with their archive files and thumbnails. Depaper cannot read their text again.

On an iPhone, **Settings > Camera > Formats > Most Compatible** makes the camera save JPEG files from then on.

The source code has the decoder, and a program from `cargo build` contains it. For an image with it, run this from the repository root:

```sh
bash image/build.sh "$context" --build-arg HEIC=yes --load --tag depaper:heic
```

Look at the patents yourself before you give such an image to others.

## Other languages

The image has the data for English, German, French, Italian and Spanish. The start of the container adds the languages in `PAPERLESS_OCR_LANGUAGES`:

```yaml
services:
  webserver:
    environment:
      PAPERLESS_OCR_LANGUAGES: pol chi-tra
      PAPERLESS_OCR_LANGUAGE: pol+eng
```

The names in `PAPERLESS_OCR_LANGUAGES` are separated by spaces and have hyphens, as in the packages of Debian. `PAPERLESS_OCR_LANGUAGE` has the names of Tesseract, for example `chi_tra`. [`languages.txt`](../apps/depaper/src/languages.txt) lists both. The log names what is not in this list, and the start goes on.

The data comes from [tessdata_fast 4.1.0](https://github.com/tesseract-ocr/tessdata_fast/tree/4.1.0), as in the image, and Depaper compares each file with a fixed checksum, also at each start. It stays in the folder `tessdata` of the data folder. So this works without root, the next container does not need the network, and a language stays there when you take it out of the setting. If a download fails, the start tries it again for two minutes, with a line in the log each time, and then ends with a message. `curl` does the download, so `https_proxy` works.

Some proxies of companies open the encrypted connections and need a certificate authority of their own. Give the container a file with its certificate. It takes the place of the usual list for this download, and the user of the server must be able to read it:

```yaml
    environment:
      CURL_CA_BUNDLE: /certs/company.pem
    volumes:
      - ./company.pem:/certs/company.pem:ro
```

To use other data, mount the file into the folder of the image:

```yaml
    volumes:
      - ./my_own.traineddata:/usr/share/tesseract-ocr/5/tessdata/my_own.traineddata:ro
```

If a language in `PAPERLESS_OCR_LANGUAGE` has no data, the container ends with a message that names all missing languages. With `restart: unless-stopped` in the compose file, Docker starts it again and again, after a while once in a minute, and the message is in the log each time. It ends before it changes the database, so the old container can go on with it.

## Own scripts

The start runs each file in `/custom-cont-init.d` once, in the order of the names. Subfolders do not count. The database is ready then, and the server starts after the last script. A script runs with `bash`, as the user of the container, which is root by default, and in `/usr/src/paperless/src`. It sees the environment of the container. A value from a secret file is there too: with `PAPERLESS_DBPASS_FILE`, the script has `PAPERLESS_DBPASS`. If a script fails, the log has its exit code, and the start goes on. If `set -e` has ended it, the log also has the command and its line, except in the image on Debian. `bash -O verbose_errexit script.sh` shows it when you try a script yourself. If one runs for more than a minute, the log says that the server waits for it. A command in place of the server runs no scripts.

A script of root is dangerous if somebody else can change it. So no script runs if the folder or one of the entries does not belong to root, or if its group or others may write to it. The log says which one it is. `chown -R root:root` and `chmod -R go-w` on the host repair that. Kubernetes gives everybody the right to write in the folder of a `ConfigMap`. Mount the single files with `subPath` there.

Try your scripts before you use them with your documents. This starts a new and empty archive with them, and Docker removes it when you press Ctrl+C:

```sh
docker run --rm --interactive --tty --env PAPERLESS_SECRET_KEY="$(openssl rand -hex 32)" \
    --volume "$PWD/scripts:/custom-cont-init.d:ro" depaper
```

The start reads the scripts before it runs them, and the log has a warning for each of these:

- `exec` with `>( )`
- the variables that are always empty here
- `sed` with `\U`, `\L`, `\u` or `\b`
- `apt-get`, `apt` and `pip`

A warning has the name of the script and the numbers of the lines, and never their content. The script runs all the same. The check looks at single lines, so it can be wrong. It does not see the other differences below, and not the files that a script starts. If you do not want to change a script, take [the image on Debian](#the-image-on-debian). It has the usual programs, and no warnings.

No program in the image is under the GPL. So these are not the programs of Debian, although they have their names:

| Names | Program |
| --- | --- |
| `bash` | OSH, the shell of [Oils](https://oils.pub) 0.38.0, with four [small repairs](../image/shells/repairs) |
| `sh` | [dash](http://gondor.apana.org.au/~herbert/dash/) 0.5.13.6, which is `sh` in Debian too |
| `ls`, `cp`, `date`, `stat`, `sort` and the other small tools | [uutils coreutils](https://github.com/uutils/coreutils) 0.13.0 |
| `find`, `xargs`, `grep`, `diff`, `cmp` | the other projects of uutils |
| `awk` | [the One True AWK](https://github.com/onetrueawk/awk) |
| `gzip`, `gunzip`, `zcat` | [pigz](https://zlib.net/pigz/) |
| `sed`, `tar`, `ps`, `hostname`, `vi` and others | [toybox](https://landley.net/toybox/) |
| `curl`, `file`, `gosu`, `tini` | the usual ones |

`image/test/scripts` has longer scripts with the usual tools. They print the same in this image and in Debian, and CI compares it.

### The shell

CI also runs the 275 short scripts in [`image/test/shells`](../image/test/shells) with these shells and with the ones of Debian 13. With `bash`, 234 of them do the same. [`bash-differences.txt`](../image/test/shells/bash-differences.txt) lists the others. 364 more scripts have each kind of command with each kind of redirection, and all of them do the same. The way in the last column works in both shells.

These differences come **without a message**, so look for them first:

| In a script for `bash` | What is different | What works |
| --- | --- | --- |
| `exec > >(tee file)` | The script never ends, and the server does not start. The log names the line before the script runs, and again after a minute. | `{ ...; } 2>&1 \| tee file` around the commands, or `exec >file` |
| `exit`, `cd` or a new value in the last part of a pipe, as in `cat list \| while read -r x; do exit 1; done` | The last part does not run in a process of its own. So `exit` ends the whole script, and the new folder or value stays. | `while read -r x; do ...; done < <(cat list)` does this in both shells. For the opposite, put `( )` around the last part. |
| `trap ... EXIT` inside of `( )` or `$( )` | It does not run. | Write the command at the end of the `( )`. |
| `for name in ...` in a function | The variable `name` is gone after the function. | Copy it to another variable in the loop. |
| `&` in `${text/b/[&]}` | It stays a `&`. | `sed 's/b/[&]/'` |
| `EPOCHSECONDS`, `EPOCHREALTIME`, `SRANDOM`, `BASH`, `BASH_COMMAND`, `BASH_SUBSHELL`, `GROUPS`, `HOSTTYPE`, `MACHTYPE` | They are empty. With `set -u`, the script ends with a message. | `date +%s` for the time, `id -G` for the groups, and `uname -m` for the kind of computer |
| `RANDOM=42` | The numbers after it are not the same each time. | `awk 'BEGIN { srand(42); print int(rand() * 100) }'` |

Smaller ones: `echo -E` prints `-E`, `-nt` and `-ot` compare whole seconds, `declare -p` prints lists in another form, scripts can use an `alias`, and `${text^^}` treats the letter ß differently.

These things end with **a message** in the log that has the line of the script:

| Missing | What works |
| --- | --- |
| `map[key]` for a `declare -A map`, without quotes | `map["key"]` or `map[$name]` |
| Patterns such as `@(a\|b)` and `+(0)` | `[[ $text =~ ^(a\|b)$ ]]`, or `case` |
| `shopt -s globstar` and `nocaseglob` | `find`, with `-iname` |
| Numbers with a point in `printf` | `awk 'BEGIN { printf "%.2f\n", 1 / 3 }'` |
| `let`, `declare -i` | `x=$((x + 1))` |
| `declare -l`, `declare -u` | `${text,,}`, `${text^^}` |
| `command \|& tee file` | `command 2>&1 \| tee file` |
| `read -t 5 text` | `text=$(timeout 5 head -n 1)` |
| `readarray -d ''` | `while IFS= read -r -d '' x; do list+=("$x"); done < <(find . -print0)` |
| `export -f`, `bash -s` | a script in a file |
| `$((08 + 1))`, and a new value for a `readonly` name | `$((10#08 + 1))`. Oils ends the script at both mistakes. |
| `coproc`, `trap ... RETURN`, `select` in one line | |

Oils ends the script at most of these. At `let`, `coproc` and wrong options it goes on with the next command, except after `set -e`.

`docker exec -it <container> bash` works with the arrow keys, the history and the names of files. It does not complete the names of commands.

### The tools

- `sed` does not know `\U`, `\L`, `\u` and `\b`, and gives no message. `\<` and `\>` work for the borders of words. `/a/I`, `1~2p`, `0,/a/` and the long form `--expression` end with an error.
- `diff` does not know `-r`, and `ps` does not know `aux`.
- `flock` locks only the number of an open file, as in `flock 9`, and does not start a command.
- `awk` has no functions of GNU, such as `gensub` and `strftime`.
- `perl`, `getent`, `useradd`, `runuser` and `xz` are not there. For another user, use `gosu`.
- `su` needs its options before the name, as in `su -s /bin/bash -c 'id' paperless`. In the other order it ends with an error.
- `tesseract` reads only simple pictures such as PNM and BMP. Depaper gives it nothing else. For a script, convert the picture first.
- `curl` has no HTTP/2, and no names of hosts with letters outside of ASCII.

### The image on Debian

If a script needs the usual `bash`, or packages from `apt-get`, build an image with the same Depaper on top of Debian 13. Docker builds it on your computer, and you need no copy of the repository. Nobody publishes this image, because Debian has programs under the GPL.

Change these lines of the service in your compose file. Volumes, ports and settings stay as they are:

```yaml
services:
  webserver:
    image: depaper-debian
    pull_policy: never
    build:
      context: https://github.com/stokaro/depaper.git#main:image/debian
      args:
        DEPAPER: depaper
        PACKAGES: ""
```

- `DEPAPER` is the image of Depaper that you have used until now.
- `image` is the name of the new one. It must be another name, or the new image takes the place of the old one.
- `pull_policy: never` is there because no registry has the new image. `docker compose pull` leaves it out then.
- `PACKAGES` has the packages of Debian that your scripts need, for example `ghostscript python3-pip`. They are in the image then, and a script does not get them again for each new container. `apt-get` works in a script too. `pip` needs `python3-pip`, and its option `--break-system-packages`.

This command builds the image and starts it. Use it again after a change of these lines, and after each update of Depaper:

```sh
docker compose up --detach --build
```

For the newest packages of Debian, run `docker pull debian:trixie-slim` and `docker compose build --no-cache` before it.

**No image of Depaper is published yet** ([#63](https://github.com/stokaro/depaper/issues/63)). Until then, build it first, also without a copy of the repository:

```sh
docker build --file image/Dockerfile --tag depaper https://github.com/stokaro/depaper.git#main
```

## User and folders

The container starts as root and does these steps:

1. It waits up to 60 seconds for the server of the database, because Compose often starts both at the same time.
2. It does the [checks at the start](settings.md#checks-at-the-start) and looks at the data that it finds, and changes nothing. The start ends here if there is a mistake, for example if the old container still runs, if the database or the documents are missing, or if the takeover cannot work. The log has all mistakes of the settings, the folders and the programs at once. The database comes after them.
3. It creates the folders that are missing, and changes the owner of each file in the data, media, consumption, export and scratch folders, and in the folder of `PAPERLESS_LOGGING_DIR`, that belongs to somebody else. It only looks at files that have the right owner, so this is quick in a large archive. If the owner cannot change, for example on a network share, the log has a warning. The start goes on if the server can write to the data, media and consumption folders all the same.
4. It gets the data of [other languages](#other-languages), as the user of the server.
5. If there are [own scripts](#own-scripts), it prepares the database and runs them.
6. It gives up root for good and starts the server.

A command in place of the server also runs if step 2 fails, because it can be the way out. Steps 3 and 4 are left out then.

If the consumption folder is on a share that [does not answer](imports.md#how-depaper-finds-the-files), these steps leave it alone, and the server starts without it. When the share is back, the server uses the folder with the owners that its files have. Only the next start of the container can change them.

Other people may be able to change some of the files that the start needs. So root uses only these:

| What | Who can change it | What the start does |
| --- | --- | --- |
| Programs of the image, `/etc/passwd`, `/etc/group` | root | It runs and writes them as root. |
| Own scripts in `/custom-cont-init.d` | root, or else they do not run | It runs them as root. |
| Environment of the container | whoever starts the container | It uses it as root. `USERMAP_UID` and `USERMAP_GID` work only here. |
| Files in `PAPERLESS_..._FILE` of the environment | their owner | Root reads them, so they can have the mode 0400. It follows a link on the way only if nobody else can have made it. |
| `paperless.conf` and the files that it names | possibly the server, or somebody with access to the folder | The user of the server reads them. If only root can read one of them, the start ends with a message. |
| Old data | the old container | The owner of the files reads it in step 2, but never root. |
| Data, media, consumption, export and scratch folders | the server, and everybody with access to a share | Root changes only owners in them, and never reads or runs a file. |
| `/usr/src/paperless/.gnupg` | the server | Root creates it and changes the owners in it, as in the folders above. |
| `/usr/src/paperless` and `/usr/src/paperless/src` | root | |
| Health check | whoever starts the container | Docker runs it as root every 30 seconds. It gives up root before it reads a file. |
| Command in place of the server, `docker exec` | whoever starts it | It runs as the user who calls it. The commands of Depaper give up root before they read `paperless.conf`. |

Root corrects the owners only in the folders that the environment names, and in the usual ones. If only `paperless.conf` names a folder, it must belong to the user of the server already, and a warning says so if it does not.

A link in the path of a folder could lead root to a file of somebody else. So root follows a link only if root owns it, and if it lies in a folder that belongs to root and that nobody else can write to. This holds for each part of the path. With another link, the owners stay as they are, and the log names the link. The server itself still follows it. If the link is right, write the folder that it leads to into the setting, or mount that folder instead. The start also refuses folders of the system, such as `/etc`.

The user of the server cannot write to its working directory `/usr/src/paperless/src`. An own script that runs as this user and writes a file there needs another folder, for example `../export`.

`USERMAP_UID=0` is possible, as in paperless-ngx v3.6.3, and the server runs as root then. This is right for a container runtime without root, where root of the container is an ordinary user of the host. In all other cases, whoever finds a mistake in the reading of documents controls the whole container. The log has a warning.

A container with `user:` in the compose file, or with `--user`, starts without root. The folders must belong to this user already. `USERMAP_UID` and `USERMAP_GID` have no effect there. `--cap-drop ALL` and `no-new-privileges` work with it.

A read-only root file system works with and without root. It needs a writable `/tmp`:

```yaml
services:
  webserver:
    read_only: true
    tmpfs: /tmp
```

If the data or the media folder is not mounted, Docker makes a volume without a name for it. A new container does not get this volume, so the log has a warning.

## Ports and health

The server listens on all addresses, for IPv4 and IPv6. `PAPERLESS_BIND_ADDR` or `GRANIAN_HOST` names one address. On a system without IPv6, it listens on IPv4 only.

Kubernetes writes an address such as `tcp://10.0.0.5:8000` into `PAPERLESS_PORT` if a service has the name `paperless`. Depaper ignores it. `GRANIAN_PORT` sets another port there.

The health check asks the server on the configured port, and the server asks its database. In paperless-ngx v3.6.3 the check always uses port 8000. The check does not read files as root. If `PAPERLESS_PORT_FILE` or `PAPERLESS_BIND_ADDR_FILE` names a file that only root can read, the server uses it, but the check asks at the usual address and calls the container unhealthy. So write the port and the address into `PAPERLESS_PORT` and `PAPERLESS_BIND_ADDR`, which are no secrets. A start that changes a large database can take longer than five checks, so failures count only after ten minutes or after the first success.

A stop takes less than ten seconds, also during an import. The next start begins this import again, see [imports](imports.md#a-stop-at-any-moment). The same holds after `docker kill` and after a power failure.

### Memory

`top` and similar tools show 65 to 80 MB for the server after an import. About two thirds of this are pages of the program file, which Linux takes back when something else needs the memory. The rest is what the server really holds: about 15 MB after the start, and 18 to 26 MB after imports. It does not grow with their number.

Reading a document needs more, for each page that Depaper reads at the same time. These are as many as there are processors, or as `PAPERLESS_THREADS_PER_WORKER` says.

With two pages at a time, the smallest limit that worked in all trials for a scan of 20 pages was 210 MB. With 200 MB, one of four imports succeeded, and with 190 MB none. On a machine with 16 processors, an earlier build of the image needed between 350 and 700 MB for this scan.

If the memory is not enough, Linux ends the import and not the server. The task gets the status `failure` and a message that names the memory, Depaper keeps the file, and the server goes on. This also holds without a limit when the memory of the whole computer is full: the processes that read documents ask Linux to end them first.

The image sets two variables for mimalloc, the part of the server that takes and returns memory. You do not need to change them:

- `MIMALLOC_PURGE_DELAY=0` gives unused memory back to the system at once. Otherwise the server keeps it, for example the 64 MiB of a sign-in.
- `MIMALLOC_ALLOW_THP=0` turns off memory pages of 2 MB for the server and the programs that it starts. With them, a few bytes in use can keep 2 MB.

Without the two, the server kept up to 128 MB after an import. The first one [costs time on amd64](#speed). If memory does not matter to you, set `MIMALLOC_PURGE_DELAY=10`. The [decision record](decisions/document-engines.md) has all measurements.

The server itself needs memory for the sign-in: 64 MiB for each check of a password, and at most 256 MiB for all checks at the same time. See [passwords](decisions/passwords.md#rules-that-come-with-it).

### What a document can reach

A document comes from a stranger, and a file can be made to use a fault in a library. So the processes that read documents give up their rights at their start. They read only their own document, the programs, the fonts and the languages of the text recognition. They write only into a folder for this document, and open no connection.

This needs no option for the container. It works without root, with the usual security profile of Docker, and with a read-only root folder. The kernel of the host needs [Landlock](https://docs.kernel.org/userspace-api/landlock.html), which is part of Linux since version 5.13. Some systems have it turned off. Then documents are imported as before, and the log says at the start what is missing:

```text
documents are imported, but with less protection: a fault in a library that reads them could read other files of this user, because Landlock is missing or turned off in the kernel, or the container does not allow it
```

`docker compose exec webserver depaper check` says the same. `cat /sys/kernel/security/lsm` on the host shows whether `landlock` is on.

Without a container, keep the documents and the data of Depaper away from the folders of programs, such as `/usr/lib` and `/usr/share`. A process that reads a document can read all files there. The log names such a folder at the start. The programs that Depaper uses, such as Tesseract, can be anywhere, but the libraries that they load have to be in one of the usual folders.

Fonts and languages can be at another place, with a link to them in the usual folder. Depaper looks for these links at its start, so restart it after you add one.

## Commands

The commands of paperless-ngx have their known names, in the short form and in the form `python3 manage.py`, and any user can call them:

```sh
docker compose exec webserver createsuperuser
docker compose exec webserver python3 manage.py document_index reindex
docker compose run --rm webserver manage_superuser
```

They run as the user of the container, in `/usr/src/paperless/src`, with the settings of the server. [commands.md](commands.md) has the list. Review the [local approval for indexing](settings.md#index-document-passages) before running `document_llmindex`.

`docker compose exec webserver depaper check` looks for mistakes in the installation and changes nothing. `docker compose run --rm webserver depaper check` does the same before the first start: it creates no folder and changes no owner. It does not report what the next start repairs, such as a missing folder or a wrong owner.

A command that is not from Depaper, such as `bash`, runs as the user of the container runtime, which is root by default.

## Parts and licenses

The image has no file under the GPL, the LGPL or the AGPL. It has no Linux distribution as its base: it consists only of the parts in [`image/parts.txt`](../image/parts.txt), with [musl](https://musl.libc.org) as the C library. The build compares each file with this table. It stops if a file is in no line, if a program or a library has no line of its own, or if a part has no version, a license that is not allowed, or not all of the license texts in [`image/license-texts.txt`](../image/license-texts.txt). The table is what protects the image. The build also looks for the usual words of the GNU licenses in each file, but many programs do not have them. The parts that a compiler puts into each program are under the GPL with an exception that allows this, and the table names them.

`/usr/share/licenses/depaper` in the image has the license texts of all parts. `README.txt` there says which file is for which part, `files.txt` lists each file with its part and license, and `versions.txt` has the versions and the places of the sources. `ptah/modules.txt` has the texts of the Go modules in Ptah. Four of them are under the MPL-2.0 and one is so in part, and the file says how to get their source.

[The record about the engines](decisions/document-engines.md#licenses-and-duties) has the reasons. A security scanner that looks for the packages of a distribution finds none in this image. Give it the SPDX list instead: CI keeps it with the inventory, and `image/sbom.sh` writes it for your own build.

### Updates

[Publish a release](releasing.md) describes what happens for a version tag.
The workflow builds the tagged tree without the caches of CI, repeats all
tests of the image and looks for [known weaknesses](releasing.md#known-weaknesses)
in its parts. Then it publishes the release.

#### Update a build image

The five global arguments at the top of [the Dockerfile](../image/Dockerfile)
name the images for the build stages. Each tag has a SHA-256 digest for
one index with both Linux platforms. The final stage starts from `scratch`.
These digests do not fix the versions of packages fetched during a build.
For example, the Alpine package server can have a newer version of OpenSSL.

The weekly workflow **Check build images and known weaknesses** compares those tags with Docker Hub.
To repeat the check, use Python 3 and Docker Buildx from the repository root.

```sh
python3 -B image/test/bases.py --check-tags "$context" < image/Dockerfile
```

If a tag moved, review the new index and its upstream changes. Check for
both `linux/amd64` and `linux/arm64` before updating the matching `ARG`.
Run the check again and test both native builds in CI. A network failure
also stops the weekly check. Retry it before changing a digest. The job
never edits the Dockerfile. Pull requests check for missing digests without
requiring the tag to keep its old value.

#### Update a component

No distribution updates the parts of this image. A repaired version comes only with a new build, and for most parts somebody must change a number first. The [check for known weaknesses](releasing.md#known-weaknesses) reads public databases each week and before a release. It knows the packages in Depaper, Ptah, gosu and the web interface, the library of Go, SQLite, the packages of Alpine, and most programs in C. It does not know PDFium, the fonts, Oils, dash, `awk`, tini, ZXing and stb, so look at their news yourself.

| Part | Where its version is | Where news about security come from |
| --- | --- | --- |
| Rust packages in Depaper | `Cargo.lock`, `cargo update --package <name>` | CI and version tags use the [same dependency check](../.github/actions/dependencies/action.yml), including the [RustSec](https://rustsec.org) list. |
| `coreutils`, `diffutils`, `find`, `xargs`, `grep` | `cargo install` in `image/Dockerfile` | the releases of [uutils](https://github.com/uutils), and RustSec for the packages in `rust-tools.txt` |
| Tesseract, Leptonica | [`tools/install-tesseract.sh`](../tools/install-tesseract.sh) | the releases of [Tesseract](https://github.com/tesseract-ocr/tesseract/releases) and [Leptonica](https://github.com/DanBloomberg/leptonica/releases) |
| PDFium | [`tools/install-pdfium.sh`](../tools/install-pdfium.sh) | [the releases of Chrome](https://chromereleases.googleblog.com). PDFium reads files of strangers, so it needs a new version often. |
| qpdf, `file`, curl, `awk`, pigz, tini, toybox, Oils, dash | `ADD` lines in `image/Dockerfile` | the page of each project in `versions.txt`, and for curl [its own list](https://curl.se/docs/security.html) |
| Ptah | [`tools/install-ptah.sh`](../tools/install-ptah.sh) and `crates/database/src/ptah.rs` | its [releases](https://github.com/stokaro/ptah/releases), see [how to change it](database-changes.md#change-the-version-of-ptah) |
| gosu | `ADD` line, and the version of Go in `GO` | its [notes about security](https://github.com/tianon/gosu/blob/master/SECURITY.md) |
| musl, OpenSSL, zlib, libjpeg-turbo, libedit, ncurses, certificates, time zones | The pinned `ALPINE` and `RUST` images and packages installed by `apk` | [the list of Alpine](https://security.alpinelinux.org) |
| Fonts | Packages installed from Debian 13 | [the list of Debian](https://www.debian.org/security/) |
| Packages of the web interface | `web/pnpm-lock.yaml` | `pnpm audit` in `web/` |

To update a part, change its version and its checksum, build the image and run its [tests](#tests). With a wrong checksum the build stops. A new version of `bash` or `sh` can change the [list of differences](#the-shell), and the tests say so. Three of the files in `image/shells/repairs` go away with the next version of Oils, and each file says when. The build stops if one does not fit any more. The packages of Alpine and Debian have no checksum in this repository, but the signature of the distribution. For new ones, build without old layers:

```sh
docker build --pull --no-cache --file image/Dockerfile --tag depaper .
```

This refreshes downloads during the build. Packages already in a pinned
image can keep their old versions. For example, the musl loader comes
from the `files` stage based on `RUST`. To pick up a new loader from that
image, [update its digest](#update-a-build-image) too. Check the installed
versions in `/usr/share/licenses/depaper/versions.txt` after rebuilding.

### Speed

musl is slow when many threads take and return memory. So the program has another allocator, mimalloc, and SQLite does not count its memory. These are seconds with 16 clients at the same time:

| Work | arm64, before | arm64, now | amd64, before | amd64, now |
| --- | ---: | ---: | ---: | ---: |
| 3,000 lists of documents | 2.62 | 0.80 | 5.56 | 4.67 |
| 3,000 searches | 1.86 | 1.72 | 9.62 | 10.22 |
| 6,000 single documents | 0.81 | 0.75 | 1.37 | 2.71 |

The server had four processors on arm64, and two on amd64, on a computer with other work at the same time. So compare only the two columns of one computer. Single documents are slower on amd64, because the server gives memory back at once. A request still takes less than half a millisecond of this time. "Before" is the program with glibc and without these two changes, as it ran in the earlier image on Debian. The [decision record](decisions/document-engines.md) has the other allocators that were tried.

### Texts of old documents

Tesseract 5.5.6 in this image reads some scans differently than 5.5.0, the version in Debian 13. The texts in the archive do not change. Only a document that somebody processes again gets a new text. Of 36 scanned test pages, 31 have the same text. In four of the others, single letters and signs differ. The fifth one has many small dots, and 5.5.6 reads much more of it. Thumbnails and files without text recognition do not change.

## Tests

`image/test/run.sh` tests a built image, also on another Docker host. It uploads the invented documents of [`crates/test-documents`](../crates/test-documents/README.md), which this command writes: `cargo run -p depaper-test-documents -- target/test-documents`. CI builds and tests the image on amd64 and arm64 for each pull request. It publishes nothing.

### The caches of CI

A build of the image without a cache compiles about 1,000 packages of other projects, which takes half an hour or more. So `main` keeps three things for the next runs:

| What | When it is made again |
| --- | --- |
| The tools of the image, from Tesseract to Ptah and its license texts | after a change of their versions or of `image/Dockerfile`, and each week |
| The compiled packages of other projects, the stage `dependencies` | after a change of `Cargo.lock`, a `Cargo.toml`, `image/Dockerfile` or a crate of Depaper that packages of others need. The build then goes on from the last state, and Cargo compiles only what is different. After a change of the image with the compilers or of their stage in `image/Dockerfile`, it begins without an older state, and each week `main` does so too. |
| The test documents | after a change in `crates/test-documents` |

[`image/dependencies.sh`](../image/dependencies.sh) compiles the packages and removes what the build does not use, so nothing of an older version stays. It also protects the packages in `[patch]` whose files are in this repository, and the crates that they need. It finds them in the `Cargo.toml` files, so nobody has to keep a list. Cargo sees a change only by the time of a file. The script gives an old time only to a file with exactly the content that was compiled, so a changed one is always compiled again.

Cargo does not see a new compiler for C, which some packages need, for example SQLite. That is why the name of a state has the image with the compilers in it. The packages that `apk add` installs beside it can change without a new line in `image/Dockerfile`. Then only the new state of the next week has them.

To build on top of an older state yourself, keep the stage as a folder and put it in the place of the stage `older`:

```sh
docker buildx build --file image/Dockerfile --target dependencies \
    --output type=oci,dest=target/older,tar=false .
docker buildx build --file image/Dockerfile \
    --build-context older=oci-layout://$PWD/target/older --tag depaper .
```

**A release is always built without these caches, and with `--no-cache`.** They come from another run, and nobody can see from the finished image what was in them. A build without a cache is the only one where each part comes from the sources that this repository names. The two ways should give the same program, and this is only for tests.
