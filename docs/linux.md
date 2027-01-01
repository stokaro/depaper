# Run Depaper on Linux without containers

The Linux package has the program, the web interface and one systemd service.
It is for Debian 13 and similar systems on `x86_64` and `aarch64`. Other
operating systems are not supported.

There is no published release yet. The packages are unsigned test builds of CI,
so try them on an isolated machine with invented documents or with a copy.
To replace an installation of paperless-ngx, read
[Switch without containers](migration.md#switch-without-containers) first.

## Find the files

1. Choose a trusted revision on the main branch and check the **CI** run,
   or choose a version tag and check its **Release checks** run. Check the
   revision and make sure the whole run succeeded, including both native
   builds. The [tag workflow](image.md#updates) starts without CI caches.
   CI keeps the files for seven days.
   Use `linux-amd64` for `x86_64` and `linux-arm64` for `aarch64`.
2. Download that artifact into an empty folder and open the outer archive
   from Actions there. The inner ZIP and its checksum belong together.
   A checksum can detect a damaged download. Anyone who can replace both
   files can also replace the checksum.
3. On the Linux machine, set `arch` to `amd64` or `arm64` as above and
   check the file. Stop on any error. Extract into a fresh folder.

```sh
arch=arm64
zip="depaper-linux-$arch.zip"
sha256sum -c "$zip.sha256" &&
    mkdir depaper-package &&
    unzip -q "$zip" -d depaper-package &&
    cat depaper-package/build.txt
```

Compare the platform and revision with the CI run before using any program.
The `software-<architecture>` artifact from the same run lists the image ID.
The package includes the following files.

| Path | Contents |
| --- | --- |
| `install.sh` | Installs the service, or updates the program |
| `program/` | Depaper, Ptah, PDFium and the built web interface |
| `systemd/` | The service, and a socket for port 80 |
| `build.txt` | Revision, image ID and Linux platform |
| `versions.txt`, `files.txt` | Program versions and sources, and the license of each program file |
| `licenses/`, `program/web/licenses/` | License notices for the programs, their dependencies and the web interface |

## Prepare the host

Depaper needs the loader of musl and a few programs for scans and PDF files.
For example, on Debian 13 with English scans, run as root

```sh
apt-get update
apt-get install musl unzip curl file qpdf tesseract-ocr tesseract-ocr-eng tesseract-ocr-osd \
    zxing-cpp-tools fonts-liberation fonts-droid-fallback \
    fonts-crosextra-carlito fonts-crosextra-caladea
```

Add a language package for each other [OCR language](settings.md#text-recognition),
such as `tesseract-ocr-deu` for German. The fonts help with office files
and PDFs that name a font without embedding it. Install fonts for other
scripts as needed.

Depaper also starts when one of these programs is missing. The log has a
warning that names the program and what does not work without it, for example
`tesseract is not installed`. Without the musl loader, the shell says that
`depaper` does not exist although the file is there.

SQLite needs no other service. Depaper also works with a PostgreSQL or MariaDB
server, see the [database settings](settings.md#database). It needs no message
broker.

## Install

Run the script as root from the extracted package.

```sh
./install.sh
```

It installs into `/opt/paperless`. Give another absolute path as the argument
to use another folder. The service does not see home directories and `/tmp`, so
the script refuses a folder there. This is what the script does:

- It puts the program into `program/` of the installation. These files belong to
  root, and the service cannot change them. For the same reason, the folder of the
  installation itself belongs to root after that. The script prints the owner that
  it had before. The owners of the folders in it stay as they are.
- It creates the system account `paperless` if there is none. The service runs
  as this account.
- It installs `depaper.service` and `depaper.socket` in
  `/usr/local/lib/systemd/system`.
- If there is no configuration yet, it writes `paperless.conf` with a new
  `PAPERLESS_SECRET_KEY` and creates the folders `data`, `media` and `consume`.
  An existing configuration and existing folders stay as they are.

It does not start a new service. First look at the configuration. For a new
installation, name the [first administrator](settings.md#first-administrator) in
`/opt/paperless/paperless.conf`:

```ini
PAPERLESS_ADMIN_USER=admin
PAPERLESS_ADMIN_PASSWORD=<a long password>
```

Then start the service, now and at each boot.

```sh
systemctl enable --now depaper.service
systemctl status depaper.service
curl --fail http://127.0.0.1:8000/healthz
```

The log is in `journalctl --unit depaper.service`. Read the warnings of the
first start. Then open port 8000 of the machine in a browser, and upload a PDF
with text and a scan in each language that you use. Search for a word on the
scan, and compare a downloaded original with the file that you sent.

The server listens on all addresses of the machine. Set
`PAPERLESS_BIND_ADDR=127.0.0.1` if only a [reverse proxy](reverse-proxy.md) on
the same machine may reach it. See also [port 80](#port-80).

## Folders and settings

| Path | What goes there |
| --- | --- |
| `/opt/paperless/program/` | The program. An update replaces this folder, so keep nothing of your own in it |
| `/opt/paperless/paperless.conf` | The [settings](settings.md) |
| `/opt/paperless/data/` | The SQLite database, the search index and the log files |
| `/opt/paperless/media/` | The documents |
| `/opt/paperless/consume/` | Incoming scans. Depaper removes each file after its import |

These folders are the defaults, so the configuration does not have to name them.
Depaper also finds the configuration in `/etc/paperless.conf` and
`/usr/local/etc/paperless.conf` if there is none in the installation.

- A relative path in the configuration, such as `PAPERLESS_DATA_DIR=../data`,
  begins in `program/`. This also holds when you run a command in another folder.
  Only the paths in the options of `PAPERLESS_DB_OPTIONS` must be absolute.
- If you choose another folder for documents, data, scans, logs or temporary
  files, the service needs the right to write there, see
  [Change the service](../install/systemd/README.md#change-the-service).
- Put all settings into `paperless.conf` and not into the service. The commands
  below read the same file.

## Run a command

Use the account of the service. Files that root creates in the data folder
can stop the server.

```sh
cd /opt/paperless/program
runuser --user paperless -- ./depaper check
runuser --user paperless -- ./depaper createsuperuser

install -d -o paperless -g paperless -m 700 /srv/depaper-export
runuser --user paperless -- ./depaper document_exporter /srv/depaper-export
```

[commands.md](commands.md) has all commands. `manage.py` is not necessary: the
known names are commands of `depaper`. An export needs an existing folder that
the account can write to.

## Port 80

The service has no right to open a port below 1024. systemd can open port 80 for
it. The address settings have no effect then.

```sh
systemctl stop depaper.service
systemctl enable --now depaper.socket
systemctl start depaper.service
```

Keep the service enabled too. Otherwise imports and regular jobs wait for the
first request after a boot.

## Update

1. Read the notes of the new version, and make a [backup](export.md#make-a-backup).
   The first start of a new version can change the database, and an older
   version may not be able to read it after that. Keep the old package until you
   have checked the new version.
2. Extract the new package into another folder, as in [Find the files](#find-the-files).
3. Run `./install.sh` from there, with the same path as before if it is not
   `/opt/paperless`.
4. Read the log of the start, look at the number of documents, and download one.

The script stops the service, replaces the folder `program/` as a whole and
starts the service again if it was running. No file of the old version stays.
The configuration, the folders and your
[changes of the service](../install/systemd/README.md#change-the-service) stay as
they are. If `program/` has files that are not from Depaper, the script stops
before it changes anything and names them.

To go back, stop the service, restore the backup, and run `install.sh` of the
old package.

## Remove the program

This leaves the configuration and all documents.

```sh
systemctl disable --now depaper.socket depaper.service
rm /usr/local/lib/systemd/system/depaper.service /usr/local/lib/systemd/system/depaper.socket
systemctl daemon-reload
rm -r /opt/paperless/program
```

## Build the trial ZIP

From a clean checkout, build the image from the same commit with
[the image build script](image.md). Use the Docker context and architecture
of that image. The output folder must be new.

```sh
bash image/build.sh "$context" --load -t depaper:test
mkdir -p target
bash install/linux.sh "$context" depaper:test "$arch" target/trial-linux
```

The script copies files from a container that has never been started.
It checks the platform and revision and reads the units from that commit.
The packer compares program paths with the image inventory, checks for
required files and refuses links. It writes and checks the ZIP with
ArcForge before making the file available.

## Repeat the installation check

Each native Linux job runs [the installation test](../install/test-linux.py)
before uploading the ZIP. To repeat it after the build above, keep the
build outputs and use a new directory for the sample letters. Run as
an ordinary user on Linux with Python 3, `musl` and `file` installed.
Only test a ZIP from your trusted build. The test runs both programs.

```sh
cargo run --locked -p depaper-test-documents --example sample_archive -- 1000 target/trial-letters &&
    python3 -I install/test-linux.py target/debug/examples/linux_bundle \
      "target/trial-linux/depaper-linux-$arch.zip" target/trial-letters/originals/0000001.txt
```

ArcForge extracts the package twice. The test passes a local listening
socket to the server on each start, reads a packaged site file over HTTP
and checks an invented letter after each stop. The second start uses the
same build with a fresh program directory. This exercises the replacement
steps.

The installed program then writes [a ZIP backup](export.md#write-one-zip-file)
named `letters.2026.zip` with a private passphrase file. The test checks
that a restore without that file stops for the missing passphrase. It
imports the ZIP into empty folders with a different server key and no
initial administrator. It runs the [file checker](file-check.md), looks
for one active administrator and compares the original letter byte for
byte in both installations.

The passphrase protects selected fields. Anyone with the ZIP can still
read the documents. This SQLite trial uses one text file. It does not
test OCR, a database upgrade or recovery of every kind of
credential. [Test a restore](restore.md) with your own installation
before relying on a backup.

[A second test](../install/test-systemd.py) runs as root on the same runner,
where systemd is the init system. It needs a free `/opt/paperless`, port 8000
and port 80, so run it only on a machine for tests.

```sh
python3 -I install/test-systemd.py \
    "target/trial-linux/depaper-linux-$arch.zip" target/trial-letters/originals/0000001.txt
```

It installs the package with `install.sh` and imports a letter through the
service. Then it checks that

- the service cannot write outside of its folders, also where ordinary file
  permissions allow it,
- `systemctl stop` during an import ends without an error, and the document is
  there after the next start,
- a start without Tesseract gives a warning that names it,
- an update leaves no old file in `program/`, and changes neither the
  configuration nor the originals, and
- systemd can open port 80 for the service.

## Check the installed program size

The installation test reports the size of `program/depaper` in bytes
after extraction and before startup. These measurements come from the
[two native jobs](https://github.com/stokaro/depaper/actions/runs/52680856729)
at revision `9064697c6`. They exclude Ptah, PDFium, the site and the rest of
the ZIP.

| Platform | Installed bytes | Limit in MiB |
| --- | ---: | ---: |
| linux/amd64 | 228,953,464 | 230 |
| linux/arm64 | 218,213,512 | 219 |

Each limit allows 5% growth over this build, rounded up to the next
whole MiB (1,048,576 bytes). The job fails above the limit. For a change
that needs more room, compare both platforms on the same revision,
explain what grew in the pull request and update this table and the
[limits in the packer](../crates/archive/examples/linux_bundle.rs) together.
