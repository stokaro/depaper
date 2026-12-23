# English is the source of all texts. Every text is written for Depaper.
# Comments tell translators where a text appears and what a placeholder means.

## Frame

# Link that keyboard users reach first. It jumps over the navigation.
skip-to-content = Skip to the content
navigation = Main navigation
dashboard = Dashboard
documents = Documents
# Title of the browser tab. $page is the name of the page.
page-title = { $page } – Depaper
loading = Loading
back-to-documents = Back to the documents

## Dashboard

# $name is the user name, for example "anna".
signed-in-as = You are signed in as { $name }.
sign-out = Sign out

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
section-preview = Preview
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
document-missing = This document does not exist, or you may not see it.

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
load-failed = The server did not answer as expected.
try-again = Try again
page-missing = There is no page at this address.
page-failed = This page could not be loaded.
page-failed-reason = The connection may be down, or Depaper was updated in the meantime.
load-again = Load again
