# Workflows

A workflow changes documents by itself: at an event that one of its triggers names, for the documents that fit the filters of this trigger, it carries out its actions in their order.

**Depaper runs workflows on import, after changes, on a schedule and on request.** A workflow can [send mail](#send-mail), [send a webhook](#send-a-webhook) or request [external text recognition](settings.md#external-ocr). It can also [use suggestions](#use-suggestions) from an approved model. Password removal is planned.

At startup the server logs how many workflows have a trigger or action it cannot run yet. The **Workflows** page names the missing parts. You can edit and save them.

## Set up a workflow

1. Open **Workflows** and choose **New workflow**. Give it a name. Turn it off while you set it up if you want to review the saved rule before it takes effect.
2. Choose **Add a trigger**. For example, choose **Document added** and enter `*invoice*` as the file name. Without a filter this trigger applies to every new document, including those of other users.
3. Choose **Add an action**. With **Assign**, select a tag for those invoices. Choose **Change the order** to move an action with the mouse or keyboard.
4. Choose **Create**. If the workflow is off, check its filters and actions before turning it on. An enabled workflow applies to future events. It does not go back over old invoices.

To restrict a trigger by the values of custom fields, choose **Add a condition** and **Custom fields**. The same [conditions and groups](documents.md#queries-for-custom-fields) work in the document list. Finish each condition before you save. For a link, select a document or clear the unfinished title. Removing the last condition removes the filter.

To try a variation, copy the workflow and give it a new name. Canceling leaves the original alone. If someone else changes the scope while you edit, review the new rule before saving. Deleting the workflow leaves past changes to documents in place.

## When they run

| `type` of the trigger | Event | |
| --- | --- | --- |
| 1, consumption started | A file begins its import, from any source. Its text is not read yet. | built |
| 2, document added | The import knows everything about the new document: its text, its date, the labels of the [matching rules](matching.md) and the inbox tags. | built |
| 3, document updated | Somebody has changed a document, see [below](#after-a-change). | built |
| 4, scheduled | [A document is due](#run-a-workflow-on-a-schedule) and matches the filters of that trigger. | built |
| 5, manual | A user [runs the workflow](#run-a-workflow-by-hand) for selected documents. | built |

- **Nobody sees a new document before its workflows have run.** What they do is a part of the step that creates the document. If a workflow makes it private, it was never public.
- Workflows run in the order of `order`, and with the same number, the oldest one runs first. Each one sees what the ones before it have changed.
- One trigger is enough, and all its filters must fit. A trigger without filters is for every document.
- A new version of a document starts neither of the two events. A document that somebody has made by splitting or joining others starts both, with the source "consumption folder" (1), as in paperless-ngx.
- **A change by a workflow starts no other workflow.** So two workflows cannot start each other for ever.

### Run a workflow on a schedule

Choose **On a schedule** and a date. Depaper checks at five minutes past every hour. [Change the schedule](settings.md) with `PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON`. The value `disable` stops these checks for the whole server.

For example, to review a contract a week before it ends, select its date field and set the offset to seven days before. Documents without that date never qualify. For a date from a custom field, a reminder can be up to 365 days late. The limit starts on the day of the reminder. A reminder 366 days after the date can still run on time.

A workflow runs once per document unless you choose repetition. The interval starts at its last scheduled run. Several matching triggers do not cause duplicate runs at the same check. A missed check can catch up on the next one. Documents already in the archive count too.

The editor shows how many documents are due before you save a new schedule or turn one on. Only a superuser sees an archive-wide number. The count can change before the server runs the workflow. Review the filters and actions, especially changes of owner and moves to the trash.

An export has no run history. Depaper leaves every restored workflow with a schedule off, including its other triggers. The list explains why. Check the count before turning the workflow back on. A direct database takeover preserves the history and the switch.

For clients, `POST /api/workflows/schedule_preview/` accepts `triggers` with the proposed filters. Include `workflow` with its ID to use the previous runs. For a known trigger send its ID and just the changes, as in a workflow update. For example, `{"triggers":[{"type":4,"schedule_date_field":"created"}]}` counts documents whose creation date has arrived. The response has `due` and `all_documents`. If a filter cannot be evaluated or the request times out, `due` is null. A restored workflow reports `schedule_needs_review` until enabled or saved without a schedule.

Earlier development builds did not record whether an archive came from an export. On upgrade, Depaper also pauses existing schedules without a recorded scheduled run if the installation has no completed direct takeover. This includes schedules that were created locally and could not run yet.

### Run a workflow by hand

1. On the **Workflows** page, make sure the workflow is on and has a **By hand** trigger.
2. Select documents in the list or open a single document. Under **Actions**, choose **Run a workflow** and select the workflow.
3. Review **Ignore the filters**. The box is clear in the list and checked when you open one document. With the box checked, the workflow can change every selected document, even move it to the trash.
4. Choose **Run workflow**. The server checks your rights again for each document. You need permission to view workflows and to change and share each document. An administrator can also run the workflow for documents that belong to other people.

The server reads the current workflow for each document. If an administrator changes the actions while documents are waiting, those documents can get the new actions. If the administrator turns the workflow off, the remaining documents stay as they are.

The API request is a `POST` to `/api/documents/bulk_edit/`. This request applies workflow 7 only where a manual trigger matches.

```json
{"documents":[12,15],"method":"run_workflow","parameters":{"workflow":7,"filter_documents":true}}
```

By default, the filters apply. Set `filter_documents` to `false` to ignore them. The response gives the `task_id` of a background task of type `bulk_update`. The selection stays fixed. Deleting the workflow stops the run. A failure on one document does not undo earlier changes. The worker continues with the other documents and reports the failure at the end.

### After a change

The workflows run soon after the change, in the background. The answer to the request does not wait for them, as in paperless-ngx. Open browsers hear of the document again when they have run.

| Starts them | Starts nothing |
| --- | --- |
| each time somebody saves a document, also without a difference | a note |
| a change of many documents, for those with a difference | another name for a tag, a correspondent or another label, and its deletion |
| a new, a renamed, a deleted or a restored version, and a document that takes in others as versions | a new reading of the text |
| a new parent for a tag that the document has | the trash, and the way back |
| | the import of a new document |
| | a link from another document to this one, and a custom field or a choice of it that goes away |

- **Several changes before the run are one event.** The workflows see the document as it is then.
- **The event survives a restart.** The server saves it with the change. If somebody changes the document during the run, the workflows run again for the new state. If the document goes to the trash before the run, the event waits until somebody restores the document.
- **The changes take effect together.** Nobody sees the new owner with the old rights. A rule that cannot be evaluated skips that workflow. A failed title template leaves the last successful title in place. The log gives the reason in each case.
- If the worker cannot process one document after three attempts, it logs the error and drops that event. A later change can start a new run. If the problem affects the whole archive, the worker waits and tries again.
- **The newest change comes first.** After a change of thousands of documents, their workflows need minutes. Somebody who changes one document in this time does not wait for them. Imports go on beside this work.
- Between the change and the run, other users see the document as the change has left it.
- **The workflows count as they are at the run.** If somebody turns one off or changes it while documents wait, it does not run, or it runs in its new form.
- An open page shows the new values by itself, and keeps what a user has typed. A script that sends `unchanged_since` with the time from its own change gets 409, and reads the document again.

### The filters

- **At the start of an import**, only `sources`, `filter_mailrule`, `filter_filename` and `filter_path` count. Depaper ignores the other ones, because there is no document yet.
- **For a document**, these four do not count, except for `filter_filename`.
- `filter_filename` is a pattern for the whole name that the file had when it came. Upper and lower case are the same. `*` stands for any letters, `?` for one, and `[a-c]` for one of some.
- `filter_path` is a pattern for the whole path in the consumption folder, for example `*/Bank/*`. Upper and lower case are different. An upload has no path, only its name.
- `match` works like a [matching rule](matching.md). An algorithm without a text fits no document. **If an expression needs too much time, nobody knows whether the workflow is for this document. Then it does not run.** It can be the workflow that makes the document private, so the task of the import says that a workflow is missing, and the log has its name. An old installation can have an expression that Depaper cannot search for. Such a workflow never runs, and the log names it at each start of the server.
- `filter_has_not_correspondents` and its like also let documents pass that have no correspondent.

### The actions

| `type` | Action | |
| --- | --- | --- |
| 1 | assign | built |
| 2 | remove | built |
| 6 | move to trash | built. At the start of an import it keeps the input with the task. |
| 3 | send a mail | built, requires local approval and SMTP |
| 4 | send a webhook | built, requires local approval |
| 7 | read the text with a service | at the start of an import with [local approval](settings.md#external-ocr) |
| 5 | remove passwords | planned |
| 8 | use suggestions | built, requires local approval for the model address and the rule |

- **Assign:** the title, the correspondent, the type, the storage path and the owner replace the old value. Tags come with their parent tags. Tags, rights and custom fields are added to the ones that are there. A custom field keeps its value if the action has none for it.
- **Remove:** everything of a kind, or only the values in the list. With a tag, the tags below it go too. "All permissions" leaves the owner. **Without an owner, everybody with the right to view documents sees the document.**
- **At the start of an import**, the values of the workflows win over those of the upload or of the mail rule. "Remove" takes only away what another workflow has assigned in this import. The tags of an upload stay.
- **A title** can have 127 characters at the start of an import and 128 later. The rest is cut. A template sees what its own action has assigned, and everything before it. If a template fails or gives an empty text, the old title stays, and the log has the reason. At the start of an import, only the last template counts, and the document gets the name of its file then. An empty text counts as a template that fails, unlike in paperless-ngx.
- **A user who gets documents from a workflow cannot be deleted**, also if the workflow is turned off. Without the user, the next documents would be there for everybody. If an old database names a user who does not exist, an upload stays with its sender, and a file from the consumption folder is not imported and stays where it is.
- **"Move to trash" is always the last step** of its workflow, wherever it is in the list. No later workflow runs for the document.

**At the start of an import, "Move to trash" skips the import.** Depaper saves the original before processing the file. The task succeeds and explains why there is no document. Nothing enters the trash. Open **Tasks** and choose **Download original**. The sender needs permission to view the task. A superuser can also download the file, including an input without a sender. Assigning a document owner in a workflow does not give that person the private original.

If a mail rule requires a saved attachment, Depaper checks the saved file before it acts on the mail. When a workflow skips one part of a scan, the parent task counts it separately. If a page edit needs every output to replace the old document, the old document stays.

**An action that cannot run can prevent a move to the trash.** The other actions still run. The server logs the missing action. For example, when a mail or webhook needs an attached document at the start of an import, the import continues. The attachment waits for the stored document. The private input never takes its place. Check earlier workflows for attachments too.

### Use suggestions

Choose **Use suggestions** on a rule that runs when a document is added or
changed, on a schedule or by hand. Select the fields the model may fill.
The action skips the start of an import and documents without text.

After saving, ask an administrator to [review the model address and the
workflow](settings.md#ai) on the server. Approval for manual requests does
not allow background work. The workflow list shows a message while automatic
suggestions are paused. An unapproved action leaves other assignments in
place. A move to the trash in the same workflow waits.

Depaper queues a separate task for each approved action. One such task runs
at a time across the servers that share the archive. Depaper checks the rule,
document and permissions again before sending data and before saving a reply.
A timeout allows up to three retries. An invalid configuration gets no retry.

- **Replace the values that a document has already** allows a new title, date, correspondent, type or storage path
  to replace the current one. Otherwise, only empty fields change. A stored
  document always has a date. Depaper takes the first valid date and keeps
  at most 128 characters of the proposed title.
- **Tags** are added to the existing tags. The model cannot remove them.
- Names are matched against labels visible to the document owner. For an
  ownerless document, only labels without an owner count and no example
  documents are sent. If permitted, the action can create missing tags,
  correspondents and document types. It never creates a storage path.

A successful change updates search without starting another workflow for
document changes. A failed suggestion leaves the document in the archive.
If a later action fails, earlier successful actions remain in effect.

### Send mail

Only a superuser can create, edit or delete a workflow that sends mail. This includes changes to a trigger or action through its own API path. The rule can apply to other people's documents. Check the recipients, the filters and whether the action attaches the original.

1. Configure outgoing mail with `PAPERLESS_EMAIL_HOST`. Set `PAPERLESS_URL` for links to documents. Depaper includes the configured path prefix in `{{ doc_url }}`.
2. Choose **Send a mail**. Separate addresses with commas. Everyone receives the same message and can see the other addresses. The subject and plain text body can use [placeholders](#placeholders). The addresses are fixed.
3. If the editor says mail is paused, review every mail action, check the approval box and save. This applies to rules from older installations and to rules restored from an export. An API client can check `mail_needs_review` and submit each mail action with its full `email` object. Changing only the name or turning on the workflow leaves approval pending.

At the start of an import, mail without an attachment can leave before the import finishes. The title defaults to the uploaded title or the file name without its extension. An attachment waits until the document is stored. If the import fails, the log says that the attachment did not leave. For a stored document, the worker checks the original file against the saved checksum and uses its original name. A mail can carry up to 100 MiB of files. A server handles at most two document messages at once, including mail sent by users.

Depaper saves each message encrypted with `PAPERLESS_SECRET_KEY` in the same transaction as the change. A separate worker sends it. A missing mail server or a broken template leaves the other actions available. Depaper skips a move to the trash if it cannot prepare the mail. A document already in the trash can still be sent. Turning off, changing or deleting a rule cancels waiting messages. An SMTP transfer already in progress may finish. Document history records accepted deliveries and their recipients when history is on.

Each workflow can send to 200 recipients in a rolling hour. The log reports a backlog, and the worker waits for space for the whole recipient list. A temporary failure or a failed login leads to retries after 1, 5, 15 and 60 minutes, then every 4 hours for up to 2 days. A permanent refusal of a recipient or message stops that delivery. The log identifies the workflow and the document. If a server stops after SMTP accepts a message but before it records the answer, a retry can deliver a duplicate.

### Send a webhook

Only a superuser can configure a workflow that sends webhooks. A request can send original files and information about other people's documents. Check the triggers, permissions and [allowed destinations](settings.md#webhooks). Prefer HTTPS. A receiver inside your network needs explicit permission in the server settings.

1. Choose **Send a webhook** and enter the receiver's address. The address and header values are literal. Use [placeholders](#placeholders) for the parameter values or the text body.
2. Choose parameters for a form or a JSON object. With an attachment, the receiver gets all parameters as form fields and the original in the field `file`, even with JSON selected. In v3.6.3 the JSON option could drop the parameters. Check that the receiver may see them.
3. Choose a text body for plain text or one JSON string. This mode never attaches a file, even if an old rule asks for one. Depaper logs a warning. A plain body has no content type unless you supply one. Depaper sets the host, connection and transfer headers and the boundary of a multipart form.
4. For a paused rule, review every destination, header, field and attachment before checking the approval box and saving. Mail has its own approval. In the API, check `webhook_needs_review`. Send `approve_webhooks: true` with the complete list of actions and every webhook's `url`, `use_params`, `params`, `body`, `as_json`, `headers` and `include_document`. Changing an address requires entering its secret header values again.

The worker sends a POST with the values at the time of the action. It shares the encrypted queue and attachment checks with mail. At the start of an import a request without a file can leave immediately. A file waits for a successful import. For a stored document, a receiver can read it immediately if it has permission. A broken template stops that request. An unapproved action also prevents a move to the trash.

Every attempt has five seconds. A status outside 200–299 leads to at most three retries, after 1, 5 and 15 minutes. Depaper never follows redirects. A blocked address, a connection error or a timeout ends the delivery. The log gives the destination without paths, queries or headers. Changing, disabling or deleting the workflow cancels waiting requests. A request already in progress can finish. A retry after an interruption can deliver a duplicate, so the receiver should tolerate it.

### Who learns of it

- The history of a document has the values without a user.
- The log has a line for each run, with the workflow and the document. If a workflow for a changed document has a problem, only the log says so.
- If a workflow gives a document to somebody else, **the task of the import stays with the user who has sent the file**. A file from the consumption folder has no such user. Its task follows the owner of the document, and other users do not see it any more.
- **Until a workflow has given the file an owner, everybody who may see tasks sees its task with its name.** With "consumption started", this is until the import begins, and no message goes out before that. With "document added", it is nearly the whole import, and everybody with the right to view documents hears the steps. So use "consumption started" for files whose names are private.
- The [messages about an import](live-connection.md) go to the owner of the document and to everybody with a right for it, as soon as a workflow has decided this. The user who has sent the file still hears how the import goes on and that it has ended, but not who has the document.

## Reading them

`GET /api/workflows/` has the workflows with their triggers and actions. `/api/workflow_triggers/` and `/api/workflow_actions/` have the same triggers and actions as single objects, also those that no workflow uses. The fields are in the description of the API at `/api/schema/view/`. This page has what the description does not say.

- **A workflow has no owner.** Everybody with the right `view_workflow` sees all of them. The two other paths need `view_workflowtrigger` and `view_workflowaction`.
- **The order** is the number in `order`, and workflows with the same number follow their ID.
- **A trigger and an action belong to one workflow.** paperless-ngx can share one between several workflows. After a takeover, each of them has a copy with its own ID.
- **Filters and actions have the IDs of tags, users and other objects, also of those that the reader may not see.** The names are not there. If an answer left such an ID out, a client that sends the workflow back would remove a filter that it does not know, and the workflow would act on more documents.
- The IDs in a list such as `filter_has_tags` are in ascending order. The order has no meaning.

## Changing them

`POST`, `PUT`, `PATCH` and `DELETE` work on all three paths, as in paperless-ngx. A workflow comes with its triggers and actions, and everything is saved in one step or not at all.

- **The lists in a request are complete.** An entry with the `id` of a trigger or an action changes it, one without an `id` adds a new one, and one that is missing goes away. A `PATCH` without a list leaves it alone.
- **The actions run in the order of the list.** The triggers have no order.
- **A field that is missing keeps its value**, also in an entry of a list. Only `email` and `webhook` are replaced as a whole: a webhook without `headers` has none afterward.
- **An `id` of another workflow, or one that does not exist, gives 400.** paperless-ngx takes such a part into both workflows. In a new workflow, the entries become new triggers and actions, so a script can read a workflow and create it again with another name. If a trigger in this list has the `id` of an existing one, it also gets the filters that the request does not name.
- A trigger or an action that was created alone comes into a workflow through its `id`. The workflow has a copy then, with an `id` of its own.
- **With a workflow, its triggers and actions go away.** In paperless-ngx, they stay until somebody saves another workflow.

### What is refused

Depaper checks a workflow when somebody saves it, and not when a document arrives. The answer is 400, and it names the entry and the field. These are the rules of paperless-ngx:

- A trigger for the beginning of an import needs a filter for the name or the path, or a mail rule. A request that says `"filter_mailrule": null` itself means every file from the sources. The web interface of paperless-ngx always says it.
- An action needs what belongs to its type: a mail with a subject, a text and a recipient, a webhook with an address, at least one password, or the names of fields for suggestions.
- Remote OCR needs a trigger for the beginning of an import, and suggestions need another one.
- A title and a query for custom fields must have no mistake.

Depaper refuses more, where a workflow could never work:

| Value | Rule |
| --- | --- |
| `match` with `matching_algorithm` 4 | a regular expression that Depaper can search for |
| `assign_custom_fields_values` | an object with the IDs of custom fields. The values of the assigned fields must fit their types. An empty text and `null` stand for no value. |
| `params` | an object, and each value is a text, a number, `true` or `false` |
| `headers` | an object with names and values that a web request can have, up to 8,000 characters for each header |
| `passwords` | a list of texts |
| numbers such as `order` and `schedule_offset_days` | up to 2,147,483,647 |

**What was there before stays.** A workflow from an old installation can have a value that Depaper would refuse, or a filter with a tag that the user does not see. It can still be renamed, turned off and sent back as a whole. A field that comes back as it was read is not touched, also not the spaces around its text. Only a new mistake gives 400. `email` and `webhook` are replaced as a whole, so whoever changes a part of them needs right values in all of it.

## Passwords and headers

An action can have passwords for protected files (`passwords`), and a webhook can have secrets in its `headers`.

- **Only users who may change workflows read these values**, that is, users with the right `change_workflow` or `change_workflowaction`. Everybody else gets ten asterisks for each value. The number of the passwords and the names of the headers are visible.
- **The database has them only encrypted**, with a key from `PAPERLESS_SECRET_KEY`. After a change of this key, nobody can read them, and everybody gets the asterisks. The log of the start names the workflows. [The record about stored secrets](decisions/stored-secrets.md) has the details and the limits.
- **A client can send the asterisks back**, and the stored values stay. That works only for all values of a list together: among several passwords, nobody knows which one a new text replaces. So a list with asterisks and other texts gives 400, and so does one with another length.
- **A header counts only for the address that it was entered for.** Whoever changes the address of a webhook must send the headers again, with their values. Otherwise somebody could send a key to an own server.
- **Everything else is visible to everybody who sees the workflow**: the address of a webhook, its parameters and its body, and the recipients of a mail. So put a secret for a webhook into a header, and not into the address.

## Placeholders

The title that an action assigns, the subject and the text of a mail, and the body and the values of the parameters of a webhook are templates: `{{ created_year }}-{{ created_month }} {{ correspondent }}`. **The server checks a title when somebody saves it.** Everything else in an action, such as the recipients, the address and the headers, is plain text.

The language is the one of the [names for files](file-names.md), with the same filters. The variables are others:

| Variable | Value |
| --- | --- |
| `correspondent`, `document_type`, `owner_username` | the name, or an empty text |
| `added` | the time of the import where the server is, for example `2026-03-09T14:05:00.250000+01:00` |
| `added_year`, `added_year_short`, `added_month`, `added_day` | `2026`, `26`, `03`, `09` |
| `added_month_name`, `added_month_name_short`, `added_time` | `March`, `Mar`, `14:05` |
| `created` | the date of the document, for example `2026-03-09` |
| `created_year` and so on | as for `added`. `created_time` is always `00:00`. |
| `original_filename` | the name of the file when it came, without its ending |
| `filename` | the name in the media folder, without its ending |
| `custom_fields` | the fields of the document. `custom_fields.Total.value` and `custom_fields["Invoice No"].value` have the value, and `type` instead of `value` has the type. |
| `doc_title`, `doc_id` | the title and the ID |
| `doc_url` | the address of the document in the web interface |

- **All values are text**, also numbers such as `created_year`. Only the values of custom fields have their own types. `{{ created_year | int + 1 }}` calculates with one.
- **Names and titles stay as they are.** In a name for a file, `A/B` becomes `A-B`, because it must not be a folder. Here this happens only to the names of custom fields and to the texts in them, as in paperless-ngx v3.6.3.
- **A variable that does not exist is a mistake**, and so is a custom field that the document does not have. `{{ custom_fields | get_cf_value("Total", "unknown") }}` gives `unknown` then.
- **A value is never a template.** If somebody uploads a file with the title `{{ doc_url }}`, the title is only this text.
- **A template sees nothing but these values.** It has the [limits](decisions/file-names.md#limits) of a name for a file, and its text can have 64 KiB.
- **The month names are English.** `{{ created | localize_date("MMMM", "de_DE") }}` gives `März`.

At the start of an import, the document does not exist yet:

- The date is not known, so `created` and its like are a mistake.
- A title cannot use `doc_title`, `doc_url` and `doc_id`. In a mail and a webhook, `doc_url` and `doc_id` are empty.
- `filename` is the same as `original_filename`. A new document has an empty `filename` until its file has its name.

A title at a later event can use `doc_id`, but `doc_title` and `doc_url` are empty there, as in v3.6.3.

Before a title is saved, the server looks for mistakes in its form and for names of variables and filters that do not exist. A title with a custom field is accepted, because each document has others.

Depaper refuses a few titles that v3.6.3 saves:

- **They never work, or fail as soon as the part with the mistake runs:** `{% include %}` and `{% import %}`, a test that does not exist, and a filter that does not exist inside of an `{% if %}`.
- **Depaper does not have it:** `{% autoescape %}`, and `varargs` and `kwargs` in a macro.

## Who should have the right to change workflows

The server carries out the actions, and not the user who wrote them. An action can give every document another owner, or let somebody see it. **So whoever may change workflows can get every document of the archive.** Give the rights to add and to change workflows and their actions only to people who may see everything.
