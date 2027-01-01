# Find a word on your first scan

Try a new archive with one invented letter. Its file is called `scan.pdf`, and this name says nothing about the letter. You will find it by a word on the page, even after a restart.

Depaper is in development. There is no published image yet. Use test files only. If you have an existing archive, keep its folders and database separate from this exercise. Read the [migration guide](migration.md) before you start a server on a copy of that archive.

## Start with an empty archive

You need a computer with Linux or macOS and these things on it:

- Docker Engine 28 or later, or a current Docker Desktop or OrbStack. Start it first. `docker version` must print a part "Server" with this version. If it says `permission denied` on Linux, your user needs the [right to use Docker](https://docs.docker.com/engine/install/linux-postinstall/). Older engines stop with `digest mismatch`, because one of the download servers refuses them. The package `docker.io` of Debian 13 is too old, so use the [packages of Docker](https://docs.docker.com/engine/install/).
- Git and OpenSSL
- 30 GB of free disk space for the build, and a connection to the Internet
- Port 8000, which no other program uses. [Another port](#if-port-8000-is-in-use) works too

Get the source code. Use the same shell in this folder for all the steps.

```sh
git clone https://github.com/stokaro/depaper.git
cd depaper
```

Run `docker context ls` and look for the context of the engine on this computer. It is often called `default` or `desktop-linux`. Replace `default` in the first line with that name. With a remote engine the address below would point to the wrong computer.

```sh
context=default
docker --context "$context" build --file image/Dockerfile --tag depaper-trial .
```

The build downloads and compiles everything, so the first one takes long: in our trials 40 minutes with 18 processors and 47 minutes with 6. If it ends with an error about a download, run the last command again. It goes on after the last finished step.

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

The container does not start again by itself after a restart of the computer. [In a new shell](#in-a-new-shell) shows how to go on then.

### If port 8000 is in use

Docker says `port is already allocated` or `address already in use`, and leaves a container that does not run. So the same command fails again, because the name is taken. Remove this container:

```sh
docker --context "$context" rm --volumes "$name"
```

Then run the command above with another port in front, for example `--publish 127.0.0.1:8010:8000`, and open `http://127.0.0.1:8010/` in place of the address below.

## Sign in

This page has the names of the English interface. Depaper takes the language of your browser, so a browser in German shows German names. After the sign-in, **Language and dates** in the user menu changes it.

Open [Depaper on this computer](http://127.0.0.1:8000/) in a browser. The first start prepares the database and may take a little time. If the page stays unavailable, look at `docker --context "$context" logs "$name"` and at [Depaper does not start](troubleshooting.md#depaper-does-not-start).

Open the file `settings.env` from above in a private editor. Enter `operator` in **User name**, copy the value after `PAPERLESS_ADMIN_PASSWORD=` into **Password** and choose **Sign in**.

## Explore the archive

You can skip this part. Choose **Take a tour** under **First steps** on the dashboard. The tour opens only the pages that you can use. Press Enter or the right arrow to go forward, the left arrow to go back and Escape to leave the tour. You can start it again in **Settings** under **General**.

The tour ends on the settings page. There, **State of the server** says that something needs attention, also in a new archive without a fault: the server has not learned from documents yet, and it has not checked the files yet. Both are regular jobs, and the first one needs documents.

The version at the bottom of the navigation opens **About Depaper**. In a small window, scroll the navigation to see it. A build like yours has the version 0.0.0. The dialog asks **Check for updates?**, and [update checks](settings.md#application-configuration) explains what the server sends if you say yes.

## Choose a scan

The checkout has a scan for this exercise, [`scan.pdf`](../screenshots/first-steps/scan.pdf) in the folder `screenshots/first-steps`. It is an invented letter with three pages. Each page is only a picture, so nobody can search for its words before Depaper has read it. The first page is English, the second German and the third French. A new archive reads only English, so the text of the other two has mistakes, above all in letters such as ä and è. For your own documents, set the [languages](settings.md#text-recognition) that you need.

With a scanner, you can take a page of your own instead. Print **Marlowe Street Boiler Service** in large dark type and scan the page as `scan.pdf`. A clear photo named `scan.jpg` works too. Leave the word Marlowe out of the file name.

## Upload and find the page

1. Choose **Upload** at the top or **Choose files** on the dashboard. Select the scan. Wait for **Done**. Depaper has to read the page before it can find a word.
2. Enter `Marlowe` in **Search the archive** at the top, and choose the magnifying glass in this field. The list shows the documents with this word in the title or in the text. Here the word comes from the page. If the list is empty, see [troubleshooting](troubleshooting.md#search-does-not-find-a-document).

The Enter key opens the list too. But when the suggestions below the field are there and name only one document, Enter opens this document at once.

![A search for Marlowe finds the document scan](../screenshots/first-steps/result.png)

## Restart and check the original

Stop and start the same container. Keep both volumes. The data volume holds the database and the media volume holds the files.

```sh
docker --context "$context" stop "$name"
docker --context "$context" start "$name"
```

Reload the page and repeat the search. Open **scan** and check the recognized text under **Content**. Choose **Download**, then **Original file**.

![The Download menu on the open scan offers Original file](../screenshots/first-steps/download.png)

Compare the download with the file you uploaded. The name of the download begins with the date of the letter. Most browsers put it into the folder for downloads without a question. For the scan from the checkout, run the following command, and change the path if your browser has another folder. An identical copy gives no output and exit status 0.

```sh
cmp screenshots/first-steps/scan.pdf "$HOME/Downloads/2025-03-14 scan.pdf"
```

## Go on, or clean up

To go on with the trial, read about the [daily use](daily-use.md). `docker --context "$context" stop "$name"` stops it and leaves everything in place.

For an archive that stays, use the [guided installation](install.md#guided-installation). Stop the trial first, because both use port 8000. The installation takes the image that you have built if you give it the name: `docker --context "$context" tag depaper-trial depaper:local`.

### In a new shell

The commands need the same folder and the same three values. `ls -d "$HOME"/depaper-try.*` shows the folder of the trial. Replace its name, the path of the checkout and the context.

```sh
cd "$HOME/depaper"
context=default
trial=$HOME/depaper-try.XXXXXXXX
name=$(basename "$trial")
docker --context "$context" start "$name"
```

### Delete the trial

These commands delete the trial with all documents in it.

```sh
docker --context "$context" rm --force --volumes "$name"
docker --context "$context" volume rm "$name-data" "$name-media"
rm -r "$trial"
```

The image stays, with about 700 MB, and so does the cache of the build, with about 25 GB. The next command deletes the image. Leave it out if you want to install Depaper with this image.

```sh
docker --context "$context" image rm depaper-trial
```

**The last command deletes the unused build cache of all projects on this engine,** not only the one of Depaper. Their next build takes longer then. It asks before it begins.

```sh
docker --context "$context" builder prune
```
