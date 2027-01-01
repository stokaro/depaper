# English is the source of all texts. Every text is written for Depaper.
# Comments tell translators where a text appears and what a placeholder means.

## Language and dates

# Title of a dialog, of the entry in the user menu that opens it, and of a group of settings.
language-and-dates = Language and dates
language = Language
# The first choice. $language is for example "Deutsch (German)".
language-of-browser = Language of the browser: { $language }
# $own is the name of a language in itself, and $english in English.
language-name = { $own } ({ $english })
# Titles of groups in the list of languages.
languages-translated = Translated
languages-incomplete = Incomplete
languages-missing = Not translated yet
# At a language. $percent is a number with its sign, for example "80%".
language-percent = { $percent } translated
# Below the field, when the user has chosen a language without a translation. $language is for example
# "American English".
language-missing-hint = Depaper is not translated into this language yet. The texts are in { $language }. Dates and numbers follow your choice.
date-language = Dates
date-language-same = Like the language
date-language-iso = Year, month, day (ISO 8601)
# Title of a group with all languages.
date-languages = Other languages
date-length = Length of dates
date-short = Short
date-medium = Medium
date-long = Long
# Examples below the fields. $size is a size of a file.
format-examples = Examples: { $date } · { $time } · { $number } · { $size }

## Frame

# Link that keyboard users reach first. It jumps over the navigation.
skip-to-content = Skip to the content
navigation = Main navigation
open-navigation = Open the navigation
close-navigation = Close the navigation
# Buttons at the end of the navigation. The narrow form shows only the signs of the entries.
navigation-narrow = Show only the icons
navigation-wide = Show the names of the pages
# A button below the navigation, and the title of its dialog
arrange = Arrange the navigation
arrange-help = Each change counts at once, in every browser that you use.
arrange-views = Order of the saved views
arrange-views-help = Drag a view to another place, or use the two buttons beside it.
# At the entry for tasks in the navigation, behind its name. They have failed or were canceled.
tasks-need-attention =
    { $count ->
        [one] { $count } needs attention
       *[other] { $count } need attention
    }
# Below the navigation. The name of the product is at the top of the page already.
version = Version { $version }
release-about = About Depaper
release-new = New
release-dismiss = Dismiss the update notice
release-available = Update available · { $version }
release-installed = Installed
release-compatibility = Follows the paperless-ngx { $version } API.
release-check = Check for updates?
release-off = Update checks are off. You can change this in Settings.
release-empty = Release notes are unavailable. You can check the releases page on GitHub.
release-all = All releases
release-source = Source code
release-support = Get help
# Title of the browser tab. $page is the name of the page, $archive the title of the installation.
tab-title = { $page } – { $archive }
# Link around the logo. $archive is the title of the installation.
to-dashboard = { $archive }, to the dashboard
loading = Loading
# After some seconds, beside the text above or alone
loading-long = The server needs longer than usual for this.
# At midnight, for a list with a period such as "today". $date is the day before.
new-day = A new day has begun on the server. The list still shows the documents of { $date }, because you have selected some of them.
new-day-load = Load the list again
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
new-ocr-template = New OCR template
edit-ocr-template = Edit OCR template
forms-empty = No OCR templates yet
forms-help = Choose a sample and mark where the same information appears on each form. A template can fill in these fields on new documents.
forms-delete = Delete the template “{ $name }” and its zones?
forms-enabled = Use this template for new documents
forms-zones = Zones
forms-combine = Combine zones
forms-combine-help = Write the zone names in braces and add any text between them. Leave a field blank to use the zone order.
forms-missing = Unavailable field #{ $id }
forms-sample = Sample document
forms-choose = Choose a sample to draw and test zones on a document. Existing zones stay in place when you change the sample.
forms-unavailable = This document is unavailable. Choose a different sample. Your zones are still here.
forms-preview = Page with zones
forms-pan = Pan page
forms-pan-help = Scroll the page with a finger. Turn off Pan page to draw again.
forms-draw = Drag to draw. Press Escape to cancel. Use Add zone and the arrow keys to work without a mouse.
forms-move = Move zone { $name }
forms-zoom = Zoom { $zoom }%. Reset to 100%.
forms-add = Add zone
forms-remove = Remove zone
forms-zone-number = Zone { $number }
forms-zone-name = Zone name
forms-target = Write to
forms-missing-target = Choose a replacement for the deleted field
forms-last = Last page
forms-x = Left
forms-y = Top
forms-width = Width
forms-height = Height
forms-languages = OCR languages
forms-languages-help = Use the language codes installed on the server. For English and German, enter eng+deu.
forms-transform = Change the text
forms-strip = Trim spaces
forms-original = Keep the text
forms-upper = Uppercase
forms-lower = Lowercase
forms-number = Numeric
forms-punctuation = Remove punctuation
forms-date = Read a date
forms-qr = Read a QR code
forms-format = Date format
forms-format-help = For 2026-03-17, enter %Y-%m-%d.
forms-pattern = Validation pattern
forms-test = Test zone
forms-raw = Raw text
forms-value = Result
forms-no-text = No text found
forms-no-value = No value
forms-matches = Matches the pattern
forms-not-matched = Does not match the pattern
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

## Keys

# The list of keys that work on the present page.
keyboard = Keyboard
# Heading of the keys that work on every page.
keys-everywhere = Everywhere
# Heading of the keys that work while a document is open.
keys-document = Document
# Heading of the keys that work in every program.
keys-ordinary = Controls
key-list-meaning = Show or hide this list
key-list-escape = Remove the selection, then the filters
# $name is the name of a menu, for example "Tags".
key-list-menu = { $name }: filter the list, or change the selected documents
key-select-all = Select all documents of the list
key-open-first = Open the first selected document, or the first one of the list
# The name on the key itself.
key-ctrl = Ctrl
# The name on the key itself.
key-shift = Shift
# The name on the key itself.
key-space = Space
key-space-meaning = Presses a button, and selects a document in the list.
# A choice in the list of keys. Somebody who dictates can press a letter by accident.
single-keys = Use single letters and signs as keys
single-keys-hint = Switch this off if you use speech input. Keys with Ctrl and Esc still work.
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
# The name of a button with a time. $words is for example "3 days ago", and $time the date with the time of the day.
time-in-words = { $words }, { $time }
# The size of a file. $size is a number that is written in the way of the language.
file-size =
    { $unit ->
       *[B] { $size } B
        [KB] { $size } KB
        [MB] { $size } MB
        [GB] { $size } GB
        [TB] { $size } TB
        [PB] { $size } PB
    }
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
# Only for a changed view that the user may change.
unsaved-save = Save and leave

# Documents kept in this browser tab.
open-storage = This tab cannot store your latest changes. Save them before reloading or leaving this site.
document-recover = You can still copy your unsaved entries
open-list = Open documents
open-close-all = Close all documents
open-unsaved = { $title }, unsaved changes
open-close = Close { $title }
open-ask = Close “{ $title }”?
open-ask-all = Close all documents?
open-ask-sign-out = Sign out and close all documents?
open-ask-oldest = You can keep { $count } documents open. Opening another one will close the oldest and discard its unsaved changes.
open-ask-reason =
    { $count ->
        [one] One document has unsaved changes. Closing it will discard them.
       *[other] { $count } documents have unsaved changes. Closing them will discard those changes.
    }
open-save = Save and close
open-sign-out = Discard changes and sign out
open-leave = Discard changes and close
open-not-saved = Could not save “{ $title }”. Your changes are still in this tab.
document-changed = This document changed. The latest version is now open.
document-newer = This document changed on { $time }. Your unsaved changes are still here.
document-load-newer = Discard my changes and reload

signed-in-again = You are signed in again.
signed-in-unsaved = You are signed in again. Your last change was not saved. Save it now.
title-signed-in = You are signed in
signed-in-page = You can close this window and go on in the other one.
stay-here = Go on in this window
server-away = The server does not answer. Depaper tries again by itself.
imports-away = The state of the imports does not load. Depaper tries again by itself.
part-away = A part of this page does not load. Depaper tries again by itself.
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
unknown-filters = Depaper does not know these filters of the address: { $names }. The list shows the documents without them.
wrong-filters = Depaper cannot read the value of these filters of the address: { $names }. The list shows the documents without them.
title-missing = Nothing is here
missing-page = This address does not exist, or you may not see what is there.
title-failed = This page could not be loaded
# A dialog comes from the server when somebody opens it for the first time.
dialog-failed = This dialog could not be loaded. Check the connection and try again.
# After a change of the language. The page still has the old one.
language-failed = The new language could not be loaded. Load the page again to try once more.
# In the place of a field, a calendar or a preview whose script did not load. The rest of the page still works.
part-failed = This part of the page did not load. If trying again does not help, Depaper may have been updated: save your changes, and open the page again.
failed-page = The connection may be down, or Depaper was updated in the meantime.
load-again = Load again

## Dashboard

# $name is the first name of the user, and $archive the title of the installation.
dashboard-hello = Hello { $name }, this is { $archive }.
dashboard-add = Add documents
dashboard-choose-files = Choose files
dashboard-drop = You can also drop files anywhere on a page.
# On the dashboard, when a view has no document at the moment.
dashboard-view-empty = This view has no documents at the moment.
# In the place of the documents of one view. The other views are there.
dashboard-view-failed = The documents of this view could not be loaded.
# Some filters of a view are unknown here, so the documents would not be the right ones.
dashboard-view-unusable = This view has filters that Depaper cannot use, so it can show more documents than it should. Open the view to see them.
dashboard-no-views = There are no saved views here yet
dashboard-no-views-help = Choose filters in the list of the documents and save them as a view. Then switch on "Show it on the dashboard".
dashboard-choose-views = Choose from your saved views
# On the dashboard, a list of numbers such as "Documents 1,234"
statistics = The archive in numbers
statistics-failed = The numbers of the archive could not be loaded.
statistics-serial = Highest serial number
statistics-characters = Letters in all texts
statistics-types = Types of files
# All types that have no line of their own
statistics-other = Others
# For a user with the right to see the statistics of the whole archive
statistics-whole = These numbers are for the whole archive. The lists show only what you may see.
# For a new user. It goes away when the user has a document and a view.
dashboard-welcome = First steps
dashboard-first-document = Add a document. You can use the button on this page, or drop a file.
dashboard-first-view = Put a saved view here, for example with everything that waits for you.
dashboard-welcome-end = Do not show this again

tour-title = Archive tour
tour-start = Take a tour
tour-unsaved = Save or cancel your changes before leaving Settings.
tour-step = Step { $step } of { $count }
tour-back = Back
tour-next = Next
tour-end = End tour
tour-finish = Finish
tour-dashboard = This is your starting page. You can put saved views here to keep an eye on documents that need attention.
tour-upload = Choose one or more files to add to the archive. You can follow their progress here as well.
tour-documents = Open a document to read it. Use these controls to sort the list or change how it looks.
tour-filters = Narrow the list by date, tag or other details. Combine filters to find just the documents you need.
tour-saved = A saved view brings you back to a filtered list. Choose which views appear on your dashboard or in the navigation.
tour-attributes = See how documents are grouped and described. These tabs show the types of information you have access to.
tour-mail = Mail accounts connect an inbox to the archive. Rules decide which messages and attachments to import.
tour-workflows = Workflows automate repeated tasks, such as adding a tag when a document arrives.
tour-tasks = Check what is still running or find out why a task failed. Switch between lists here.
tour-settings = Change your language, appearance and other preferences here. You can start this tour again under General.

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
upload-step-new-file = The server begins with it
upload-step-parsing-document = Its text is read
upload-step-generating-thumbnail = Its preview is made
upload-step-parse-date = Its date is looked up in the text
upload-step-save-document = Is stored
upload-step-finished = Is in the archive
upload-step-handed-over = The server has it. You may not see how it goes on.
upload-step-done = Done
upload-step-failed = Failed
upload-copy = The archive already has a document with the same content.
# The heading of a list, for example with words that are on no page.
upload-missing = The document does not have everything of this file
upload-duplicate = The archive already has this file.
upload-duplicate-in-trash = This file is already in the trash. Restore it there, or empty the trash and send it again.
upload-refused = The server did not accept this file.
upload-number-taken = Another document already has this archive serial number.
upload-number-in-trash = A document in the trash has this archive serial number. Restore it there, or empty the trash and send the file again.
upload-number-out-of-range = This archive serial number is too large or too small.
upload-unsupported = Files of this type cannot be added.
upload-gone = The file was gone before the server could read it.
upload-no-first-script = The program that runs before each import is missing on the server. Its administrator can correct that.
upload-first-script = The program that runs before each import has failed on the server. The log of the server has the reason.
upload-no-last-script = The program that runs after each import is missing on the server. Its administrator can correct that.
upload-last-script = The program that runs after each import has failed on the server. The log of the server has the reason.
upload-too-large = This file is larger than the server or its proxy allows.
upload-forbidden = You do not have the right to add documents.
upload-lost = The connection was lost twice. You can send the file again, and it is still added only once. If this happens with every large file, a proxy may limit the size or the time.
upload-incomplete = The browser did not send the whole file, or the file has changed. Send it again. If that does not help, choose the file once more.
upload-unreadable = The browser cannot read this file any more. It may have been moved or deleted.
upload-broken = The server had a problem with this file. Its log has the reason.
upload-failed-notice = { $name } was not added.
upload-lost-notice = The connection was lost while { $name } was sent.
upload-done-notice = { $name } is in the archive.
# Somebody has joined documents and wanted the old ones in the trash. $name is the name of the new file.
kept-notice = { $name } is in the archive, but the old documents are still there too.
kept-title = The old documents are still there
# $name is the title of an old document.
kept-other-version = { $name }: It has got another version in the meantime. The new document does not have it.
kept-no-right = { $name }: You may not delete it any more.
kept-other-document = { $name }: It stays because another one of the old documents has to stay.
kept-more =
    { $count ->
        [one] { $count } more document
       *[other] { $count } more documents
    }

## Document list

document-count =
    { $count ->
        [one] { $count } document
       *[other] { $count } documents
    }
# The number of documents while a filter is on.
document-count-filtered =
    { $count ->
        [one] { $count } document with these filters
       *[other] { $count } documents with these filters
    }
# In place of the number of documents, as soon as the user has selected one.
documents-selected = { $selected } of { $count } selected
# Short form beside the actions on a phone.
selection-count = { $count } selected
# A button with a menu. The user selects documents with it.
select = Select
# The box at the top of the table, and a key.
select-page = Select all documents of the page
# In the menu "Select". $count is the number of documents on the page.
select-page-of =
    { $count ->
        [one] This page ({ $count } document)
       *[other] This page ({ $count } documents)
    }
# In the menu "Select". $count is the number of documents on all pages of the list.
select-all =
    { $count ->
        [one] The whole list ({ $count } document)
       *[other] The whole list ({ $count } documents)
    }
# In the menu "Select". Takes all documents out of the selection.
select-nothing = Nothing
# After a change of the filters. Documents that do not match any more leave the selection.
selection-not-checked = Depaper cannot say which of the selected documents match these filters.
column-title = Title
column-correspondent = Correspondent
column-created = Date
column-type = Type
column-tags = Tags
# Number that is printed on a label and glued to the paper. Short, because the column is narrow.
column-serial = Serial no.
column-pages = Pages
column-path = Storage path
column-owner = Owner
column-notes = Notes
column-shared = Shared
# When the document came into the archive.
column-added = Added
column-modified = Changed
# How well a document fits to the search.
column-score = Relevance
# Shown for a document that has no title.
untitled = Untitled document { $id }
# For a document whose title Depaper does not know
document-number = Document { $id }
no-documents = No documents yet.
no-documents-help = Upload files with the button at the top, or drop them on this page.
no-matches = No document matches these filters.
# The words of the server follow, in English.
search-incomplete = This search can miss documents at the moment.
sort-by = Sort by
direction = Direction
order = Order of the list
# $field is a column, for example "Date". $direction is "Ascending" or "Descending".
order-is = Order: { $field }, { $direction }
order-ascending = Ascending
order-descending = Descending
more-tags = { $more } more
# In the place of a name that the user has no right to see.
private = Private
private-tags =
    { $count ->
        [one] { $count } private tag
       *[other] { $count } private tags
    }
# On a name in the list. A press shows only the documents with it, or all again.
filter-by = Filter by { $name }
pages =
    { $count ->
        [one] { $count } page
       *[other] { $count } pages
    }
notes =
    { $count ->
        [one] { $count } note
       *[other] { $count } notes
    }
shared = Shared with others
# Title of a small box with the date of the document, of its import and of its last change.
dates = Dates
# The name of the button that opens this box. $date is what the button shows.
dates-of = { $date }, dates of { $title }
# In front of a passage of a note in which the search has found a word.
in-note = Note:
open = Open
# $title is the title of a document.
open-document = Open { $title }
download-document = Download { $title }
relevance-low = Low relevance
relevance-medium = Medium relevance
relevance-high = High relevance
# The pages of the list, 50 documents on each.
pages-of-list = Pages of the list
# The same control again below the last document.
pages-of-list-end = Pages at the end of the list
previous-page = Previous page
next-page = Next page
form = Form of the list
form-table = Table
form-small-cards = Small cards
form-large-cards = Large cards
# Button for the menu with the visible fields and the number of documents on a page.
display = Display
visible-fields = Visible fields
page-size = Documents on a page

## Filters

filters = Filters
# A button that shows and hides the filters on a phone. $count says how many are in use, and 0 is not shown.
filters-in-use =
    { $count ->
        [0] Filters
       *[other] Filters ({ $count })
    }
# On a phone. A press shows the menus for all filters, the next press only those in use.
more-filters = More filters
# $name is what the menu filters by, for example "Tags".
filter-of = Filter: { $name }
remove-filter = Remove the filter: { $name }
remove-filters = Remove all filters
other-filters = More filters
# Field at the top of a menu. $name is for example "Tags".
search-in = Search in: { $name }
excluded = excluded
# An entry of a filter that the server does not name. $id is its number.
gone-or-private = Gone or private (ID { $id })
filter-no-tags = No tags
filter-no-correspondent = No correspondent
filter-no-type = No document type
filter-no-path = No storage path
filter-any-value = Any value
# $name is a name, or a number if there are several.
filter-not = Not { $name }
filter-tags-mode = Documents need
filter-tags-all = All of these tags
filter-tags-any = One of these tags
filter-one-of-mode = Documents have
filter-one-of = One of these
filter-none-of = None of these
# The menu for the date of a document and the date of its import. Each has a period, or a first and a last day.
filter-dates = Dates
period = Period
period-any = Any time
similar-dates = Choose specific dates for similar documents. Relative periods need a separate search.
# Also a button that writes the present day into a field.
period-today = Today
period-yesterday = Yesterday
# These four end with today, and begin so long ago. "Previous month" is the one of the calendar.
period-last-week = Past 7 days
period-last-month = Past month
period-last-quarter = Past 3 months
period-last-year = Past year
period-this-month = This month
period-this-year = This year
period-previous-week = Previous week
period-previous-month = Previous month
period-previous-quarter = Previous quarter
period-previous-year = Previous year
# The days of a period, and what the button of the menu says. All of these are dates.
day-range = { $from } to { $to }
days-from = from { $from }
days-until = until { $to }
# $time is a date with a time.
days-since = Since { $time }
day-from = From
day-to = To
# $field is "From" or "To".
day-today = { $field }: today
days-turned = This day is before the first one, so no document fits.
# Only a saved view of another program can have both.
period-and-days = The period and the days below count together. A document has to fit both.
# $zone is the name of a time zone, such as Europe/Berlin.
days-of-server = The server counts the days in the time zone { $zone }. It is { $date } there now.
# The menu for the owner. "Me" is the user who reads it.
sharing-documents = Documents
sharing-all = All documents
sharing-mine = Mine
sharing-with-me = Shared with me
sharing-by-me = Shared by me
# $names has one or more users.
sharing-of = Owner: { $names }
sharing-not-of = Owner: not { $names }
sharing-by = Shared by { $names }
sharing-hide-unowned = Hide documents without an owner
sharing-owners = Chosen owners
sharing-no-owners = Nobody is chosen.
# $field is a date, for example "Added". $date is a day or a year.
filter-year = { $field } in { $date }
filter-after = { $field } after { $date }
filter-from = { $field } from { $date }
filter-before = { $field } before { $date }
filter-until = { $field } until { $date }
filter-month = { $field } in { $month } of any year
filter-day = { $field } on day { $day } of any month
filter-above = { $field } above { $value }
filter-at-least = { $field } from { $value }
filter-below = { $field } below { $value }
filter-at-most = { $field } up to { $value }
filter-is = { $field }: { $value }
filter-is-not = { $field }: not { $value }
filter-all-of = { $field }: all of { $value }
filter-starts = { $field }: starts with “{ $value }”
filter-ends = { $field }: ends with “{ $value }”
filter-contains = { $field }: contains “{ $value }”
filter-exactly = { $field }: exactly “{ $value }”
filter-id = ID
filter-content = Text
filter-search = Search
filter-file-name = File name
filter-checksum = Checksum
filter-shared-by = Shared by
filter-no-owner = No owner
filter-any-owner = With an owner
filter-any-correspondent = With a correspondent
filter-any-type = With a document type
filter-any-path = With a storage path
filter-no-serial = No serial number
filter-any-serial = With a serial number
filter-custom-fields = With custom fields
filter-no-custom-fields = No custom fields
filter-inbox = In the inbox
filter-not-inbox = Not in the inbox
filter-tagged = With tags
# The menu in front of the search field.
search-what = Search in
search-what-is = Search in: { $mode }
search-title = Title
search-text = Title and content
search-serial = Serial number
search-type = File type
search-query = Full text
search-duplicates = Duplicates
search-hint = Type to search
search-query-hint = Type a query, then press Enter
search-short = From three letters on. Enter searches at once.
serial-test = Serial number
serial-test-is = Serial number: { $test }
serial-is = is
serial-empty = is missing
serial-any = is present
serial-above = is greater than
serial-below = is less than
duplicates-with = Has duplicates
duplicates-without = Has no duplicates
# $title is the title of a document.
similar-to = Similar to { $title }
find-similar = Find similar documents
find-similar-to = Find documents similar to { $title }

## Many documents at once

# The bar for the selected documents. It stands in the place of the filters.
bulk-actions = Change the selected documents
# The window of a menu. $name is for example "Tags".
bulk-menu = Change for the selected documents: { $name }
# For screen readers, at an entry of such a menu. The number of these documents follows.
entry-in-some = only some of the selected documents have it
# Three short marks at an entry of a menu. They say what will happen, and nothing has happened yet.
bulk-note-add = add
bulk-note-remove = remove
bulk-note-value = new value
# Starts the change that the user has chosen in the menu.
bulk-apply = Apply
# Takes the choice in the menu back.
bulk-reset = Reset
bulk-question =
    { $count ->
        [one] Change { $count } document?
       *[other] Change { $count } documents?
    }
bulk-confirm = Change
# $names has the names of all tags, also of the ones above.
bulk-tags-added =
    { $count ->
        [one] This tag is added: { $names }
       *[other] These tags are added: { $names }
    }
bulk-tags-removed =
    { $count ->
        [one] This tag is removed: { $names }
       *[other] These tags are removed: { $names }
    }
# None of the documents has these tags at the moment, but somebody else can add one in the meantime.
# Nobody may read this as if a document were deleted.
bulk-tags-below =
    { $count ->
        [one] This tag lies below and is removed too, from each document that has it: { $names }
       *[other] These tags lie below and are removed too, from each document that has one of them: { $names }
    }
# Nobody knows whether there are any, so this only says what would happen.
bulk-tags-blocked = A document would lose a tag that is missing from this list. Keep the parent tag or ask an administrator to review the selection.
bulk-tags-below-private = If a document would lose a tag you cannot see, the change stops for all documents.
# Opens the complete sentences below the short ones.
bulk-all-names = All names
bulk-fields-removed =
    { $count ->
        [one] This custom field is removed with its values: { $names }
       *[other] These custom fields are removed with their values: { $names }
    }
# $field is for example "Correspondent".
bulk-value-new = New value for { $field }: { $name }
bulk-value-none = { $field }: the present value is removed.
bulk-values-help = All selected documents get these values, in place of the ones that they have. A field that you leave empty has no value then.
bulk-values-incomplete = Nothing was sent. One of the values is not complete.
# Somebody has added or removed documents while the dialog was open.
bulk-other-number = Nothing has changed yet. In the meantime, the selection has got another number of documents: { $count }. Check it, and confirm once more.
# Somebody has moved, added or deleted a tag while the dialog was open. The dialog names what changes now.
bulk-other-tags = Nothing has changed yet. In the meantime, somebody has moved, added or deleted a tag, so other tags change now. Check the names, and confirm once more.
# The same, after an attempt without an answer.
bulk-other-tags-repeated = Somebody has moved, added or deleted a tag, so other tags change now. The server did not answer before, so it may have made the change already. Look at the list before you confirm once more.
bulk-tags-unknown = Nothing has changed yet, because the tags did not load. Without them, Depaper cannot say which ones change. Confirm once more to try again.
bulk-list-unknown = Nothing has changed yet, because the server did not say in time which documents are in the list.
bulk-list-changing = Nothing has changed yet, because the list changes while Depaper reads it. Try again in a moment.
# When the question opens. The names of the documents can follow.
bulk-list-changed = The list has changed since you saw it. The question is about the documents that are in it now.
# The selection has another number of documents, after an attempt without an answer.
bulk-other-number-repeated = The selection now has another number of documents: { $count }. The server did not answer before, so it may have made the change already. Look at the list before you confirm once more.
# The names of the documents follow.
bulk-other-documents = Nothing has changed yet. In the meantime, other documents are in the list. Check them, and confirm once more.
bulk-other-documents-repeated = Other documents are in the list now. The server did not answer before, so it may have made the change already. Look at the list before you confirm once more.
bulk-came = New in the list: { $names }.
bulk-left = No longer in the list: { $names }.
# While the page asks which documents the question is about
bulk-listing = Depaper is looking which documents are in the list.
# The details of a notice, after "Nothing was changed". The user has closed the dialog before the answer came.
bulk-closed-number = In the meantime, the selection has got another number of documents: { $count }.
bulk-closed-documents = In the meantime, other documents are in the list.
bulk-closed-tags = In the meantime, somebody has moved, added or deleted a tag, so other tags would change now.
bulk-closed-unknown = The tags did not load, so Depaper cannot say which ones would change.
bulk-closed-list = The server did not say in time which documents are in the list.
bulk-closed-changing = The list changes while Depaper reads it.
# After one of the two sentences above. $names has titles of documents. The page cannot tell which of the two it is.
bulk-gone = Deleted or hidden from you: { $names }.
bulk-no-right = You may not change all of the selected documents.
bulk-old-day = A new day has begun on the server, so the whole list is another one now. Load the list again first.
bulk-not-owner = One of the selected documents belongs to somebody else. Only the owner can change its access.
# In a menu that cannot say what a change would do. The reason stands above it.
bulk-uncounted = Nothing can be applied before Depaper knows what the selected documents have. Your choice stays.
# In a menu, after the user has applied the choice.
bulk-counting = Depaper is still looking at what the selected documents have. It goes on after that.
# Somebody else has made the same change in the meantime.
bulk-nothing = There is nothing to change. The selected documents already are as you want them.
# The user has closed a menu that did not get what it needs.
bulk-not-applied = Nothing was changed. Depaper could not find out what the selected documents have.
# Popups about the work of the server.
bulk-waiting =
    { $count ->
        [one] The server still has to change { $count } document. You can go on working.
       *[other] The server still has to change { $count } documents. You can go on working.
    }
bulk-done =
    { $count ->
        [one] The change of { $count } document is done.
       *[other] The change of { $count } documents is done.
    }
bulk-failed =
    { $count ->
        [one] The change of { $count } document has failed. Nothing was changed.
       *[other] The change of { $count } documents has failed. Nothing was changed.
    }
bulk-unanswered =
    { $count ->
        [one] The server did not answer. Look at the list to see whether it has changed the { $count } document.
       *[other] The server did not answer. Look at the list to see whether it has changed the { $count } documents.
    }
# Without the live connection, and without the right to see tasks.
bulk-unknown =
    { $count ->
        [one] The server has the change of { $count } document. The list shows the new values when it is done.
       *[other] The server has the change of { $count } documents. The list shows the new values when it is done.
    }
# The button of the menu with the next actions.
bulk-more = Actions
download-selected = Download …
send-by-mail = Send by e-mail …
turn = Turn the pages …
join = Join …
read-again = Read again …
zones-run = Read form fields …
zones-question =
    { $count ->
        [one] Read form fields on { $count } document?
       *[other] Read form fields on { $count } documents?
    }
zones-template = Template
zones-match = All matching templates
zones-version = File version
zones-original = Original file
zones-version-name = Version { $number }
pdf-continues = Closing this window will not stop the request.
pdf-native = In Settings, turn off “{ $setting }”. Enter the password in the document preview, then choose Remove PDF password.
pdf-too-long = The editor can open PDFs with 1 to 100,000 pages.
document-actions = Document actions
pdf-edit = Edit PDF pages
pdf-unlock = Remove PDF password
pdf-enter = Enter the password in the preview first. Then remove the password to edit the pages.
pdf-unreadable = Depaper could not read this PDF. Close the editor and try again.
pdf-original = The editor uses the original PDF of the selected version.
pdf-page = Page { $number }
pdf-part = Part { $number }
pdf-order = Pages in the new order
pdf-count = Pages left: { $pages } · Parts: { $parts }
pdf-all = Select all pages
pdf-none = Clear selection
pdf-left = Turn page { $number } left
pdf-right = Turn page { $number } right
pdf-remove = Remove page { $number }
pdf-many-left = Turn selected pages left
pdf-many-right = Turn selected pages right
pdf-many-remove = Remove selected pages
pdf-cut = Split after page { $number }
pdf-uncut = Undo split after page { $number }
pdf-reset = Reset pages
pdf-empty = Keep at least one page to continue.
pdf-next = Next
pdf-back = Back
pdf-confirm = Confirm
pdf-review = Review PDF changes
pdf-result = Save as
pdf-create = New documents
pdf-version = New version
pdf-split-help = A split creates one document for each part. Undo all splits to make a new version.
pdf-copy = Copy fields and access rights
pdf-trash = Move the original document and all its versions to the trash after import
pdf-leave = Keep the original document and its versions.
pdf-keep = The current file stays available as an earlier version.
pdf-unlock-help = Confirming sends the password to Depaper for this operation. The server does not store it. Anyone with access to the new file can read it without a password. The original stays protected.
pdf-shared = Anyone with access to this document can read the new version. Links to the latest file will also show it.
pdf-unsaved = Save or discard your changes before working on the PDF.
pdf-changed = The file or its document has changed. Close the editor and check the document before trying again.
pdf-discard = Discard your PDF changes?
pdf-continue = Keep editing
pdf-close = Discard changes
pdf-waiting = The server is preparing the PDF. You can go on working.
pdf-done = The PDF is ready for import. Follow the new files in Uploads.
pdf-ended = The server finished the PDF task. Check the result in Uploads.
pdf-failed = The PDF operation failed.
pdf-unanswered = No reply. Check the tasks and uploads before trying again.
pdf-unknown = Depaper could not check the PDF task. Check the document and uploads.

file-versions = File versions
combine-attach = Add another document
combine-versions = Combine as versions
combine-confirm = Combine
combine-filter = To combine versions, select the documents one by one.
combine-few = Select at least two documents to combine as versions.
combine-search = Find a document by title
combine-root = Keep the fields of
combine-order = Order of the added files
combine-order-help = The files of this document stay first. Add the others from oldest to newest. The last file becomes the current version.
combine-fields = “{ $title }” keeps its fields and permissions. If it has no archive serial number, it takes the first one from the others.
combine-access = The other documents leave the list. Their files become versions. Anyone who can read this document can read the added files and notes. Public links keep their files.
combine-final = The other titles, tags and incoming links are lost. You cannot undo this change.
combine-owner = You must own each document or it must have no owner. You also need the rights to change and delete documents.
combine-several = A document with several versions can only be the one you keep.
combine-unsaved = Save or discard the changes in the open documents first.
combine-uploading = Wait for the upload to finish.
combine-gone = A document is no longer available. Check the selection.
combine-waiting = The server is combining the documents as versions.
combine-failed = The server could not combine the documents as versions.
combine-unanswered = The server did not answer. Check the file versions before you try again.
combine-unknown = The server took the request. Check the file versions later.
combine-done = { $count } documents were combined as versions.
combine-open = Open the remaining document
file-upload = Upload a version
file-choose = Choose a file
file-upload-help = The new file will become the latest version of this document. The other files will stay.
file-upload-name = Version name (optional)
file-viewing = You are viewing an earlier file. Choose the newest file in File versions to return to it.
file-rename = Rename version
file-version-name = Version name
file-name-help = Leave this empty to remove the name.
file-delete = Delete version
file-delete-ask = Move { $name } to the trash? The document and its other versions will stay.
file-discard-question = Discard text changes?
file-discard = Discard text changes
file-discard-help = Changing files will discard your unsaved text corrections. Changes to the document fields will stay.
zones-replace = The server reads the latest file. Recognized values replace existing entries on the document.
zones-replace-one = Values from this file replace existing entries on the main document.
zones-force = This template will run even if its rule does not match.
zones-disabled = This template is disabled. It will run once, even if its rule does not match.
zones-changed = The template is no longer available as shown. Close this dialog and check again.
zones-unsaved = Use the saved document?
zones-draft = You have unsaved changes. The server will use the saved document. Your edits will stay open for review.
zones-continue = Continue
zones-confirm = Read fields
zones-skipped = No template matched this document.
zones-waiting = The server is reading form fields.
zones-done = The server finished reading form fields.
zones-failed = The server could not finish reading form fields. Check which documents changed before trying again.
zones-unanswered = The server did not answer. Check whether the task started before trying again.
zones-unknown = The server received the request. Check the document fields later.

run-workflow = Run a workflow …
run-not-owner = Only the owner can run a workflow on a document that belongs to someone.
run-question =
    { $count ->
        [one] Run a workflow on { $count } document?
       *[other] Run a workflow on { $count } documents?
    }
run-choice = Workflow
run-ignore = Ignore the filters
run-ignore-help = Run the workflow even on documents that do not match its filters.
run-latest = The server checks the current workflow for each document. Changes to this workflow can affect documents still waiting.
run-trash = This workflow moves matching documents to the trash.
run-trash-all = This workflow moves every selected document to the trash.
run-changed = The workflow has changed. Close this dialog and review it before trying again.
run-confirm = Run workflow
run-waiting = The server is running the workflow.
run-done = The workflow task finished.
run-failed = The workflow could not finish. Check which documents changed before trying again.
run-failed-for = The workflow failed for: { $names }
run-uncertain-for = Check these documents before trying again. The server could not confirm the changes to: { $names }
zones-failed-for = Could not read the form fields: { $names }
run-unanswered = The server did not answer. Check whether the workflow ran before trying again.
run-unknown = The server received the request. Check the documents later to see the result.
delete-selected = Delete …

## Documents in an e-mail

# The name of the list with the titles, for a screen reader.
chosen-titles =
    { $count ->
        [one] The document
       *[other] The documents
    }
# After the first titles.
chosen-more =
    { $count ->
        [one] and { $count } more
       *[other] and { $count } more
    }

mail-question =
    { $count ->
        [one] Send { $count } document by e-mail
       *[other] Send { $count } documents by e-mail
    }
# $count is the largest number.
mail-too-many = One e-mail can have { $count } documents at most. Select fewer.
mail-sender = The e-mail comes from the address of this installation, and not from you. Answers go there too.
mail-addresses = To
mail-addresses-hint = Several addresses have commas between them. Everybody sees all addresses.
mail-message = Message
mail-archive =
    { $count ->
        [one] Send the archive version
       *[other] Send the archive versions
    }
mail-archive-hint =
    { $count ->
        [one] Without this, the original file leaves.
       *[other] Without this, the original files leave.
    }
mail-no-archive =
    { $count ->
        [one] The document has no archive version, so the original file leaves.
       *[other] Not every document has an archive version, so the original files leave.
    }
mail-size = Most mail servers do not take large e-mails, many of them no more than 25 MB.
mail-confirm = Send
# On the button while the e-mail leaves.
mail-sending = Sending …
mail-wait = The e-mail is on its way to the mail server. With large files, this can take some minutes. You can close this and go on working.
mail-done =
    { $count ->
        [one] The e-mail with { $count } document is sent.
       *[other] The e-mail with { $count } documents is sent.
    }
# The dialog is closed, and the details have the reason.
mail-failed =
    { $count ->
        [one] The e-mail with { $count } document was not sent.
       *[other] The e-mail with { $count } documents was not sent.
    }
# Nobody knows whether the e-mail has left.
mail-open = The server did not confirm delivery. Sending again may send a second copy. If you have access to the document history, check it first.
mail-missing-files = Some documents are missing from the selection. Check the list before sending.
# The server lets one user write to only so many recipients in an hour.
mail-too-often =
    { $minutes ->
        [one] You have written to many recipients in the last hour. You can send this e-mail in { $minutes } minute.
       *[other] You have written to many recipients in the last hour. You can send this e-mail in { $minutes } minutes.
    }

## Turning, joining and other work on the selected documents

# $names has the titles of the first documents.
names-and-more = { $names } and { $count } more
zip-question =
    { $count ->
        [one] Download { $count } document?
       *[other] Download { $count } documents?
    }
# missing-files.txt is the name of a file, and stays as it is.
zip-help = The files come as one ZIP file. If the server cannot read one of them, missing-files.txt in it says which one.
# The label of a list with the next three entries.
zip-files = Files
zip-archive = Archive versions
zip-originals = Originals
zip-both = Archive versions and originals
zip-archive-help = Of a document without an archive version, the original comes.
zip-folders = Use the folders and names of the archive
zip-folders-help = Without this, the name of each file has the date, the correspondent and the title.
zip-confirm = Download
# In a popup, after the button. Nobody knows here when the file is complete.
zip-started =
    { $count ->
        [one] Your browser gets { $count } document as a ZIP file, and shows how far it is.
       *[other] Your browser gets { $count } documents as one ZIP file, and shows how far it is.
    }
zip-failed = The download did not begin.
turn-not-owner = One of the selected documents belongs to somebody else. Only the owner can turn its pages.
# $count is the largest number.
turn-too-many = Depaper can turn { $count } documents at once, and not more. Select fewer.
turn-question =
    { $count ->
        [one] Turn the pages of { $count } document?
       *[other] Turn the pages of { $count } documents?
    }
turn-confirm = Turn
turn-left = Turn left
turn-right = Turn right
turn-none = Not turned yet
turn-by-90 = Turned right by 90 degrees
turn-by-180 = Turned by 180 degrees
turn-by-270 = Turned left by 90 degrees
turn-help = Only PDF files can be turned. Each document gets a new version of its file. The old version stays.
join-may-not-add = You need the right to add documents to join some.
join-whole-list = To join documents, select them one by one. For the whole list, the order of the pages is not known.
join-too-few = Select at least two documents to join them.
join-question =
    { $count ->
        [one] Join { $count } document?
       *[other] Join { $count } documents?
    }
join-confirm = Join
join-help = The archive gets a new document with the pages of these documents, in this order.
join-order = Order of the pages
# In a list that the user puts into an order. $title is the title of a document or the name of a view.
order-drag = Move { $title }
order-up = Move { $title } up
order-down = Move { $title } down
# For screen readers, after an entry has moved.
order-moved = { $title } is number { $position } of { $count } now.
join-left-out = Not a PDF file. It is left out.
join-with-archive = Takes part with its archive version.
join-too-few-files = Fewer than two of these documents can take part.
join-gone =
    { $count ->
        [one] { $count } selected document is not in the archive any more.
       *[other] { $count } selected documents are not in the archive any more.
    }
join-like = Take the fields from
join-like-none = No document
join-like-one = { $position }. { $title }
join-like-help = Without a document, the new one is treated like a new file.
join-archive = Use the archive version of files that are not PDF
join-archive-help = Without it, such files are left out.
join-remove = Move the old documents to the trash
join-remove-help = This happens after the new document is in the archive. What is left out stays.
# Below the last entry, if it and the use of archive versions are both switched on. The originals are for example scans.
join-scans =
    { $count ->
        [one] The new document gets only the archive version of { $count } file. Its original goes to the trash.
       *[other] The new document gets only the archive versions of { $count } files. Their originals go to the trash.
    }
join-may-not-delete = You do not have the right to delete documents, so the old ones stay.
join-not-owner = One of the documents belongs to somebody else, so the old ones stay.
# Popups about the work of the server.
turn-waiting =
    { $count ->
        [one] The server is turning the pages of { $count } document. You can go on working.
       *[other] The server is turning the pages of { $count } documents. You can go on working.
    }
join-waiting =
    { $count ->
        [one] The server is joining { $count } document. You can go on working.
       *[other] The server is joining { $count } documents. You can go on working.
    }
# The import of the new files comes after this. The list of the uploads shows it.
turn-done =
    { $count ->
        [one] The pages of { $count } document are turned. The archive is adding the new file.
       *[other] The pages of { $count } documents are turned. The archive is adding the new files.
    }
join-done =
    { $count ->
        [one] The new file has the pages of { $count } document. The archive is adding it.
       *[other] The new file has the pages of { $count } documents. The archive is adding it.
    }
pages-nothing = There is no new file, because none of the documents could take part.
# The server has finished, but Depaper does not know whether it has left documents out.
turn-ended = The server has finished turning. Look at the documents, because some of them may have been left out.
join-ended = The server has finished joining. Look at the new document before you delete the old ones, because some of them may have been left out.
# The other documents are turned. $names has the titles, and the details have the reasons.
turn-partly = Not all documents were turned. Depaper could not turn: { $names }
turn-failed =
    { $count ->
        [one] Turning the pages of { $count } document has failed.
       *[other] Turning the pages of { $count } documents has failed.
    }
join-failed =
    { $count ->
        [one] Joining { $count } document has failed. The old ones stay.
       *[other] Joining { $count } documents has failed. The old ones stay.
    }
turn-unanswered =
    { $count ->
        [one] The server did not answer. Look at the { $count } document to see whether its pages are turned.
       *[other] The server did not answer. Look at the { $count } documents to see whether their pages are turned.
    }
join-unanswered = The server did not answer. Look at the list to see whether there is a new document.
# Without the live connection, and without the right to see tasks.
turn-unknown =
    { $count ->
        [one] The server is turning the pages of { $count } document. The document shows it when it is done.
       *[other] The server is turning the pages of { $count } documents. The documents show it when it is done.
    }
join-unknown = The server is joining the documents. The new one is in the list when it is done.
# Why documents were left out. $names has the titles.
pages-not-a-pdf = Left out, not a PDF file: { $names }
pages-needs-password = Left out, protected with a password: { $names }
pages-file-missing = Left out, the file is missing on the server: { $names }
pages-damaged = Left out, the file is damaged: { $names }
pages-wrong-password = Left out, the password is wrong: { $names }
pages-no-password = Left out, the file has no password: { $names }
pages-no-such-page = Left out, the requested page is missing: { $names }
pages-no-pages-left = Left out, the file would have no pages left: { $names }
pages-unknown-reason = The server left out these documents: { $names }
pages-unsure = More documents may have been left out.
pages-without-bookmarks = The new file does not have the bookmarks of: { $names }
# A button with only a sign
selection-clear = Remove the selection

## Document page

section-details = Details
section-content = Content
section-metadata = File data
section-preview = Preview
section-notes = Notes
section-history = History
section-duplicates = Duplicates

# The name of the section with the number of notes in it.
notes-tab = Notes ({ $count })
# Below the names of the sections, at the notes of the document.
notes-none = Nobody has written a note about this document yet.
note-new = New note
# Two buttons above the field for a new note. The other one is "Preview".
note-write = Write
note-hint = Markdown works here, for example **bold**, lists and links.
note-preview-empty = There is no text yet.
note-add = Add note
# After an error of the server.
note-kept = Your note is not added. The text is still in the field.
# In the place of the button "Add note", if the user loses the right while they write.
note-not-allowed = You cannot add notes to this document anymore. Your text stays here until you leave the page, so you can copy it.
note-unanswered = The server did not answer, so nobody knows yet whether it has your note. The text is still here. Look at the list below before you add it again.
# A button beside the message above. It loads the notes again.
note-look = Load the notes again
note-more = Show the whole note
note-less = Show less
note-delete = Delete note
note-delete-one = Delete note: { $text }
note-delete-title = Delete this note?
note-delete-reason = The note of { $name } goes away for everybody, and nobody can bring it back.
note-delete-reason-unknown = This note goes away for everybody, and nobody can bring it back.
# In the place of a name, at a note and in the history.
person-unknown = Private or deleted user
# For a screen reader, at an entry of a list with check boxes.
markdown-done = Done
markdown-open = Open

# In the history of a document. The first two say what kind of change it was.
history-created = Document created
history-changed = Change
history-empty = No change is recorded.
# In the place of a person.
history-by-nobody = Automatic, or by a deleted user
# In the place of a value.
history-nothing = No value
history-before = Before: { $value }
history-tags-added = Tags added
history-tags-removed = Tags removed
# Comes after the names of the other tags.
history-hidden-tags =
    { $count ->
        [one] { $count } private or deleted tag
       *[other] { $count } private or deleted tags
    }
history-private-field = A private custom field
history-note-added = Note added
history-note-deleted = Note deleted
# The value is the list of the addresses.
history-mail = Sent by e-mail to
history-share-link-added = Share link created
history-share-link-deleted = Share link deleted
history-version-added = Version added
history-version-deleted = Version deleted
history-version-label = Name of a version
history-merged =
    { $count ->
        [one] { $count } document became a version of this one
       *[other] { $count } documents became versions of this one
    }
history-deleted-at = Put into the trash
history-restored-at = Came back from the trash
history-more = Show older entries ({ $count } more)

# In the section "File data".
file-original = Original
file-archive = Archive version
file-original-name = Name at the upload
file-place = File in the archive
file-archive-place = File of the archive version
file-type = File type
file-size-name = Size
file-missing = The file is not at its place
file-checksum = SHA-256
file-archive-checksum = SHA-256 of the archive version
# Can be opened. Behind it are the author, the program and so on, as they are in the file.
file-original-properties = Properties inside the original
file-archive-properties = Properties inside the archive version
barcodes = Barcodes
barcode-page = Page
barcode-type = Type
barcode-content = Content
# $name is for example "SHA-256".
copy-value = Copy: { $name }
value-copied = In the clipboard: { $name }
value-not-copied = The browser did not copy this: { $name }

duplicates-help = These documents have the same file.
duplicate-in-trash = In the trash
document-sections = Sections of the document
field-title = Title
field-serial = Archive serial number
field-serial-hint = The number on the label of the paper original.
next-serial = Fill in the next free number
field-created = Date
field-correspondent = Correspondent
field-type = Document type
field-path = Storage path
field-tags = Tags
no-tags = No tags
default-path = Without one, the default path of the server applies.
# Under a field whose value belongs to somebody else.
private-value = The present value is private. It stays until you choose another one.
no-value = no value
no-content = This document has no text.
# On a sign beside a field. $name is for example a correspondent.
filter-by-new-tab = Documents with { $name }, in a new tab
filter-by-tags-new-tab = Documents with these tags, in a new tab
new-correspondent = New correspondent
new-type = New document type
new-path = New storage path
new-tag = New tag
# In the dialogs for a new tag, correspondent or document type. The user has chosen this on the page for the settings.
new-without-owner = By your settings, it gets no owner. Everybody with the right for this kind of object can see and change it.
new-for-other-owner = { $reader ->
    [administrator] By your settings, it belongs to somebody else.
   *[user] By your settings, it belongs to somebody else. You may not be able to see it.
}
# At a field, when the user has typed a name that does not exist.
name-missing = This name is not in the list.
name-several = More than one entry has this name. Choose one from the list.
# $name is what the user has typed. The dialog for a new entry opens with it.
create-name = Create “{ $name }”
# $form is the next text, for example DD.MM.YYYY.
date-incomplete = This is no complete date. Type it as { $form }.
# How a date is typed, in an empty field. Use the letters that stand for day, month and year in your
# language. $sign stands between them. $order says which one comes first.
date-form =
    { $order ->
        [mdy] MM{ $sign }DD{ $sign }YYYY
        [dmy] DD{ $sign }MM{ $sign }YYYY
       *[ymd] YYYY{ $sign }MM{ $sign }DD
    }
# $day is a number, for example 31 in April.
date-no-day = This month has no day { $day }.
# $first and $last are years. Somebody has typed another one, or a year of a calendar with other years.
date-year = Type a year from { $first } to { $last }.
name = Name
create = Create
cancel = Cancel
no-match = Nothing matches.
show-choices = Show choices
# $field is the name of a date field.
show-calendar = Show calendar: { $field }
previous-month = Previous month
next-month = Next month
# Screen readers read the name of the tag after this text, for example "Remove Inbox".
remove = Remove
save = Save
saving = Saving
saved = Saved.
# The first one opens the next document of the list. The last document has the second one.
save-next = Save and open next
save-close = Save and go to list
# The same two buttons on a phone, right after "Save". Use the last words of the long texts, because a screen reader
# reads those, and people who control the page with their voice say what they see.
save-next-short = and open next
save-close-short = and go to list
discard = Discard changes
# $title is the title of a document.
inbox-skipped = Skipped automatic inbox tag removal because the list of tags was incomplete. Your other changes were saved.
saved-title = Saved: { $title }
saved-no-access = Saved. You cannot see this document anymore.
entries-kept = Nothing was saved. Your entries are still here.
# The save removes a tag, and the document has another one whose name or place did not load.
save-tags-unknown = Nothing was saved, because the names of the tags did not load. One of them could go away with a tag that this save removes. Your entries are still here.
# Before a save, if the settings take inbox tags away with each save. $parents are the inbox tags.
save-with-inbox =
    { $count ->
        [one] Your settings take inbox tags away with each save. This tag lies below { $parents } and is removed too: { $tags }
       *[other] Your settings take inbox tags away with each save. These tags lie below { $parents } and are removed too: { $tags }
    }
# After a try to save. The names stand below it.
save-more-tags = Nothing was saved. This save would also remove a tag below an inbox tag that this page had not named before. Look at the names below, and save once more.
# After a save. The connection broke before the answer came.
save-unanswered = The server did not answer, so nobody knows yet whether it has your changes. Your entries are still here.
# Above the form. $fields are the names of custom fields.
fields-deleted =
    { $count ->
        [one] The custom field { $fields } was deleted. Your entry in it cannot be saved. Everything else can.
       *[other] These custom fields were deleted: { $fields }. Your entries in them cannot be saved. Everything else can.
    }
# At a custom field that somebody has deleted.
field-deleted = This custom field was deleted. You can still copy your entry.
# $fields has the names of the fields that have the reason below them.
reasons-at-fields = Nothing was saved. The reason is at the field: { $fields }
# Somebody else has saved the same document. $fields has the names of the fields.
conflict = Somebody else has changed the same field: { $fields }
# After a try to save.
conflict-stops = Nothing was saved. Decide first what to keep: { $fields }
# After a try to save, when a date has no year or a name does not exist.
open-stops = Nothing was saved. Complete these fields first: { $fields }
# Leads from the message to the field.
show-field = Show the field
# At the field. $value is what somebody else has saved.
conflict-value = Somebody else has saved: { $value }
conflict-take = Use this
conflict-keep = Keep my entry
# In the place of the value, when somebody else has taken the custom field away.
conflict-gone = Somebody else has removed this field from the document.
# The user has removed tags, and now others lie below them. These are new on the document, or somebody has moved them.
tags-new-below =
    { $count ->
        [one] New in the meantime: { $tags } belongs to { $parents }, which you have removed.
       *[other] New in the meantime: { $tags } belong to { $parents }, which you have removed.
    }
# At the tags, when the user has removed private tags and one of them lies above other tags.
tags-left-below =
    { $count ->
        [one] { $tags } belongs to { $parents }, which you have removed.
       *[other] { $tags } belong to { $parents }, which you have removed.
    }
tags-keep-all = Keep all of them
tags-remove-all = Remove all of them
# After a save, the document has other tags than the user wanted. $tags has their names, and $others has the names
# of the tags that are the reason.
tags-added = Added by the server: { $tags }
tags-added-with = Added together with { $others }: { $tags }
tags-removed = Removed by the server: { $tags }
tags-removed-with = Removed together with { $others }: { $tags }
tags-removed-inbox = Removed, because your settings take inbox tags away with each save: { $tags }
tags-stay = Not removed by the server: { $tags }
tags-stay-for = Still here because of { $others }: { $tags }
tags-stay-hidden =
    { $count ->
        [one] { $tags } stays, because a tag that you cannot see belongs to it.
       *[other] These tags stay, because a tag that you cannot see belongs to them: { $tags }
    }
document-gone = This document was deleted, or you may not see it anymore. Your entries are still on this page.
document-file-gone = This file version is no longer available. You can still copy your changes.
document-unbound = This draft does not say which file you edited. Copy your changes before closing the document.
document-editing-earlier = A newer file is available. Your text changes apply to the earlier file shown here.
document-missing = This document was deleted, or you may not see it anymore.
read-only = You can read this document, but not change it.
close-document = Back to the list
previous-document = Previous document
next-document = Next document
# $position is the place of the document in the list, $count the length of the list.
document-of = { $position } of { $count }
download = Download
# The searchable PDF file that Depaper has made.
download-archive = Archive file (PDF)
download-original = Original file
# A file name made from the template of the storage path.
download-named = With the file name of the storage path
delete-document = Delete this document
delete-title = Delete this document?
delete-reason = { $title } goes to the trash.
# In the same question, when the page has entries that are not saved.
delete-entries = The entries on this page that are not saved get lost.
delete-confirm = Move to the trash
document-deleted = In the trash: { $title }
open-trash = Open the trash

## Suggestions for the fields of a document

# A button beside the label of the title. The server then looks for labels and dates that fit the document.
suggestions-ask = Look for suggestions
# The same button while the server is at work.
suggestions-asking = Looking for suggestions…
# The same button after an answer. The number of suggestions stands in front of it.
suggestions-again = Look again
suggestions-count =
    { $count ->
        [0] No suggestions
        [one] { $count } suggestion
       *[other] { $count } suggestions
    }
# The user has taken all of them.
suggestions-none-left = No more suggestions
suggestions-failed = The suggestions did not load.
# The name of a group of buttons, for screen readers. $field is for example "Correspondent".
suggestions-for = Suggestions for { $field }
# The name of a button for screen readers. It brings back the value that a suggestion has taken out of the field.
suggestion-back = Back to { $name }
# On a small button behind the suggestions that fit into the line. $count is the number of the others. The button
# opens a menu with all of them.
suggestions-more = { $count } more

## Deleting selected documents, and reading them again

delete-not-owner = One of the selected documents belongs to somebody else. Only the owner can delete it.
delete-may-not = You do not have the right to delete documents.
delete-question =
    { $count ->
        [one] Delete { $count } document?
       *[other] Delete { $count } documents?
    }
delete-goes-to-trash =
    { $count ->
        [one] It goes to the trash with all its versions.
       *[other] They go to the trash with all their versions.
    }
delete-days =
    { $days ->
        [one] The trash keeps a document for { $days } day, and you can bring it back until then. After that, the server deletes it for good.
       *[other] The trash keeps a document for { $days } days, and you can bring it back until then. After that, the server deletes it for good.
    }
# In its place, when an administrator has switched off the regular clean-up.
delete-no-days = A document stays in the trash until somebody deletes it for good, and you can bring it back until then.
delete-waiting =
    { $count ->
        [one] The server is moving { $count } document to the trash.
       *[other] The server is moving { $count } documents to the trash. You can go on working.
    }
delete-done =
    { $count ->
        [one] { $count } document is in the trash.
       *[other] { $count } documents are in the trash.
    }
# For a single document. $title is its title.
delete-done-one = In the trash: { $title }
# The button in this notice. It brings the documents back.
undo = Undo
# The trash does one thing at a time.
undo-waiting =
    { $count ->
        [one] The trash is still busy. After that, { $count } document comes back. If you close this tab, it stays in the trash.
       *[other] The trash is still busy. After that, { $count } documents come back. If you close this tab, they stay in the trash.
    }
undo-progress =
    { $count ->
        [one] Depaper is restoring { $count } document.
       *[other] Depaper is restoring { $count } documents. The restore continues if you close this tab.
    }
undo-some =
    { $count ->
        [one] { $count } document is back. Not in the trash any more: { $gone }.
       *[other] { $count } documents are back. Not in the trash any more: { $gone }.
    }
undo-none = None of these documents is in the trash any more.
delete-failed =
    { $count ->
        [one] Deleting { $count } document has failed. Nothing was deleted.
       *[other] Deleting { $count } documents has failed. Nothing was deleted.
    }
delete-unanswered = The server did not answer. Look at the trash to see whether the documents are there.
delete-unknown = The server is moving the documents to the trash. They leave the list when it is done.
read-question =
    { $count ->
        [one] Read { $count } document again?
       *[other] Read { $count } documents again?
    }
read-help = The server reads the stored original with the present settings, for example with another language. A new text and a new thumbnail take the place of the old ones, and a new archive version if the settings make one. The original and all fields stay.
read-corrected = A text that somebody has corrected by hand is replaced too.
# After it, when the archive keeps a history.
read-history = The history of the document keeps the old text.
read-no-stop = Nobody can stop this after it has begun. New files go first, so it can take hours for many documents.
read-confirm = Read again
read-waiting = The server is preparing to read the documents again.
# $done of the $count documents are at their end. The notice stays until the last one.
read-progress =
    { $count ->
        [one] The server is reading { $count } document again. You can go on working.
       *[other] The server is reading documents again: { $done } of { $count } are done. You can go on working, or close this page.
    }
read-done =
    { $count ->
        [one] { $count } document was read again.
       *[other] { $count } documents were read again.
    }
# $count documents of $all have failed.
read-canceled =
    { $count ->
        [one] { $count } pending reading was canceled.
       *[other] { $count } pending readings were canceled.
    }
read-partly =
    { $count ->
        [one] { $count } of { $all } documents could not be read again. It stays as it was.
       *[other] { $count } of { $all } documents could not be read again. They stay as they were.
    }
# Below the documents that have their names there
read-more-failed =
    { $count ->
        [one] { $count } more document could not be read.
       *[other] { $count } more documents could not be read.
    }
read-failed =
    { $count ->
        [one] Reading { $count } document again has not begun. Nothing was changed.
       *[other] Reading { $count } documents again has not begun. Nothing was changed.
    }
read-unanswered = The server did not answer, so it may read the documents again. Look at the text of one of them after a while.
# Without the right to see tasks, or when somebody else has started readings at the same moment.
read-unknown =
    { $count ->
        [one] The server is reading { $count } document again. It has its new text when that is done. Depaper cannot say here when that is, and whether it fails.
       *[other] The server is reading { $count } documents again. Each one has its new text when it is done. Depaper cannot say here when the last one is done, and whether one fails.
    }

## Lists and dialogs of tags, correspondents, document types and storage paths

# Below the title of a list. $kind is tags, correspondents, document_types or storage_paths.
label-count =
    { $kind ->
        [correspondents]
            { $count ->
                [one] { $count } correspondent
               *[other] { $count } correspondents
            }
        [document_types]
            { $count ->
                [one] { $count } document type
               *[other] { $count } document types
            }
        [storage_paths]
            { $count ->
                [one] { $count } storage path
               *[other] { $count } storage paths
            }
       *[tags]
            { $count ->
                [one] { $count } tag
               *[other] { $count } tags
            }
    }
labels-selected = { $selected } of { $count } selected
labels-deleting = Deleting
# The field above a list
labels-filter = Name contains
rows-on-page = Rows on a page
# The name of a group of buttons
labels-choose = Selection
# On a button. $count is the number of entries on all pages.
labels-select-all = Select all ({ $count })
labels-clear = Clear the selection
labels-share = Change access
labels-delete = Delete
# Somebody has selected entries that belong to others.
labels-locked =
    { $count ->
        [one] { $count } of the selected entries belongs to somebody else. Only the owner can delete it or change its access.
       *[other] { $count } of the selected entries belong to somebody else. Only the owner can delete them or change their access.
    }
labels-none =
    { $kind ->
        [correspondents] There are no correspondents yet.
        [document_types] There are no document types yet.
        [storage_paths] There are no storage paths yet.
       *[tags] There are no tags yet.
    }
labels-none-help = Create the first one with the button at the top.
labels-no-match = No name contains “{ $name }”.
labels-no-match-help = Change the filter, or empty it to see everything.
labels-actions = Actions
# For screen readers, at a tag of a tree. $name is the tag above it.
label-below = below { $name }
label-color = Color
# The title of a column: the date of the newest document of a correspondent
label-last = Last document
# The buttons of one row. $name is the name of the entry.
label-edit = Edit { $name }
label-delete = Delete { $name }
label-actions = Actions for { $name }
label-documents =
    { $count ->
        [one] Show { $count } document with { $name }
       *[other] Show { $count } documents with { $name }
    }
# In a menu
label-show =
    { $count ->
        [one] Show { $count } document
       *[other] Show { $count } documents
    }
edit = Edit
delete = Delete
# Why a button of a row does nothing
label-not-changeable = This entry belongs to somebody else, who has not allowed you to change it.
label-not-deletable = This entry belongs to somebody else. Only the owner can delete it.
labels-ask = Delete for good?
labels-ask-one =
    { $kind ->
        [correspondents] The correspondent “{ $name }” goes away.
        [document_types] The document type “{ $name }” goes away.
        [storage_paths] The storage path “{ $name }” goes away.
       *[tags] The tag “{ $name }” goes away.
    }
labels-ask-many =
    { $kind ->
        [correspondents]
            { $count ->
                [one] { $count } correspondent goes away.
               *[other] { $count } correspondents go away.
            }
        [document_types]
            { $count ->
                [one] { $count } document type goes away.
               *[other] { $count } document types go away.
            }
        [storage_paths]
            { $count ->
                [one] { $count } storage path goes away.
               *[other] { $count } storage paths go away.
            }
       *[tags]
            { $count ->
                [one] { $count } tag goes away.
               *[other] { $count } tags go away.
            }
    }
labels-ask-below =
    { $count ->
        [one] With it goes { $count } more tag that lies below.
       *[other] With it go { $count } more tags that lie below.
    }
labels-ask-documents = The documents stay. Nobody can take this back.
# The same for storage paths
paths-ask-documents = The documents stay, and their files move to the default place. Nobody can take this back.
# The user has pressed "Delete", and the server has found more tags than the question had.
labels-ask-again = Nothing is deleted yet. In the meantime, somebody has put other tags below.
label-deleted = Deleted: { $name }
labels-deleted =
    { $kind ->
        [correspondents]
            { $count ->
                [one] { $count } correspondent deleted
               *[other] { $count } correspondents deleted
            }
        [document_types]
            { $count ->
                [one] { $count } document type deleted
               *[other] { $count } document types deleted
            }
        [storage_paths]
            { $count ->
                [one] { $count } storage path deleted
               *[other] { $count } storage paths deleted
            }
       *[tags]
            { $count ->
                [one] { $count } tag deleted
               *[other] { $count } tags deleted
            }
    }
labels-delete-open = The server did not answer, so nobody knows yet whether the entries are deleted. The list shows what is there as soon as the server answers.
# The server says why in its own words below.
labels-delete-changed = Nothing was deleted. The entries or your rights have changed in the meantime.
labels-delete-failed = Nothing was deleted.
labels-shared =
    { $count ->
        [one] Access of { $count } entry changed.
       *[other] Access of { $count } entries changed.
    }
labels-hidden =
    { $count ->
        [one] You cannot see { $count } of them anymore.
       *[other] You cannot see { $count } of them anymore.
    }
edit-tag = Edit the tag
edit-correspondent = Edit the correspondent
edit-type = Edit the document type
edit-path = Edit the storage path
label-created = Created: { $name }
label-saved = Saved: { $name }
# The dialog is still open, because the user has typed while the server saved.
label-has-more = Saved, but without what you have entered since then. Save once more to keep it.
# These two come after the dialog is closed.
label-not-saved = Not saved: { $name }
label-save-open = The server did not answer, so nobody knows yet whether it has this entry: { $name }
label-incomplete = Nothing was saved. Something in this form is not complete, and the field says what.
label-color-missing = A tag needs a color.
# In the color of a new tag that has no name yet
label-sample = Sample
label-parent = Parent
label-parent-hint = A document with this tag gets the parent too.
label-inbox = Inbox tag
label-inbox-hint = Every new document gets this tag.
# A template has the names of the files of a storage path. $example is one, with signs that nobody translates.
template = Template
template-hint = The folders and the name for each file, for example { $example }
template-moves = After a change of the template or of the name above, the files of the documents move.
template-help = Everything that a template can use
# A field where the user picks a document
template-try = Try it with a document
template-try-hint = Shows the name that its file would get. Nothing moves.
# In the place of that name
template-wrong = This template has a mistake, or it leads out of the folder for the documents.
template-empty = The template gives no name for this document. The file would keep its default name.
label-conflict = Somebody else has changed this entry in the meantime. Nothing was saved.
label-look-again = Somebody else has changed this entry in the meantime, and nothing was saved. Read the note beside the button, and then save again.
label-conflict-value = { $field }: { $value }

## How the server finds the documents of a tag, a correspondent, a document type or a storage path

matching = Automatic assignment
# $rule is one of the next names, and $pattern is what the user has typed.
matching-short = { $rule }: { $pattern }
matching-automatic = Automatic
matching-automatic-help = Learns from the documents that have it already.
matching-any = Any word
matching-any-help = One of the words is in the document.
matching-all = All words
matching-all-help = All words are in the document, in any order.
matching-exact = Exact text
matching-exact-help = The document has this text word for word.
matching-expression = Regular expression
matching-expression-help = A part of the document matches this expression.
matching-similar = Similar text
matching-similar-help = The document has a text that is almost the same.
matching-none = None
matching-none-help = Only people assign it.
matching-pattern = Pattern
matching-ignore-case = Ignore upper and lower case

## The page of the background tasks

# Tabs with the groups. $name is one of the next four texts.
tasks-tab = { $name } ({ $count })
tasks-all = All
# Tasks that have failed, or that were canceled
tasks-attention = Needs attention
tasks-progress = In progress
tasks-completed = Completed
# The place with all entries, for a screen reader
tasks-list = List of the tasks
tasks-none = There are no tasks.
tasks-none-help = Imports, changes of many documents and regular jobs appear here.
tasks-no-match = No task matches these filters.
tasks-no-match-help = Change a filter, or remove them to see everything.
# Filters above the list
tasks-filter-type = Type
tasks-every-type = All types
tasks-filter-source = Started by
tasks-every-source = Everything
tasks-search-in = Search in
tasks-in-name = Name
tasks-in-result = Result
# The number of a task, for example the answer to an upload by a script
tasks-in-number = ID of the task
tasks-search = Search
tasks-no-filters = Remove all filters
# A box. Without it, the list stays as it is.
tasks-live = Keep the list up to date
# Only tasks that have ended can be selected.
tasks-choose-shown = Select the shown ones ({ $count })
tasks-dismiss-chosen = Dismiss the selected ones ({ $count })
tasks-dismiss-all = Dismiss all ({ $count })
# A link below the first ten entries of a group
tasks-show-all =
    { $group ->
        [needs_attention] Show all { $count } that need attention
        [in_progress] Show all { $count } in progress
       *[completed] Show all { $count } completed
    }
# The question before several entries go away
tasks-ask = Dismiss these entries?
tasks-ask-confirm = Dismiss
tasks-ask-count =
    { $count ->
        [one] { $count } entry disappears from this page, for all users.
       *[other] { $count } entries disappear from this page, for all users.
    }
tasks-ask-failed =
    { $count ->
        [one] { $count } of them has failed or was canceled.
       *[other] { $count } of them have failed or were canceled.
    }
tasks-ask-help = Documents stay as they are. What still runs, or ends from now on, stays on the page.
tasks-gone =
    { $count ->
        [one] { $count } entry dismissed
       *[other] { $count } entries dismissed
    }
tasks-dismiss-failed = No entry was dismissed.
tasks-dismiss-open = The server did not answer, so nobody knows yet whether the entries are dismissed. The list shows it as soon as the server answers.

# One entry. $time tells two entries with the same name apart, for a screen reader.
task-entry = { $name }, added { $time }
# Two entries have the same name and the same time. $number is 1 for the older one.
task-entry-number = { $name }, added { $time }, number { $number }
# What the task does. $name is for a type that this version does not know.
task-type =
    { $type ->
        [consume_file] Import of a file
        [mail_fetch] Fetching mail
        [bulk_update] Change of documents
        [bulk_delete] Deletion of documents
        [bulk_restore] Restore from the trash
        [reprocess_document] Reading a document again
        [apply_ai_suggestions] Suggestions of the language model
        [build_share_link] Files for a share link
        [check_workflows] Check of the workflows
        [empty_trash] Emptying the trash
        [sanity_check] Check of the files
        [train_classifier] Learning the assignments
        [llm_index] Index of the language model
       *[other] { $name }
    }
# What has started the task. $name is for something that this version does not know, as in the next two texts.
task-source =
    { $source ->
        [web_ui] Web interface
        [api_upload] Other program
        [folder_consume] Folder for imports
        [email_consume] Mail
        [scheduled] Schedule
        [manual] By hand
        [system] Server
       *[other] { $name }
    }
# The operation on many documents. The number of documents stands below it.
task-operation =
    { $operation ->
        [set_correspondent] New correspondent
        [set_document_type] New document type
        [set_storage_path] New storage path
        [add_tag] New tag
        [remove_tag] Tag removed
        [modify_tags] Change of tags
        [modify_custom_fields] Change of custom fields
        [set_permissions] Change of the access
        [run_workflow] Workflow
        [delete] Moved to the trash
        [reprocess] Reading again
        [rotate] Pages turned
        [merge] Documents joined
        [edit_pdf] Pages changed
        [split] Document split
        [delete_pages] Pages removed
        [remove_password] Password removed
       *[other] { $name }
    }
task-status =
    { $status ->
        [pending] Waiting
        [started] Running
        [success] Completed
        [failure] Failed
        [revoked] Canceled
       *[other] { $name }
    }
# Marks beside a name
task-copy = File was there already
task-dismissed = Dismissed
# Links to documents: the new one, the one that the task is about, and the one that had the same file before
task-document = Open the document
task-subject = Show the document
task-scan-download = Download original
task-older = Open the document that was there before
task-older-trash = The document that was there before is in the trash
# Controls of an entry. $name is the name of the file or of the operation.
task-choose = Select { $name }
task-details = Details of { $name }
task-dismiss = Dismiss { $name }
task-created = Added
task-started = Begun
task-ended = Ended
task-number = ID of the task
# Headings above the data that the server has stored, for somebody who looks for a reason
task-input = Input
task-result = Result

## Log files

# How many lines the page shows, as a choice of numbers
logs-limit = Lines
# A box. Without it, the page stays as it is.
logs-live = Load new lines every five seconds
# The name of the area with the lines, for a screen reader. $name is the name of a file, such as mail.log.
logs-lines = Lines of { $name }
# A button that appears when somebody has scrolled up
logs-to-end = Go to the newest line
# Between two lines, when the page does not know what came between them, for example because the server has begun a new file
logs-gap = Some lines may be missing here.
logs-file-empty = This file is empty.
logs-none = This log has no lines yet.
logs-none-help = The server creates its file with the first message.

## Trash

# Below the heading. $days is the setting of the server.
trash-help =
    { $days ->
        [one] A deleted document stays here for { $days } day. After that, the server deletes it for good.
       *[other] A deleted document stays here for { $days } days. After that, the server deletes it for good.
    }
# In its place, when an administrator has switched off the regular clean-up.
trash-help-off = Deleted documents stay here until somebody deletes them for good. The server does not do that by itself.
trash-read-only = You do not have the right to restore or delete these documents.
trash-is-empty = The trash is empty.
trash-is-empty-help = A document that you delete comes here first, so you can bring it back.
# Button for all pages of the list.
trash-empty = Empty the trash
trash-restore-all = Restore all
# The group of buttons for the selected documents.
trash-selected = Selected documents
trash-restore-selected = Restore
trash-delete-selected = Delete for good
# The buttons of one row. $title is the title of a document.
trash-restore = Restore { $title }
trash-delete = Delete { $title } for good
# The box at the top of a table, for all rows of the page.
select-rows = Select all rows of the page
# Column titles
trash-deleted-at = Deleted
trash-left = Time left
trash-actions = Actions
trash-days =
    { $days ->
        [one] { $days } day left
       *[other] { $days } days left
    }
# In the same column, in place of the last day.
trash-last-day = Less than a day left
# In the same column, when the time is over.
trash-due = Goes with the next clean-up
# Below the title: the entry is one file version of a document, and the document itself is not in the trash.
trash-version = A version of this document
trash-version-file = A version of this document: { $file }
# The question before something goes for good
trash-ask = Delete for good?
trash-ask-one = { $title } disappears with its file and all its data.
trash-ask-version = A version of { $title } disappears with its file. The document stays.
trash-ask-many =
    { $count ->
        [one] { $count } document disappears with its file and all its data.
       *[other] { $count } documents disappear with their files and all their data.
    }
# When there are only single versions. Several of them can belong to one document.
trash-ask-only-versions =
    { $count ->
        [one] { $count } version disappears with its file. Its document stays.
       *[other] { $count } versions disappear with their files. Their documents stay.
    }
# After the sentence with the number.
trash-ask-versions =
    { $versions ->
        [one] { $versions } of them is only a version. Its document stays.
       *[other] { $versions } of them are only versions. Their documents stay.
    }
trash-ask-forever = Nobody can undo this.
trash-confirm = Delete for good
# The question before everything in the trash comes back
trash-ask-restore = Restore everything?
trash-ask-restore-all =
    { $count ->
        [one] { $count } document comes back from the trash.
       *[other] { $count } documents come back from the trash, also the ones that you deleted some time ago.
    }
# In the line below the list, while the server works
trash-restoring = Restoring
trash-deleting = { $done } of { $total } deleted for good
# The name of the bar that shows how far it is.
trash-progress = Progress of the deletion
trash-progress-help = You can open other pages meanwhile. If you close this tab, the rest stays in the trash.
# Notices about what the server has done. $title is the title of a document.
trash-restored = Restored: { $title }
trash-restored-version = Restored: a version of { $title }
trash-restored-many =
    { $count ->
        [one] { $count } document restored
       *[other] { $count } documents restored
    }
trash-restored-versions =
    { $count ->
        [one] { $count } version restored
       *[other] { $count } versions restored
    }
trash-deleted = Deleted for good: { $title }
trash-deleted-version = Deleted for good: a version of { $title }
trash-deleted-many =
    { $count ->
        [one] { $count } document deleted for good
       *[other] { $count } documents deleted for good
    }
trash-deleted-versions =
    { $count ->
        [one] { $count } version deleted for good
       *[other] { $count } versions deleted for good
    }
trash-less-deleted = { $done } of { $total } documents deleted for good. The others were not in the trash anymore.
# Somebody else has restored or deleted one of the documents, so the server did nothing.
trash-delete-changed =
    { $done ->
        [0] Nothing was deleted, because the trash has changed in the meantime. Look at the list again.
       *[other] { $done } of { $total } documents are deleted for good. The rest was not deleted, because the trash has changed in the meantime. Look at the list again.
    }
# The reason follows as a sentence of its own, for example that the disk is full.
trash-restore-failed = Nothing was restored.
trash-delete-failed =
    { $done ->
        [0] Nothing was deleted.
       *[other] { $done } of { $total } documents are deleted for good. The rest was not deleted.
    }
# The connection broke before the answer came.
trash-restore-open = The server did not answer, so nobody knows yet whether the documents are restored. Look at the list again in a moment.
trash-delete-open =
    { $done ->
        [0] The server did not answer, so nobody knows yet whether something was deleted. Look at the list again in a moment.
       *[other] { $done } of { $total } documents are deleted for good. Then the server did not answer, so nobody knows yet about the others. Look at the list again in a moment.
    }
# The server answered with an error of its own. One of the two sentences about the list follows.
trash-restore-broken = The server had an error during the restore.
trash-delete-broken =
    { $done ->
        [0] The server had an error during the deletion.
       *[other] { $done } of { $total } documents are deleted for good. Then the server had an error.
    }
trash-loaded-again = The list was loaded again. It shows what is still in the trash.
trash-not-loaded = The list could not be loaded again, so nobody knows yet what is still in the trash. Look at it in a moment.

## Fields for all kinds of values

# Button in a field that takes the value away. $field is the name of the field.
empty-field = Empty the field: { $field }
# Question before something goes away that this user cannot see.
remove-hidden-title = Remove what you cannot see?
# $entry is for example "2 private tags".
remove-hidden-reason = { $entry }: You cannot see what you remove, so you cannot add it again.
remove-hidden-confirm = Remove
# For screen readers, after the last entry of a field was removed with a key.
removed = Removed: { $names }
yes = Yes
no = No
# $example is a number with the signs of the language, for example 1,234.5.
number-unclear = This number is not clear. Type it like this: { $example }
number-whole = Type a whole number.
# $first and $last are numbers.
number-range = Type a number from { $first } to { $last }.
# $count is the most digits that a number can have.
number-digits = This number has too many digits. { $count } are possible.
money-decimals = An amount has at most two decimals.
money-currency = Type the currency with three letters, for example EUR.
# At an amount that another program or an old version has stored in another form.
money-unreadable = This stored amount has a form that Depaper does not know. It stays as it is until you change it.
# The small field in front of an amount. $field is the name of the amount.
money-currency-of = Currency: { $field }
# $field is the name of a field with an address.
open-link = Open in a new tab: { $field }
# At a field with fixed choices, when somebody has deleted the chosen one.
option-gone = The present choice does not exist anymore. It stays until you choose another one.
option-unknown = Unknown choice
no-links = No linked documents
links-type = Type at least { $count } letters of a title.
links-failed = The search has failed. Change the text to try again.
# Below the results of a search. A link appears in both documents.
links-left-out =
    { $count ->
        [one] { $count } document is not here, because you may not change it.
       *[other] { $count } documents are not here, because you may not change them.
    }
links-more = There are more documents. Type more of the title.
unavailable-documents =
    { $count ->
        [one] { $count } document that is not available
       *[other] { $count } documents that are not available
    }
linked-documents =
    { $count ->
        [one] { $count } linked document
       *[other] { $count } linked documents
    }

## Custom fields

# Button that opens a list of the custom fields that a document does not have.
add-field = Add a field
# For screen readers. $name is the name of a custom field.
field-added = Added: { $name }
remove-field = Remove the field { $name }
# In the place of a field that the user has removed, while somebody else has changed it.
field-removed = You have removed the field { $name }.
no-more-fields = There is no other field.
# To a user who may not see the names of custom fields.
custom-fields-hidden =
    { $count ->
        [one] This document has { $count } custom field that you may not see.
       *[other] This document has { $count } custom fields that you may not see.
    }
new-field = New custom field
edit-field = Change the custom field
field-kind = Type
field-kind-hint = The type cannot be changed later.
# For a field that exists.
field-kind-fixed = The type of a field stays, because the values of the documents belong to it.
field-options = Choices
# A choice without a name yet. $number is its place in the list.
choice-number = Choice { $number }
choice-add = Add a choice
# $name is the name of a choice, or "Choice 3".
choice-remove = Remove the choice { $name }
choice-empty = This choice needs a name.
choice-double = Another choice has this name too.
# In the dialog, after three tries to save. Each time, somebody else had added a choice right before.
field-outrun = Other people are changing the choices of this field at the moment. Nothing was saved. Try again in a minute.
# The question before a stored choice goes away
choice-ask = Remove this choice?
choice-ask-reason = Every document with the choice “{ $name }” loses this value when you save. The field stays on the document.
# The same with the number of documents, for a user who sees all of them. The ones in the trash do not count.
choice-ask-count =
    { $count ->
        [0] No document outside of the trash has the choice “{ $name }”.
        [one] { $count } document has the choice “{ $name }” and loses this value when you save. The field stays on it.
       *[other] { $count } documents have the choice “{ $name }” and lose this value when you save. The field stays on them.
    }
# The same for a user who cannot see each document. $count is the number of the ones that this user sees.
choice-ask-least =
    { $count ->
        [0] No document that you can see has the choice “{ $name }”. Others can have it, and they lose this value when you save.
        [one] At least { $count } document has the choice “{ $name }” and loses this value when you save. The field stays on it.
       *[other] At least { $count } documents have the choice “{ $name }” and lose this value when you save. The field stays on them.
    }
choice-ask-confirm = Remove the choice
choice-ask-keep = Keep it
# Two people have given a choice another name. $before is the old one.
choice-renamed = You have renamed the choice “{ $before }” to “{ $own }”. Somebody else now calls it “{ $other }”. Nothing was saved.
choice-renamed-take = Use the other name
choice-renamed-keep = Keep my name
# The buttons are the ones of the question above.
choice-removed-renamed = You remove the choice “{ $before }”. Somebody else now calls it “{ $other }”. Nothing was saved.
# The user has changed the name to $name, and somebody else has removed the choice.
choice-gone = Somebody else has removed the choice that you have called “{ $name }”. Its documents have lost the value.
choice-gone-take = Leave it out
choice-gone-keep = Add it as a new choice
# The page with all custom fields
fields-count =
    { $count ->
        [one] { $count } custom field
       *[other] { $count } custom fields
    }
fields-none = There are no custom fields yet.
fields-none-help = A custom field holds something that documents have no place for, such as the number of an invoice or a due date.
fields-ask =
    { $count ->
        [0] The field “{ $name }” goes away. No document that you can see has it.
        [one] The field “{ $name }” goes away, with its value in { $count } document.
       *[other] The field “{ $name }” goes away, with its values in { $count } documents.
    }
# For a user who does not see all documents.
fields-ask-hidden = Documents that you may not see lose it too.
fields-ask-views = Saved views lose its column. A saved view that filters by this field does not work any more until somebody changes the filter.
field-currency = Usual currency
field-currency-hint = Three letters, for example EUR. Empty means the currency of the language.
type-text = Text
type-long-text = Long text
type-link = Link
type-date = Date
type-yes-no = Yes or no
type-whole-number = Whole number
type-number = Number
type-money = Amount of money
type-documents = Links to documents
type-choice = Choice

## Shared access

# Button on the page of a document.
access = Owner and access
# $name is the title or the name of an object.
access-title = Owner and access: { $name }
access-title-many =
    { $count ->
        [one] Owner and access of { $count } object
       *[other] Owner and access of { $count } objects
    }
access-no-owner = Without an owner, everybody with the right for this kind of object can see and change it.
# Below the owner, when users give their own object to somebody else.
access-given-away = If you give this to somebody else, you may lose your own access.
access-view = Who may see it
access-change = Who may change it
access-change-hint = Whoever may change it may also see it.
access-users = Users
access-groups = Groups
no-users = No users
no-groups = No groups
unknown-users =
    { $count ->
        [one] { $count } unknown user
       *[other] { $count } unknown users
    }
unknown-groups =
    { $count ->
        [one] { $count } unknown group
       *[other] { $count } unknown groups
    }
# To a user who may not see the names of all accounts. $lists says which ones.
access-unseen =
    { $lists ->
        [users] You may not see the list of users. The present users keep their access.
        [groups] You may not see the list of groups. The present groups keep their access.
       *[both] You may not see the lists of users and groups. The present ones keep their access.
    }
# The same without the second sentence, because the present users and groups do not stay.
access-unseen-lists =
    { $lists ->
        [users] You may not see the list of users.
        [groups] You may not see the list of groups.
       *[both] You may not see the lists of users and groups.
    }
# A warning to the same user, when the new entries take the place of the present ones.
access-unseen-lost =
    { $lists ->
        [users] All users who have shared access to these objects now lose it. You may not see who they are.
        [groups] All groups that have shared access to these objects now lose it. You may not see which ones they are.
       *[both] All users and groups that have shared access to these objects now lose it. You may not see who they are.
    }
# A switch for several objects. The two hints say what it does in each state.
access-merge = Keep the present access and add to it
access-merge-hint = The users and groups are added, and nobody loses access. Only objects without an owner get the new one.
access-replace-hint = All objects get exactly this owner and these lists. An empty field takes the present entries away.
access-open-warning = Without an owner, these objects become visible for all users.
access-saved = Access saved: { $title }
access-incomplete = Nothing was saved. One of the names is not in its list.
# The user gives a document away while the page behind the dialog has entries. Two answers follow.
access-entries = The page has other entries that are not saved, and after this change you may not be able to save them.
access-entries-stay = The page cannot save all of them at the moment. Cancel here to read the reason there.
access-save-entries = Save the entries first
access-lose-entries = Go on and lose the entries
# $owner is a name.
access-other-owner = Nothing was saved. Somebody else has set another owner: { $owner }

## Settings page

# Name of the list of its parts, for screen readers.
settings-parts = Parts of the settings
settings-general = General
settings-documents = Documents
# The part with the owner and the access of new objects.
settings-permissions = Permissions
settings-notifications = Notifications
# $right is the name of a permission in the API and must not be translated.
settings-read-only = You can see your settings, but not change them. Ask an administrator for the permission to add UI settings ({ $right }).
# In a group of settings whose function does not exist yet. A link to the task follows.
settings-planned = Depaper does not have this function yet. Your choice is kept for it.
# To a user who has left the page before the answer of the server came.
settings-saved = Your settings are saved.
# After the language was changed and saved. A button to load the page again follows.
settings-language-saved = Messages from before stay in the former language until you load the page again.
# A question when the user opens another part of the settings with changes that are not saved.
settings-switch-title = Save your changes first?
settings-switch-reason = Your changes are not saved yet. If you save later, they stay, and one save is enough for all parts of the settings.
settings-switch-save = Save and go on
settings-switch-later = Save later

settings-appearance = Appearance
theme-system = Use the light or dark mode of your system
theme-dark = Dark mode
theme-invert = Invert the pictures in the list in dark mode
theme-invert-hint = White paper is dark then. An open document does not change.
theme-color = Color of buttons and links
theme-color-hint = Depaper makes it lighter or darker where it would be hard to read.
# $example is a color, for example #0b5468.
color-unclear = Type a color like this: { $example }
# Button with a palette of colors. $field is the name of the field.
color-pick = Pick from a palette: { $field }
color-random = Random color

settings-navigation = Navigation
# Title of a list of pages. The user can hide some of them in the navigation.
settings-entries = Visible entries
settings-entries-hint = A hidden page still opens with its address.
settings-keys = Keyboard

settings-search = Search in the bar at the top
search-by-title = Find documents only by their title
search-by-title-hint = Without this, the search also looks into their text.
search-more = List of all results
search-more-hint = The Enter key opens it with this kind of search. If there is only one result, the key opens this result.

views-warn = Ask before changes of a view get lost
views-count = Show the number of documents at each view in the navigation

settings-updates = New versions of Depaper
updates-check = Look for new versions
updates-undecided = Not decided
# The administrator has decided for everybody without an own choice. $answer is "Yes" or "No".
updates-server = Like the server: { $answer }
updates-reason = When you open Depaper, your server asks GitHub for the latest Depaper release. GitHub sees your server's IP address. The request contains no account or document data.

settings-list = List of documents
# A tag can lie below another one, for example "Kitchen" below "Flat".
tags-with-path = Show the tags above a tag too
tags-with-path-hint = For example “Flat › Kitchen” in place of “Kitchen”.

settings-document = Page of a document
# Title of a list of fields. The user can hide some of them on the page of a document.
settings-fields = Visible fields
settings-fields-hint = A hidden field keeps its value.
save-without-inbox = Take inbox tags away with each save
notes-on = Use notes
notes-on-hint = Without this, your notes are hidden. They are not deleted.

settings-preview = Preview of files
viewer-native = Show PDF files with the viewer of your browser
viewer-zoom = Zoom at the start
viewer-zoom-hint = Only in the viewer of Depaper.
viewer-thumbnail = Show a small picture until the file is loaded

settings-suggestions = Suggestions
suggestions-auto = Ask for suggestions when you open a document from the inbox
suggestions-source = Source of the suggestions
# An alternative to the preferred source, for the current document only.
suggestions-changed = Different from your preference
suggestions-new = New names
# Depaper compares a new document with those that are filed already.
suggestions-learned = Your filed documents
suggestions-ai = Language model
suggestions-both = Both

settings-bulk = Changes of many documents
bulk-ask = Ask before each change
bulk-on-close = Start a change as soon as its menu closes

settings-editor = Editor for PDF files
# What happens with a file that somebody has edited. The next two are the choices.
editor-result = Result of an edit
editor-new-document = New document
editor-new-version = New version of the same document

access-of-new = New objects that you create here get this owner and this access, for example tags and correspondents. New documents do not get them.
access-of-new-open = An object without an owner is open to everybody.

settings-imports = New files
notify-done = Tell me when a file is in the archive
notify-done-hint = It is in the list behind the bell. Nothing appears on the page.
notify-failed = Tell me when a file could not be added
notify-failed-hint = A message appears on the page at once.

## Application configuration

# Name of the list of its parts, for screen readers.
config-parts = Parts of the configuration
config-ocr = Text recognition
config-barcodes = Barcodes
# Artificial intelligence.
config-ai = AI
# $right is the name of a permission in the API and must not be translated.
config-read-only = You can see the configuration, but not change it. Ask an administrator for the permission to change the application configuration ({ $right }).
# To a user who has left the page before the answer of the server came.
config-saved = The configuration is saved.
# $fields is a list of fields. The button to save does not work until they are right.
config-incomplete = Complete these fields first, then you can save: { $fields }
# $fields is a list of fields. The reasons stand at the fields.
config-refused = Nothing was saved. The server does not take these fields: { $fields }
# A field with the name of its group, because two groups can have a field with the same name.
config-field-of = { $group }: { $field }
# $action is the name of a button, for example "Read again".
config-counts-for-new = A change here counts for new documents. To use it for documents in the archive too, mark them in the list and choose “{ $action }”.

# A choice in a list: nothing is saved on this page.
config-not-set = Not set here
# Button that takes the saved value away, so that another one counts.
config-reset = Do not set here
config-reset-one = Do not set here: { $field }
config-on = On
config-off = Off
config-none = nothing
config-no-limit = no limit

# The next ones stand below a field and say which value counts now, and why. $variable is an environment variable.
config-now-here = Now: { $value }, saved here.
config-now-outside = Now: { $value }, from { $variable }.
config-now-default = Now: { $value }, the default.
# $field is another field on this page.
config-now-options = Now: { $value }. An entry in “{ $field }” decides this, and not this field.
# The name of the variable must not be translated.
config-now-options-outside = Now: { $value }. An entry in PAPERLESS_OCR_USER_ARGS decides this, and not this field.
config-hidden-here = Hidden value saved here.
config-hidden-outside = The server uses a hidden value from { $variable }.
config-options-here = The options here count.
config-options-outside = The options in { $variable } count. This page does not show them, because they can contain a password.
config-ignored = The saved value has no effect, because Depaper does not know it.
config-wins = { $variable } is set too. The value here wins.
config-options-win = { $variable } is also set. The OCR options take precedence.
config-outside-wrong = { $variable } is set to a wrong value, which has no effect. The log of the server says what it must be.
config-set-outside = { $variable } is set on the server. A value here wins.

config-from = The number must be { $first } or more.
config-between = The number must be from { $first } to { $last }.
# $example is a text for a program.
config-json-wrong = This is not JSON. An example: { $example }
config-json-object = This must be a JSON object with curly brackets. An example: { $example }
config-json-texts = Each value must be a text in quotation marks. An example: { $example }

config-title = Title
config-title-hint = In the bar at the top, in the browser window and on the page for the sign-in.
config-title-none = Depaper
config-logo = Logo
# Description of the picture for screen readers.
config-logo-present = The present logo
config-logo-none = There is no logo.
config-logo-outside = This logo comes from { $variable }. A file from this page wins over it.
config-logo-hint = A JPEG, PNG, GIF or SVG file. It is saved at once, without the button “Save”. Everybody who can open the page for the sign-in sees it.
config-logo-choose = Choose a logo
config-logo-sending = Sending …
config-logo-remove = Remove the logo
config-logo-saved = The logo is saved.
config-logo-removed = The logo is removed.
# $reason comes from the server.
config-logo-refused = Nothing was changed. { $reason }

config-reading = Reading
config-mode = Read the text from the picture of a page
config-mode-auto = If the file has no text
config-mode-redo = Always, and keep the text that is visible
config-mode-force = Always, and make each page a picture
config-mode-off = Never
config-languages = Languages
config-languages-hint = Codes of Tesseract, for example deu+eng. The import of a scan fails if the server has no data for a language.
config-pages = Read only the first pages
config-pages-hint = The number of pages. The other pages stay without text recognition.
config-pages-all = all pages
config-pages-selection = page selection { $value }
config-archive-file = Archive file
config-archive = Make an archive file
config-archive-auto = For pictures and files without text
config-archive-always = Always
config-archive-never = Never
config-output = Format
config-output-hint = PDF/A is made for storage over many years.
config-colors = Colors
config-colors-keep = Keep the colors
config-colors-gray = Gray
config-scans = Scans
config-deskew = Straighten tilted pages
config-rotate = Turn pages that lie on the side or upside down
config-rotate-from = How sure the direction must be
config-rotate-from-hint = With a smaller number, Depaper turns more pages, and more of them wrongly.
config-clean = Remove dots and dark borders
config-clean-none = No
config-clean-reading = Only for the text recognition
config-clean-final = Also in the archive file
config-dpi = Resolution of pictures
config-dpi-hint = In dots per inch, for a picture that does not say its own.
config-pixels = Largest picture
config-pixels-hint = In pixels. Depaper refuses a file with a picture of more than twice this number.
config-more = More options
config-options = Options as JSON
config-options-hint = Use OCRmyPDF option names. Options override individual settings, except that an explicit pixel limit takes precedence over max_image_mpixels.

# A service on the internet that reads the text of scans.
config-remote = External text recognition
config-remote-note = When active, Azure receives the entire file. Depaper keeps the original and uses the returned text and PDF.
config-remote-approval = Depaper uses local OCR. To send files, a server administrator must approve this address and mode with DEPAPER_REMOTE_OCR_APPROVAL.
config-remote-incomplete = Depaper uses local OCR. Check the service, address and API key.
config-remote-key = Depaper uses local OCR. Enter a key for this service address.
config-remote-off = External recognition is off. Depaper uses local OCR.
config-service = Service
config-address = Address
config-key = API key
config-key-stored = A key is saved, and nobody can read it again. Type another one to replace it.
config-key-goes = The saved key goes away when you save.
config-key-hidden = A key needs something else than asterisks.
config-remote-mode = Send documents
config-remote-mode-hint = A workflow can request recognition when an import starts. Users can also request it when reading a document again.
config-remote-always = All supported pictures and PDFs that need an archive copy
config-remote-workflow = Only on request

config-separators = Separate documents in a stack
config-separator = Begin a new document at each separator page
config-separator-text = Text of the barcode on a separator page
config-separator-keep = Keep the separator pages
config-barcode-search = Search for barcodes
config-barcode-tiff = Also in TIFF files
config-barcode-upscale = Enlarge the page by this factor
config-barcode-dpi = Resolution of the page in dots per inch
config-barcode-pages = Look only at the first pages
config-asn-group = Archive serial number
config-asn = Take the number from a barcode
config-asn-prefix = Beginning of such a barcode
config-tag-group = Tags
config-tags = Add tags from barcodes
config-tag-mapping = Which barcode gives which tag
config-tag-mapping-hint = A JSON object with a regular expression and the name of a tag for each kind of barcode.
config-tag-split = Begin a new document at a barcode with a tag
config-barcode-contents = Contents of barcodes
config-barcode-values = Keep the contents with the document

config-llm = Language model
config-llm-note = Suggestions can send the file name, document text and excerpts with visible labels from up to five similar documents. Opening an inbox item may start a request. First review the service with depaper check --ai and approve it on the server with DEPAPER_AI_LLM_APPROVAL.
chat-title = Ask about documents
chat-one = This document
chat-all = All documents you can view
chat-notice = Each question goes to both services. The language model can also receive up to five passages, including notes, custom values and labels you can view.
chat-question = Your question
chat-independent = Ask one question at a time. Earlier messages stay in this tab only.
chat-send = Ask
chat-stop = Stop
chat-clear = Clear chat
chat-pending = Looking for an answer…
chat-long = Still waiting for the model. You can stop at any time.
chat-sources = Sources
chat-more = Show all sources
chat-less = Show fewer sources
chat-failed = The answer was interrupted. Try asking again.
chat-stopped = Stopped
chat-limit = Use up to 4,000 characters.
chat-unnamed = Document { $id }

config-ai-on = Use a language model
config-model = Model
config-context = Longest text for the model, in tokens
config-timeout = Seconds until a request ends
config-answer-language = Language of the answers
# For the search by meaning. A model turns texts into numbers for it.
config-embedding = Search by meaning
config-embedding-note = Indexing sends text, notes and custom fields from all active documents to this service. A model change can send them again. Check the address and document count with depaper check --ai and set DEPAPER_AI_EMBEDDING_APPROVAL on the server. A new address needs new approval. For local indexing use Ollama. The built-in Hugging Face model is unavailable.
config-chunk = Estimated tokens per text segment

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
# Some pages of the file are visible, others are damaged.
preview-partly = A part of this file cannot be shown.
preview-missing = The file of this document is missing on the server.
preview-none = There is no preview for this type of file.
preview-cut = This text is long. Here you see only its beginning.
preview-download = Download the file
file-protected = This file is protected with a password.
file-password-note = Viewing and printing keep the password in this page’s memory. Only confirming password removal sends it to Depaper. The server does not store it.
file-password = Password of the file
file-password-wrong = This password is wrong. Try again.
file-open = Open the file
# For screen readers, on a control that has only a sign. $title is the title of a document.
preview-open = Open the file of { $title } in a new tab
# Name of the small window beside the list.
preview-of = Preview of { $title }
print = Print
# The button in a list of documents.
print-document = Print { $title }
print-stop = Stop printing
print-prepares = The pages are being prepared for printing.
print-page = Page { $page } of { $pages }
print-failed = { $title } cannot be printed.
print-long = This text is too long to print it from here. Download the file instead.
# Somebody has replaced the file while its pages were on the way.
print-changed = { $title } was not printed, because its file has changed in the meantime. Print it again.

## Failures

try-again = Try again
failure-away = The server does not answer.
failure-signed-out = Your session has ended. Sign in again.
failure-forbidden = You do not have the right to do this.
failure-missing = This does not exist, or you may not see it.
failure-refused = The server does not accept this.
# The status 413. It can also come from a proxy.
failure-too-large = This is more than the server, or a proxy in front of it, takes in one request. Nothing was changed. An administrator can set a higher limit.
failure-list-changing = The list changes while Depaper reads it. Try again in a moment.
# The server has too much to do, or does not reach its database. In most places, its own words stand below.
failure-busy = The server cannot do this now. Try again in a moment.
failure-full = The disk of the server is full.
failure-broken = The server has a problem. Its log has the reason.
failure-here = Something went wrong on this page.

## Saved views

# The button of the menu above the list.
views = Views
# The same button, when the open view shows something else than what is saved.
views-changed = Saved views, this one is changed
open-view = Open a view
all-saved-views = All saved views
# A sign beside the name of a view that shows something else than what is saved.
view-changed = Changed
view-save = Save the view
view-save-as = Save as a new view …
view-back-to-saved = Back to the saved view
# In the place of "Remove all filters", on the page of a view.
view-filters-back = Back to the filters of the view
view-saved = The view "{ $name }" is saved.
view-not-saved = The view "{ $name }" was not saved.
view-unanswered = The server did not answer. Depaper loads the view "{ $name }" again. Look whether it is still marked as changed.
view-changed-meanwhile = The view "{ $name }" was changed meanwhile. Nothing was saved. Compare your list with the new state, and save once more if you still want to.
view-foreign = You may not change this view. Your changes are only for you, and you can save them as a new view.
# Title of a question
view-leave = Leave the changed view "{ $name }"?
view-leave-reason = The list shows something else than the saved view. You can save it, or leave without saving.
view-leave-foreign = The list shows something else than the saved view, and you may not change this view. To keep the list, stay here and save it as a new view.
view-leave-impossible = The list has a filter that no view can keep. To save the view, stay here and leave this filter out first.
# Filters from the address that no view can store. The list of them stands below.
view-cannot-keep =
    { $count ->
        [one] A view cannot keep this filter. It would show more documents without it.
       *[other] A view cannot keep these filters. It would show more documents without them.
    }
view-leave-out = Leave this filter out
view-leave-out-of = Leave this filter out: { $name }
# Rules of the view. The list of them stands below.
view-unusable =
    { $count ->
        [one] Depaper cannot use one rule of this view yet. The list can show more documents than the view means. The rule stays in the view.
       *[other] Depaper cannot use { $count } rules of this view yet. The list can show more documents than the view means. The rules stay in the view.
    }
# Rules that had no effect until now. The list of them stands below.
view-leaving =
    { $count ->
        [one] One rule of this view had no effect until now. Without the filter that you have taken away, it would begin to filter. So it goes away when you save the view.
       *[other] { $count } rules of this view had no effect until now. Without the filter that you have taken away, they would begin to filter. So they go away when you save the view.
    }
view-take-out = Take this rule out
view-take-out-of = Take this rule out: { $name }
view-rule-similar = Similar to the document with the ID { $id }
view-rule-fields = A query of custom fields
view-rule-unknown = Rule with the number { $number }
view-other-order = Depaper does not know the order of this view yet, so the newest documents come first. The order stays in the view until you choose another one.
# The user cannot see which of the two it is, and Depaper does not know it.
view-gone-tag =
    { $count ->
        [one] The filter names a tag that was deleted or that you may not see.
       *[other] The filter names { $count } tags that were deleted or that you may not see.
    }
view-gone-correspondent =
    { $count ->
        [one] The filter names a correspondent that was deleted or that you may not see.
       *[other] The filter names { $count } correspondents that were deleted or that you may not see.
    }
view-gone-type =
    { $count ->
        [one] The filter names a document type that was deleted or that you may not see.
       *[other] The filter names { $count } document types that were deleted or that you may not see.
    }
view-gone-path =
    { $count ->
        [one] The filter names a storage path that was deleted or that you may not see.
       *[other] The filter names { $count } storage paths that were deleted or that you may not see.
    }
view-remove-gone =
    { $count ->
        [one] Remove it from the filter
       *[other] Remove them from the filter
    }
# The same for a screen reader. $name is for example "Tags".
view-remove-gone-of =
    { $count ->
        [one] Remove it from the filter: { $name }
       *[other] Remove them from the filter: { $name }
    }

save-view-title = Save the list as a view
save-view-help = A view keeps the filters, the order, the form and the visible fields of this list.
view-in-sidebar = Show it in the sidebar
view-on-dashboard = Show it on the dashboard
view-shelf-not-saved = You do not have the right to save settings.
view-created = The view "{ $name }" is saved.
view-not-shown = The view "{ $name }" is saved, but Depaper could not put it into the sidebar or on the dashboard.
view-create-unanswered = The server did not answer. Look in the menu "Views" whether the new view is there before you save it once more.

picture = Picture
# $name is what the chosen picture shows, for example "Funnel". The picture stands behind it.
picture-is = Picture: { $name }
picture-archive = Box
picture-bank = Bank
picture-basket = Basket
picture-bell = Bell
picture-bookmark = Bookmark
picture-boxes = Boxes
picture-briefcase = Briefcase
picture-building = Building
picture-calculator = Calculator
picture-calendar = Calendar
picture-camera = Camera
picture-card-checklist = Card with ticks
picture-cash = Money
picture-chat-left-text = Speech bubble
picture-check-circle = Tick in a circle
picture-clipboard = Clipboard
picture-clock-history = Clock
picture-credit-card = Credit card
picture-download = Download
picture-envelope = Letter
picture-exclamation-triangle = Warning
picture-file-earmark = Empty sheet
picture-file-earmark-check = Sheet with a tick
picture-file-earmark-lock = Sheet with a lock
picture-file-earmark-medical = Sheet with a cross
picture-file-earmark-person = Sheet with a person
picture-file-earmark-spreadsheet = Sheet with a table
picture-file-text = Sheet with text
picture-files = Two sheets
picture-folder = Folder
picture-funnel = Funnel
picture-gear = Gear
picture-globe2 = Globe
picture-hash = Number sign
picture-heart = Heart
picture-house = House
picture-inbox = Inbox
picture-journals = Notebooks
picture-list-task = List
picture-newspaper = Newspaper
picture-paperclip = Paper clip
picture-people = People
picture-person = Person
picture-printer = Printer
picture-receipt = Receipt
picture-safe = Safe
picture-search = Magnifying glass
picture-send = Paper plane
picture-shop = Shop
picture-stack = Stack
picture-stars = Stars
picture-tag = Tag
picture-tags = Two tags
picture-telephone = Telephone
picture-truck = Truck
picture-upc-scan = Bar code
picture-wallet2 = Wallet

## The page with all saved views

views-none = No saved views yet.
views-none-help = Open the documents, set the filters that you need, and save the list with "Views". The view then appears here.
views-help = Here you change the name of a view, its look, and where it appears. You change its filters in the list of the view itself. Everything on this page waits until you save it.
views-order = Order in the sidebar
views-order-help = Drag a view to another place, or use the two buttons beside it. The order waits for "Save" too.
# Below the cards, when there are several pages
views-number =
    { $count ->
        [one] { $count } view
       *[other] { $count } views
    }
# Beside the buttons at the end of the page
views-changed-count =
    { $count ->
        [one] { $count } view is changed.
       *[other] { $count } views are changed.
    }
views-places-changed = The places of the views are changed.
views-not-saved = Not saved: { $names }. The reason stands at the view.
views-show-failed = Show the view
views-places-not-saved = Depaper could not save where the views appear.
# Somebody else has deleted the view while this user was changing it.
view-lost = The view "{ $name }" does not exist any more, or you may not see it now. Your changes to it are gone.
view-fixed = You may not change this view. You can still choose where it appears for you.
# After the name of a field and the value that somebody else has saved
view-conflict = Somebody else has saved this in the meantime.
view-page-size = Documents on the dashboard
view-page-size-help = Without a number, it is 10. At the moment, the dashboard only has a link to the view.
form-usual = Usual form
columns-help = A click or Enter takes a field to the other group, and you can drag it too. The order in a group has no effect.
columns-shown = Shown
columns-hidden = Hidden
columns-usual = Nothing is chosen, so the list shows its usual fields.
# For screen readers, after a field has gone to the other group
column-shown = { $name } is shown now.
column-hidden = { $name } is hidden now.
# In place of the name of a custom field
column-unknown = A field that you may not see
view-save-first = Save or discard your changes of this view first.
view-access-help = This shares only the view. Everybody still sees only their own documents and the ones that are shared with them.
view-no-access = Saved. You cannot see the view "{ $title }" any more.
# $name is the name of a view.
view-delete = Delete the view { $name }
view-delete-title = Delete this view?
view-delete-reason = The view "{ $name }" disappears from the sidebar and the dashboard. Its documents stay.
view-delete-of-all = The view belongs to nobody, so all users lose it.
# $names has users and groups.
view-delete-shared = They lose it too: { $names }.
view-delete-others =
    { $count ->
        [one] { $count } other user or group loses it too.
       *[other] { $count } other users and groups lose it too.
    }
view-delete-unknown = Depaper could not find out who else has this view. They lose it too.
view-deleted = Deleted: the view "{ $name }"

## The page with the users and the groups

# Heading of the list, above the one of the groups
users = Users
new-user = New user
edit-user = Change the user
new-group = New group
edit-group = Change the group
# Marks beside the name of a user
user-inactive = Turned off
user-superuser = Superuser
# Why somebody cannot use the buttons beside an account
superuser-fixed = Only a superuser can change or delete a superuser.
groups-none = There are no groups yet.
groups-none-help = A group gives its rights to all users in it, and you can share documents with a group.
# The questions before an account goes away. $name is its name.
user-ask = The user { $name } cannot sign in anymore, and nobody can bring the account back.
user-ask-own = This is your own account. You are signed out at once.
user-ask-objects = Nothing that belongs to this user is deleted. If there still is something, for example a document or a tag, the account stays, and Depaper says what it is. You can also turn the account off instead.
group-ask = The group { $name } goes away.
group-ask-users = Its users stay. They lose the rights that only this group gives them, and see nothing more that is shared only with this group.

# Fields of a user
user-name-hint = Letters, digits, and @ . + - _
user-email = Mail address
user-email-hint = Can be empty. With an address, the user can ask for a new password without your help.
user-password = Password
user-password-hint = Without one, nobody can sign in to this account with a password.
user-new-password = New password
user-new-password-hint = Leave it empty to keep the present one. A new one signs the user out everywhere.
# Below the fields for a password
password-rules = At least 8 characters, and not only digits. Common words and the name of the user do not work.
# A button in the field for a password. It is on while the typed text can be read.
secret-show = Show the password
secret-show-again = Show the repeated password
password-hidden-text = A password needs something else than asterisks.
own-password-note = This is your own password. After saving, you sign in again with the new one.
user-first-name = First name
user-last-name = Last name
user-active = Active
user-active-hint = An account that is not active stays with everything that belongs to it, but nobody can sign in to it.
# Beside the button "Save", when somebody takes rights away from the own account
own-rights-note = This is your own account. After saving, it has fewer rights, and only somebody else can give them back.
own-inactive-note = This is your own account. After saving, you are signed out and cannot sign in again.
user-staff = Administrator
user-staff-hint = Sees the background tasks of all users and the log files. They have the names and titles of all documents, also of those that are not shared. The rights below stay as they are.
user-superuser-hint = May do everything, and sees every document. No right is checked anymore.
# Below both, for somebody who is no superuser
user-rank-fixed = Only a superuser can change this.
# The code of an app after the password
user-factor = Second step of the sign-in
user-factor-on = This user needs a code from an app after the password.
user-factor-off = Turn the code off
user-factor-ask = Only do this if { $name } has lost the phone and the recovery codes. It happens at once, without "Save". Then the password is enough.
user-factor-gone = The code is off. { $name } now signs in with only the password.
user-factor-open = The server did not answer, so nobody knows yet whether the code is off. You can try it again.
# Below the form, when a field says what is wrong
account-refused = Nothing was saved. The field with the problem says why.

# The table of the rights
rights = Rights
rights-help = A right opens a function. Which documents somebody sees also depends on whom they belong to, and on the people who share them.
rights-superuser = A superuser has all rights. If you turn that off, the rights of the account itself count again.
rights-limited = You can only give rights that you have yourself.
# Below the table, for a user or a group with rights that another program has given
rights-unseen =
    { $count ->
        [one] { $count } more right that is not in this table stays as it is.
       *[other] { $count } more rights that are not in this table stay as they are.
    }
rights-everything = Everything
# Headings in the table. Each one also has a box that gives all rights below it.
rights-documents = Documents and labels
rights-sharing = Sharing
rights-automation = Mail and automation
rights-people = People
rights-server = Server and interface
# Headings of the columns
right-type = For
right-all = All
right-add = Add
right-change = Change
right-delete = Delete
right-view = View
# The name of one box for a screen reader, for example "Tags: View"
right-box = { $type }: { $action }
right-from-groups =
    { $count ->
        [one] From the group { $names }
       *[other] From the groups { $names }
    }
right-from-unseen-groups = From a group
# Rows that have no page with the same name
right-interface = Settings of the interface
right-interface-note = Without "View", the web interface does not open.
right-history = History
right-history-note = Who has changed a document, and how.
right-notes = Notes
right-mail-accounts = Mail accounts
right-mail-rules = Mail rules
right-users = Users
right-groups = Groups
right-share-bundles = Share links for several documents
right-processed-mail = Mails already read
right-processed-mail-note = What the mail rules have done with each mail.
right-statistics = Statistics
right-statistics-note = How many documents there are, for the dashboard.
right-monitoring = State of the server
right-monitoring-note = Also with numbers about the tasks of all users.
right-tasks-note = Imports and other work in the background.
right-configuration-warning = These settings count for the whole server.
right-workflows-warning = A workflow also changes documents of other users, and can send them away.

global-search = Search the archive
global-search-list = Show all matching documents
global-search-mail-accounts = Mail accounts
global-search-mail-rules = Mail rules
global-search-wait = Searching…
global-search-empty = No matches.
global-search-failed = Search could not finish.
global-search-count = { $count ->
    [one] One match.
   *[other] { $count } matches.
  }
global-search-edit = Edit { $name }
global-search-download = Download { $name }
global-search-rename = Change name in { $group }

## Mail accounts and mail rules

mail-accounts = Mail accounts
# Title of the dialog, and the button that opens it.
new-mail-account = New mail account
mail-connect-gmail = Connect Gmail
mail-connect-outlook = Connect Outlook
mail-connected = Mailbox connected. Enter the full email address as the user name and save the account.
mail-connected-readonly = Mailbox connected. Ask an administrator to add the email address to the account.
mail-connect-failed = Depaper could not connect the mailbox. Try again or ask an administrator to check the server log.
edit-mail-account = Edit mail account
mail-accounts-none = There are no mail accounts yet.
mail-accounts-none-help = With an account, Depaper fetches documents from a mailbox.
# Below the name of an account. $kind is its number in the API, and the names are the same in all languages.
mail-kind =
    { $kind ->
        [2] Gmail
        [3] Outlook
       *[1] IMAP
    }
mail-account-name-hint = Only for you, for example "Invoices at home".
# The computer of the mail provider that has the mails.
mail-server = Mail server
mail-server-hint = Your mail provider names it in its help for "IMAP", for example imap.example.com.
mail-server-address = This looks like a mail address. The server has a name such as imap.example.com.
mail-port = Port
mail-port-missing = Enter the port. It is mostly 993.
mail-security = Encryption
mail-security-tls = TLS from the start
mail-security-starttls = STARTTLS
mail-security-none = None
mail-security-none-hint = Everybody in the network can then read the password and the mails.
mail-user = User name
mail-user-hint = With most providers, this is the whole mail address.
mail-password = Password
mail-password-hint = Some providers want a password that you make only for Depaper.
mail-password-stored = Depaper has a password. Leave this empty to keep it.
mail-check-destination = The mail server, port or encryption changed. Check where your password will go before you save again.
mail-password-again = The stored password belongs to the old server, port or encryption. Enter it again, so that it only goes to a server that you mean.
mail-password-missing = Enter the password.
# In the place of the password, when the box below is on.
mail-token-field = Access token
mail-provider-token-hint = Leave this empty to keep the current token. Saving a replacement stops automatic renewal.
mail-token = The password is an access token
mail-token-hint = Only for providers with OAuth2.
mail-character-set = Character set
mail-character-set-hint = For the search in the mailbox. UTF-8 is right for nearly every server.
# A button. It signs in to the mailbox with the entries of the form.
mail-test = Test the connection
mail-testing = Depaper signs in to the mailbox. This can take two minutes.
mail-test-good = The connection works. Your edits have not been saved.
mail-test-help = Your mail provider names the server, the port and the encryption in its help for "IMAP". Some want you to allow IMAP first, or to make a password only for Depaper.
# Buttons for a mail account or a mail rule. The first text is in a menu, the second one names a button with only a sign.
mail-fetch = Fetch mails now
mail-fetch-of = Fetch the mails of { $name } now
mail-fetch-owner = Only the owner of an account can fetch its mails.
mail-fetch-no-rule = This account has no rule that is on, so no mail would become a document.
mail-fetch-no-rule-seen = You see no rule that is on for this account. Without one, no mail becomes a document.
mail-fetch-started = Depaper fetches the mails of { $name }. The tasks show the result.
mail-fetch-failed = Depaper does not fetch the mails of { $name }.
mail-not-shareable = Only the owner can share this entry.
# For all buttons of an entry that the user can only look at.
mail-of-other = This belongs to somebody else, and you can only look at it.
mail-access-account = Whoever may change this account can use it for own rules, and so read, move and delete its mails.
mail-access-rule = Whoever may see this rule can also see its conditions.
# After somebody has given the own access away.
mail-no-access = Saved. You cannot see "{ $title }" any more.
mail-account-ask = Do you want to delete the mail account "{ $name }"?
# A list of the rules follows.
mail-account-ask-rules =
    { $count ->
        [one] This rule goes too:
       *[other] These { $count } rules go too:
    }
# For users who cannot see all rules. The first one stands below the names of the visible ones.
mail-account-ask-others = Rules of other users for this account go too, also those that you cannot see.
mail-account-ask-all = All rules of this account go too, also those that you cannot see.
mail-account-ask-documents = The documents and the mails in the mailbox stay. Depaper forgets which mails it has fetched already.

mail-rules = Mail rules
new-mail-rule = New mail rule
edit-mail-rule = Edit mail rule
mail-rules-none = There are no mail rules yet.
mail-rules-none-help = A rule says which mails of an account become documents. Without one, Depaper fetches nothing.
mail-rules-need-account = A rule needs a mail account. Create one first.
mail-rule-ask = Do you want to delete the mail rule "{ $name }"?
mail-rule-ask-records = Its records of processed mails go too. The documents and the mails stay.
mail-copy = Copy
mail-copy-of = Copy { $name }
# The name of a new rule that begins with the entries of another one.
mail-copy-name = Copy of { $name }
# The title of a column, and a box in the form of a rule.
mail-rule-on = On
mail-rule-off = Off
# No answer came after a press on the box.
mail-rule-unknown = Nobody knows whether this rule is on. The list loads again.
# A column with the action, for example "Delete the mail".
mail-afterward = Afterward
# The question before a rule starts to delete or move every mail of a folder.
mail-turn-on-ask = Turn this rule on?
mail-turn-on-confirm = Turn it on
mail-turn-on-name = This is the mail rule "{ $name }".
mail-turn-on-soon = Depaper looks into the mailbox every ten minutes, if nobody has changed that.
# The name of a box in the list, for screen readers.
mail-turn-on = { $name } is on
mail-account = Mail account
mail-account-missing = Choose a mail account.
mail-part-which = Which mails
mail-part-which-hint = A mail must fit everything that you fill in. The mail server searches, and many servers find only whole words.
mail-folder = Folder
mail-age = Highest age in days
mail-age-hint = Older mails do not come. With 0, all of them come.
mail-age-missing = Enter a number of days, or 0 for all mails.
mail-from = Sender
mail-to = Recipient
mail-subject = Subject
mail-text = Text of the mail
mail-part-what = What becomes a document
mail-scope = Take
mail-scope-files = The files in the mail
mail-scope-mail = The mail itself
mail-scope-both = The mail itself and its files
mail-files = Which files
mail-files-attached = Only attached files
mail-files-all = Also files in the text, for example pictures
mail-names-in = Only files with these names
mail-names-hint = The whole name counts. *invoice* finds every name with this word, and *.pdf every PDF file. Put commas between several patterns.
mail-names-out = No files with these names
mail-layout = Pages of a mail
mail-layout-usual = As the server is set
mail-layout-text-html = Text, then the formatted mail
mail-layout-html-text = The formatted mail, then the text
mail-layout-html = Only the formatted mail
mail-layout-text = Only the text
mail-part-then = What happens to the mail afterward
mail-action = Action
mail-action-delete = Delete the mail
mail-action-move = Move it to a folder
mail-action-read = Mark it as read
mail-action-flag = Flag it
mail-action-keyword = Add a keyword
mail-target = Folder or keyword
mail-target-folder = Folder for these mails
mail-target-keyword = Keyword
mail-target-missing = This action needs an entry here.
mail-delete-files = Depaper deletes the mail on the server when the archive has all files that this rule takes. The text of the mail and all other files are gone then. If something is missing, the mail stays.
mail-delete-mail = Depaper deletes the mail on the server when the archive has the whole mail. If something is missing, the mail stays.
mail-move-note = The folder must exist in the mailbox, with its whole name, for example Archive/2026. Without it, the rule imports nothing.
mail-read-note = This rule takes only unread mails. If somebody reads a mail first, it does not come.
mail-flag-note = This rule takes only mails without a flag.
mail-keyword-note = This rule takes only mails without this keyword. With Gmail, the keyword is a label.
# Beside the button "Save". The rule takes every mail.
mail-deletes-all = Without a condition, this rule deletes every mail in the folder { $folder } from which it has imported something. Mails without a file stay.
# The rule takes the mail itself. $days is the highest age, and 0 means that there is none.
mail-deletes-every =
    { $days ->
        [0] Without a condition, this rule deletes every mail in the folder { $folder }.
        [one] Without a condition, this rule deletes every mail in the folder { $folder } that is not older than { $days } day.
       *[other] Without a condition, this rule deletes every mail in the folder { $folder } that is not older than { $days } days.
    }
mail-moves-all = Without a condition, this rule moves every mail in the folder { $folder } from which it has imported something. Mails without a file stay.
mail-moves-every =
    { $days ->
        [0] Without a condition, this rule moves every mail in the folder { $folder }.
        [one] Without a condition, this rule moves every mail in the folder { $folder } that is not older than { $days } day.
       *[other] Without a condition, this rule moves every mail in the folder { $folder } that is not older than { $days } days.
    }
mail-part-document = What the document gets
mail-title-subject = The subject of the mail
mail-title-file = The name of the file
mail-title-none = No title from the mail
mail-correspondent-none = None
mail-correspondent-address = The address of the sender
mail-correspondent-name = The name of the sender
mail-correspondent-fixed = Always the same one
mail-correspondent-hint = Depaper creates the correspondent if there is none with this name.
mail-fixed-correspondent = This correspondent
mail-correspondent-missing = Choose a correspondent.
mail-owner = The documents belong to the owner of this rule
mail-owner-hint = Otherwise they belong to nobody, and everybody can see them.
mail-part-order = Several rules
mail-order = Order
mail-order-hint = The rule with the smallest number comes first. A mail is only for the first rule that takes something from it.
mail-order-missing = Enter a number, for example 0.
mail-stop = No other rule after this one
mail-stop-hint = If this rule has found something, the later rules of the account do not run.

# A button for the records of one rule, and the name of their list.
mail-records = Processed mails
mail-records-of = Processed mails of { $name }
mail-records-none = This rule has not taken a mail yet.
mail-records-none-help = Depaper looks into the mailbox every ten minutes, if nobody has changed that.
mail-records-count =
    { $count ->
        [one] { $count } mail
       *[other] { $count } mails
    }
mail-received = Received
mail-no-date = No date
mail-no-subject = No subject
mail-processed = Processed
mail-result = Result
mail-result-good = Imported
mail-result-failed = Failed
# The mail had no file that the rule takes.
mail-result-nothing = Nothing to import
mail-records-delete = Delete the records
mail-records-ask =
    { $count ->
        [one] Delete this record? Depaper can then take the mail again, if it is still in the mailbox and fits the rule. The document stays.
       *[other] Delete these { $count } records? Depaper can then take the mails again, if they are still in the mailbox and fit the rule. The documents stay.
    }
mail-records-deleted =
    { $count ->
        [one] { $count } record is deleted.
       *[other] { $count } records are deleted.
    }

## The own account

# The user name in the dialog for the own account
profile-fixed-name = Only an administrator can change it.
profile-links = Connected accounts
profile-connect = Connect { $provider }
profile-connect-save = Save or discard your changes before connecting an account.
profile-disconnect-from = Disconnect { $provider }
profile-disconnect = Disconnect
profile-disconnect-ask = Disconnect { $name } from { $provider }? You will no longer be able to sign in with this account.
profile-disconnected = The account is disconnected.
profile-last-link = This account is your only way to sign in. Choose a password first, and then you can disconnect it.
profile-passwords-off = Password sign-in is disabled. Connect another account before disconnecting this one.
profile-email-hint = Links for a new password go to this address.
# A second field appears after a change of the first one, so that a typing mistake shuts nobody out.
profile-email-again = Mail address again
profile-password-hint = Leave it empty to keep the present one.
profile-password-again = Password again
profile-differs = This is not the same as above.
# Stands after the note that a new password ends all sessions
profile-password-token = Your API token keeps working. If a stranger was in your account, create a new token too, before you save.
# The dialog says it for two seconds, and then the page for the sign-in opens.
profile-password-saved = Your new password is saved. Sign in with it now.
# The API token is a long text with which an app or a script uses the account.
token = API token
token-hint = Apps and scripts use your account with this text in place of the password. Whoever has it can do everything that you can do.
token-present = Your token
token-hidden = It is hidden.
token-none = You have no token yet. Some apps create one when you sign in there.
token-show = Show
token-hide = Hide
token-copy = Copy
token-copied = The token is in the clipboard.
token-not-copied = The token could not be copied. Show it, and copy it by hand.
token-create = Create a token
token-renew = Create a new token
token-renew-ask = The present token stops working at once. Each app and each script that uses it has to sign in again.
token-renewed = The new token works now.
# A code from an app on the phone, after the password
factor = Second step of the sign-in
factor-hint = After the password, the sign-in asks for a code from an app on your phone. So a stolen password is not enough.
factor-is-off = It is off. The password is enough to sign in.
factor-begin = Set it up
factor-scan = Open an authenticator app on your phone and scan this picture.
# For somebody who cannot see the picture
factor-picture = QR code with the secret for the app. The same secret stands below as a text.
factor-by-hand = Or type this secret into the app:
factor-secret = Secret
factor-code = Code from the app
factor-code-hint = Six digits. The app shows a new code every 30 seconds.
factor-wrong-code = This code is not right, and nothing has changed. Wait for the next one and look whether the clock of your phone is right.
factor-turn-on = Turn it on
factor-codes = Recovery codes
factor-codes-only-now = The second step is on. Save these recovery codes now. Nobody can show them to you again.
factor-codes-help = Without your phone, each of these codes lets you in once. Keep them at another place than the phone.
factor-codes-done = I have saved them
factor-codes-lost = The second step is on, but your recovery codes did not arrive. Turn it off and set it up again to get new ones.
factor-is-on = It is on. The sign-in asks for a code after the password.
factor-turn-off = Turn it off
factor-turn-off-ask = After this, the password is enough to sign in. Your recovery codes stop working.

## The state of the server, a dialog of the settings (#174)

server-state = State of the server
# For screen readers, after the name of the button.
server-state-good = Everything works.
server-state-warning = Something needs attention.
server-state-problem = There is a problem.
server-state-loading = Loading
# An error stands above. The parts below are from the last answer.
server-state-old = The states below are from the last answer.
server-newer = The server has the version { $server } now, and this page is from { $page }. Load it again.
page-load-again = Load the page again
server-report-copy = Copy for an error report
server-report-copied = The report is in the clipboard. It has no names of users or documents.
server-report-not-copied = The browser did not copy the report.
state-good = Works
state-warning = Needs attention
state-problem = Problem
state-off = Off
server-installation = Installation
server-database = Database
server-tasks = Background tasks
server-health = Health
server-folders = Folders
fact-version = Version of Depaper
# The version of paperless-ngx whose API Depaper follows
fact-contract = Follows paperless-ngx
fact-installation = Kind of installation
fact-system = Operating system
install-system = On the system itself
install-docker = Docker
install-kubernetes = Kubernetes
fact-type = Type
fact-name = Name or file
fact-migration = Newest change of the tables
pending-migrations = Pending migrations
fact-broker = Message broker
broker-not-needed = Not needed
fact-imports = Files that wait for their import
fact-oldest = The oldest one came
fact-tasks =
    { $days ->
        [one] Tasks of the last day
       *[other] Tasks of the last { $days } days
    }
fact-succeeded = Succeeded
fact-failed = Failed
fact-waiting = Waiting
part-database = Connection
part-queue = Queue
part-imports = Imports
part-index = Search index
part-training = Learning from documents
part-file-check = Check of the files
part-mail = Fetch of mails
part-live = Live connection of this page
part-data = Data
part-media = Documents
part-scratch = Temporary files
part-consumption = Consumption folder
part-program = Document programs
# Both are sizes, such as "12 GB".
space-free = { $free } of { $total } free
job-start-now = Start now
# For screen readers. $name is a part above, such as "Check of the files".
job-start = Start now: { $name }
job-runs = Is running
job-runs-of = Is running: { $name }
job-not-started = This did not start: { $name }
job-unconfirmed = The server did not confirm the start of “{ $name }”. Check the task list before starting it again.
job-unknown = The task status is unknown.
job-retry = Try again to check the status of “{ $name }”

## Links for people without an account

# The dialog on the page of a document, and its button
share-title = Share links
share-help = Everybody who knows the address of a link can read the file, without an account. Treat it like a password.
share-links = Links to this document
share-none = There is no link yet.
share-new = New link
share-pinned = Visitors will get the file with ID { $id }. New uploads will not change this link.
share-period = The link ends
share-after =
    { $count ->
        [one] After { $count } day
       *[other] After { $count } days
    }
share-never = Never
share-never-note = Such a link works until somebody deletes it. Whoever finds the address in some years can still read the file.
share-archive = Archive version
share-archive-help = The PDF file that Depaper has made. Without it, the visitor gets the original.
share-no-archive = This document has no archive version, so the visitor gets the original.
# The button that makes a link. It says that the clipboard gets a new content.
share-create = Create and copy
share-created-copied = The link is there, and its address is in the clipboard.
share-create-open = The server did not answer, so nobody knows yet whether there is a new link. Look at the list before you try it again.
share-address = Address of the link
share-copy-by-hand = The browser did not copy it. Copy the marked text yourself.
# Each link in the list
share-endless = Never ends
share-ends =
    { $count ->
        [one] Ends within a day
       *[other] Ends in { $count } days
    }
share-ends-at = Ends on { $time }
share-ended = Has ended
share-of-archive = Archive version
share-of-original = Original
# $id is the number of a version
share-of-version = Always the version { $id }
share-until = Until { $time }
share-made = Created { $time }
share-by = By { $name }
share-stopped = Does not work
share-stopped-creator = Does not work, because the user who made it cannot open the document anymore.
share-stopped-file = Does not work, because the server does not find the file.
# The names of the buttons beside a link. $link says which one it is, for example "Ends in 3 days".
share-copy = Copy the address: { $link }
share-give = Send the address with another app: { $link }
share-delete = Delete the link: { $link }
share-copied = The address is in the clipboard.
share-delete-ask = The address stops working at once, for everybody who has it.
share-delete-now = Delete the link
share-deleted = The link is deleted.
share-delete-open = Depaper could not confirm deletion. The link may still work. Check the list or ask an administrator.
# For somebody who is signed in and opens a link that does not work
share-visit = The share link does not work. Ask the sender for a new one.

# One link to several documents, from the menu for selected documents
bundle-share = Share as one link …
bundle-title =
    { $count ->
        [one] One link to { $count } document
       *[other] One link to { $count } documents
    }
bundle-help = The server packs the files into one ZIP file. Everybody who knows the address of the link can download it, without an account.
bundle-documents = Documents
bundle-more =
    { $count ->
        [one] And { $count } more
       *[other] And { $count } more
    }
bundle-link = Link to the ZIP file
bundle-created-copied = The address is in the clipboard. It works when the ZIP file is ready.
bundle-wait = You can close this dialog. The server goes on.
bundle-on-page = Select only the documents on this page to share one link.
bundle-changed = This link changed. Review the current documents before publishing.
bundle-pending = Waits for the server
bundle-processing = The server packs the files
bundle-ready = Ready
bundle-failed = Failed
bundle-again = Pack again
bundle-failed-help = The server could not pack the files. Its log has the reason.
bundle-file-missing = The server does not find the file of one of the documents. Its log has the details.
bundle-interrupted = The server stopped in the middle of its work.
bundle-no-documents = All documents of this link are gone or in the trash.
bundle-no-right = The user who made this link cannot open all of its documents anymore.
bundle-disk-full = The disk of the server has no space for the ZIP file.
bundle-quarantined = The old ZIP could not be verified against the remaining documents. Public access is blocked.
bundle-restore = Restore this public download?
bundle-current = Current document or version IDs: { $ids }
bundle-public = Anyone with the original address will be able to download the new ZIP. It may include newer versions. The old ZIP stays blocked.
bundle-publish = Rebuild and publish

# The page with all links, and its two tabs
shares-help = Everybody who knows the address of a link can read its files, without an account. Delete the links that nobody needs anymore.
shares-documents = One document
shares-bundles = Several documents
# Titles of columns
shares-created = Created
shares-ends = End
shares-version = Version
shares-state = State
shares-built = Packed
shares-content = Content
shares-over = Ended { $time }
shares-count =
    { $count ->
        [one] { $count } link
       *[other] { $count } links
    }
shares-no-documents = No documents
# The name of a bundle for a screen reader and in a question
shares-bundle = ZIP file { $id } from { $time }
# The same for a link to one document. A document can have several links.
shares-link = { $title }, link { $id }
shares-explain = Why it failed: { $name }
shares-again = Pack again: { $name }
shares-ask = Delete this link?
shares-ask-link = This link goes away: { $name }. The document stays.
shares-ask-bundle = This link goes away, and its file with it: { $name }. The documents stay.
share-links-none = There is no link to a document.
share-links-none-help = You can make one on the page of a document, with the button "Share links".
bundles-none = There is no link to several documents.
bundles-none-help = Select documents in the list, and choose "Share as one link" in the menu "Actions".
bundle-why = Why there is no ZIP file
bundle-why-time = Time
bundle-why-words = Message of the server

## Workflows

new-workflow = New workflow
edit-workflow = Edit workflow
workflows-help = A workflow changes documents by itself. Workflows act on the documents of all users.
workflows-none = There are no workflows yet.
workflows-none-help = Choose when a workflow runs, which documents it affects and what it does.
workflow-state = State
workflow-on = On
workflow-off = Off
# No answer came after a press on the box.
workflow-unknown = Depaper could not confirm whether this workflow is on. Reloading the list.
# A note beside "Save", and in the question before such a workflow is turned on.
workflow-trashes-all = Without a filter, this workflow moves every document to the trash.
workflow-turn-on-ask = Turn this workflow on?
workflow-restored-schedule = Run history is missing. Exports leave it out. This workflow is off because it could process the same documents again.
workflow-mail-paused = Mail is paused. An administrator must review and approve the mail actions on this server.
workflow-hook-paused = Webhooks are paused. An administrator must review the destinations, fields and files on this server.
workflow-hook-no-file = No file attached
workflow-hook-approve = I reviewed all destinations, headers, fields and files. Allow these webhooks to run.
workflow-hook-form = The original and all parameters will go together as form data, even when JSON is selected.
workflow-hook-text-only = A text body is sent without the file. Use parameters to attach the original.
workflow-mail-original = Original file attached
workflow-mail-text = Text only
workflow-mail-approve = I reviewed the recipients and attachments. Allow this workflow to send mail when it runs.
workflow-due = Documents due now: { $count }
workflow-due-visible = This count includes only documents you can see. The workflow can also change other documents.
workflow-due-unknown = The server could not count the documents. Keep the workflow off and check the filters before trying again.
workflow-turn-on-name = This is the workflow "{ $name }".
workflow-no-trigger = Never
workflow-ask = Do you want to delete the workflow "{ $name }"?
workflow-ask-documents = The documents stay as they are.
# Signs in the list, for workflows with a part that Depaper cannot run yet. The next text follows with the names.
workflow-runs-partly = Only a part of this workflow runs.
workflow-runs-not = This workflow does not run yet.
workflow-parts-missing = Depaper does not have this yet: { $names }.
workflow-trash-waits = "Move to trash" waits for the other actions.
workflow-skip-import = At the start of an import, "Move to trash" saves the original with the task. It creates no document or trash entry. An earlier action that needs an attachment can prevent this.
workflow-skip-needs-document = An attachment needs a stored document. The import continues and skips “Move to trash” at this step.
workflow-trash-at-start = "Move to trash" skips the start of an import. It can run after a document is added or changed.
workflow-changed = The workflow changed. Review it before turning it on.
workflow-header-again = Enter a value for the new address or remove this header.
# In the question before a label, a mail rule or a custom field goes away.
workflows-can-turn-off = If a workflow uses this as a filter, it is turned off.
workflows-turn-off =
    { $count ->
        [one] This workflow uses it as a filter, and is turned off: { $names }
       *[other] These workflows use it as a filter, and are turned off: { $names }
    }
workflow-enabled = This workflow is on
workflow-order-hint = The workflow with the smallest number runs first. Each one sees what the ones before it have changed.
workflow-lists-missing = These lists did not load: { $names }. Everything else can be changed and saved.
# Somebody else has changed the triggers or the actions.
workflow-other-entries =
    { $count ->
        [one] { $count } entry of somebody else
       *[other] { $count } entries of somebody else
    }
workflow-triggers = Triggers
workflow-actions = Actions
workflow-triggers-count = When it runs ({ $count })
workflow-actions-count = What it does ({ $count })
workflow-triggers-hint = One of these is enough. Without any, the workflow never runs.
workflow-actions-hint = They run from top to bottom.
# The heading of a trigger or an action. $name is its type.
workflow-entry = { $number }. { $name }
workflow-id = ID { $id }
workflow-waits = Does not run yet
workflow-trigger-waits = Depaper stores this trigger, but nothing starts it yet.
workflow-action-waits = Depaper stores this action, but does not carry it out yet. The other actions run, except for "Move to trash".
workflow-add-trigger = Add a trigger
workflow-add-action = Add an action
workflow-entry-remove = Remove
workflow-trigger-remove = Remove this trigger
workflow-action-remove = Remove this action
# For screen readers. $action is one of the two texts above, and $name the heading of the entry.
workflow-entry-remove-of = { $action }: { $name }
workflow-trigger-ask = Remove this trigger with all its filters?
workflow-action-ask = Remove this action with all its entries?
# A button that turns the actions into a list for a new order, and the one for the way back.
workflow-sort = Change the order
workflow-sorted = The order is right
workflow-order = Order of the actions

## Triggers of a workflow

workflow-trigger-type = When
workflow-started = Import started
workflow-started-help = A file begins its import. Its text is not read yet, so only the file counts.
workflow-added = Document added
workflow-added-help = A new document has its text, its date and its labels. Nobody sees it before the workflow has run.
workflow-updated = Document changed
workflow-updated-help = Somebody has changed a document. A change by a workflow does not count.
workflow-scheduled = On a schedule
workflow-scheduled-help = Some days before or after a date of the document.
workflow-manual = By hand
workflow-manual-help = Somebody runs it for selected documents.
workflow-started-filters = Fill in at least one of these: the name, the path or the mail rule. A file must fit all of them.
workflow-filename = Name of the file
workflow-filename-hint = The whole name counts. *invoice* finds every name with this word, and *.pdf every PDF file.
workflow-path = Path in the consumption folder
workflow-path-hint = For example */Bank/*. Small and large letters are different here.
workflow-mail-rule = Mail rule
workflow-sources = Files from
workflow-source-folder = The consumption folder
workflow-source-api = Other programs
workflow-source-mail = Mails
workflow-source-page = This web interface
# The text of a document, for a trigger. Without a rule, each text fits.
workflow-text = Text of the document
workflow-any-text = Any text
workflow-date = Date
workflow-date-added = When it was added
workflow-date-created = The date of the document
workflow-date-modified = When it was changed
workflow-date-field = A custom field
workflow-date-custom = Field with the date
workflow-offset = Days
workflow-direction = Before or after
workflow-after = After the date
workflow-before = Before the date
workflow-repeat = Repeat
workflow-repeat-hint = Otherwise it runs once for each document.
workflow-interval = Days until it runs again
workflow-filter-missing = Enter a name or a path, or choose a mail rule. Otherwise the workflow is for every file.
workflow-match-missing = Enter a pattern, or choose "None". Without a pattern, no document fits.
workflow-days-missing = Enter a number of days.
workflow-field-missing = Choose a field.
# Conditions for the documents of a trigger
conditions = Conditions
conditions-none = Without a condition, it runs for every document.
conditions-help = A document must fit all of them.
condition-add = Add a condition
condition-remove = Remove the condition: { $name }
condition-tags-any = Has one of these tags
condition-tags-all = Has all these tags
condition-tags-none = Has none of these tags
condition-correspondent = The correspondent is
condition-correspondents-any = The correspondent is one of
condition-correspondents-none = The correspondent is none of
condition-type = The document type is
condition-types-any = The document type is one of
condition-types-none = The document type is none of
condition-path = The storage path is
condition-paths-any = The storage path is one of
condition-paths-none = The storage path is none of
condition-fields = Custom fields
field-filter-field = Field
field-filter-choose = Choose a field
field-filter-unknown = Unknown field ({ $field })
field-filter-operator = Test
field-filter-exists = Has the field
field-filter-isnull = Has no value
field-filter-exact = Equals
field-filter-icontains = Contains text
field-filter-gt = Greater than
field-filter-gte = At least
field-filter-lt = Less than
field-filter-lte = At most
field-filter-since = On or after
field-filter-through = On or before
field-filter-in = Is one of
field-filter-contains = Links to all
field-filter-value = Choose a value
field-filter-join = Match
field-filter-or = Any condition
field-filter-and = All conditions
field-filter-not = Not
field-filter-group = Condition group
field-filter-row = Condition { $number }
field-filter-subgroup = Group { $number }
field-filter-add-group = Add a group
field-filter-drop-group = Remove group
field-filter-drop = Remove condition
field-filter-pending = Complete every condition to apply the filter.
field-filter-date = Date
field-filter-fixed = Specific day
field-filter-past = In the past
field-filter-future = In the future
field-filter-offset = Number
field-filter-unit = Unit
field-filter-days = Days
field-filter-weeks = Weeks
field-filter-months = Months
field-filter-years = Years
field-filter-amount = Enter an amount with at most two decimal places.
field-filter-json = This condition uses the API query format. Edit it as JSON or remove it.
# Below a list of names without an entry, and in the place of names that the user may not see.
nothing-chosen = Nothing chosen
private-names =
    { $count ->
        [one] { $count } private entry
       *[other] { $count } private entries
    }

## Actions of a workflow

workflow-action-type = What
workflow-assign = Assign
workflow-assign-help = The document gets these values. An empty field changes nothing.
workflow-remove = Remove
workflow-remove-help = The document loses these values.
workflow-mail = Send a mail
workflow-mail-help = To the same addresses for each document.
workflow-webhook = Send a webhook
workflow-webhook-help = A request to another program.
workflow-passwords = Remove a password
workflow-passwords-help = A protected PDF file gets a version without its password.
workflow-trash = Move to trash
workflow-trash-help = Always the last step, wherever it is in the list. No later workflow runs for the document.
workflow-ocr = Read the text with a service
workflow-ocr-help = Another computer reads the text of the file.
workflow-suggestions = Use suggestions
workflow-suggestions-help = After you save changes, an administrator must review the rule and model address with depaper check --ai. The model can receive the file name, document text and up to five examples. This action skips the start of an import.
workflow-suggestions-paused = Automatic suggestions are paused. Ask an administrator to review this rule and the model address with depaper check --ai and allow them on the server.
workflow-suggestions-start = Suggestions need a trigger after import.
workflow-title-hint = For example { $example }. An empty field keeps the title.
workflow-placeholders = All placeholders
workflow-values = Values of these fields
workflow-values-hint = A field without a value here keeps the one that the document has.
workflow-people = Owner and access
workflow-owner-hint = Without an entry, the owner stays.
workflow-view-users = Users who may see it
workflow-view-groups = Groups that may see it
workflow-change-users = Users who may change it
workflow-change-groups = Groups that may change it
# What happens to the tags, the correspondent and so on of a document.
workflow-keep = Keep
workflow-remove-some = Remove some
workflow-remove-all = Remove all
# The field below "Remove some". $kind is for example "Tags".
workflow-chosen = { $kind } to remove
workflow-access = Access of users and groups
workflow-owners = Owners
workflow-remove-tags-hint = The tags below them go too.
workflow-remove-owner-warning = Without an owner, everybody with the right to view documents sees the document.
workflow-all-permissions-hint = The owner stays.
workflow-mail-to = Recipients
workflow-mail-to-hint = Put commas between several addresses.
workflow-mail-body = Text
workflow-attach = Attach the document
workflow-url = Address
workflow-url-hint = Everybody who sees this workflow can read the address. Put a secret into a header.
workflow-use-params = Send parameters, and no text of your own
workflow-params = Parameters
workflow-params-hint = The values can have placeholders. Everybody who sees this workflow can read them.
workflow-hook-body = Text
workflow-as-json = Send it as JSON
workflow-headers = Headers
workflow-headers-hint = Only users who may change workflows can read the values. Enter them again if you change the address.
pair-name = Name { $number }
pair-value = Value { $number }
pair-remove = Remove line { $number }
pair-double = This name is already above. Only one of them would count.
pair-missing = This value has no name.
workflow-password-list = Passwords
workflow-password-list-hint = One in each line. Depaper tries them from top to bottom.
workflow-passwords-note = Everybody who may change workflows can read these passwords.
workflow-suggested = Fields to fill in
workflow-create-missing = Create names that do not exist yet
workflow-overwrite = Replace the values that a document has already
workflow-to-missing = Enter at least one address.
workflow-text-missing = This field cannot be empty.
workflow-url-missing = Enter an address.
workflow-pairs-wrong = Repair the marked lines.
workflow-passwords-missing = Enter at least one password.
workflow-suggested-missing = Choose at least one field.
