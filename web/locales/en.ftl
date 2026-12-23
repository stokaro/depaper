# English is the source of all texts. Every text is written for Depaper.
# Comments tell translators where a text appears and what a placeholder means.

## Frame

# Link that keyboard users reach first. It jumps over the navigation.
skip-to-content = Skip to the content
navigation = Main navigation
open-navigation = Open the navigation
close-navigation = Close the navigation
# Buttons at the end of the navigation. The narrow form shows only the signs of the entries.
navigation-narrow = Show only the icons
navigation-wide = Show the names of the pages
# Title of the browser tab. $page is the name of the page, $archive the title of the installation.
tab-title = { $page } – { $archive }
# Link around the logo. $archive is the title of the installation.
to-dashboard = { $archive }, to the dashboard
loading = Loading
back-to-documents = Back to the documents
back-to-dashboard = Go to the dashboard
close = Close
# Stands after the name of a page or a function that does not exist yet.
planned = planned
documentation = Documentation
# Button that shows and hides the entries below another one. $page is its name.
show-parts = Entries below { $page }

## Names of the pages, in the navigation and as headings

title-dashboard = Dashboard
title-documents = Documents
# The page for tags, correspondents, document types, storage paths and custom fields.
title-attributes = Attributes
title-tags = Tags
title-correspondents = Correspondents
title-document-types = Document types
title-storage-paths = Storage paths
title-custom-fields = Custom fields
title-saved-view = Saved view
title-saved-views = Saved views
title-share-links = Share links
title-workflows = Workflows
# Templates that say where on a page a value stands, for example the total of an invoice.
title-ocr-templates = OCR templates
title-mail = Mail
title-trash = Trash
title-settings = Settings
# The settings for the whole installation, not for one user.
title-configuration = Configuration
title-users = Users and groups
title-tasks = Tasks
title-logs = Logs
# Headings of two groups in the navigation.
group-manage = Manage
group-administer = Administration

## User menu

user-menu = Your account and help
# $name is the name of the user.
user-menu-of = { $name }: your account and help
# $name is the user name, for example "anna".
signed-in-as = Signed in as { $name }
account = Your account
account-user-name = User name
account-name = Name
account-kind = Kind
account-administrator = Administrator
account-user = User
account-planned = You cannot change your name or your password here yet. An administrator can do it for you.
keyboard = Keyboard
key-tab = Tab
key-tab-meaning = To the next control. With Shift, to the one before.
key-enter = Enter
key-enter-meaning = Opens a link, presses a button, saves a form.
key-arrows = Arrows
key-arrows-meaning = Move inside a menu, a list or a table.
key-escape = Esc
key-escape-meaning = Closes a menu or a dialog.
key-f6 = F6
key-f6-meaning = To the messages at the edge of the page.
sign-out = Sign out

## Notifications

# The bell in the bar at the top, and the list that it opens.
notices = Notifications
notices-new =
    { $count ->
        [one] Notifications, { $count } new
       *[other] Notifications, { $count } new
    }
notices-none = No notifications.
notices-remove-all = Remove all
# $count is how many the next step shows.
notices-more = Show { $count } more
notice-remove = Remove this notification
notice-details = Details
# Name of the place where short messages appear, for screen readers.
popups = Messages
just-now = just now
# After the sign-in. $name is the first name or the user name.
welcome = Hello { $name }, you are signed in.
# $page is the name of a page.
no-right-for-page = You do not have the right to open this page: { $page }.
preference-not-saved = Your choice could not be saved. It stays until you close this page.

## Session and connection

signed-out = You are signed out
signed-out-reason = Your session has ended.
signed-out-unsaved = Your last change was not saved. Everything that you have typed is still on this page. Sign in, and save it again.
signed-out-help = This page stays as it is. Sign in to go on.
signed-out-uploads = The files that are not sent yet go on by themselves after the sign-in.
sign-in = Sign in
leave-page = Leave this page
# The browser did not open the window for the sign-in. A link follows.
sign-in-refused = Your browser did not open a new window. Use this link. Your entries stay here.
sign-in-new-tab = Sign in in a new tab

# A question before the user leaves a page with a form.
unsaved-title = Leave without saving?
unsaved-reason = This page has entries that are not saved. They get lost when you leave.
unsaved-stay = Stay here
unsaved-leave = Leave and discard
signed-in-again = You are signed in again.
signed-in-unsaved = You are signed in again. Your last change was not saved. Save it now.
title-signed-in = You are signed in
signed-in-page = You can close this window and go on in the other one.
stay-here = Go on in this window
server-away = The server does not answer. Depaper tries again by itself.
try-now = Try now
title-start-failed = Depaper cannot start
start-failed = Your account and your settings could not be loaded. What you change here is not saved.
title-no-access = You cannot use this page
no-access = Your account does not have the right to use the web interface.
# $right is the name of a permission in the API and must not be translated.
no-access-help = Ask an administrator for the permission to view UI settings ({ $right }). Apps can use the account without it.

## Pages without a function

planned-page = Depaper does not have this function yet. It is planned.
planned-page-data = If you came from paperless-ngx, your data for it is kept.
# $number is the number of a task on GitHub.
planned-page-task = See the plan (task { $number })
open-documents = Open the documents
dashboard-planned = Saved views and statistics are planned for this page.
saved-view-planned = Depaper cannot show saved views yet. This is the list of all documents.
unknown-filters = Depaper does not know these filters of the address: { $names }. The list shows the documents without them.
title-missing = Nothing is here
missing-page = This address does not exist, or you may not see what is there.
title-failed = This page could not be loaded
failed-page = The connection may be down, or Depaper was updated in the meantime.
load-again = Load again

## Object pages

# $id is the number of the document. The visible text of the button that copies it.
object-id = ID { $id }
copy-id = Copy the ID { $id }
id-copied = The ID { $id } is in the clipboard.
id-not-copied = The browser did not copy the ID { $id }.

## Upload

# Button in the bar at the top.
upload = Upload
upload-files = Upload files
drop-files = Drop the files to add them to the archive
drop-unreadable =
    { $count ->
        [one] { $count } file or folder could not be read. It was not added.
       *[other] { $count } files or folders could not be read. They were not added.
    }
# Button in the bar at the top. It opens the list of the added files.
uploads-open =
    { $count ->
        [one] { $count } file
       *[other] { $count } files
    }
# Before the text of the same button, for screen readers. Others see a sign.
uploads-failed = { $count } failed.
uploads-finished = Import status
uploads = Import status
uploads-summary = { $open } in progress, { $failed } failed, { $done } done
uploads-fold = Close the list. It opens again with the button at the top.
uploads-remove-all = Remove finished
# $name is the name of the file.
upload-remove = Remove { $name } from the list
upload-progress-of = Progress of { $name }
upload-repeat = Send it again
upload-step-queued = Waits for other files
upload-step-sending = Is sent
upload-step-interrupted = The connection is lost. It goes on by itself.
upload-step-waiting = Waits for the server
upload-step-working = Is read and stored
upload-step-handed-over = The server has it. You may not see how it goes on.
upload-step-done = Done
upload-step-failed = Failed
upload-copy = The archive already has a document with the same content.
upload-duplicate = The archive already has this file.
upload-duplicate-in-trash = This file is already in the trash. Restore it there, or empty the trash and send it again.
upload-refused = The server did not accept this file.
upload-too-large = This file is larger than the server or its proxy allows.
upload-forbidden = You do not have the right to add documents.
upload-lost = The connection was lost twice. You can send the file again, and it is still added only once. If this happens with every large file, a proxy may limit the size or the time.
upload-incomplete = The browser did not send the whole file, or the file has changed. Send it again. If that does not help, choose the file once more.
upload-unreadable = The browser cannot read this file any more. It may have been moved or deleted.
upload-broken = The server had a problem with this file. Its log has the reason.
upload-failed-notice = { $name } was not added.
upload-lost-notice = The connection was lost while { $name } was sent.
upload-done-notice = { $name } is in the archive.

## Document list

document-count =
    { $count ->
        [one] { $count } document
       *[other] { $count } documents
    }
column-title = Title
column-correspondent = Correspondent
column-created = Date
column-type = Type
column-tags = Tags
# Number that is printed on a label and glued to the paper. Short, because the column is narrow.
column-serial = Serial no.
column-pages = Pages
# Shown for a document that has no title.
untitled = Untitled document { $id }
no-documents = No documents yet.
sort-by = Sort by
sort-descending = Newest or highest first
# A second line in the list on a phone. $more is how many tags are not shown.
more-tags = { $more } more

## Document page

section-details = Details
section-content = Content
section-metadata = File data
section-preview = Preview
section-notes = Notes
section-permissions = Permissions
section-history = History
section-duplicates = Duplicates
# $section is the name of a section of the document page, for example "Notes".
section-planned = Depaper cannot show this section yet. It is planned: { $section }.
document-sections = Sections of the document
field-title = Title
field-serial = Archive serial number
field-serial-hint = The number on the label of the paper original.
field-created = Date
field-correspondent = Correspondent
field-type = Document type
field-tags = Tags
no-tags = No tags
no-match = Nothing matches.
show-choices = Show choices
show-calendar = Show calendar
previous-month = Previous month
next-month = Next month
# Screen readers read the name of the tag after this text, for example "Remove Inbox".
remove = Remove
save = Save
saving = Saving
saved = Saved.
discard = Discard changes

## Preview

viewer = Pages of the document
viewer-tools = Preview tools
page = Page
# Stands after the field with the page number. $count is the number of pages.
page-of = of { $count }
# Name of one page for screen readers.
page-number = Page { $page }
zoom = Zoom
zoom-in = Zoom in
zoom-out = Zoom out
zoom-page-width = Page width
zoom-page-fit = Whole page
find = Find in the document
find-next = Next match
find-previous = Previous match
find-result =
    { $total ->
        [0] No matches
       *[other] { $current } of { $total }
    }
preview-failed = This file cannot be shown.

## Failures

request-failed = The server did not answer as expected. Your entries are still here. Try again.
try-again = Try again
failure-away = The server does not answer.
failure-signed-out = Your session has ended. Sign in again.
failure-forbidden = You do not have the right to do this.
failure-missing = This does not exist, or you may not see it.
failure-refused = The server does not accept this.
failure-busy = The server has too much to do. Try again in a moment.
failure-broken = The server has a problem. Its log has the reason.
failure-here = Something went wrong on this page.
