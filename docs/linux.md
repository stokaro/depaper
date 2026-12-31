# Try the Linux package

This is an unsigned test build. Use an isolated Linux machine with invented
documents. A successful CI run keeps the files for seven days. There is no
published release yet.

## Find the files

1. Choose a trusted revision on the main branch and check the **CI** run,
   or choose a version tag and check its **Release checks** run. Check the
   revision and make sure the whole run succeeded, including both native
   builds. The [tag workflow](image.md#updates) starts without CI caches.
   Use `linux-amd64` for `x86_64` and `linux-arm64` for `aarch64`.
2. Download that artifact into an empty folder and open the outer archive
   from Actions there. The inner ZIP and its checksum belong together.
   A checksum can detect a damaged download. Anyone who can replace both
   files can also replace the checksum.
3. On the trial machine, set `arch` to `amd64` or `arm64` as above and
   check the file. Stop on any error. Extract into a fresh directory as
   an ordinary user.

```sh
arch=arm64
zip="depaper-linux-$arch.zip"
sha256sum -c "$zip.sha256" &&
    mkdir trial &&
    unzip -q "$zip" -d trial &&
    cat trial/build.txt
```

Compare the platform and revision with the CI run before using any program.
The `software-<architecture>` artifact from the same run lists the image ID.
The package includes the following files.

| Path | Contents |
| --- | --- |
| `build.txt` | Revision, image ID and Linux platform |
| `program/` | Depaper, Ptah, PDFium and the built web interface |
| `systemd/` | Example service and socket |
| `versions.txt`, `files.txt` | Program versions and sources, and the license of each program file |
| `licenses/`, `program/web/licenses/` | License notices for the programs, their dependencies and the web interface |

## Prepare a trial host

On Debian 13, install the `musl` package. Without its loader the shell can
report that `depaper` does not exist even when the file is there. Some ZIP
readers give every extracted file mode 0600. Set the execute bit on both
programs and check their versions.

```sh
chmod 755 trial/program/depaper trial/program/ptah &&
    trial/program/depaper --version &&
    trial/program/ptah --version
```

Install the [document tools](../CONTRIBUTING.md) on the host. A text
upload can work while PDF imports fail because `qpdf` is missing.
For example, on Debian 13 with English scans, run as root

```sh
apt-get update
apt-get install file qpdf tesseract-ocr tesseract-ocr-eng tesseract-ocr-osd \
    zxing-cpp-tools fonts-liberation fonts-droid-fallback \
    fonts-crosextra-carlito fonts-crosextra-caladea
```

Add a language package for each other [OCR language](settings.md#text-recognition),
such as `tesseract-ocr-deu` for German. The fonts help with office files
and PDFs that name a font without embedding it. Install fonts for other
scripts as needed. Check the service account's search path and language
data in the same environment that the unit uses.

```sh
command -v file && command -v qpdf && command -v ZXingReader &&
    tesseract --list-langs
```

Review the startup warnings. Test a PDF with text and a scan in each
language you use. Check the pages, search for a word on the scan and
compare each downloaded original with the file you sent.

Follow [Run one Linux service](../install/systemd/README.md) with the
extracted `program/` directory and the two files in `systemd/`. When you
install that directory as `/opt/paperless/program/`, use root ownership,
mode 0755 for the directories and the two executables, and 0644 for the
other files. The service account needs to read the files. Keep the
configuration, database, media and incoming files outside the program
directory. Do not unpack over a running installation. A production upgrade
and the checks for a signed release are still planned.

## Replace the program in a trial

1. Use an isolated copy. Stop both the socket and the service as described
   in [Check and start](../install/systemd/README.md#check-and-start).
   Stop any other writer. Back up the configuration, database and files
   together. Save the original of one test document for comparison.
2. Verify and extract the next package in a fresh directory. On the same
   file system as the current program, prepare a new directory with the
   ownership and permissions above. Check the unit files for changes.
   Keep any local paths, port settings and write permissions you need.
3. Check that the old program directory holds no configuration or archive
   data. Rename it to an unused name and keep it. Rename the new program
   directory to `program`. If this fails, put the old directory back before
   starting anything. Copying files on top of the old version can leave
   obsolete scripts in the site.
4. Follow the service checks again. Verify the document count, open the
   site and compare the downloaded original with the saved file. If you
   need to go back after starting the new version, stop both units and
   restore the matching backup too. An older program may be unable to
   read an updated database.

The service has a private temporary directory. When testing outside the
unit, give the service account its own writable `PAPERLESS_SCRATCH_DIR`.
Another account may already own the default folder in `/tmp`. A server can
pass the health check and still fail to import in that case.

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
socket to the service on each start, reads a packaged site file over HTTP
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
test systemd, OCR, a database upgrade or recovery of every kind of
credential. [Test a restore](restore.md) with your own installation
before relying on a backup.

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
