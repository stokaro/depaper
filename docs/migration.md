# From paperless-ngx to Depaper

**This guide is not complete.** It has the versions, the messages about them, and the settings of the broker. [#74](https://github.com/stokaro/depaper/issues/74) adds the rest. Depaper is in early development, and there is no release yet, so try it with a copy of your data only.

[The record about the takeover](decisions/takeover.md) explains what Depaper does with an old database and how the way back works.

## Before you begin

1. Wait until paperless-ngx has no running and no waiting task. The history of tasks and waiting uploads are not taken over.
2. Stop its containers.
3. Copy the volumes with the data folder, the media folder and the database. This is the way back to exactly this moment.

Never run paperless-ngx and Depaper at the same time on the same data. Depaper stops if it notices a running paperless-ngx with the same data folder, but it cannot see one on another computer.

## Versions

Depaper takes over databases of paperless-ngx **v3.6.0 to v3.6.3**. With another version it changes nothing and says what it found. [This record](decisions/reference-versions.md) has the reasons.

### Older: version 3 before v3.6.0

> ... is from paperless-ngx v3.1: its last change is ...

1. Set the image of the web server to `ghcr.io/paperless-ngx/paperless-ngx:3.6.3` and start it.
2. Wait until the container is healthy. It has brought the database up to date then.
3. Look at a few documents, and stop the container.
4. Set the image to Depaper and start it.

### Older: version 2

> ... is from paperless-ngx v2.20.15 or a version shortly before it: its last change is ...

> ... is from a version of paperless-ngx before v2.20.15: its last change is ...

Version 3 of paperless-ngx accepts only the database of v2.20.15.

1. If some of your documents are encrypted by a very old version, decrypt them with your version of paperless-ngx. Version 3 cannot do it anymore.
2. Set the image to `ghcr.io/paperless-ngx/paperless-ngx:2.20.15` and start it. Wait until the container is healthy, and stop it. Leave this step out if you use this version already.
3. Read [what changes in version 3](https://docs.paperless-ngx.com/migration-v3/), because some settings have new names.
4. Go on with the steps for version 3 above. The first start of v3.6.3 reads all your files, which can take long.

Paperless and Paperless-ng are the programs before paperless-ngx. Their way is the same.

### Newer than v3.6.3

> ... is from a version of paperless-ngx that this version of Depaper does not know: it has the change ...

paperless-ngx cannot bring a database back to an older version. So there are two ways:

- Continue with your version of paperless-ngx until a release of Depaper names it.
- If you updated a short time ago, restore the copy of the volumes from before the update: the database, the data folder and the media folder of the same moment. Everything that came later is missing then.

### Incomplete

> ... is incomplete: ... is missing

An update of paperless-ngx was interrupted, or somebody changed the tables. Start paperless-ngx v3.6.3 once, and then Depaper. If the message stays, restore a backup.

## The message broker

Depaper needs no Redis or Valkey. The service and its settings can stay in the compose file. If no other program uses the broker, you can remove:

- the service, often with the name `broker`, and its volume
- the line `broker` in `depends_on` of the web server
- the settings `PAPERLESS_REDIS`, `PAPERLESS_REDIS_PREFIX`, `PAPERLESS_CHANNELS_BACKEND` and `PAPERLESS_CACHE_BACKEND`

Keep them as long as you may go back to paperless-ngx, because it does not start without a broker.
