# The status of the system

`GET /api/status/` says whether the parts of the server work. Administrators look at it, and programs that watch the server ask for it. The names of the fields are the ones of paperless-ngx, so existing programs can read them.

Open **State of the server** from the user menu or the settings page. The button on the settings page and the open dialog check the status every five seconds. A superuser can start training or check the files. If you close the dialog and open it again in the same tab, the button still shows whether the job is running. If the server does not confirm the start, check the task list before trying again.

**Copy for an error report** copies the JSON response and the state of this browser's live connection. The report leaves out user and document names.

Superusers, staff and users with `view_system_monitoring` may read it. All others get 403. A monitor without access to UI settings can open the report on the page that explains the missing permission. That page has no controls to start a job.

## What the states mean

| State | Meaning |
| --- | --- |
| `OK` | It works. |
| `WARNING` | Somebody should look at it. The rest goes on. |
| `ERROR` | It does not work, or its last run has failed. |
| `DISABLED` | This server does not have it, or nobody uses it. |

For `WARNING`, `ERROR` and `DISABLED`, the field ending in `error` explains the state. For `OK` it is null.

## The parts

| Field | What it is | When it is not `OK` |
| --- | --- | --- |
| `database` | the database | It does not answer within three seconds, or gives an error. |
| `tasks.redis_status` | paperless-ngx has a message broker here. Depaper needs none, its queue is in the database. The address is empty, also if `PAPERLESS_REDIS` names one. | The database does not answer. |
| `tasks.celery_status` | the queue for the background tasks of this server | No task can start. The reason is an error of the database, a lost connection, or a queue that has not looked for tasks for 30 seconds. Many waiting tasks are no problem. |
| `tasks.index_status` | the [search index](search.md#a-new-index) | The server still builds it, or cannot open or write it. |
| `tasks.classifier_status` | [learning from the documents](automatic-matching.md) | The server has never learned, or the last training has failed. |
| `tasks.sanity_check_status` | the check of the stored files | It has never run, the last one has failed, or it has found errors. With warnings only, it is a `WARNING`. A server that cannot check the files yet says `DISABLED`. |
| `tasks.llmindex_status` | The [passage index](settings.md#index-document-passages). | `DISABLED` when off, `WARNING` before the first complete run, `ERROR` after a failure or `OK` after success. `llmindex_last_modified` gives the last successful update. `llmindex_error` explains a problem. |
| `depaper.mail` | the regular [fetch of mails](mail.md) | It has never run, the last one has failed, or no mail account could be read. If only some accounts have a problem, it is a `WARNING` with their number. Without a schedule or an account with a rule, it is `DISABLED`. A fetch that somebody starts by hand does not count, and neither does one that has found another at work. |
| `depaper.imports` | the files that wait for their import | No import is running, and a file has waited for more than an hour. Or the consumption folder is missing or does not answer. |
| `depaper.folders` | the folders of the server: `data`, `media`, `scratch` and `consumption` | See below. |
| `depaper.programs` | programs that read documents and are missing. The list is empty if all of them are there. | Always. The sentence says what cannot be imported without the program. The server checks the program paths it found at startup. If the check times out, a warning with an empty program name says the result is unknown. Restart the server to find programs installed in new locations. |

- **Free space:** less than 2 GB is a `WARNING`, and less than 512 MB is an `ERROR`. In the folder `data`, the server refuses new files at this border, because the database is often on the same disk. A folder is also an `ERROR` if it is missing, if the server cannot write into it, or if it does not answer, for example on a network share that is away. Depaper only takes files from `consumption`, so its space does not count. If the server cannot delete files there, it is a `WARNING`, because each file stays after its import.
- The last completed job is the one that finished most recently. **An old training is no problem.** The server only learns if something is new. So `classifier_last_trained` can be weeks old while the state is `OK`.
- `tasks.summary` has the tasks of all users in the last 30 days. Counting many of them can need longer than the three seconds. Then the numbers of the last look stay, or 0 after a start, and all other parts have their state.
- Everything under `depaper` and the field `depaper_version` are additions of Depaper.

## What it does not tell

Everybody with the right to watch the system reads the same answer, also if this person may not see any task or document. So it never names an account, a document or a file, and never quotes a task. It gives the long number of the task (`task_id`), and whoever may see tasks finds the reason with it: the page of the tasks searches for this number. The report includes the database name or the SQLite file name. It omits the directory. All other reasons that name a folder, a server or a user are only in the log.

## How often to ask

One look counts for five seconds, for everybody together. Each part has three seconds, and all of them are asked at once. So many programs cost as much as one, and the answer comes after three seconds at the latest, also if a part hangs.

**If the database is away, there is no status.** Depaper cannot check then who asks, and the answer is 503 as for each other request. `/healthz` needs no sign-in and says only whether the server and its database work. Use it for a container or a load balancer.
