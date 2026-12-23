## Signing in

sign-in = Anmelden
sign-in-lead = Geben Sie Ihren Benutzernamen und Ihr Passwort ein.
user-name = Benutzername
password = Passwort
name-missing = Geben Sie Ihren Benutzernamen ein.
password-missing = Geben Sie Ihr Passwort ein.
wrong-password = Der Benutzername oder das Passwort ist falsch.
too-many-attempts =
    { $minutes ->
        [one] Für dieses Konto gab es zu viele Versuche. Versuchen Sie es in { $minutes } Minute erneut.
       *[other] Für dieses Konto gab es zu viele Versuche. Versuchen Sie es in { $minutes } Minuten erneut.
    }

## Notices on the sign-in page

signed-out = Sie sind abgemeldet.
share-link-missing = Diesen Freigabelink gibt es nicht.
share-link-expired = Dieser Freigabelink ist abgelaufen. Bitten Sie den Absender um einen neuen.
sign-in-over = Diese Anmeldung ist beendet. Geben Sie Ihr Passwort noch einmal ein.
no-account-yet = Dieses Archiv hat noch kein Konto. Legen Sie das erste auf dem Server mit dem Befehl „depaper createsuperuser“ an.
passwords-off = Auf diesem Server ist die Anmeldung mit einem Passwort ausgeschaltet. Fragen Sie Ihren Administrator, wie Sie sich anmelden.

## The code after the password

enter-code = Code eingeben
code-lead = Sie melden sich als { $name } an. Den Code zeigt Ihre Authenticator-App.
code = Code
code-hint = Ohne die App können Sie einen Ihrer Wiederherstellungscodes verwenden. Jeder funktioniert einmal.
continue = Weiter
cancel = Abbrechen
code-missing = Geben Sie einen Code ein.
wrong-code = Dieser Code ist falsch oder wurde schon verwendet. Warten Sie auf den nächsten in der App, oder nehmen Sie einen anderen Wiederherstellungscode.

## Forms that the server refuses

cookie-missing = Ihr Browser hat das Cookie dieser Seite nicht gesendet. Erlauben Sie Cookies und versuchen Sie es erneut.
unknown-origin = Diese Seite hat eine andere Adresse, als der Server kennt. Ein Administrator kann die öffentliche Adresse in PAPERLESS_URL eintragen oder diese Herkunft in PAPERLESS_CSRF_TRUSTED_ORIGINS ergänzen.

## Links to the sign-in page

to-sign-in = Zur Anmeldung
other-account = Anderes Konto verwenden

## An account that is turned off

inactive = Dieses Konto ist nicht aktiv
inactive-reason = Sie können sich nicht anmelden. Bitten Sie Ihren Administrator, das Konto einzuschalten.

## Signing up

sign-up = Registrieren
sign-up-closed = Auf diesem Server kann sich niemand selbst registrieren. Bitten Sie Ihren Administrator um ein Konto.

## A forgotten password

new-password = Neues Passwort bekommen
new-password-closed = Dieser Server kann keine E-Mails senden, deshalb gibt es keinen Link für ein neues Passwort. Bitten Sie Ihren Administrator, eines für Sie festzulegen.

## Signing in with the account of another service, for example of the company

other-service = Mit einem anderen Dienst anmelden
other-service-off = Dieser Server arbeitet noch nicht mit anderen Diensten zusammen. Melden Sie sich mit Ihrem Benutzernamen und Ihrem Passwort an.
other-service-canceled = Sie haben die Anmeldung beim anderen Dienst abgebrochen und sind deshalb hier nicht angemeldet.
other-service-failed = Die Anmeldung beim anderen Dienst hat nicht funktioniert, deshalb sind Sie hier nicht angemeldet. Versuchen Sie es erneut, oder fragen Sie Ihren Administrator.

## Problems

problem = Das hat nicht funktioniert
server-busy = Im Moment melden sich viele an. Warten Sie ein paar Sekunden und versuchen Sie es erneut.
server-broken = Der Server hat ein Problem. Versuchen Sie es später erneut. Ein Administrator findet den Grund im Protokoll.
form-not-readable = Der Server konnte dieses Formular nicht lesen. Öffnen Sie die Seite noch einmal und wiederholen Sie Ihre Eingaben.
