## Signing in

sign-in = Anmelden
sign-in-with = Mit { $name } anmelden
link-service = Mein Konto mit { $name } verbinden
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
share-link-missing = Dieser Freigabelink funktioniert nicht. Bitten Sie den Absender um einen neuen.
sign-in-over = Diese Anmeldung ist beendet. Geben Sie Ihr Passwort noch einmal ein.
no-account-yet = Dieses Archiv hat noch kein Konto. Das erste darf alles. Legen Sie es an, bevor es jemand anderes tut.
address-confirmed = Ihre E-Mail-Adresse ist bestätigt.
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
sign-up-lead = Wählen Sie einen Namen und ein Passwort für Ihr Konto.
first-account = Erstes Konto anlegen
first-account-lead = Dieses Konto darf alles: Es verwaltet das Archiv und alle anderen Konten.
create-account = Konto anlegen
mail-address = E-Mail-Adresse
mail-address-hint = Das Feld kann leer bleiben. Mit einer Adresse können Sie sich selbst ein neues Passwort holen.
mail-address-missing = Geben Sie Ihre E-Mail-Adresse ein.
password-hint = Mindestens 8 Zeichen und nicht nur Ziffern. Vermeiden Sie häufige Wörter und Ihren Namen.
new-password-missing = Geben Sie das Passwort in beide Felder ein.
repeat-password = Passwort wiederholen
show-password = Passwort zeigen
show-repeated-password = Wiederholtes Passwort zeigen
passwords-differ = Die beiden Passwörter sind nicht gleich. Geben Sie sie noch einmal ein.
too-many-forms =
    { $minutes ->
        [one] Es gab zu viele Anfragen. Versuchen Sie es in { $minutes } Minute erneut.
       *[other] Es gab zu viele Anfragen. Versuchen Sie es in { $minutes } Minuten erneut.
    }
sign-up-closed = Auf diesem Server kann sich niemand selbst registrieren. Bitten Sie Ihren Administrator um ein Konto.

## Confirming a mail address

confirm-address = E-Mail-Adresse bestätigen
confirm-address-first = Sie bekommen eine E-Mail mit einem Link. Öffnen Sie ihn, bevor Sie sich anmelden. Wenn nichts ankommt, sehen Sie im Spam-Ordner nach oder fragen Sie Ihren Administrator.
confirm-address-lead = Gehört die Adresse { $email } Ihnen und zum Konto { $name }?
confirm = Bestätigen
confirm-address-over = Dieser Link funktioniert nicht oder nicht mehr. Vielleicht ist die Adresse schon bestätigt. Versuchen Sie, sich anzumelden.

## A forgotten password

new-password = Neues Passwort bekommen
new-password-lead = Geben Sie die E-Mail-Adresse Ihres Kontos ein. Sie bekommen eine E-Mail mit einem Link.
send-link = Link senden
link-sent = Sehen Sie in Ihr Postfach
link-sent-lead = Wenn ein Konto diese Adresse hat, ist eine E-Mail mit einem Link unterwegs. Der Link gilt eine Stunde. Wenn nichts ankommt, sehen Sie im Spam-Ordner nach oder fragen Sie Ihren Administrator.
choose-password = Neues Passwort wählen
choose-password-lead = Das ist das neue Passwort für das Konto { $name }.
save-password = Passwort speichern
password-saved = Ihr neues Passwort ist gespeichert
password-saved-lead = Alle Geräte sind abgemeldet. Melden Sie sich mit dem neuen Passwort an.
link-over = Dieser Link funktioniert nicht mehr
link-over-lead = Jeder Link funktioniert einmal und eine Stunde lang. Fordern Sie einen neuen an.
ask-for-link = Neuen Link anfordern
new-password-closed = Dieser Server kann keine E-Mails senden, deshalb gibt es keinen Link für ein neues Passwort. Bitten Sie Ihren Administrator, eines für Sie festzulegen.

## Mails about accounts

mail-new-password-subject = Neues Passwort wählen
mail-new-password =
    Jemand hat in { $title } ein neues Passwort für Ihr Konto angefordert.

    Wenn Sie das waren, öffnen Sie diesen Link und wählen Sie eines:

    { $link }

    Die Seite zeigt Ihren Benutzernamen. Der Link funktioniert einmal und eine Stunde lang. Wenn Sie es nicht waren, können Sie diese E-Mail ignorieren. Ihr Passwort bleibt gleich.
mail-no-account-subject = Kein Konto mit dieser Adresse
mail-no-account =
    Jemand hat in { $title } diese E-Mail-Adresse eingegeben, um ein neues Passwort zu bekommen. Kein aktives Konto dort hat diese Adresse.

    Wenn Sie das waren, versuchen Sie eine andere Adresse oder fragen Sie Ihren Administrator. Wenn nicht, können Sie diese E-Mail ignorieren.
mail-address-changed = Ihre E-Mail-Adresse wurde geändert
mail-password-changed = Ihr Passwort wurde geändert
mail-token-created = Für Ihr Konto wurde ein neues API-Token erstellt
mail-second-factor-off = Der zweite Faktor für Ihr Konto wurde deaktiviert
mail-unknown-address = unbekannt
mail-account-change =
    { $event }.
    Zeitpunkt: { $time }
    IP-Adresse: { $address }

    Wenn Sie diese Änderung nicht vorgenommen haben, setzen Sie Ihr Passwort über den Link für vergessene Passwörter auf der Anmeldeseite zurück oder bitten Sie Ihren Administrator um Hilfe. Erstellen Sie ein neues API-Token, um andere Apps zu trennen.

mail-confirm-subject = E-Mail-Adresse bestätigen
mail-confirm =
    Jemand hat diese E-Mail-Adresse bei einem Konto in { $title } eingetragen.

    Wenn Sie das waren, öffnen Sie diesen Link, um die Adresse zu bestätigen:

    { $link }

    Der Link gilt drei Tage. Wenn Sie es nicht waren, können Sie diese E-Mail ignorieren.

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

## The API: the server and the whole request

not-found = Nicht gefunden.
server-problem = Der Server hat ein Problem. Der Grund steht in seinem Protokoll.
unknown-host = Dieser Server hat einen anderen Namen. Ein Administrator kann diesen Hostnamen in PAPERLESS_ALLOWED_HOSTS ergänzen.
wrong-host = Der Header Host ist nicht richtig.
no-such-file = Diese Datei gibt es nicht.
interface-missing = Dieser Server hat keine Dateien der Weboberfläche. Die API ist unter /api/.
impossible-method = Die Methode { $method } ist hier nicht möglich.
answer-formats = Der Server kann mit { $formats } antworten.
api-versions = Der Server hat die Versionen 9 und 10 der API.
release-version = Geben Sie eine Versionsnummer ein, zum Beispiel 0.1.0.
too-many-requests =
    { $seconds ->
        [one] Zu viele Anfragen. Versuchen Sie es in { $seconds } Sekunde erneut.
       *[other] Zu viele Anfragen. Versuchen Sie es in { $seconds } Sekunden erneut.
    }
server-overloaded = Der Server hat im Moment zu viel zu tun, und es hat sich nichts geändert. Warten Sie ein paar Sekunden und versuchen Sie es erneut.
database-away = Der Server erreicht seine Datenbank nicht, und es hat sich nichts geändert. Versuchen Sie es später erneut. Den Grund findet ein Administrator im Protokoll.
passwords-busy = Der Server prüft im Moment viele Passwörter. Versuchen Sie es später erneut.
searches-busy = Im Moment laufen zu viele langsame Suchen. Versuchen Sie es später erneut.
too-many-pages = Sie haben { $most } Seiten dieses Servers geöffnet, und weitere bekommen keine Live-Nachrichten. Schließen Sie einige, die Sie nicht brauchen.
too-many-connections = Der Server hat im Moment zu viele offene Verbindungen. Versuchen Sie es später erneut.
too-slow =
    { $seconds ->
        [one] Der Server braucht dafür mehr als { $seconds } Sekunde. Verwenden Sie weniger Wörter oder Filter, oder versuchen Sie es später erneut.
       *[other] Der Server braucht dafür mehr als { $seconds } Sekunden. Verwenden Sie weniger Wörter oder Filter, oder versuchen Sie es später erneut.
    }

## The API: who sends a request

credential-missing = Diese Anfrage braucht Zugangsdaten, zum Beispiel ein API-Token.
wrong-authorization = Der Header Authorization ist nicht richtig.
wrong-token = Das API-Token ist falsch, oder sein Benutzer ist nicht aktiv.
token-needed = Dieses Konto braucht einen zweiten Faktor. Verwenden Sie ein API-Token.
wrong-csrf-token = Der Header X-CSRFToken muss den Wert des CSRF-Cookies haben.
name-or-password-missing = Der Benutzername oder das Passwort fehlt.

## The API: rights

permission-needed = Dafür brauchen Sie das Recht { $permission }.
staff-needed = Das können nur Mitarbeiter sehen.
object-not-allowed = Ihre Rechte für dieses Objekt erlauben das nicht.
changed-meanwhile = Jemand anders hat dieses Dokument inzwischen gespeichert. Es wurde nichts geändert. Lesen Sie das Dokument neu und wiederholen Sie die Änderung.
choice-missing = Das Feld hat eine Auswahl, die weder in der Liste noch in `removed_options` steht. Ihre Dokumente würden den Wert verlieren, deshalb wurde nichts geändert. Lesen Sie das Feld neu und wiederholen Sie die Änderung.
document-hidden = Sie können dieses Dokument nicht sehen.
history-off = Dieses Archiv zeichnet keinen Verlauf der Änderungen auf.
tags-of-others = Unter diesem Schlagwort sind Schlagwörter anderer Benutzer, die Sie nicht löschen können. Es wurde nichts gelöscht.
lower-tags-of-others = Unter einem dieser Schlagwörter ist ein Schlagwort eines anderen Benutzers, und Ihre Rechte dafür erlauben das nicht. Es wurde nichts geändert.
objects-not-allowed = Ihre Rechte für eines dieser Objekte erlauben das nicht. Es wurde nichts geändert.
permission-not-own = Sie können das Recht { $permission } nicht geben, weil Sie es selbst nicht haben.
superuser-protected = Nur ein Superuser kann einen Superuser ändern oder löschen.
ranks-protected = Nur ein Superuser kann ändern, wer Superuser oder Mitarbeiter ist.
group-has-more-rights = Eine Gruppe in der Liste hat Rechte für Objekte, die Sie nicht haben. Deshalb können Sie niemanden in diese Gruppe aufnehmen.
user-has-more-rights = Dieser Benutzer hat Rechte, die Sie nicht haben, zum Beispiel für eigene Dokumente. Deshalb können Sie das Passwort, die E-Mail-Adresse und den Benutzernamen nicht festlegen und das Konto nicht einschalten.

## The API: the content of a request

content-types = Der Inhaltstyp muss { $json }, { $form } oder { $parts } sein.
content-type-only = Der Inhaltstyp muss { $expected } sein.
content-too-large = Der Inhalt ist größer als { $bytes } Bytes.
content-incomplete = Der Inhalt ist nicht vollständig.
content-stopped = Der Rest des Inhalts ist nicht angekommen.
file-name-not-readable = Der Name der Datei ist nicht lesbar. Senden Sie ihn in UTF-8 oder ISO-8859-1.
content-no-json = Der Inhalt ist kein richtiges JSON: Zeile { $line }, Spalte { $column }.
content-no-object = Der Inhalt muss ein Objekt mit Feldern sein.
content-no-form = Der Inhalt ist kein richtiges Formular in mehreren Teilen.
content-no-upload = Der Inhalt ist kein vollständiges und richtiges Formular in mehreren Teilen.
fields-too-large = Die Felder haben mehr als { $bytes } Bytes.

## The API: one field of a request. The interface shows these below the field.

field-required = Dieses Feld ist erforderlich.
field-unknown = Dieses Feld gibt es nicht.
field-null = Dieses Feld kann nicht null sein.
field-empty = Dieses Feld kann nicht leer sein.
no-text = Das muss ein Text sein.
text-too-long = Dieser Text hat mehr als { $characters } Zeichen.
character-zero = Das Zeichen 0 ist nicht möglich.
no-mail-address = Das ist keine E-Mail-Adresse.
no-boolean = Das muss true oder false sein.
no-choice = Das ist keiner der möglichen Werte.
no-id = Das muss die ID eines Objekts sein, eine ganze Zahl.
no-whole-number = Das muss eine ganze Zahl sein.
number-out-of-range = Das muss eine Zahl von { $first } bis { $last } sein.
no-time = Das ist kein Zeitpunkt, zum Beispiel 2026-12-31T23:59:59+01:00.
no-date = Das ist kein Datum, zum Beispiel 2026-12-31.
no-file = Das ist keine Datei.
no-json = Das ist kein richtiges JSON.
no-object = Das muss ein Objekt sein.
no-list = Das muss eine Liste sein.

## The API: a filter of a list

filter-no-boolean = Das muss `true` oder `false` sein.
filter-no-numbers = Das müssen ganze Zahlen mit Kommas sein.
filter-unknown = Diesen Filter gibt es nicht.
filter-empty = Dieser Filter hat keinen Wert.
filter-wrong-type = Das muss ein Text, eine Zahl, true, false oder eine Liste von Zahlen sein.
too-many-words = Das hat mehr als { $words } Wörter. Anführungszeichen halten Wörter zusammen.
too-many-fields = Eine Liste kann nach höchstens { $fields } eigenen Feldern sortiert sein.

## The API: a query for the values of custom fields, for example ["Amount", "gt", 100]

no-field-query = Das muss eine Liste sein: [Feld, Operator, Wert], ["AND", [Abfrage, ...]], ["OR", [Abfrage, ...]] oder ["NOT", Abfrage].
no-logical-word = Eine Liste mit zwei Teilen beginnt mit AND, OR oder NOT.
no-queries = Das muss eine Liste mit mindestens einer Abfrage sein.
query-too-deep = Diese Abfrage hat mehr als { $levels } Ebenen.
too-many-conditions = Diese Abfrage hat mehr als { $conditions } Bedingungen.
no-field-of-query = Das muss die ID oder der Name eines eigenen Feldes sein.
no-operator-of-field = Ein Feld vom Typ { $kind } hat diesen Operator nicht.
no-number = Das muss eine Zahl sein.
no-date-of-query = Das ist kein Datum, zum Beispiel 2026-12-31, today, -1 week oder in 30 days.
no-range = Das muss eine Liste mit dem ersten und dem letzten Wert sein.
too-many-values = Diese Abfrage hat mehr als { $values } Werte.

## The API: other objects in a field

missing-object =
    { $kind ->
        [correspondent] Es gibt keinen Korrespondenten mit der ID { $id }.
        [customfield] Es gibt kein eigenes Feld mit der ID { $id }.
        [document] Es gibt kein Dokument mit der ID { $id }.
        [documenttype] Es gibt keine Dokumentart mit der ID { $id }.
        [group] Es gibt keine Gruppe mit der ID { $id }.
        [storagepath] Es gibt keinen Speicherpfad mit der ID { $id }.
        [tag] Es gibt kein Schlagwort mit der ID { $id }.
        [user] Es gibt keinen Benutzer mit der ID { $id }.
       *[other] Es gibt kein Objekt mit der ID { $id }.
    }
repeated-id =
    { $kind ->
        [group] Die ID einer Gruppe kommt in einer Liste mehr als einmal vor.
       *[user] Die ID eines Benutzers kommt in einer Liste mehr als einmal vor.
    }
missing-permission = Es gibt kein Recht „{ $permission }“.
missing-column = Es gibt keine Spalte „{ $column }“.
too-many-columns = Eine gespeicherte Ansicht kann höchstens { $most } Spalten haben.

## The API: mail accounts and mail rules

mail-account-name-taken = Ein anderes Mailkonto hat diesen Namen.
password-of-other-server = Geben Sie das Passwort noch einmal ein. Das gespeicherte gilt nur für den Server, den Port und die Sicherheit, für die es eingegeben wurde.
password-unreadable = Niemand kann das gespeicherte Passwort mehr lesen, weil sich der geheime Schlüssel von Depaper geändert hat. Geben Sie es noch einmal ein.
mail-login-refused = Der Mailserver hat den Benutzernamen oder das Passwort nicht angenommen.
mail-server-failed = Depaper kann sich bei diesem Mailserver nicht anmelden. Prüfen Sie den Server, den Port und die Sicherheit. Der Grund steht im Protokoll von Depaper.
mail-server-unwilling = Der Mailserver nimmt die Anmeldung nicht an und nennt einen anderen Grund als ein falsches Passwort. Er steht im Protokoll von Depaper. Manche Anbieter verlangen ein Passwort, das Sie nur für Depaper anlegen.
mail-server-needs-encryption = Dieser Mailserver nimmt kein Passwort ohne Verschlüsselung an. Wählen Sie TLS oder STARTTLS.
mail-server-not-trusted = Depaper vertraut dem Zertifikat dieses Mailservers nicht. Es kann abgelaufen sein, für einen anderen Namen gelten oder von einer Stelle kommen, die Depaper nicht kennt. Ein Administrator kann die Stelle Ihres eigenen Servers hinzufügen.
action-without-parameter = Diese Aktion braucht einen Wert im Feld action_parameter: den Ordner oder das Schlüsselwort.
workflow-name-taken = Ein anderer Workflow hat diesen Namen.
consumption-without-filter = Dieser Auslöser braucht einen Filter für den Namen oder den Pfad der Datei oder eine E-Mail-Regel.
email-missing = Diese Aktion braucht eine E-Mail in „email“ mit einem Betreff, einem Text und einem Empfänger.
webhook-missing = Diese Aktion braucht eine Adresse in „webhook“.
passwords-missing = Diese Aktion braucht eine Liste mit mindestens einem Passwort, und keines darf leer sein.
suggestion-fields-missing = Diese Aktion braucht mindestens eines dieser Felder und keine anderen: { $fields }.
suggestions-without-trigger = Vorschläge eines Sprachmodells brauchen einen Auslöser, der nicht der Beginn eines Imports ist.
ocr-without-trigger = Diese Aktion braucht einen Auslöser für den Beginn eines Imports.
secrets-incomplete = Geben Sie alle diese Werte noch einmal ein. Sternchen stehen nur für die gespeicherten Werte, und Header gelten nur für die Adresse, für die sie eingegeben wurden.
wrong-headers = Ein Header hat einen Namen ohne Leerzeichen und einen Wert ohne Zeilenumbruch. Beide zusammen haben höchstens 8.000 Zeichen.
wrong-params = Die Parameter sind ein Objekt mit Namen, und jeder Wert ist ein Text, eine Zahl, true oder false.
wrong-web-address = Geben Sie eine vollständige Adresse mit http:// oder https:// ein.
wrong-field-ids = Die Namen in diesem Objekt müssen die IDs von eigenen Feldern sein.
unknown-mail-color = Diese Farbe gibt es in Apple Mail nicht. Es gibt: { $colors }

## The API: tags, correspondents, document types and storage paths

name-taken = Ein Objekt mit diesem Namen und diesem Eigentümer gibt es schon.
names-taken = Nach dieser Änderung hätte ein Eigentümer zwei Objekte mit demselben Namen. Es wurde nichts geändert.
ocr-outside-page = Die ganze Zone muss auf die Seite passen.
ocr-duplicate-zone = Geben Sie jeder Zone einen anderen Namen.
ocr-field = Nur eine Zone für ein eigenes Feld darf ein Feld angeben. Wählen Sie weder eine Auswahl noch einen Dokumentverweis.
ocr-zone-page = Geben Sie eine Seitenzahl ab 1 ein oder -1 für die letzte Seite.
ocr-format-key = Geben Sie nur für ein Feld, das eine Zone ausfüllt, ein Format an.
ocr-formats-too-long = Die Formate dürfen zusammen als JSON in MariaDB höchstens 65.535 Bytes belegen.
ocr-date-format = Geben Sie ein Format mit Tag, Monat und Jahr ein, zum Beispiel %d.%m.%Y.
wrong-expression = Das ist kein regulärer Ausdruck, den Depaper verwenden kann: { $reason }
wrong-color = Eine Farbe hat die Form #RRGGBB, zum Beispiel #a6cee3.
wrong-template = Diese Vorlage kann nicht verwendet werden: { $reason }
template-outside = Diese Vorlage führt aus dem Ordner der Dokumente hinaus.
own-parent = Ein Schlagwort kann nicht unter sich selbst stehen.
parent-below = Das übergeordnete Schlagwort steht unter diesem Schlagwort.
too-many-levels = Schlagwörter können höchstens { $levels } Ebenen haben.

## The API: accounts and groups

user-name-taken = Ein anderer Benutzer hat diesen Namen.
mail-address-taken = Ein anderer Benutzer hat diese E-Mail-Adresse.
group-name-taken = Eine andere Gruppe hat diesen Namen.
wrong-user-name = Ein Name hat höchstens 150 Zeichen: Buchstaben, Ziffern und @ . + - _
last-superuser = Das ist der einzige aktive Superuser. Machen Sie zuerst ein anderes Konto zum Superuser.
user-has-objects = Diesem Benutzer gehören Objekte: { $objects }. Auch Dokumente im Papierkorb zählen. Ohne Eigentümer könnten andere Benutzer sie sehen. Geben Sie sie zuerst jemand anderem, oder behalten Sie das Konto und schalten Sie es aus.
user-gets-documents =
    { $count ->
        [one] Ein Workflow gibt diesem Benutzer Dokumente. Ohne den Benutzer hätten neue Dokumente keinen Eigentümer, und andere Benutzer könnten sie sehen. Ändern Sie zuerst den Workflow, oder behalten Sie das Konto und schalten Sie es aus. Auch ein ausgeschalteter Workflow zählt.
       *[other] { $count } Workflows geben diesem Benutzer Dokumente. Ohne den Benutzer hätten neue Dokumente keinen Eigentümer, und andere Benutzer könnten sie sehen. Ändern Sie zuerst die Workflows, oder behalten Sie das Konto und schalten Sie es aus. Auch ausgeschaltete Workflows zählen.
    }
owned-objects =
    { $kind ->
        [correspondent] Korrespondenten ({ $count })
        [document] Dokumente ({ $count })
        [documenttype] Dokumentarten ({ $count })
        [mailaccount] E-Mail-Konten ({ $count })
        [mailrule] E-Mail-Regeln ({ $count })
        [ocrtemplate] OCR-Vorlagen ({ $count })
        [paperlesstask] Aufgaben ({ $count })
        [savedview] gespeicherte Ansichten ({ $count })
        [sharelink] Freigabelinks ({ $count })
        [sharelinkbundle] Pakete von Freigabelinks ({ $count })
        [storagepath] Speicherpfade ({ $count })
        [tag] Schlagwörter ({ $count })
       *[other] Objekte ({ $count })
    }
password-not-saved = Das Passwort wurde nicht gespeichert.
password-too-short = Ein Passwort braucht mindestens 8 Zeichen.
password-only-digits = Ein Passwort braucht noch etwas anderes als Ziffern.
password-common = Viele Menschen verwenden dieses Passwort. Wählen Sie ein anderes.
password-similar = Dieses Passwort ist dem Namen oder der E-Mail-Adresse zu ähnlich.
second-factor-is-on = Dieses Konto hat schon eine Authenticator-App. Schalten Sie sie zuerst aus.
wrong-app-secret = Das ist kein Schlüssel für eine Authenticator-App. Fordern Sie einen neuen an.
second-factor-protected = Nur ein Superuser kann den zweiten Faktor eines anderen Kontos ausschalten.
name-too-long-for-picture = Ihr Benutzername ist zu lang für einen QR-Code.
link-unknown = Sie haben kein verknüpftes Konto mit dieser Nummer.
last-way-to-sign-in = Nur damit können Sie sich anmelden. Legen Sie zuerst ein Passwort fest.
last-provider = Lassen Sie dieses Konto verbunden. Die Anmeldung mit Passwort ist in der Weboberfläche deaktiviert.

## The API: custom fields

field-name-taken = Ein anderes eigenes Feld hat diesen Namen.
field-type-in-use = Dokumente haben Werte in diesem Feld, auch solche im Papierkorb. Deshalb kann sich sein Typ nicht ändern. Legen Sie ein neues Feld an.
wrong-currency = Die Währung in `{ $setting }` muss 3 Zeichen haben.
choices-missing = Dieser Typ braucht eine Liste von Auswahlmöglichkeiten in `{ $setting }`, mit mindestens einem Eintrag.
choice-without-label = Jede Auswahlmöglichkeit braucht einen Text in `label`.
choice-id-no-text = Die `id` einer Auswahlmöglichkeit muss ein Text sein.
choice-id-twice = Zwei Auswahlmöglichkeiten haben die ID { $id }.

## The API: the application configuration

number-too-small = Das muss eine Zahl sein, und mindestens { $first }.
no-web-address = Das muss eine Adresse mit http oder https und einem Host sein, zum Beispiel https://ai.example.test/v1.
model-public-address = Die Adresse des Modelldienstes muss ausschließlich auf öffentliche IP-Adressen verweisen.
ocr-base-address = Geben Sie die Basisadresse des OCR-Dienstes ohne Zugangsdaten, Abfrage oder Fragment ein.
ocr-public-address = Die Adresse des OCR-Dienstes muss ausschließlich auf öffentliche IP-Adressen verweisen.
ocr-key-for-service = Geben Sie den Schlüssel für diesen OCR-Dienst ein. Der bisherige Schlüssel gehört zu einer anderen Adresse.
ocr-service-changed = Der OCR-Dienst oder sein Schlüssel wurde geändert. Laden Sie die Einstellungen neu und versuchen Sie es erneut.
no-object-with-texts = Das muss ein Objekt sein, und alle seine Werte müssen Texte sein.
wrong-recognition-language = „{ $language }“ nennt keine Sprachen von Tesseract. Schreiben Sie zum Beispiel deu, oder deu+eng für zwei Sprachen.
wrong-option = Die Option { $option } ist nicht möglich: { $reason }.
logo-is-no-file = Senden Sie das Logo als Datei, in einem Formular mit mehreren Teilen.
file-name-too-long = Der Name der Datei hat mehr als { $characters } Zeichen.
no-logo = Ein Logo muss eine Datei vom Typ JPEG, PNG, GIF oder SVG sein.
logo-too-large = Dieses Bild hat mehr als { $pixels } Pixel. Ein Administrator kann die Grenze in PAPERLESS_MAX_IMAGE_PIXELS festlegen.
unusable-logo = Diese Datei kann nicht das Logo sein: { $reason }.

## The API: documents

title-too-long = Ein Titel hat höchstens { $characters } Zeichen.
serial-number-range = Eine Archivnummer ist eine Zahl von 0 bis { $last }.
serial-number-taken = Ein anderes Dokument hat diese Archivnummer.
serial-number-in-trash = Ein Dokument im Papierkorb hat diese Archivnummer. Stellen Sie das Dokument wieder her, oder entfernen Sie es endgültig.
custom-field-value =
    { $kind ->
        [string] Das Feld { $id } braucht einen Text mit höchstens 128 Zeichen.
        [longtext] Das Feld { $id } braucht einen Text.
        [url] Das Feld { $id } braucht einen Link mit einem Schema, zum Beispiel https://example.test/.
        [date] Das Feld { $id } braucht ein Datum in der Form JJJJ-MM-TT.
        [boolean] Das Feld { $id } braucht true oder false.
        [integer] Das Feld { $id } braucht eine ganze Zahl von -2147483648 bis 2147483647.
        [float] Das Feld { $id } braucht eine Zahl.
        [monetary] Das Feld { $id } braucht einen Betrag wie 11.10 oder EUR11.10.
        [select] Das Feld { $id } braucht die ID einer seiner Auswahlmöglichkeiten.
        [documentlink] Das Feld { $id } braucht eine Liste verschiedener Dokument-IDs.
       *[other] Das Feld { $id } braucht einen Wert von einem anderen Typ.
    }
link-to-itself = Ein Dokument kann keinen Link auf sich selbst haben.
custom-fields-form = Senden Sie eine Liste von IDs oder ein Objekt mit einem Wert für jede ID.
documents-not-unique = Eines dieser Dokumente gibt es nicht, oder es ist mehr als einmal in der Liste.
no-quarter-turn = Das muss ein Vielfaches von 90 Grad sein.
pages-missing = Nennen Sie mindestens eine Seite.
invalid-page-ranges = Geben Sie Seitenzahlen oder Bereiche durch Kommas getrennt an, zum Beispiel 1,2-4.
invalid-page-numbers = Geben Sie eine Liste mit ganzen Seitenzahlen ab 1 an.
explicit-documents-needed = Dieser Vorgang braucht eine Liste von Dokumenten. Er lässt `all` nicht zu.
file-without-pages = Keine Seite hat in `doc` die Nummer { $doc }, aber eine andere hat eine höhere. Jede neue Datei braucht eine Seite.
pages-of-one-document = Es können immer nur die Seiten von einem Dokument geändert werden.
version-of-one-file = Eine neue Version ist eine einzige Datei, die Seiten sind aber auf mehrere Dateien verteilt. Erstellen Sie stattdessen neue Dokumente.
no-such-page =
    { $pages ->
        [one] Es gibt keine Seite { $page }. Das Dokument hat { $pages } Seite.
       *[other] Es gibt keine Seite { $page }. Das Dokument hat { $pages } Seiten.
    }
metadata-not-selected = Wählen Sie eines der markierten Dokumente als Quelle für den Titel, die Tags und die anderen Angaben.
two-documents-needed = Wählen Sie mindestens zwei Dokumente aus.
root-not-selected = Sie wollen ein Dokument behalten, das nicht zu Ihrer Auswahl gehört. Wählen Sie eines aus der Auswahl.
label-for-one-version = Eine Bezeichnung geht nur, wenn genau ein Dokument zur Version wird.
not-a-main-document = Eine dieser Nummern gehört zu einer Version. Wählen Sie nur Hauptdokumente aus.
has-versions = Ein Dokument mit eigenen Versionen kann keine Version werden. Auch seine Versionen im Papierkorb zählen.
not-in-trash = Eines dieser Dokumente ist nicht im Papierkorb, oder es ist mehr als einmal in der Liste. Eine Version, deren Dokument auch im Papierkorb liegt, kommt nur zusammen mit diesem Dokument zurück und geht auch nur mit ihm.
first-file-stays = Die erste Datei geht nur zusammen mit ihrem Dokument.
documents-or-all = Nennen Sie die Dokumente in `documents`, oder setzen Sie `all` auf true.
objects-or-all = Nennen Sie die Objekte in `objects`, oder setzen Sie `all` auf true.
objects-not-unique = Eines dieser Objekte gibt es nicht, oder es ist mehr als einmal in der Liste. Es wurde nichts geändert.
filters-needed = `all` braucht auch die `filters`. Ein leeres Objekt findet alles.
permissions-empty = `{ $name }` ist leer. Lassen Sie es weg, oder nennen Sie, wer die Objekte sehen oder ändern darf.
# The client has named everything that may go. `expected_ids` is the name of the field.
more-than-expected = Es würde auch ein Objekt gelöscht, das nicht in `expected_ids` steht, zum Beispiel ein Schlagwort, das inzwischen unter einem von diesen liegt. Es wurde nichts gelöscht.
# `delete` is the name of an operation.
expected-only-deleted = Das gibt es nur für die Operation `delete`.
too-many-lists = Eine Anfrage kann die Dokumente von { $most } Listen zählen.
excluded-without-all = `excluded_documents` funktioniert nur zusammen mit `all`.
expected-without-all = `expected_count` funktioniert nur zusammen mit `all`.
other-count =
    { $expected ->
        [one] Sie haben { $expected } Dokument ausgewählt, die Auswahl hat jetzt aber { $found }. Es wurde nichts geändert.
       *[other] Sie haben { $expected } Dokumente ausgewählt, die Auswahl hat jetzt aber { $found }. Es wurde nichts geändert.
    }
parameter-missing = Die Operation { $method } braucht den Parameter `{ $name }`.
permissions-or-owner = Die Operation set_permissions braucht `set_permissions`, `owner` oder beides.
fields-to-add-wrong = `add_custom_fields` muss eine Liste von IDs sein, oder ein Objekt mit einer ID und einem Wert für jedes Feld.
workflow-not-by-hand = Diesen Workflow kann niemand von Hand starten. Er ist ausgeschaltet, oder er hat keinen Auslöser dafür.
too-many-new-files = Dabei würden { $count } neue Dateien entstehen, mit einer einzigen Anfrage sind höchstens { $most } möglich. Teilen Sie die Änderung auf mehrere Anfragen auf.
too-many-rows = Das ist zu viel für eine einzige Änderung: Sie würde { $count } Tags, benutzerdefinierte Felder, Verknüpfungen oder Berechtigungen schreiben, möglich sind höchstens { $most }. Wählen Sie weniger Dokumente aus, oder teilen Sie die Änderung auf. Eine Verknüpfung zählt doppelt, weil sie in beiden Dokumenten steht.
too-long-for-all = Die neuen Werte sind zu lang für eine einzige Änderung. In allen ausgewählten Dokumenten zusammen brauchen sie { $size } MiB, möglich sind höchstens { $most } MiB. Wählen Sie weniger Dokumente aus, oder teilen Sie die Änderung auf.
stored-file-missing = Die Datei dieses Dokuments fehlt auf dem Server. Im Protokoll des Servers steht, wo sie sein muss.
stored-file-unreadable = Der Server kann die Datei dieses Dokuments nicht lesen. Der Grund steht in seinem Protokoll.
mail-sent = Die E-Mail ist verschickt.
mail-not-sent = Die E-Mail wurde nicht verschickt. Der Grund steht im Protokoll des Servers.
mail-too-large = Diese Dokumente sind zu groß für eine E-Mail. Alle Dateien zusammen können bis zu { $megabytes } MiB haben.
no-documents = Das muss eine Liste mit mindestens einem Dokument sein.
too-many-for-mail = Eine E-Mail kann höchstens { $most } Dokumente haben.
no-mail-addresses = „{ $address }“ ist keine E-Mail-Adresse.
too-many-mail-addresses = Eine E-Mail kann an höchstens { $most } Adressen gehen.
no-stored-file = Der Server hat keine der Dateien dieser Dokumente. Die Gründe stehen in seinem Protokoll.
too-many-downloads = Sie laden schon { $most }-mal viele Dokumente herunter. Warten Sie, bis ein Download fertig ist.
downloads-busy = Im Moment laufen zu viele Downloads mit vielen Dokumenten. Versuchen Sie es später erneut.
download-failed = Der Server konnte die ZIP-Datei nicht erstellen. Der Grund steht in seinem Protokoll.
missing-files = Der Server konnte diese Dateien nicht lesen, deshalb fehlen sie in dieser ZIP-Datei. Die Gründe stehen in seinem Protokoll.
missing-file = Dokument { $document }: { $name }
document-twice = Das Dokument { $id } steht zweimal in der Liste.
bundle-in-work = Der Server packt diese Dokumente gerade. Warten Sie, bis er fertig ist.
shared-file-not-ready = Der Server packt die Dateien dieses Freigabelinks noch. Versuchen Sie es in einigen Minuten erneut.
no-shared-file = Die Dateien dieses Freigabelinks sind im Moment nicht da. Bitten Sie den Absender um einen neuen Link.
file-part-outside =
    { $bytes ->
        [one] Die Datei hat nur { $bytes } Byte.
       *[other] Die Datei hat nur { $bytes } Bytes.
    }

## The API: uploads

one-file-only = Senden Sie nur eine Datei mit einer Anfrage.
wrong-upload-key = Der Header { $header } muss einmal da sein, mit 1 bis { $characters } sichtbaren ASCII-Zeichen.
upload-key-used = Dieser Benutzer hat mit demselben Idempotency-Key eine andere Datei gesendet. Diese Datei wurde nicht gespeichert.
file-too-large = Die Datei ist größer als { $bytes } Bytes.
other-file-size =
    { $bytes ->
        [one] Die Datei hat { $bytes } Byte und nicht { $expected }.
       *[other] Die Datei hat { $bytes } Bytes und nicht { $expected }.
    }
impossible-file-type = Depaper kann keine Dateien vom Typ { $media_type } importieren.
office-needs-password = Die Datei kann nicht importiert werden: Die Office-Datei braucht ein Passwort. Speichern Sie sie ohne Passwort und senden Sie sie noch einmal.

missing-letters =
    { $count ->
        [one] Keine Schrift des Servers hat das Zeichen { $names }. Die Seiten zeigen an seiner Stelle ein leeres Kästchen.
       *[other] Keine Schrift des Servers hat diese { $count } Zeichen, deshalb zeigen die Seiten an ihrer Stelle leere Kästchen: { $names }
    }
missing-pictures =
    { $count ->
        [one] Ein Bild fehlt auf den Seiten: { $names }
       *[other] { $count } Bilder fehlen auf den Seiten: { $names }
    }
damaged-pages =
    { $count ->
        [one] Die Datei ist beschädigt. Ein Teil von Seite { $names } fehlt oder kann falsch sein, zum Beispiel eine Zahl. Vergleichen Sie die Seite mit dem Original.
       *[other] Die Datei ist beschädigt. Teile von { $count } Seiten fehlen oder können falsch sein, zum Beispiel eine Zahl: { $names }. Vergleichen Sie die Seiten mit dem Original.
    }
missing-last-pages = Die Datei ist beschädigt, und am Ende können Seiten fehlen. Vergleichen Sie das Dokument mit dem Original.
pictures-on-servers =
    { $count ->
        [one] Ein Bild dieser E-Mail liegt auf einem Server im Internet. Depaper lädt es nicht, deshalb zeigen die Seiten es nicht.
       *[other] { $count } Bilder dieser E-Mail liegen auf Servern im Internet. Depaper lädt sie nicht, deshalb zeigen die Seiten sie nicht.
    }
missing-slides =
    { $count ->
        [one] Die Datei nennt eine Folie, die sie nicht enthält.
       *[other] Die Datei nennt { $count } Folien, die sie nicht enthält.
    }
missing-deleted-text = Der Text, der in der Datei als gelöscht markiert ist, fehlt.
missing-comments = Die Kommentare fehlen.
missing-text-boxes = Textfelder, die mehr als viermal ineinander liegen, fehlen.
missing-words =
    { $count ->
        [one] Ein Wort der Datei ist weder im Text noch auf einer Seite: { $names }
       *[other] { $count } Wörter der Datei sind weder im Text noch auf einer Seite: { $names }
    }
missing-inserted-files =
    { $count ->
        [one] In den Text ist eine Datei mit einem anderen Format eingefügt. Ihr Text oder ihre Bilder sind nicht vollständig.
       *[other] In den Text sind { $count } Dateien mit einem anderen Format eingefügt. Ihr Text oder ihre Bilder sind nicht vollständig.
    }
missing-results =
    { $count ->
        [one] Eine Formel hat kein gespeichertes Ergebnis, deshalb ist ihre Zelle leer.
       *[other] { $count } Formeln haben keine gespeicherten Ergebnisse, deshalb sind ihre Zellen leer.
    }
old-results =
    { $count ->
        [one] Das Ergebnis einer Formel kann falsch sein. Laut der Datei muss es neu berechnet werden, und Depaper zeigt das gespeicherte.
       *[other] Die Ergebnisse von { $count } Formeln können falsch sein. Laut der Datei müssen sie neu berechnet werden, und Depaper zeigt die gespeicherten.
    }
empty-results =
    { $count ->
        [one] Das Ergebnis der einzigen Formel ist 0 oder leer. Wenn das falsch ist, hat das Programm, das die Datei geschrieben hat, sie nicht berechnet.
       *[other] Die Ergebnisse aller { $count } Formeln sind 0 oder leer. Wenn das falsch ist, hat das Programm, das die Datei geschrieben hat, sie nicht berechnet.
    }
missing-sheets =
    { $count ->
        [one] Ein Blatt, das keine Tabelle ist, fehlt, zum Beispiel ein Blatt nur mit einem Diagramm.
       *[other] { $count } Blätter, die keine Tabellen sind, fehlen, zum Beispiel Blätter nur mit einem Diagramm.
    }
missing-cells =
    { $count ->
        [one] Eine Zelle der Tabelle konnte nicht gelesen werden, und ihr Wert fehlt.
       *[other] { $count } Zellen der Tabelle konnten nicht gelesen werden, und ihre Werte fehlen.
    }
chart-cell-limit = Depaper hat beim Lesen der Diagrammdaten die Höchstzahl der Zellen erreicht.
missing-controls = Die Formularfelder und die eingebetteten Objekte der Tabelle fehlen.
missing-header-pictures = Die Bilder in den Kopf- und Fußzeilen der Tabelle fehlen.
missing-charts =
    { $count ->
        [one] Ein Diagramm fehlt auf den Seiten. Sein Titel und seine Namen stehen im Text.
       *[other] { $count } Diagramme fehlen auf den Seiten. Ihre Titel und Namen stehen im Text.
    }
missing-shapes =
    { $count ->
        [one] Eine gezeichnete Form fehlt auf den Seiten.
       *[other] { $count } gezeichnete Formen fehlen auf den Seiten.
    }
missing-list-numbers =
    { $count ->
        [one] Die Nummer oder das Zeichen eines Eintrags in einer Liste fehlt oder kann falsch sein. Vergleichen Sie die Seiten mit dem Original.
       *[other] Die Nummern oder Zeichen von { $count } Einträgen in Listen fehlen oder können falsch sein. Vergleichen Sie die Seiten mit dem Original.
    }
missing-rules = Farben, die von den Werten der Zellen abhängen, fehlen.
missing-macros = Die Datei enthält Makros. Depaper führt sie nicht aus, und sie sind nur im Original.
missing-objects =
    { $count ->
        [one] Ein Objekt steht nicht so auf den Seiten, wie die Datei es zeigt, zum Beispiel ein Diagramm, ein eingefügtes Dokument, eine 3D-Szene, ein Formularfeld oder ein Video.
       *[other] { $count } Objekte stehen nicht so auf den Seiten, wie die Datei sie zeigt, zum Beispiel Diagramme, eingefügte Dokumente, 3D-Szenen, Formularfelder oder Videos.
    }
simple-formulas =
    { $count ->
        [one] Eine Formel steht als eine Zeile Text auf den Seiten.
       *[other] { $count } Formeln stehen als je eine Zeile Text auf den Seiten.
    }
empty-fields =
    { $count ->
        [one] Ein Feld ist auf den Seiten leer, zum Beispiel ein Datum oder eine berechnete Zahl. Die Datei enthält kein gespeichertes Ergebnis dafür.
       *[other] { $count } Felder sind auf den Seiten leer, zum Beispiel Datumsangaben oder berechnete Zahlen. Die Datei enthält keine gespeicherten Ergebnisse dafür.
    }
missing-parts =
    { $count ->
        [one] Ein Teil der Datei ist beschädigt, und was hinter der beschädigten Stelle steht, kann fehlen. Vergleichen Sie die Seiten mit dem Original.
       *[other] { $count } Teile der Datei sind beschädigt, und was hinter den beschädigten Stellen steht, kann fehlen. Vergleichen Sie die Seiten mit dem Original.
    }
missing-mail-parts =
    { $count ->
        [one] Ein Teil der E-Mail wurde nicht gelesen, weil er zu tief in anderen Teilen liegt oder weil es zu viele Teile gibt.
       *[other] { $count } Teile der E-Mail wurden nicht gelesen, weil sie zu tief in anderen Teilen liegen oder weil es zu viele Teile gibt.
    }
unknown-charsets =
    { $count ->
        [one] Buchstaben dieser E-Mail können falsch sein, weil Depaper den Zeichensatz nicht lesen kann: { $names }
       *[other] Buchstaben dieser E-Mail können falsch sein, weil Depaper die Zeichensätze nicht lesen kann: { $names }
    }
ends-too-early = Die Datei hört zu früh auf. Es können Seiten oder Teile davon fehlen. Vergleichen Sie das Dokument mit dem Papier oder mit einer anderen Kopie der Datei.
damaged-pdf = Die Datei ist beschädigt. Seiten oder Teile davon können fehlen oder falsch sein. Vergleichen Sie das Dokument mit dem Papier oder mit einer anderen Kopie der Datei.
unreadable-pages =
    { $found ->
        [one] Die Datei nennt { $said } Seiten, aber nur 1 davon ist lesbar.
       *[other] Die Datei nennt { $said } Seiten, aber nur { $found } davon sind lesbar.
    }
missing-not-known = Depaper konnte nicht prüfen, ob das Dokument alle Wörter der Datei hat.
missing-workflows =
    { $count ->
        [one] Ein Workflow ist nicht gelaufen, weil niemand sagen kann, ob seine Regel für den Text auf dieses Dokument passt. Prüfen Sie den Eigentümer und die Berechtigungen des Dokuments. Das Protokoll des Servers nennt den Workflow.
       *[other] { $count } Workflows sind nicht gelaufen, weil niemand sagen kann, ob ihre Regeln für den Text auf dieses Dokument passen. Prüfen Sie den Eigentümer und die Berechtigungen des Dokuments. Das Protokoll des Servers nennt die Workflows.
    }
missing-other = Depaper konnte nicht die ganze Datei lesen, deshalb kann etwas fehlen oder anders aussehen. Vergleichen Sie die Seiten mit dem Original.
only-text-comments = Die Kommentare stehen nur im Text und nicht auf den Seiten.
only-text-notes = Die Notizen stehen nur im Text und nicht auf den Seiten.
only-text-hidden-slides = Die ausgeblendeten Folien stehen nur im Text und nicht auf den Seiten.
only-text-hidden-sheets = Die ausgeblendeten Tabellenblätter stehen nur im Text und nicht auf den Seiten.
only-text-tables = Tabellen, die mehr als neunmal ineinander liegen, stehen nur im Text und nicht auf den Seiten.
covered-parts = Auf einer Folie liegt etwas mit sehr vielen Linien über einem Foto. Ein Teil des Fotos, den niemand sieht, kann noch in der Archivdatei sein. Prüfen Sie das, bevor Sie das Dokument teilen.
only-text-last-pages = Die Tabelle hat mehr als { $most } Seiten. Der Rest steht nur im Text.
only-text-words =
    { $count ->
        [one] Ein Wort des Textes ist auf den Seiten nicht zu finden: { $names }
       *[other] { $count } Wörter des Textes sind auf den Seiten nicht zu finden: { $names }
    }
only-pages-words =
    { $count ->
        [one] Ein Wort steht nur auf den Seiten, und die Suche findet es nicht: { $names }
       *[other] { $count } Wörter stehen nur auf den Seiten, und die Suche findet sie nicht: { $names }
    }

empty-file = Die Datei kann nicht importiert werden: Sie ist leer.
unusable-file = Die Datei kann nicht importiert werden: { $reason }.
too-many-imports = Zu viele Ihrer Dateien warten auf den Import. Versuchen Sie es später erneut.
disk-full = Der Server hat keinen Platz mehr für diese Datei.
disk-full-for-change = Der Server hat keinen Platz mehr für diese Änderung.
text-too-long-for-database = Der Text ist zu lang für die Datenbank. Sie nimmt weniger als { $bytes } Bytes in einer Änderung an. Der Text eines Dokuments zählt doppelt, und der Verlauf speichert den alten und den neuen Text zusammen.

## The API: tasks

tasks-or-all = Senden Sie entweder `tasks` mit einer Liste von Zahlen oder `all` mit true.
filters-without-all = `filters` funktioniert nur zusammen mit `all`.
tasks-not-unique = Eine Zahl in dieser Liste kommt zweimal vor, oder Sie sehen keine Aufgabe mit ihr.
job-needs-superuser = Nur ein Superuser kann diese Aufgabe starten.
workflow-mail-admin = Nur ein Superuser kann einen Arbeitsablauf einrichten, der E-Mails sendet.
workflow-webhook-admin = Nur ein Superuser kann einen Arbeitsablauf einrichten, der Webhooks sendet.
job-not-by-hand = Diese Aufgabe kann niemand von Hand starten.
job-planned = Diese Version von Depaper kann diese Aufgabe noch nicht ausführen.

log-unreadable = Der Server kann diese Protokolldatei nicht lesen. Den Grund zeigt seine Konsole.

## The search

two-searches = `text` und `title_search` funktionieren nicht zusammen. Verwenden Sie eines davon.
invalid-similarity-source = Ungültige Angabe für more_like_id
mixed-similarity-search = Verwenden Sie more_like_id allein, ohne text, title_search oder query.
search-term-missing = Geben Sie den Parameter term an.
search-query-short = Geben Sie mindestens drei Zeichen ein.
search-too-long = Der Text einer Suche kann höchstens { $characters } Zeichen haben.
search-too-slow = Diese Suche dauert zu lange. Verwenden Sie weniger Wörter oder weniger der Platzhalter * und ?.
index-checked = Der Suchindex hat ein Problem, und der Server prüft ihn. In diesem Ergebnis können Dokumente fehlen.
index-incomplete = Der Suchindex ist noch nicht vollständig, und der Server arbeitet daran. In diesem Ergebnis können Dokumente fehlen.
index-broken = Der Suchindex hat ein Problem, das im Protokoll des Servers steht. In diesem Ergebnis können Dokumente fehlen.
index-behind = Der Suchindex hat die letzten Änderungen noch nicht. In diesem Ergebnis können Dokumente fehlen.

## Mistakes in the query language of the search

query-brackets = Mehr als { $brackets } Klammern sind gleichzeitig offen.
query-range-open = { $field }: Der Bereich „{ $range }“ hat keine schließende Klammer.
query-no-range = { $field }: „{ $text }“ ist kein Bereich. Schreiben Sie [a to b].
query-range-of-text = { $field }: „{ $range }“ ist ein Bereich, und dieses Feld hat einen Text. Bereiche funktionieren für Daten und Zahlen.
query-wildcard = { $field }: „{ $text }“ hat einen Platzhalter, und dieses Feld erlaubt nur ganze Wörter.
query-number-too-large = { $field }: „{ $text }“ ist zu groß.
query-no-number = { $field }: „{ $text }“ ist keine ganze Zahl. Schreiben Sie zum Beispiel 100, [100 to 200] oder *.
query-no-date = { $field }: „{ $text }“ ist kein Datum. Schreiben Sie zum Beispiel 2005, 2005-03, 2005-03-04, today, "last monday" oder [2005 to 2009].
query-quotes-missing = { $field }: Setzen Sie mehrere Wörter in Anführungszeichen: { $field }:"{ $text }".
query-year-missing = { $field }: „{ $text }“ braucht ein Jahr, weil am Ende des Bereichs ein Jahr allein steht. Schreiben Sie zum Beispiel [{ $text } { $year } to { $end }].

## Der Zustand des Systems

status-database-silent = Die Datenbank antwortet nicht.
status-database-fails = Die Datenbank meldet einen Fehler. Der Grund steht im Protokoll des Servers.
status-not-known = Nicht bekannt, weil die Datenbank nicht antwortet.
ai-disabled = KI ist ausgeschaltet. Bitten Sie die Administration, sie einzuschalten.
chat-no-content = Ich habe im Index keine passenden Inhalte gefunden.
chat-failed = Ich konnte diese Frage nicht beantworten.
ai-settings = Bitten Sie die Administration, die Modelleinstellungen und die lokale Freigabe für diesen Dienst zu prüfen.
ai-service-failed = Das Modell hat keine brauchbaren Vorschläge geliefert. Versuchen Sie es erneut oder lassen Sie den Dienst prüfen.
ai-service-timeout = Die Antwort des Modells hat zu lange gedauert. Versuchen Sie es später erneut.
status-no-ai = Dieser Server hat keinen KI-Index.
status-model-waiting = Die erste Aktualisierung des KI-Index ist noch nicht abgeschlossen.
status-model-failed = Der KI-Index konnte nicht aktualisiert werden. Prüfen Sie den Dienst für Einbettungen und seine lokale Freigabe. Führen Sie dann document_llmindex update aus.
status-no-index = Dieser Server hat keinen Suchindex.
status-no-schedule = Der regelmäßige Abruf von E-Mails ist ausgeschaltet oder es gibt keine Konten dafür.
status-job-off = Dieser Server führt diese Aufgabe nicht aus.
status-programs-silent = Die Prüfung der Programme für Dokumente dauerte zu lange.
status-index-silent = Der Suchindex hat nicht rechtzeitig geantwortet.
status-index-compared = Der Suchindex wird mit dem Archiv verglichen.
status-index-behind = Der Suchindex wird aktualisiert: Es fehlen noch { $left } von { $all } Dokumenten.
status-index-fails = Der Suchindex bekommt keine neuen Änderungen. Der Grund steht im Protokoll des Servers.
status-no-queue = Dieser Server führt keine Hintergrundaufgaben aus.
status-queue-fails = Es beginnt keine Hintergrundaufgabe, weil die Warteschlange einen Fehler von der Datenbank erhält. Der Grund steht im Protokoll des Servers.
status-queue-lock-lost = Es beginnt keine Hintergrundaufgabe, weil die Warteschlange ihre Verbindung zur Datenbank verloren hat.
status-queue-silent = Die Warteschlange der Hintergrundaufgaben arbeitet nicht mehr. Starten Sie den Server neu.
status-no-training = Depaper hat noch nicht aus den Dokumenten gelernt.
status-training-failed = Das letzte Training ist fehlgeschlagen. Der Grund steht bei Aufgabe { $task }.
status-no-file-check = Die Dateien wurden noch nicht geprüft.
status-file-check-failed = Die letzte Prüfung der Dateien ist fehlgeschlagen. Der Grund steht im Protokoll des Servers, siehe auch Aufgabe { $task }.
status-file-check-errors =
    { $documents ->
        [one] Die letzte Prüfung der Dateien hat Fehler in { $documents } Dokument gefunden. Das Protokoll des Servers nennt sie, siehe auch Aufgabe { $task }.
       *[other] Die letzte Prüfung der Dateien hat Fehler in { $documents } Dokumenten gefunden. Das Protokoll des Servers nennt sie, siehe auch Aufgabe { $task }.
    }
status-file-check-warnings =
    { $problems ->
        [one] Die letzte Prüfung der Dateien hat { $problems } Warnung. Sie steht im Protokoll des Servers, siehe auch Aufgabe { $task }.
       *[other] Die letzte Prüfung der Dateien hat { $problems } Warnungen. Sie stehen im Protokoll des Servers, siehe auch Aufgabe { $task }.
    }
status-no-mail-fetch = Der Zeitplan hat noch keine Mails abgeholt.
status-mail-fetch-failed = Das letzte Abholen der Mails ist fehlgeschlagen. Der Grund steht im Protokoll des Servers, siehe auch Aufgabe { $task }.
status-no-mailbox =
    { $accounts ->
        [one] Das einzige Mail-Konto hat ein Problem. Der Grund steht im Protokoll des Servers, siehe auch Aufgabe { $task }.
       *[other] Alle { $accounts } Mail-Konten haben ein Problem. Die Gründe stehen im Protokoll des Servers, siehe auch Aufgabe { $task }.
    }
status-mailboxes-fail = Von { $accounts } Mail-Konten haben { $failed } ein Problem. Die Gründe stehen im Protokoll des Servers, siehe auch Aufgabe { $task }.
status-imports-wait = Dateien warten seit mehr als einer Stunde auf ihren Import, und kein Import läuft.
status-consumption-away = Der Eingangsordner fehlt oder antwortet nicht. Deshalb wird keine Datei daraus importiert.
status-folder-silent = Der Ordner antwortet nicht.
status-folder-gone = Der Ordner fehlt, oder der Server darf ihn nicht verwenden.
status-folder-read-only = Der Server kann nicht in den Ordner schreiben.
status-folder-keeps-files = Der Server kann in dem Ordner keine Dateien löschen. Deshalb bleibt jede Datei nach ihrem Import dort.
status-folder-full = Es sind nur noch { $megabytes } MB frei, und neue Dateien werden abgelehnt.
status-folder-little = Es sind nur noch { $megabytes } MB frei.
status-program-missing =
    { $program ->
        [file] Das Programm „file“ fehlt. Es kann kein Dokument importiert werden.
        [qpdf] Das Programm „qpdf“ fehlt. Beschädigte PDF-Dateien und manche Formulare können nicht importiert werden.
        [tesseract] Das Programm „tesseract“ fehlt. Scans und Bilder können nicht importiert werden.
        [pdfium] Die Bibliothek „pdfium“ fehlt. PDF-Dateien können nicht importiert werden und haben keine Vorschaubilder.
       *[other] Das Programm „{ $program }“ fehlt.
    }

## Lists

list = { $list }, { $next }
