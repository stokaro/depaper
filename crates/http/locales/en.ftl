# The texts of the pages that the server writes itself, such as the sign-in
# page. English is the source of all texts. Every text is written for Depaper.
# The texts of the web interface are in web/locales.
#
# Comments tell translators where a text appears and what a placeholder means.
# The column of the page is narrow, so short sentences look best.

## Signing in

# Title of the page, and the text of its button.
sign-in = Sign in
sign-in-lead = Enter your user name and your password.
user-name = User name
password = Password
name-missing = Enter your user name.
password-missing = Enter your password.
# The page does not say which of the two is wrong.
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
share-link-missing = This share link does not exist.
share-link-expired = This share link has expired. Ask the sender for a new one.
# The user gave the right password, but not the code of the app in time.
sign-in-over = This sign-in is over. Enter your password again.
# "depaper createsuperuser" is a command. Do not translate it.
no-account-yet = This archive has no account yet. Create the first one with the command “depaper createsuperuser” on the server.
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
# PAPERLESS_URL and PAPERLESS_CSRF_TRUSTED_ORIGINS are names of settings.
unknown-origin = This page has another address than the server knows. An administrator can set the public address in PAPERLESS_URL, or add this origin to PAPERLESS_CSRF_TRUSTED_ORIGINS.

## Links to the sign-in page

to-sign-in = Go to the sign-in page
other-account = Use another account

## An account that is turned off

inactive = This account is not active
inactive-reason = You cannot sign in. Ask your administrator to turn the account on.

## Signing up

sign-up = Sign up
sign-up-closed = Nobody can sign up on this server. Ask your administrator for an account.

## A forgotten password

new-password = Get a new password
new-password-closed = This server cannot send mail, so there is no link for a new password. Ask your administrator to set one for you.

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
