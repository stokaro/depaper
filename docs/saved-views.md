# Saved views

A saved view is a filter of the document list with a name, an order and a form. The server only stores it. A client reads the view and asks for the documents with `GET /api/documents/`, so a view shows nobody more than the list does.

The web interface saves the document list as a view, opens it at `/view/<id>`, and changes its filters there. The page `/savedviews` has all views, and changes everything else. The sidebar shows how many documents each view has, and the dashboard shows the first documents of the views that the user has put there.

## The parts of a view

`/api/saved_views/` follows the [common rules](api-resources.md) for lists, owners, access and versions. The fields are in the description of the API at `/api/schema/view/`. This page has what the description does not say.

- **The filter rules are written as a whole.** A change without `filter_rules` keeps them. One with a list replaces all of them. They come back in the same order.
- **A rule has the number of a parameter of the document list, and the value as a text.** `SavedView::RULE_PARAMETERS` in [`saved_view.rs`](../crates/core/src/saved_view.rs) has the 51 numbers of the contract. The server checks the number and the length of the value, and not what the value means. So a view can have a rule for a tag that does not exist anymore. A rule without a value and one with an empty text are different: rule 3 without a value means "no correspondent".
- **One rule waits for its filter.** The list answers 400 to `more_like_id` (rule 21, [#208](https://github.com/stokaro/depaper/issues/208)). A view can have it already.
- **`PUT` without an owner keeps the owner**, as in v3.6.3. Other kinds lose it.
- **`sort_field` is not checked**, as in v3.6.3. The list ignores an order that it does not know.
- **An owner has each name once.** An old installation can have several views with one name. They stay as they are, and none of them can get this name again. A view that gets another name or another owner must be the only one with this name there.
- A view can name a tag, a user or a custom field that the reader may not see. The answer has only the number.
- Some rare forms of a request get 400 here, and v3.6.3 accepts them: spaces around the name of a column, a page size such as `"5.0"`, and filter rules in the fields of an HTML form.

## What the interface does with the rules

A save of the list writes only the filters, the order, the form and the columns. The name, the picture and the access stay.

- **A rule whose filter has not changed goes back as it was**, with its number, its value and its place. So a save never changes what the user has not touched. Only the older rules 8, 9, 13 and 14 get the newer numbers 43 to 46, and the day beside. An older rule keeps its number if the view has the newer one too, because both count.
- **Shared documents.** Several rules of type 37 select documents shared by any listed owner. The list sends their IDs together in `shared_by__id`. A single owner or label and a list for the same field can both apply. Saving the layout preserves both rules. Choosing a replacement changes both.
- **What the list cannot use stays in the view.** These are rule 21, a value that the list would refuse, and the first of two searches. The page names each one, and the user can take it out. If the user takes the other search away, the first one would begin to filter. So it goes away with the next save, and the page says so before.
- **A yes/no rule means "yes" with `true` or `1`, and "no" with everything else**, as on the page of v3.6.3. One view can show other documents than there: for rule 5 (in the inbox), that page sends `is_in_inbox=1`, its server ignores it, and the view shows all documents. Here it shows the documents that are in the inbox.
- **A rule for something that was deleted stays too.** The page says that the filter names something that was deleted or that this user may not see, and offers to remove it.
- **A filter that no rule can say is never left out without a word.** An address can have some, for example `title__istartswith`. The user has to take them out before a save, because the view would show more documents than the list. Where a rule means exactly the same, the interface uses it: `created__gte` becomes rule 44.
- **The server does not compare the state of a view.** So the interface reads the view again right before a save. If somebody else has changed it, nothing is saved, and the user decides again.

## The page with all views

A user changes any number of views on `/savedviews`, and saves them together. The two switches for the sidebar and the dashboard and the order in the sidebar wait for the same button. The access and the deletion have a dialog of their own.

- **A request has only the fields that the user has changed.** The interface reads each view again right before. If somebody else has changed the same field, this view is not saved, and the user decides. A change of another field stays, and the visible fields of both are put together.
- **One view that is refused does not stop the others.** The page names it and leads to it. If the server does not answer, the rest waits.
- **Somebody who may see a view but not change it** can still decide where it appears, because this belongs to the user.
- **`page_size` counts for the dashboard**, with 10 documents if a view has none. The list of a view has the page size of the user.
- **The question before a deletion names who else loses the view**: the owner and the users and groups with access, as far as this user may see them. The others are only a number.

## Columns with custom fields

`display_fields` has the names of the columns. `custom_field_3` is the column of the custom field with the ID 3. An empty list is stored as `null`, and the client uses its own columns then.

A new column needs a custom field that the user can see. A hidden field and a missing one have the same answer. A column that the view has already stays allowed, because a client sends back all of them.

When somebody deletes a custom field, all views lose its column. A view in the order of this field gets the order `created`. The filter rules stay, because the view would show more documents without them.

A change of a view holds the custom fields that it names, and the deletion of a field holds the field first and then the views. So the two wait for each other, and no change is lost ([#397](https://github.com/stokaro/depaper/issues/397)).

## The dashboard and the sidebar

Each user decides which views are on the own dashboard and in the own sidebar. This is not a part of the view. The preferences of the user (`/api/ui_settings/`) have the lists `dashboard_views_visible_ids` and `sidebar_views_visible_ids` below `saved_views`. `sidebar_views_sort_order` and `dashboard_views_sort_order` are the orders. A dialog that opens from the sidebar changes the first one, and the blocks of the dashboard themselves change the second one. Both changes are saved at once.

`sidebar_views_show_count` switches the numbers of documents on and off. The server does not know which filters a view stands for. So a client turns the rules of its views into parameters of the list, and asks for [all numbers with one request](documents.md#the-numbers-of-many-lists).

The dashboard also has the numbers of `GET /api/statistics/`, such as the documents in the inbox and the types of files. They count what the user may see, and with the right `view_global_statistics` the whole archive. They come after the documents of the views, so nothing waits for them.

The dashboard asks for each view with one `GET /api/documents/`, for the first page with the `page_size` of the view. A view without a form is a table there, and one without columns has the date, the title, the tags and the correspondent.

- In version 9 of the API, a view has the fields `show_on_dashboard` and `show_in_sidebar` instead. They come from the lists of the user who asks, and change only them. Version 10 ignores the two fields.
- Such a request changes only the entry of its own view, behind a lock of the row of the user. Two of them at the same moment do not lose an entry, and unknown entries stay.
- Somebody who can see a view but not change it gets 403 for these fields too, as in v3.6.3. In version 10, the same person can change the lists.
- **The deletion of a view takes its ID out of the lists of all users.** v3.6.3 leaves it there. A client can bring such an ID back, and an old installation can have some. They have no effect. The preferences keep any number that a client writes, and no answer says whether a view with this number exists. But a number disappears when somebody deletes its view. So a user can learn that a hidden view existed, and when it went away, but not its name.

`POST /api/ui_settings/` always replaces all preferences of the user, as in v3.6.3. A client that sends an old copy can remove an entry that another one has just added. The web interface reads the preferences again before it saves, but only the tabs of one browser wait for each other.
