# Find a word on your first scan

Try a new archive with one invented letter. Give the file a name that says nothing about the company. You will be able to find it by a word on the page, even after a restart.

Depaper is in development. There is no published image yet. Use test files only. If you have an existing archive, keep its folders and database separate from this exercise. Read the [migration guide](migration.md) before you start a server on a copy of that archive.

## Start with an empty archive

You need a computer with Linux or macOS and these things on it:

- Docker Engine 28 or later, or a current Docker Desktop or OrbStack. `docker version` shows the version of the server. Older engines stop with `digest mismatch`, because one of the download servers refuses them. The package `docker.io` of Debian 13 is too old, so use the [packages of Docker](https://docs.docker.com/engine/install/).
- Git and OpenSSL
- 30 GB of free disk space for the build, and a connection to the Internet
- Port 8000, which no other program uses

Get the source code. Use the same shell in this folder for all the steps.

```sh
git clone https://github.com/stokaro/depaper.git
cd depaper
```

Run `docker context ls` and look for the context of the engine on this computer. It is often called `default` or `desktop-linux`. Enter that name when prompted. With a remote engine the address below would point to the wrong computer.

```sh
printf 'Local Docker context? '
read -r context
docker --context "$context" build --file image/Dockerfile --tag depaper-trial .
```

The build downloads and compiles everything, so the first one takes long: about 40 minutes on a computer with 18 processors, and more than an hour on a small one. If it ends with an error about a download, run the last command again. It goes on after the last finished step.

Make a private folder for this trial. The commands below put a fresh key and password in it and use its name for a new container and two volumes. Stop if a command fails.

```sh
trial=$(mktemp -d "$HOME/depaper-try.XXXXXXXX")
name=$(basename "$trial")
(
    set -e
    umask 077
    key=$(openssl rand -hex 32)
    password=$(openssl rand -hex 16)
    printf 'PAPERLESS_SECRET_KEY=%s\nPAPERLESS_ADMIN_USER=operator\nPAPERLESS_ADMIN_PASSWORD=%s\n' \
        "$key" "$password" > "$trial/settings.env"
)
printf 'Keep this file private: %s/settings.env\n' "$trial"
```

Keep the file for as long as you keep the archive. A new [secret key](settings.md#sign-in) ends existing sessions and can make stored credentials unreadable. Anyone with access to the Docker engine can also read the container's settings.

```sh
docker --context "$context" run --detach --name "$name" \
    --publish 127.0.0.1:8000:8000 --env-file "$trial/settings.env" \
    --volume "$name-data:/usr/src/paperless/data" \
    --volume "$name-media:/usr/src/paperless/media" depaper-trial
```

## Sign in

Open [Depaper on this computer](http://127.0.0.1:8000/) in a browser. The first start prepares the database and may take a little time. If the page stays unavailable, look at `docker --context "$context" logs "$name"` and at [Depaper does not start](troubleshooting.md#depaper-does-not-start).

Open the file `settings.env` from above in a private editor. Enter `operator` in **User name**, copy the value after `PAPERLESS_ADMIN_PASSWORD=` into **Password** and choose **Sign in**.

## Explore the archive

You can skip this part. Choose **Take a tour** under **First steps** on the dashboard. The tour opens only the pages that you can use. Press Enter or the right arrow to go forward, the left arrow to go back and Escape to leave the tour. You can start it again in **Settings** under **General**.

The version at the bottom of the navigation opens **About Depaper**. It shows the version of Depaper and the version of the paperless-ngx API it follows. See [update checks](settings.md#application-configuration) before you decide whether to load release notes.

## Choose a scan

The checkout has a scan for this exercise, [`scan.pdf`](../screenshots/first-steps/scan.pdf) in the folder `screenshots/first-steps`. It is an invented letter with three pages. Each page is only a picture, so nobody can search for its words before Depaper has read it.

With a scanner, you can take a page of your own instead. Print **Marlowe Street Boiler Service** in large dark type and scan the page as `scan.pdf`. A clear photo named `scan.jpg` works too. Leave the word Marlowe out of the file name.

## Upload and find the page

1. Choose **Upload** at the top or **Choose files** on the dashboard. Select the scan. Wait for **Done**. Depaper has to read the page before it can find a word.
2. Enter `Marlowe` in **Search the archive** and press Enter. Use **Title and content**. The match in the example comes from the page. If it is missing, see [troubleshooting](troubleshooting.md#search-does-not-find-a-document).

![A search for Marlowe finds the document scan](../screenshots/first-steps/result.png)

## Restart and check the original

Stop and start the same container. Keep both volumes. The data volume holds the database and the media volume holds the files.

```sh
docker --context "$context" stop "$name"
docker --context "$context" start "$name"
```

Reload the page and repeat the search. Open **scan** and check the recognized text under **Content**. Choose **Download**, then **Original file**.

![The Download menu on the open scan offers Original file](../screenshots/first-steps/download.png)

Compare the download with the file you uploaded. For example, save the download of the scan from the checkout as `returned.pdf` in the trial folder and run the following command. An identical copy gives no output and exit status 0.

```sh
cmp screenshots/first-steps/scan.pdf "$trial/returned.pdf"
```

## Go on, or clean up

To go on with the trial, read about the [daily use](daily-use.md). `docker --context "$context" stop "$name"` stops it and leaves everything in place. In a new shell you can find the container name with `docker --context "$context" ps --all` after choosing the same context. For an archive that stays, use the [guided installation](install.md#guided-installation). It takes the image that you have built if you give it the name: `docker --context "$context" tag depaper-trial depaper:local`.

These commands delete the trial with all documents in it. They leave the image, which has a size of about 600 MB, and the cache of the build.

```sh
docker --context "$context" rm --force --volumes "$name"
docker --context "$context" volume rm "$name-data" "$name-media"
rm -r "$trial"
```
