# Workflows

A workflow changes documents by itself: at an event that one of its triggers names, for the documents that fit the filters of this trigger, it carries out its actions in their order.

**Depaper stores workflows and does not run them yet.** An installation that comes from paperless-ngx has them turned on, and they do nothing until [#128](https://github.com/stokaro/depaper/issues/128) is done. The log says after the takeover and at each start of the server how many of them wait.

These parts are planned:

- to create, change and delete workflows ([#127](https://github.com/stokaro/depaper/issues/127)). Until then, every method except for `GET` answers 405.
- to run them at the events of a document ([#128](https://github.com/stokaro/depaper/issues/128)), on a schedule and by hand ([#206](https://github.com/stokaro/depaper/issues/206))
- the page for workflows in the web interface ([#168](https://github.com/stokaro/depaper/issues/168))

## Reading them

`GET /api/workflows/` has the workflows with their triggers and actions. `/api/workflow_triggers/` and `/api/workflow_actions/` have the same triggers and actions as single objects, also those that no workflow uses. The fields are in the description of the API at `/api/schema/view/`. This page has what the description does not say.

- **A workflow has no owner.** Everybody with the right `view_workflow` sees all of them. The two other paths need `view_workflowtrigger` and `view_workflowaction`.
- **The order** is the number in `order`, and workflows with the same number follow their ID.
- **A trigger and an action belong to one workflow.** paperless-ngx can share one between several workflows. After a takeover, each of them has a copy with its own ID.
- **Filters and actions have the IDs of tags, users and other objects, also of those that the reader may not see.** The names are not there. If an answer left such an ID out, a client that sends the workflow back would remove a filter that it does not know, and the workflow would act on more documents.
- The IDs in a list such as `filter_has_tags` are in ascending order. The order has no meaning.

## Passwords and headers

An action can have passwords for protected files (`passwords`), and a webhook can have secrets in its `headers`.

- **Only users who may change workflows read these values**, that is, users with the right `change_workflow` or `change_workflowaction`. Everybody else gets ten asterisks for each value. The number of the passwords and the names of the headers are visible.
- **The database has them only encrypted**, with a key from `PAPERLESS_SECRET_KEY`. After a change of this key, nobody can read them, and everybody gets the asterisks. The log of the start names the workflows. [The record about stored secrets](decisions/stored-secrets.md) has the details and the limits.
- **Everything else is visible to everybody who sees the workflow**: the address of a webhook, its parameters and its body, and the recipients of a mail. So put a secret for a webhook into a header, and not into the address.

## Who should have the right to change workflows

The server carries out the actions, and not the user who wrote them. An action can give every document another owner, or let somebody see it. **So whoever may change workflows can get every document of the archive.** Give the rights to add and to change workflows and their actions only to people who may see everything.
