# Find a word on your first scan

Try a new archive with one invented invoice. Give the file a name that says nothing about the company. You will be able to find it by a word on the page, even after a restart.

Depaper is in development. There is no published image yet. Use test files only. If you have an existing archive, keep its folders and database separate from this exercise. Read the [migration guide](migration.md) before you start a server on a copy of that archive.

## Start with an empty archive

You need a checkout of this repository, a local Docker engine for Linux containers, OpenSSL and a free port 8000. Use the same shell in the root of the checkout for all the steps. Run `docker context ls` and look for the context of the engine on this computer. Enter that name when prompted. With a remote engine the address below would point to the wrong computer.

```sh
printf 'Local Docker context? '
read -r context
docker --context "$context" build --file image/Dockerfile --tag depaper-trial .
```

Wait for the build to finish. Make a private folder for this trial. The commands below put a fresh key and password in it and use its name for a new container and two volumes. Stop if a command fails.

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

Open [Depaper on this computer](http://127.0.0.1:8000/). The first start prepares the database and may take a little time. If the page stays unavailable, check `docker --context "$context" logs "$name"` and the [startup checks](settings.md#checks-at-the-start).

## Explore the archive

After you sign in, choose **Take a tour** under **First steps** on the dashboard. The tour opens only the pages that you can use. Press Enter or the right arrow to go forward, the left arrow to go back and Escape to leave the tour. You can start it again in **Settings** under **General**.

The version at the bottom of the navigation opens **About Depaper**. It shows the version of Depaper and the version of the paperless-ngx API it follows. See [update checks](settings.md#application-configuration) before you decide whether to load release notes.

## Choose a scan

Print **Marlowe Street Boiler Service** in large dark type and scan the page as `scan-gray.pdf`. A clear photo named `scan-gray.jpg` works too. Leave the word Marlowe out of the file name.

For the exact example shown here, you can instead use Rust to make the [test documents](../crates/test-documents/README.md). Pick just `scan-gray.pdf` from the new folder.

```sh
cargo run --locked -p depaper-test-documents -- "$trial/examples"
```

## Upload and find the page

1. Open `settings.env` in a private editor. Enter `operator` in **User name**, copy the value after `PAPERLESS_ADMIN_PASSWORD=` into **Password** and choose **Sign in**.
2. Choose **Upload** at the top or **Choose files** on the dashboard. Select the scan. Wait for **Done**. Depaper has to read the page before it can find a word.
3. Enter `Marlowe` in **Search the archive** and press Enter. Use **Title and content**. The match in the example comes from the page. If it is missing, see [troubleshooting](README.md#troubleshooting).

![A search for Marlowe finds the document scan-gray](../screenshots/first-steps/result.png)

## Restart and check the original

Stop and start the same container. Keep both volumes. The data volume holds the database and the media volume holds the files.

```sh
docker --context "$context" stop "$name"
docker --context "$context" start "$name"
```

Reload the page and repeat the search. Open **scan-gray** and check the recognized text under **Content**. Choose **Download**, then **Original file**.

![The Download menu on the open scan offers Original file](../screenshots/first-steps/download.png)

Compare the download with the file you uploaded. For example, if you generated the PDF, save the download as `returned.pdf` in the trial folder and run the following command. An identical copy gives no output and exit status 0.

```sh
cmp "$trial/examples/scan-gray.pdf" "$trial/returned.pdf"
```

When you are done, `docker --context "$context" stop "$name"` leaves this trial in place. In a new shell you can find the container name with `docker --context "$context" ps --all` after choosing the same context. See the [guide](README.md) to try a saved search or make a backup.
