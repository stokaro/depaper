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

Provide the [document tools](../CONTRIBUTING.md) and their data separately.
For example, text recognition needs Tesseract and the languages of your
documents. Install the fonts you need. Review startup warnings before
testing an import.

Follow [Run one Linux service](../install/systemd/README.md) with the
extracted `program/` directory and the two files in `systemd/`. When you
install that directory as `/opt/paperless/program/`, use root ownership,
mode 0755 for the directories and the two executables, and 0644 for the
other files. The service account needs to read the files. Keep the
configuration, database, media and incoming files outside the program
directory. Do not unpack over a running installation. A production upgrade
and the checks for a signed release are still planned.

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
