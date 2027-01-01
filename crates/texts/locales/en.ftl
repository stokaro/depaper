# The texts of the server: the pages that it writes itself, such as the sign-in
# page, and the errors of its API. English is the source of all texts. Every
# text is written for Depaper. The texts of the web interface are in
# web/locales.
#
# Comments tell translators where a text appears and what a placeholder means.
# The column of a page is narrow, so short sentences look best there.
#
# The web interface and other programs show the errors of the API to people.
# Words such as `documents`, true, JSON or PAPERLESS_URL in them are names, and
# stay as they are.
#
# A line "OLD: ..." in the comment above a translation has the former English
# text. The program shows English there until somebody has looked at the
# translation and has removed the line.

## Signing in

# Title of the page, and the text of its button.
sign-in = Sign in
sign-in-with = Sign in with { $name }
link-service = Link my account to { $name }
sign-in-lead = Enter your user name and your password.
user-name = User name
password = Password
name-missing = Enter your user name.
password-missing = Enter your password.
# On the sign-in page and in the API. It does not say which of the two is wrong.
wrong-password = The user name or the password is wrong.
# After five wrong passwords or codes. $minutes is a number from 1 to 5.
too-many-attempts =
    { $minutes ->
        [one] There were too many attempts for this account. Try again in { $minutes } minute.
       *[other] There were too many attempts for this account. Try again in { $minutes } minutes.
    }

## Notices on the sign-in page

signed-out = You are signed out.
# A share link lets somebody without an account see a document.
share-link-missing = This share link does not work. Ask the sender for a new one.
# The user gave the right password, but not the code of the app in time.
sign-in-over = This sign-in is over. Enter your password again.
# Below it is the link "Create the first account".
no-account-yet = This archive has no account yet. The first one can do everything, so create it before somebody else does.
# After the link in a mail.
address-confirmed = Your mail address is confirmed.
passwords-off = Signing in with a password is turned off on this server. Ask your administrator how to sign in.

## The code after the password

# Title of the page.
enter-code = Enter your code
# $name is the user name, for example "anna".
code-lead = You sign in as { $name }. Your authenticator app shows the code.
# Label of the field.
code = Code
# Below the field. A recovery code is one of the codes that the user has written
# down for the case that the phone is lost.
code-hint = Without the app, use one of your recovery codes. Each one works once.
continue = Continue
cancel = Cancel
code-missing = Enter a code.
wrong-code = This code is wrong, or it was used before. Wait for the next one in the app, or use another recovery code.

## Forms that the server refuses

cookie-missing = Your browser did not send the cookie of this page. Allow cookies and try again.
# On the sign-in page and in the API. PAPERLESS_URL and
# PAPERLESS_CSRF_TRUSTED_ORIGINS are names of settings.
unknown-origin = This page has another address than the server knows. An administrator can set the public address in PAPERLESS_URL, or add this origin to PAPERLESS_CSRF_TRUSTED_ORIGINS.

## Links to the sign-in page

to-sign-in = Go to the sign-in page
other-account = Use another account

## An account that is turned off

inactive = This account is not active
inactive-reason = You cannot sign in. Ask your administrator to turn the account on.

## Signing up

# Title of the page, and the link to it.
sign-up = Sign up
sign-up-lead = Choose a name and a password for your account.
# Title of the same page while the archive is empty, and the link to it.
first-account = Create the first account
first-account-lead = This account can do everything: it manages the archive and all other accounts.
create-account = Create account
sign-up-closed = Nobody can sign up on this server. Ask your administrator for an account.
mail-address = Mail address
# Below the field.
mail-address-hint = You can leave this empty. With an address, you can get a new password yourself.
mail-address-missing = Enter your mail address.
# Below the field for a new password.
password-hint = At least 8 characters, and not only digits. Avoid common words and your name.
new-password-missing = Enter the password in both fields.
repeat-password = Repeat the password
# Buttons inside of the fields. They are on while somebody can read the typed text.
show-password = Show the password
show-repeated-password = Show the repeated password
passwords-differ = The two passwords are not the same. Enter them again.
# After too many forms from one place. $minutes is a number from 1 to 60.
too-many-forms =
    { $minutes ->
        [one] There were too many requests. Try again in { $minutes } minute.
       *[other] There were too many requests. Try again in { $minutes } minutes.
    }

## Confirming a mail address

# Title of the page.
confirm-address = Confirm your mail address
# After signing up, and after a sign-in without a confirmed address.
confirm-address-first = You get a mail with a link. Open it before you sign in. If nothing arrives, look into your folder for spam, or ask your administrator.
# After the link in the mail. $email is an address, $name a user name.
confirm-address-lead = Does the address { $email } belong to you and to the account { $name }?
confirm = Confirm
confirm-address-over = This link does not work, or not anymore. Maybe the address is confirmed already. Try to sign in.

## A forgotten password

# Title of the page, and the link to it on the sign-in page.
new-password = Get a new password
new-password-lead = Enter the mail address of your account. You get a mail with a link.
send-link = Send the link
# Title of the next page. It is the same for every address, so that nobody
# learns who has an account.
link-sent = Look into your mailbox
link-sent-lead = If an account has this address, a mail with a link is on its way. The link works for one hour. If nothing arrives, look into your folder for spam, or ask your administrator.
# Title of the page behind the link.
choose-password = Choose a new password
# $name is the user name.
choose-password-lead = This is the new password for the account { $name }.
save-password = Save the password
# Title of the last page.
password-saved = Your new password is saved
password-saved-lead = All devices are signed out. Sign in with the new password.
# Title of the page for a link that was used or is too old.
link-over = This link does not work anymore
link-over-lead = Each link works once and for one hour. Ask for a new one.
ask-for-link = Get a new link
new-password-closed = This server cannot send mail, so there is no link for a new password. Ask your administrator to set one for you.

## Mails about accounts

# $title is the name of the installation, for example "Depaper". It also stands
# in square brackets before each subject. $link is an address.
mail-new-password-subject = Choose a new password
# It must not have the user name, because a stranger could have chosen it.
mail-new-password =
    Somebody asked for a new password for your account in { $title }.

    If this was you, open this link and choose one:

    { $link }

    The page shows your user name. The link works once and for one hour. If this was not you, you can ignore this mail. Your password stays the same.
mail-no-account-subject = There is no account with this address
# Somebody entered an address that belongs to no account.
mail-no-account =
    Somebody entered this mail address to get a new password in { $title }. No active account there has this address.

    If this was you, try another address, or ask your administrator. If not, you can ignore this mail.
mail-address-changed = Your email address changed
mail-password-changed = Your password changed
mail-token-created = Someone created a new API token for your account
mail-second-factor-off = Someone turned off the second factor for your account
mail-unknown-address = unknown
# $event is also the subject. $address is the IP address of the visitor.
mail-account-change =
    { $event }.
    Time: { $time }
    IP address: { $address }

    If you did not make this change, use the forgotten password link on the sign-in page to set a new password, or ask your administrator for help. Create a new API token to disconnect other apps.

# After signing up, and after a user has changed the address.
mail-confirm-subject = Confirm your mail address
mail-confirm =
    Somebody has given this mail address to an account in { $title }.

    If this was you, open this link to confirm the address:

    { $link }

    The link works for three days. If this was not you, you can ignore this mail.

## Signing in with the account of another service, for example of the company

other-service = Sign in with another service
other-service-off = This server does not work with other services yet. Sign in with your user name and your password.
other-service-canceled = You have canceled the sign-in at the other service, so you are not signed in here.
other-service-failed = The sign-in at the other service did not work, so you are not signed in here. Try again, or ask your administrator.

## Problems

# Title of a page that says what went wrong.
problem = That did not work
server-busy = Many people sign in at this moment. Wait a few seconds and try again.
server-broken = The server has a problem. Try again later. An administrator can find the reason in the log.
form-not-readable = The server could not read this form. Open the page again and repeat your entries.

## The API: the server and the whole request

# The object does not exist, or the user may not know about it.
not-found = Not found.
server-problem = The server has a problem. Its log has the reason.
# The browser asked for a host name that the settings do not allow.
unknown-host = This server has another name. An administrator can add this host name to PAPERLESS_ALLOWED_HOSTS.
# Host is the name of a header.
wrong-host = The header Host is not correct.
# A picture or a script of the web interface.
no-such-file = There is no such file.
# In place of the web interface. /api/ is an address.
interface-missing = This server has no files of the web interface. The API is at /api/.
# $method is a word of HTTP, for example PUT.
impossible-method = The method { $method } is not possible here.
# $formats is one media type or a list, for example "application/json".
answer-formats = The server can answer with { $formats }.
api-versions = The server has the versions 9 and 10 of the API.
release-version = Enter a version number, for example 0.1.0.
too-many-requests =
    { $seconds ->
        [one] Too many requests. Try again in { $seconds } second.
       *[other] Too many requests. Try again in { $seconds } seconds.
    }
# The database gets no further with all the requests. This one had not begun to change anything.
server-overloaded = The server has too much to do at the moment, and nothing has changed. Wait a few seconds and try again.
database-away = The server cannot reach its database, and nothing has changed. Try again later. An administrator can find the reason in the log.
passwords-busy = The server checks many passwords at the moment. Try again later.
searches-busy = Too many slow searches run at the moment. Try again later.
# The user has this server open in many tabs of the browser.
too-many-pages = You have { $most } open pages of this server, and more of them get no live messages. Close some that you do not need.
too-many-connections = The server has too many open connections at the moment. Try again later.
too-slow =
    { $seconds ->
        [one] The server needs more than { $seconds } second for this. Use fewer words or filters, or try again later.
       *[other] The server needs more than { $seconds } seconds for this. Use fewer words or filters, or try again later.
    }

## The API: who sends a request

credential-missing = This request needs a credential, for example an API token.
# Authorization is the name of a header.
wrong-authorization = The header Authorization is not correct.
wrong-token = The API token is wrong, or its user is not active.
# An app has sent a name and a password, and the account has an authenticator
# app too.
token-needed = This account needs a second factor. Use an API token.
# X-CSRFToken is the name of a header.
wrong-csrf-token = The header X-CSRFToken must have the value of the CSRF cookie.
name-or-password-missing = The user name or the password is missing.

## The API: rights

# $permission is a code, for example view_tag.
permission-needed = This needs the permission { $permission }.
# Staff is a mark of an account, like superuser.
staff-needed = Only staff can see this.
object-not-allowed = Your rights for this object do not allow this.
# Two people save the same document at the same moment. This is the answer to the second one.
changed-meanwhile = Somebody else saved this document in the meantime. Nothing was changed. Read the document again and repeat the change.
choice-missing = The field has a choice that is neither in the list nor in `removed_options`. Its documents would lose the value, so nothing was changed. Read the field again and repeat the change.
document-hidden = You cannot see this document.
history-off = This archive keeps no history of changes.
tags-of-others = Below this tag are tags of other users that you cannot delete. Nothing was deleted.
# Two answers to one change of many objects.
lower-tags-of-others = Below one of these tags is a tag of another user, and your rights for it do not allow this. Nothing was changed.
objects-not-allowed = Your rights for one of these objects do not allow this. Nothing was changed.
# $permission is a code, for example view_tag.
permission-not-own = You cannot give the permission { $permission }, because you lack it.
superuser-protected = Only a superuser can change or delete a superuser.
# Staff is a mark of an account, like superuser.
ranks-protected = Only a superuser can change who is a superuser or staff.
group-has-more-rights = A group in the list has rights for objects that you lack, so you cannot add anybody to it.
user-has-more-rights = This user has rights that you lack, for example for own documents, so you cannot set the password, the mail address or the user name, and you cannot turn the account on.

## The API: the content of a request

# $json, $form and $parts are media types, for example application/json.
content-types = The content type must be { $json }, { $form } or { $parts }.
# $expected is a media type.
content-type-only = The content type must be { $expected }.
content-too-large = The content is larger than { $bytes } bytes.
content-incomplete = The content is not complete.
content-stopped = The rest of the content did not arrive.
# A program has sent the name in a wrong form. Browsers do not do this.
file-name-not-readable = The name of the file is not readable. Send it in UTF-8 or ISO-8859-1.
content-no-json = The content is not correct JSON: line { $line }, column { $column }.
# An object of JSON.
content-no-object = The content must be an object with fields.
# A form of a browser that can also have files.
content-no-form = The content is not a correct form in several parts.
content-no-upload = The content is not a complete and correct form in several parts.
# All fields of an upload together, without the file.
fields-too-large = The fields have more than { $bytes } bytes.

## The API: one field of a request. The interface shows these below the field.

field-required = This field is required.
field-unknown = There is no such field.
# null is a word of JSON.
field-null = This field cannot be null.
field-empty = This field cannot be empty.
no-text = This must be a text.
text-too-long = This text has more than { $characters } characters.
# The character with the number 0. No keyboard has it.
character-zero = The character 0 is not possible.
no-mail-address = This is not a mail address.
# true and false are words of JSON.
no-boolean = This must be true or false.
no-choice = This is not one of the possible values.
no-id = This must be the ID of an object, a whole number.
no-whole-number = This must be a whole number.
number-out-of-range = This must be a number from { $first } to { $last }.
no-time = This is not a time, for example 2026-12-31T23:59:59+01:00.
no-date = This is not a date, for example 2026-12-31.
no-file = This is not a file.
no-json = This is not correct JSON.
# An object of JSON.
no-object = This must be an object.
no-list = This must be a list.

## The API: a filter of a list

filter-no-boolean = This must be `true` or `false`.
# For example 1,2,3.
filter-no-numbers = This must be whole numbers with commas.
filter-unknown = There is no such filter.
filter-empty = This filter has no value.
filter-wrong-type = This must be a text, a number, a boolean or a list of numbers.
too-many-words = This has more than { $words } words. Quotation marks keep words together.
too-many-fields = A list can be sorted by at most { $fields } custom fields.

## The API: a query for the values of custom fields, for example ["Amount", "gt", 100]

no-field-query = This must be a list: [field, operator, value], ["AND", [query, ...]], ["OR", [query, ...]] or ["NOT", query].
no-logical-word = A list with two parts begins with AND, OR or NOT.
no-queries = This must be a list with at least one query.
query-too-deep = This query has more than { $levels } levels.
too-many-conditions = This query has more than { $conditions } conditions.
no-field-of-query = This must be the ID or the name of a custom field.
# $kind is the name of a type in the API, for example "integer".
no-operator-of-field = A field of the type { $kind } does not have this operator.
no-number = This must be a number.
no-date-of-query = This is not a date, for example 2026-12-31, today, -1 week or in 30 days.
no-range = This must be a list with the first and the last value.
too-many-values = This query has more than { $values } values.

## The API: other objects in a field

# The request names an object that does not exist, or that the user cannot see.
missing-object =
    { $kind ->
        [correspondent] There is no correspondent with the ID { $id }.
        [customfield] There is no custom field with the ID { $id }.
        [document] There is no document with the ID { $id }.
        [documenttype] There is no document type with the ID { $id }.
        [group] There is no group with the ID { $id }.
        [storagepath] There is no storage path with the ID { $id }.
        [tag] There is no tag with the ID { $id }.
        [user] There is no user with the ID { $id }.
       *[other] There is no object with the ID { $id }.
    }
# In the lists of users and groups that can see or change an object.
repeated-id =
    { $kind ->
        [group] The ID of a group occurs more than once in a list.
       *[user] The ID of a user occurs more than once in a list.
    }
# $permission is a code that somebody has typed.
missing-permission = There is no permission "{ $permission }".
# A column of the document list. $column is a name in the request, such as `title`.
missing-column = There is no column "{ $column }".
too-many-columns = A saved view can have { $most } columns at most.

## The API: mail accounts and mail rules

mail-account-name-taken = Another mail account has this name.
password-of-other-server = Enter the password again. The stored one counts only for the server, the port and the security that it was entered for.
password-unreadable = Nobody can read the stored password anymore, because the secret key of Depaper has changed. Enter it again.
mail-login-refused = The mail server did not accept the user name or the password.
# The reason is only in the log, because it can tell something about the network.
mail-server-failed = Depaper cannot sign in to this mail server. Check the server, the port and the security. The log of Depaper has the reason.
mail-server-unwilling = The mail server does not accept the sign-in, and names another reason than a wrong password. The log of Depaper has it. Some providers want a password that you make only for Depaper.
mail-server-needs-encryption = This mail server takes no password without encryption. Choose TLS or STARTTLS.
mail-server-not-trusted = Depaper does not trust the certificate of this mail server. It can be out of date, for another name, or from an authority that Depaper does not know. An administrator can add the authority of your own server.
action-without-parameter = This action needs a value in the field action_parameter: the folder or the keyword.
workflow-name-taken = Another workflow has this name.
consumption-without-filter = This trigger needs a filter for the name or the path of the file, or a mail rule.
email-missing = This action needs a mail in "email", with a subject, a text and a recipient.
webhook-missing = This action needs an address in "webhook".
passwords-missing = This action needs a list with at least one password, and none of them can be empty.
suggestion-fields-missing = This action needs at least one of these fields, and no others: { $fields }.
suggestions-without-trigger = Suggestions of a language model need a trigger that is not the beginning of an import.
ocr-without-trigger = This action needs a trigger for the beginning of an import.
secrets-incomplete = Enter all of these values again. Asterisks only stand for the values that are stored, and headers only count for the address that they were entered for.
wrong-headers = A header has a name without spaces, and a value without line breaks. Both together have up to 8,000 characters.
wrong-params = The parameters are an object with names, and each value is a text, a number, true or false.
wrong-web-address = Enter a complete address with http:// or https://.
wrong-field-ids = The names in this object must be the IDs of custom fields.
# $colors is a list of names in the request, such as `red, orange`.
unknown-mail-color = Apple Mail does not have this color. It has: { $colors }

## The API: tags, correspondents, document types and storage paths

name-taken = An object with this name and this owner exists already.
# Many objects get the same owner.
names-taken = After this change, one owner would have two objects with the same name. Nothing was changed.
# $reason comes from a library and is always English.
ocr-outside-page = Keep the whole zone inside the page.
ocr-duplicate-zone = Give each zone a different name.
ocr-field = Only a custom field zone can name a field. Choose a field other than a selection or a document link.
ocr-zone-page = Enter a page number from 1 or use -1 for the last page.
ocr-format-key = Give a format only for a field that a zone fills in.
ocr-formats-too-long = The formats together must fit in 65,535 bytes of JSON in MariaDB.
ocr-date-format = Enter a format with a day, a month and a year, for example %m/%d/%Y.
wrong-expression = This is not a regular expression that Depaper can use: { $reason }
wrong-color = A color has the form #RRGGBB, for example #a6cee3.
# Templates decide where the files of documents are stored. $reason is always English.
wrong-template = This template cannot be used: { $reason }
template-outside = This template leads out of the folder of the documents.
# Tags can be below other tags, like folders.
own-parent = A tag cannot be its own parent.
parent-below = The parent is below this tag.
too-many-levels = Tags can have at most { $levels } levels.

## The API: accounts and groups

user-name-taken = Another user has this name.
mail-address-taken = Another user has this mail address.
group-name-taken = Another group has this name.
wrong-user-name = A name has at most 150 characters: letters, digits, and @ . + - _
# Somebody wants to delete the account, turn it off or take its rights away.
last-superuser = This is the only active superuser. Make another account a superuser first.
# The answer to the deletion of a user. $objects is a list of the next text, for
# example "document (3), tag (1)".
user-has-objects = This user owns objects: { $objects }. Documents in the trash count too. Without an owner, other users could see them. Give them to somebody else first, or keep the account and set it inactive.
# $count says how many actions of workflows give documents to the user.
user-gets-documents =
    { $count ->
        [one] A workflow gives documents to this user. Without the user, new documents would have no owner, and other users could see them. Change the workflow first, or keep the account and set it inactive. A workflow that is turned off counts too.
       *[other] { $count } workflows give documents to this user. Without the user, new documents would have no owner, and other users could see them. Change the workflows first, or keep the account and set it inactive. Workflows that are turned off count too.
    }
# A part of the list in the text above. $count says how many objects of this kind
# the user has.
owned-objects =
    { $kind ->
        [correspondent] correspondent ({ $count })
        [document] document ({ $count })
        [documenttype] document type ({ $count })
        [mailaccount] mail account ({ $count })
        [mailrule] mail rule ({ $count })
        [ocrtemplate] ocr template ({ $count })
        [paperlesstask] task ({ $count })
        [savedview] saved view ({ $count })
        [sharelink] share link ({ $count })
        [sharelinkbundle] share link bundle ({ $count })
        [storagepath] storage path ({ $count })
        [tag] tag ({ $count })
       *[other] object ({ $count })
    }
password-not-saved = The password was not saved.
password-too-short = A password needs at least 8 characters.
password-only-digits = A password needs something else than digits.
password-common = Many people use this password. Choose another one.
password-similar = This password is too similar to the name or the mail address.
# An authenticator app is a program on a phone that shows codes for the sign-in.
second-factor-is-on = This account has an authenticator app already. Turn it off first.
# The server gives the secret to the app, usually as a picture (QR code).
wrong-app-secret = This is no secret for an authenticator app. Ask for a new one.
second-factor-protected = Only a superuser can turn off the second factor of another account.
# The QR code for the app has the name in it.
name-too-long-for-picture = Your user name is too long for a QR code.
# A linked account is one at another service, with which the user can sign in.
link-unknown = You have no linked account with this number.
last-way-to-sign-in = You can sign in to your account only with this one. Set a password first.
last-provider = Keep this account connected. Password sign-in is disabled in the web interface.

## The API: custom fields

field-name-taken = Another custom field has this name.
field-type-in-use = Documents have values of this field, also ones in the trash. So its type cannot change. Create a new field.
# $setting is a name in the request, such as `default_currency`.
wrong-currency = The currency in `{ $setting }` must have 3 characters.
choices-missing = This type needs a list of choices in `{ $setting }`, with at least one choice.
# `label` and `id` are names in the request.
choice-without-label = Each choice needs a text in `label`.
choice-id-no-text = The `id` of a choice must be a text.
choice-id-twice = Two choices have the ID { $id }.

## The API: the application configuration. An administrator changes it in the
## settings of the interface.

# Also a number with a fraction, such as 1.5.
number-too-small = This must be a number, and at least { $first }.
no-web-address = This must be an address with http or https and a host, for example https://ai.example.test/v1.
model-public-address = The model service must resolve only to public IP addresses.
ocr-base-address = Enter the base address of the OCR service without credentials, a query or a fragment.
ocr-public-address = The OCR service must resolve only to public IP addresses.
ocr-key-for-service = Enter the key for this OCR service. The existing key belongs to a different address.
ocr-service-changed = Someone changed the OCR service or its key. Reload the settings and try again.
# An object of JSON, for example with patterns and the names of tags.
no-object-with-texts = This must be an object, and all its values must be texts.
# Tesseract is the program that reads text in pictures. $language is what
# somebody has typed.
wrong-recognition-language = "{ $language }" does not name languages of Tesseract. Write for example deu, or deu+eng for two languages.
# $option is the name of an option for the text recognition. $reason is always
# English.
wrong-option = The option { $option } is not possible: { $reason }.
logo-is-no-file = Send the logo as a file, in a form with several parts.
file-name-too-long = The name of the file has more than { $characters } characters.
no-logo = A logo must be a file of the type JPEG, PNG, GIF or SVG.
# PAPERLESS_MAX_IMAGE_PIXELS is the name of a setting.
logo-too-large = This picture has more than { $pixels } pixels. An administrator can set the limit in PAPERLESS_MAX_IMAGE_PIXELS.
# $reason is always English.
unusable-logo = This file cannot be the logo: { $reason }.

## The API: documents

title-too-long = A title has at most { $characters } characters.
serial-number-range = An archive serial number is a number from 0 to { $last }.
serial-number-taken = Another document has this archive serial number.
serial-number-in-trash = A document in the trash has this archive serial number. Restore that document or remove it for good.
# A custom field of a document got a value of the wrong type. $id is the ID of
# the field. The last sentence is for a type that the server does not know.
custom-field-value =
    { $kind ->
        [string] The field { $id } needs a text with at most 128 characters.
        [longtext] The field { $id } needs a text.
        [url] The field { $id } needs a link with a scheme, such as https://example.test/.
        [date] The field { $id } needs a date in the form YYYY-MM-DD.
        [boolean] The field { $id } needs true or false.
        [integer] The field { $id } needs a whole number from -2147483648 to 2147483647.
        [float] The field { $id } needs a number.
        [monetary] The field { $id } needs an amount such as 11.10 or EUR11.10.
        [select] The field { $id } needs the ID of one of its choices.
        [documentlink] The field { $id } needs a list of different document IDs.
       *[other] The field { $id } needs a value of another type.
    }
# Of a custom field that names other documents.
link-to-itself = A document cannot have a link to itself.
custom-fields-form = Send a list of IDs, or an object with a value for each ID.
documents-not-unique = One of these documents does not exist, or it is there more than once.
no-quarter-turn = This must be a multiple of 90 degrees.
pages-missing = Name at least one page.
invalid-page-ranges = Use page numbers or ranges separated by commas, for example 1,2-4.
invalid-page-numbers = Give a list of whole page numbers starting at 1.
explicit-documents-needed = This operation needs a list of documents. It cannot use `all`.
# `doc` is the name of a field. It says to which new file a page belongs.
file-without-pages = No page has the number { $doc } in `doc`, but another one has a higher number. Each new file needs a page.
pages-of-one-document = The pages of only one document can change at a time.
# `doc` in the request puts the pages into several files.
version-of-one-file = A new version is one file, but the pages go into several files. Make new documents instead.
no-such-page =
    { $pages ->
        [one] There is no page { $page }. The document has { $pages } page.
       *[other] There is no page { $page }. The document has { $pages } pages.
    }
metadata-not-selected = Choose one of the selected documents as the source of the title, the tags and the other details.
two-documents-needed = Select at least two documents.
root-not-selected = You want to keep a document that is not in your selection. Choose one from the selection.
label-for-one-version = A label is possible only if exactly one document becomes a version.
not-a-main-document = One of these numbers belongs to a version. Select only main documents.
has-versions = A document with versions of its own cannot become a version. Its versions in the trash count too.
not-in-trash = One of these documents is not in the trash, or it is in the list more than once. A version whose document is in the trash too comes back or goes together with that document.
first-file-stays = The first file goes only together with its document.
# `documents` and `all` are names of fields.
documents-or-all = Name the `documents`, or set `all` to true.
# `objects`, `all`, `filters` and `permissions` are names of fields.
objects-or-all = Name the `objects`, or set `all` to true.
objects-not-unique = One of these objects does not exist, or it is there more than once. Nothing was changed.
filters-needed = `all` needs the `filters` too. An empty object finds everything.
# `name` is the name of the field.
permissions-empty = `{ $name }` is empty. Leave it out, or name who may see or change the objects.
# The client has named everything that may go. `expected_ids` is the name of the field.
more-than-expected = The deletion would take an object that is not in `expected_ids`, for example a tag that came below one of these in the meantime. Nothing was deleted.
# `delete` is the name of an operation.
expected-only-deleted = Only the operation `delete` can have this.
too-many-lists = One request can count the documents of { $most } lists.
excluded-without-all = `excluded_documents` works only together with `all`.
# `expected_count` and `all` are names of fields.
expected-without-all = `expected_count` works only together with `all`.
# The client has named the number of documents that the user saw.
other-count =
    { $expected ->
        [one] You have selected { $expected } document, but the selection has { $found } now. Nothing was changed.
       *[other] You have selected { $expected } documents, but the selection has { $found } now. Nothing was changed.
    }
# `name` is a parameter of the API, and `method` is the name of the operation.
parameter-missing = The operation { $method } needs the parameter `{ $name }`.
# `set_permissions` and `owner` are names of parameters.
permissions-or-owner = The operation set_permissions needs `set_permissions`, `owner` or both.
fields-to-add-wrong = `add_custom_fields` must be a list of IDs, or an object with an ID and a value for each field.
workflow-not-by-hand = Nobody can start this workflow by hand. It is turned off, or it has no trigger for this.
too-many-new-files = This would make { $count } new files, and { $most } is the limit for one request. Send several requests.
# `count` is the number of documents times the number of tags, custom fields, users, groups and links that each of them gets. A link counts twice.
too-many-rows = This is too much for one change: it would write { $count } tags, custom fields, links or permissions, and { $most } is the limit. Select fewer documents, or send several changes. A link counts twice, because it appears in both documents.
too-long-for-all = The new values are too long for one change. They need { $size } MiB in all selected documents together, and { $most } MiB is the limit. Select fewer documents, or send several changes.
stored-file-missing = The file of this document is missing on the server. The log of the server says where it must be.
stored-file-unreadable = The server cannot read the file of this document. Its log has the reason.
mail-sent = The mail is sent.
# The mail server refused the mail, or it did not answer.
mail-not-sent = The mail was not sent. The log of the server has the reason.
# The files of the documents that somebody wants to send in one mail.
mail-too-large = These documents are too large for a mail. All files together can have up to { $megabytes } MiB.
no-documents = This must be a list with at least one document.
too-many-for-mail = One mail can have { $most } documents at most.
# The field is a list of mail addresses with commas between them.
no-mail-addresses = “{ $address }” is not a mail address.
too-many-mail-addresses = One mail can go to { $most } addresses at most.
# Somebody wants the files of many documents as one ZIP file.
no-stored-file = The server has none of the files of these documents. Its log has the reasons.
too-many-downloads = You have { $most } downloads of many documents already. Wait for the end of one.
downloads-busy = Too many downloads of many documents run at the moment. Try again later.
download-failed = The server could not prepare the ZIP file. Its log has the reason.
# The first line of a text in the ZIP file. The next one names each missing file.
missing-files = The server could not read these files, so they are not in this ZIP file. Its log has the reasons.
# $name is the name that the file would have in the ZIP file.
missing-file = Document { $document }: { $name }
# Somebody makes a share link to several documents. The server packs them into one ZIP file.
document-twice = The document { $id } is in the list twice.
bundle-in-work = The server packs these documents at the moment. Wait until it has finished.
# For somebody without an account who opens such a link.
shared-file-not-ready = The server still packs the files of this share link. Try again in a few minutes.
no-shared-file = The files of this share link are not there at the moment. Ask the sender for a new link.
# A browser asked for a part of a file, and the part begins after its end.
file-part-outside =
    { $bytes ->
        [one] The file has only { $bytes } byte.
       *[other] The file has only { $bytes } bytes.
    }

## The API: uploads

one-file-only = Send only one file with a request.
# $header is the name of a header.
wrong-upload-key = The header { $header } must be there once, with 1 to { $characters } visible ASCII characters.
# Idempotency-Key is the name of a header. A client sends the same key when it
# repeats an upload.
upload-key-used = This user has sent another file with the same Idempotency-Key. This file was not stored.
file-too-large = The file is larger than { $bytes } bytes.
# The browser announced a file with $expected bytes, and $bytes arrived.
other-file-size =
    { $bytes ->
        [one] The file has { $bytes } byte and not { $expected }.
       *[other] The file has { $bytes } bytes and not { $expected }.
    }
# $media_type is a word such as video/mp4.
impossible-file-type = Depaper cannot import files of the type { $media_type }.
# A file of Word, Excel or PowerPoint.
office-needs-password = The file cannot be imported: the office file needs a password. Save it without one, and send it again.

# What a document does not have from its office file or its mail. The record of the import
# shows these texts. $names is a list from the file, and it ends with three dots
# if it is shorter than $count.
missing-letters =
    { $count ->
        [one] No font of the server has the letter { $names }. The pages show an empty box in its place.
       *[other] No font of the server has these { $count } letters, so the pages show empty boxes in their place: { $names }
    }
missing-pictures =
    { $count ->
        [one] A picture is not on the pages: { $names }
       *[other] { $count } pictures are not on the pages: { $names }
    }
# About a scan or a photo. The names are the numbers of the pages.
damaged-pages =
    { $count ->
        [one] The file is damaged. A part of page { $names } is missing or can be wrong, for example a number. Compare it with the original.
       *[other] The file is damaged. Parts of { $count } pages are missing or can be wrong, for example a number: { $names }. Compare them with the original.
    }
missing-last-pages = The file is damaged, and pages can be missing at its end. Compare the document with the original.
# About a mail. Depaper never loads a picture from an address in it.
pictures-on-servers =
    { $count ->
        [one] A picture of this mail is on a server on the internet. Depaper does not load it, so the pages do not show it.
       *[other] { $count } pictures of this mail are on servers on the internet. Depaper does not load them, so the pages do not show them.
    }
missing-slides =
    { $count ->
        [one] The file names a slide that it does not contain.
       *[other] The file names { $count } slides that it does not contain.
    }
missing-deleted-text = The text that is marked as deleted in the file is left out.
missing-comments = The comments are left out.
missing-text-boxes = Text boxes that are more than four times inside each other are left out.
missing-words =
    { $count ->
        [one] A word of the file is neither in the text nor on a page: { $names }
       *[other] { $count } words of the file are neither in the text nor on a page: { $names }
    }
# Such a file is a part of the text of a Word file, and has another format.
missing-inserted-files =
    { $count ->
        [one] A file of another format is inserted into the text, and its text or its pictures are not complete.
       *[other] { $count } files of another format are inserted into the text, and their text or their pictures are not complete.
    }
missing-results =
    { $count ->
        [one] A formula has no saved result, so its cell is empty.
       *[other] { $count } formulas have no saved results, so their cells are empty.
    }
# A program that writes such a file often puts 0 in the place of each result.
old-results =
    { $count ->
        [one] The result of a formula can be wrong. The file says that it has to be calculated again, and Depaper shows the saved one.
       *[other] The results of { $count } formulas can be wrong. The file says that they have to be calculated again, and Depaper shows the saved ones.
    }
# It can also be right, for example in a form that nobody has filled in yet.
empty-results =
    { $count ->
        [one] The result of the only formula is 0 or empty. If this is wrong, the program that wrote the file did not calculate it.
       *[other] The results of all { $count } formulas are 0 or empty. If this is wrong, the program that wrote the file did not calculate them.
    }
missing-sheets =
    { $count ->
        [one] A sheet that is no table is left out, for example a sheet with only a chart.
       *[other] { $count } sheets that are no tables are left out, for example sheets with only a chart.
    }
missing-cells =
    { $count ->
        [one] A cell of the table could not be read, and its value is missing.
       *[other] { $count } cells of the table could not be read, and their values are missing.
    }
chart-cell-limit = Depaper stopped reading chart data at its cell limit.
missing-controls = The form fields and the embedded objects of the table are left out.
missing-header-pictures = The pictures in the headers and footers of the table are left out.
missing-charts =
    { $count ->
        [one] A chart is not on the pages. Its title and its names are in the text.
       *[other] { $count } charts are not on the pages. Their titles and names are in the text.
    }
# Lines, arrows and other things that somebody drew on a table.
missing-shapes =
    { $count ->
        [one] A drawn shape is not on the pages.
       *[other] { $count } drawn shapes are not on the pages.
    }
# The numbers or signs before the entries of a list, for example the number of a
# paragraph in a contract.
missing-list-numbers =
    { $count ->
        [one] The number or the sign of an entry in a list is missing or can be wrong. Compare the pages with the original.
       *[other] The numbers or signs of { $count } entries in lists are missing or can be wrong. Compare the pages with the original.
    }
# "Conditional formatting" in Excel, for example a red cell for a number below 0.
missing-rules = Colors that depend on the values of the cells are left out.
missing-macros = The file has macros. Depaper does not run them, and they are only in the original.
missing-objects =
    { $count ->
        [one] An object is not on the pages as the file shows it, for example a chart, an inserted document, a 3D scene, a form field or a video.
       *[other] { $count } objects are not on the pages as the file shows them, for example charts, inserted documents, 3D scenes, form fields or videos.
    }
simple-formulas =
    { $count ->
        [one] A formula stands on the pages as one line of text.
       *[other] { $count } formulas stand on the pages as one line of text each.
    }
# A field is a place in a text that the office program fills, for example a date or
# the result of a formula.
empty-fields =
    { $count ->
        [one] A field is empty on the pages, for example a date or a calculated number. The file has no saved result for it.
       *[other] { $count } fields are empty on the pages, for example dates or calculated numbers. The file has no saved results for them.
    }
missing-parts =
    { $count ->
        [one] A part of the file is damaged, and what stands after the damage can be missing. Compare the pages with the original.
       *[other] { $count } parts of the file are damaged, and what stands after the damage can be missing. Compare the pages with the original.
    }
missing-mail-parts =
    { $count ->
        [one] A part of the mail was not read, because it is too deep inside other parts or because there are too many parts.
       *[other] { $count } parts of the mail were not read, because they are too deep inside other parts or because there are too many parts.
    }
# A character set says which letter each number in the mail is, for example UTF-8.
unknown-charsets =
    { $count ->
        [one] Letters of this mail can be wrong, because Depaper cannot read its character set: { $names }
       *[other] Letters of this mail can be wrong, because Depaper cannot read its character sets: { $names }
    }
# The three about a PDF file. The original is damaged too, so nobody can compare with it.
ends-too-early = The file ends too early, so pages or parts of them can be missing. Compare the document with the paper, or with another copy of the file.
damaged-pdf = The file is damaged, so pages or parts of them can be missing or wrong. Compare the document with the paper, or with another copy of the file.
unreadable-pages =
    { $found ->
        [one] The file says that it has { $said } pages, but only 1 of them can be read.
       *[other] The file says that it has { $said } pages, but only { $found } of them can be read.
    }
missing-not-known = Depaper could not check whether the document has all words of the file.
# About a new document. $count says how many workflows it is.
missing-workflows =
    { $count ->
        [one] A workflow did not run, because nobody can say whether its rule for the text fits this document. Check the owner and the permissions of the document. The log of the server has the name of the workflow.
       *[other] { $count } workflows did not run, because nobody can say whether their rules for the text fit this document. Check the owner and the permissions of the document. The log of the server has the names of the workflows.
    }
missing-other = Depaper could not read all of the file, so something can be missing or look different. Compare the pages with the original.
only-text-comments = The comments are only in the text, and not on the pages.
only-text-notes = The notes are only in the text, and not on the pages.
only-text-hidden-slides = The hidden slides are only in the text, and not on the pages.
only-text-hidden-sheets = The hidden sheets are only in the text, and not on the pages.
only-text-tables = Tables that are more than nine times inside each other are only in the text, and not on the pages.
covered-parts = Something with very many lines is in front of a photo on a slide. A part of the photo that nobody sees can still be in the archive file. Look at it before you share the document.
only-text-last-pages = The table has more than { $most } pages. The rest is only in the text.
only-text-words =
    { $count ->
        [one] A word of the text cannot be found on the pages: { $names }
       *[other] { $count } words of the text cannot be found on the pages: { $names }
    }
only-pages-words =
    { $count ->
        [one] A word is only on the pages, and the search does not find it: { $names }
       *[other] { $count } words are only on the pages, and the search does not find them: { $names }
    }

empty-file = The file cannot be imported: the file is empty.
# $reason is always English.
unusable-file = The file cannot be imported: { $reason }.
# UTF-8 is a way to store text.
too-many-imports = Too many of your files wait for their import. Try again later.
disk-full = The server has no space left for this file.
disk-full-for-change = The server has no space left for this change.
# $bytes is a setting of MariaDB. The text of a document is stored a second time
# for searches. The entry in the history has the old and the new text in one change.
text-too-long-for-database = The text is too long for the database. It takes less than { $bytes } bytes in one change. The text of a document counts twice, and the history keeps the old and the new text together.

## The API: tasks

# `tasks` and `all` are names of fields.
tasks-or-all = Send either `tasks` with a list of numbers, or `all` with true.
filters-without-all = `filters` works only together with `all`.
tasks-not-unique = A number in this list is there twice, or you see no task with it.
# Work in the background that a person starts, for example the check of all files.
job-needs-superuser = Only a superuser can start this work.
workflow-mail-admin = Only a superuser can configure a workflow that sends email.
workflow-webhook-admin = Only a superuser can configure a workflow that sends webhooks.
job-not-by-hand = Nobody can start this work by hand.
job-planned = This version of Depaper cannot do this work yet.

# The page for administrators with the log files of the server. The console is where the server runs.
log-unreadable = The server cannot read this log file. Its console has the reason.

## The search

# `text` and `title_search` are names of parameters.
two-searches = `text` and `title_search` do not work together. Use one of them.
invalid-similarity-source = Invalid more_like_id
mixed-similarity-search = Use more_like_id on its own, without text, title_search or query.
search-term-missing = Send the term parameter.
search-query-short = Enter at least three characters.
search-too-long = The text of a search can have at most { $characters } characters.
search-too-slow = This search takes too long. Use fewer words, or fewer of the wildcards * and ?.
# The next four are above the found documents.
index-checked = The search index has a problem, and the server checks it. This result can miss documents.
index-incomplete = The search index is not complete yet, and the server works on it. This result can miss documents.
index-broken = The search index has a problem, and the log of the server describes it. This result can miss documents.
index-behind = The search index does not have the last changes yet. This result can miss documents.

## Mistakes in the query language of the search. $field is the name of a field,
## such as created. The rest in quotation marks is what the user has typed. The
## words of the language, such as to and today, stay English.

query-brackets = More than { $brackets } brackets are open at one time.
query-range-open = { $field }: The range "{ $range }" has no closing bracket.
query-no-range = { $field }: "{ $text }" is not a range. Write [a to b].
query-range-of-text = { $field }: "{ $range }" is a range, and this field has a text. Ranges work for dates and numbers.
query-wildcard = { $field }: "{ $text }" has a wildcard, and this field allows complete words only.
query-number-too-large = { $field }: "{ $text }" is too large.
query-no-number = { $field }: "{ $text }" is not a whole number. Write for example 100, [100 to 200] or *.
query-no-date = { $field }: "{ $text }" is not a date. Write for example 2005, 2005-03, 2005-03-04, today, "last monday" or [2005 to 2009].
query-quotes-missing = { $field }: Write quotes around several words: { $field }:"{ $text }".
query-year-missing = { $field }: "{ $text }" needs a year, because the range ends with a year alone. Write for example [{ $text } { $year } to { $end }].

## The status of the system. Administrators read these texts, and programs that watch the
## server show them. None of them names an account, a document or a file.

status-database-silent = The database does not answer.
status-database-fails = The database gives an error. The log of the server has the reason.
status-not-known = Not known, because the database does not answer or needs too long.
ai-disabled = AI is off. Ask an administrator to enable it.
chat-no-content = I found no matching content in the index.
chat-failed = I could not answer this question.
ai-settings = Ask an administrator to check the model settings and the local approval for this service.
ai-service-failed = The model did not return usable suggestions. Try again or ask an administrator to check the service.
ai-service-timeout = The model took too long to answer. Try again later.
status-no-ai = This server has no AI index.
status-model-waiting = The AI index has not finished its first update.
status-model-failed = The AI index could not be updated. Check the embedding service and its local approval, then run document_llmindex update.
status-no-index = This server has no search index.
status-no-schedule = Scheduled mail fetching is off or has no accounts to check.
status-job-off = This server does not run this job.
status-programs-silent = The check for document programs did not finish in time.
status-index-silent = The search index did not respond in time.
status-index-compared = The search index is being compared with the archive.
status-index-behind = The search index is being updated: { $left } of { $all } documents are left.
status-index-fails = The search index does not get new changes. The log of the server has the reason.
status-no-queue = This server does no background tasks.
status-queue-fails = No background task starts, because the queue gets an error from the database. The log of the server has the reason.
status-queue-lock-lost = No background task starts, because the queue has lost its connection to the database.
status-queue-silent = The queue of the background tasks does not work anymore. Start the server again.
status-no-training = Depaper has not learned from the documents yet.
# $task is the number of a task in the list of tasks.
status-training-failed = The last training has failed. Task { $task } has the reason.
status-no-file-check = The files have not been checked yet.
status-file-check-failed = The last check of the files has failed. The log of the server has the reason, see also task { $task }.
status-file-check-errors =
    { $documents ->
        [one] The last check of the files has found errors in { $documents } document. The log of the server names them, see also task { $task }.
       *[other] The last check of the files has found errors in { $documents } documents. The log of the server names them, see also task { $task }.
    }
status-file-check-warnings =
    { $problems ->
        [one] The last check of the files has { $problems } warning. The log of the server has it, see also task { $task }.
       *[other] The last check of the files has { $problems } warnings. The log of the server has them, see also task { $task }.
    }
status-no-mail-fetch = The schedule has not fetched mails yet.
status-mail-fetch-failed = The last fetch of mails has failed. The log of the server has the reason, see also task { $task }.
status-no-mailbox =
    { $accounts ->
        [one] The only mail account has a problem. The log of the server has the reason, see also task { $task }.
       *[other] All { $accounts } mail accounts have a problem. The log of the server has the reasons, see also task { $task }.
    }
status-mailboxes-fail = { $failed } of { $accounts } mail accounts have a problem. The log of the server has the reasons, see also task { $task }.
status-imports-wait = Files wait for their import for more than an hour, and no import is running.
status-consumption-away = The consumption folder is missing or does not answer, so no file from it is imported.
status-folder-silent = The folder does not answer.
status-folder-gone = The folder is missing, or the server may not use it.
status-folder-read-only = The server cannot write into the folder.
status-folder-keeps-files = The server cannot delete files in the folder. So each file stays there after its import.
status-folder-full = Only { $megabytes } MB are free, and new files are refused.
status-folder-little = Only { $megabytes } MB are free.
# $program is a word of the program. Everything outside of the brackets is the text for a new one.
status-program-missing =
    { $program ->
        [file] The program "file" is missing. No document can be imported.
        [qpdf] The program "qpdf" is missing. Damaged PDF files and some forms cannot be imported.
        [tesseract] The program "tesseract" is missing. Scans and pictures cannot be imported.
        [pdfium] The library "pdfium" is missing. PDF files cannot be imported and have no thumbnails.
       *[other] The program "{ $program }" is missing.
    }

## Lists

# Two parts of a list inside of a sentence. $list can have several parts already.
list = { $list }, { $next }
