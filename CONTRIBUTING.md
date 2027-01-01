# Contributing to Depaper

Depaper is in early development. The most useful contributions now are use cases, corrections, and observations of how existing clients and scripts use paperless-ngx.

[AGENTS.md](AGENTS.md) has the rules for work in this repository. They apply to people as well as to coding agents. This page covers what you need before you open an issue or a pull request.

## Have you read the paperless-ngx source?

paperless-ngx is GPL-3.0 and Depaper is MIT, so the two code bases must stay apart.

If you have read or changed its source, please do not write Depaper code. You can still write tasks that describe behavior in your own words, report bugs, test and review.

If you haven't, you can write code, but please do not open the source while you work on Depaper. The documentation, a running instance, screenshots and issue descriptions are fine.

In both cases, do not paste code, texts, templates, styles, icons, translations or test files from paperless-ngx into an issue, a discussion or a pull request.

## Issues

Search the existing issues first. A question or an early idea belongs in [Discussions](https://github.com/stokaro/depaper/discussions).

Give the issue a plain title that names the problem. For a bug, say what you did, what you expected and what happened. **Never attach a real document.** Issues are public, so reproduce the problem with a synthetic file and remove tokens and addresses from logs.

## Pull requests

Open an issue before a change of behavior, so that the design is settled before the code exists.

Work on a branch from `origin/main`. Use an imperative subject under about 72 characters, and fill in the [template](.github/pull_request_template.md). It asks which task and which open material the change is based on.

```sh
cargo xtask check
```

This runs formatting, the skill checks, Clippy and the tests. rustup installs the pinned toolchain, and the command builds the pinned version of [Ptah](https://github.com/stokaro/ptah), which applies the database migrations. The first build takes a few minutes. You need Go 1.21 or later for it, and a C compiler for SQLite.

At its end, the command looks for the passwords, tokens and keys of all tests in the logs and answers of the servers, and it fails if one is there. A test that makes a secret in another way than with `random_password` notes it with `depaper_test_records::secret`.

The tests for PostgreSQL and MariaDB need Docker. The tests for a full disk, a read-only disk and a disk that ignores case need small file systems, which a script mounts. On Linux it uses `sudo`.

```sh
docker compose -f dev/compose.yaml up --wait
tools/test-disks.sh mount
cargo xtask check --databases
tools/test-disks.sh unmount
docker compose -f dev/compose.yaml down
```

The tests that read documents need Tesseract, qpdf, `file`, Poppler and Java. `tools/install-engine-packages.sh` installs them on Debian 13. On other systems, a container is the easiest way:

```sh
docker run --rm -it -v "$PWD":/work -w /work \
    --tmpfs /small-disk:size=30m,mode=1777 -e DEPAPER_SMALL_DISK=/small-disk \
    rust:1.100.1-trixie \
    sh -c 'tools/install-engine-packages.sh && CARGO_TARGET_DIR=/tmp/target cargo xtask check --engines'
```

The small disk is for the test of a full disk, which does not run without `DEPAPER_SMALL_DISK`. The command downloads the pinned versions of PDFium and [veraPDF](https://verapdf.org/). `cargo xtask corpus 2` converts the public test files of veraPDF to PDF/A-2 in the same way. CI runs both when a crate, the program or one of these tools changes, because an import uses nearly all of them.

Run the tests as a normal user, because `root` ignores the rights of files.

CI runs the same checks at the same time in several jobs: `cargo xtask check --part rules`, and `--part postgres` and `--part mariadb` for each supported version. So a test that needs a server must have `postgres` or `mariadb` in its name. A test without one fails in the job `check`, which has no server.

To start the server with an SQLite database and the files in directories of your choice:

```sh
mkdir -p target/data target/media
export DEPAPER_PTAH=target/ptah/ptah PAPERLESS_DATA_DIR=target/data PAPERLESS_MEDIA_ROOT=target/media
PAPERLESS_SECRET_KEY=$(openssl rand -hex 32) cargo run -p depaper -- serve
curl http://localhost:8000/healthz
```

To check local Markdown links and images, run `cargo test -p xtask --test documentation`. This test also runs in `cargo xtask check` and CI. It checks paths and links to headings in the guides, decision records and project pages. It reports the file and line of each broken link. `cargo xtask links` asks the other sites, needs some minutes and runs in CI once a week, so a foreign server cannot stop a pull request. If a site refuses programs, write its address and the reason into `xtask/accepted-links.txt`.

The examples of the API in the guide run in tests, as they are on the page:

- A block with the language `http` has the method and the path in its first line, and below an empty line the JSON that it sends. `cargo test -p depaper-http --test description` sends it. It also sends examples such as "`POST /api/trash/` with `{"action": "empty"}`", and it finds each path in the text that the server does not have.
- A block for a shell that uses `/api/` runs in `cargo test -p depaper --test documentation`. It uses the function `api` and the variable `server` of [Use the REST API](docs/api.md#make-a-request). The test needs `curl`, `jq` and `openssl`.

To try the offline guide, commit the changes first. From the repository root, choose a new folder under an existing directory and run

```sh
cargo xtask guide target/offline-guide
DEPAPER_GUIDE_DIR="$PWD/target/offline-guide" cargo test --locked -p xtask --test documentation
```

The packer reads the Markdown files under `docs/` and the [Linux service instructions](install/systemd/README.md) from Git at `HEAD`. Use inline links for files outside the guide and PNG images under `screenshots/` for illustrations. The packer keeps links within the guide, includes the pictures and points links to other repository files at the same commit. CI checks the download before it uploads the **guide** artifact. On a version tag the job waits for both the screen reader record and the dependency check.

The same pages also become a site. Commit the changes, and choose a new folder:

```sh
cargo xtask site target/site
DEPAPER_SITE_DIR="$PWD/target/site" cargo test --locked -p xtask --test documentation
```

Open `target/site/index.html` in a browser. The pages have no scripts, and `xtask/src/site.css` has their look. CI builds the site for each pull request, checks the links in the HTML and keeps it as the artifact **site** for seven days. A version tag starts [a workflow](.github/workflows/site.yml) that publishes it, after the approval in the environment `release`. Approve it after the release itself is public, because the job fails before that. For a repair of an older series, it leaves the site as it is. A version such as `v0.4.0-rc.1` only builds the site. The publication is prepared and turned off: the job runs only if the repository variable `PUBLISH_SITE` is `true`.

A change of the API also needs `cargo xtask compare`. It sends requests to Depaper and compares the answers with recorded ones of paperless-ngx. [Comparison with paperless-ngx](docs/comparison.md) explains how to add a case.

[Add a resource to the REST API](docs/api-resources.md) shows how to build on the rules for access, pages and errors. [Settings](docs/settings.md) explains the variables, and `crates/config/src/names.rs` how to add one.

[Add or correct a translation](docs/translations.md) is for people who translate Depaper. Its rules about the origin of texts also hold for new English texts. A change of the interface follows the [rules for accessibility](docs/accessibility.md), and [web/README.md](web/README.md) shows how to add a page.

[Tables of the database](docs/database-tables.md) lists the tables, and [Database changes](docs/database-changes.md) explains how to change them. A new dependency needs a license from the list in `deny.toml`. Look into its code too, because its authors may have taken parts from a program under another license. `cargo xtask licenses target/licenses.txt` searches the comments for that, and [`xtask/origins.md`](xtask/origins.md) has the places that were read.

## License

Depaper is under the [MIT License](LICENSE). By contributing you agree that your contribution is under the same terms, and you confirm that you have the right to give it.

## Conduct

The [Code of Conduct](CODE_OF_CONDUCT.md) applies in all project spaces.
