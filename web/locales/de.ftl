## Language and dates

language-and-dates = Sprache und Datum
language = Sprache
language-of-browser = Sprache des Browsers: { $language }
language-name = { $own } ({ $english })
languages-translated = Übersetzt
languages-incomplete = Unvollständig
languages-missing = Noch nicht übersetzt
language-percent = Zu { $percent } übersetzt
language-missing-hint = Depaper ist noch nicht in diese Sprache übersetzt. Die Sprache der Texte ist { $language }. Datum und Zahlen richten sich nach Ihrer Wahl.
date-language = Datum
date-language-same = Wie die Sprache
date-language-iso = Jahr, Monat, Tag (ISO 8601)
date-languages = Andere Sprachen
date-length = Länge des Datums
date-short = Kurz
date-medium = Mittel
date-long = Lang
format-examples = Beispiele: { $date } · { $time } · { $number } · { $size }

## Frame

skip-to-content = Zum Inhalt springen
navigation = Hauptnavigation
open-navigation = Navigation öffnen
close-navigation = Navigation schließen
navigation-narrow = Nur Symbole zeigen
navigation-wide = Namen der Seiten zeigen
arrange = Navigation anpassen
arrange-help = Jede Änderung gilt sofort, in jedem Browser, den Sie benutzen.
arrange-views = Reihenfolge der gespeicherten Ansichten
arrange-views-help = Ziehen Sie eine Ansicht an eine andere Stelle, oder nehmen Sie die beiden Schaltflächen daneben.
tasks-need-attention =
    { $count ->
        [one] { $count } braucht Aufmerksamkeit
       *[other] { $count } brauchen Aufmerksamkeit
    }
version = Version { $version }
release-about = Über Depaper
release-new = Neu
release-dismiss = Hinweis auf das Update schließen
release-available = Update verfügbar · { $version }
release-installed = Installiert
release-compatibility = Entspricht der API von paperless-ngx { $version }.
release-check = Nach Updates suchen?
release-off = Die Suche nach Updates ist ausgeschaltet. Sie können dies in den Einstellungen ändern.
release-empty = Die Versionshinweise sind nicht verfügbar. Sie finden die Veröffentlichungen auf GitHub.
release-all = Alle Veröffentlichungen
release-source = Quellcode
release-support = Hilfe erhalten
tab-title = { $page } – { $archive }
to-dashboard = { $archive }, zur Übersicht
loading = Wird geladen
loading-long = Der Server braucht dafür länger als sonst.
new-day = Auf dem Server hat ein neuer Tag begonnen. Die Liste zeigt noch die Dokumente vom { $date }, weil Sie einige davon ausgewählt haben.
new-day-load = Liste neu laden
back-to-documents = Zurück zu den Dokumenten
back-to-dashboard = Zur Übersicht
close = Schließen
planned = geplant
documentation = Dokumentation
show-parts = Einträge unter { $page }

## Names of the pages, in the navigation and as headings

title-dashboard = Übersicht
title-documents = Dokumente
title-attributes = Merkmale
title-tags = Schlagwörter
title-correspondents = Korrespondenten
title-document-types = Dokumentarten
title-storage-paths = Speicherpfade
title-custom-fields = Eigene Felder
title-saved-view = Gespeicherte Ansicht
title-saved-views = Gespeicherte Ansichten
title-share-links = Freigabelinks
title-workflows = Abläufe
title-ocr-templates = OCR-Vorlagen
new-ocr-template = Neue OCR-Vorlage
edit-ocr-template = OCR-Vorlage bearbeiten
forms-empty = Noch keine OCR-Vorlagen
forms-help = Wählen Sie ein Beispiel und markieren Sie die Stellen, an denen die Angaben auf jedem Formular stehen. Eine Vorlage kann diese Felder in neuen Dokumenten ausfüllen.
forms-delete = Die Vorlage „{ $name }“ und ihre Bereiche löschen?
forms-enabled = Diese Vorlage für neue Dokumente verwenden
forms-zones = Bereiche
forms-combine = Bereiche verbinden
forms-combine-help = Setzen Sie die Bereichsnamen in geschweifte Klammern und schreiben Sie beliebigen Text dazwischen. Ein leeres Feld verwendet die Reihenfolge der Bereiche.
forms-missing = Feld Nr. { $id } nicht verfügbar
forms-sample = Beispieldokument
forms-choose = Wählen Sie ein Beispiel zum Zeichnen und Testen. Vorhandene Bereiche bleiben erhalten, wenn Sie das Beispiel wechseln.
forms-unavailable = Dieses Dokument ist nicht verfügbar. Wählen Sie ein anderes Beispiel. Ihre Bereiche bleiben erhalten.
forms-preview = Seite mit Bereichen
forms-pan = Seite verschieben
forms-pan-help = Verschieben Sie die Seite mit dem Finger. Schalten Sie diese Funktion zum Zeichnen wieder aus.
forms-draw = Zum Zeichnen ziehen. Esc bricht ab. Ohne Maus können Sie einen Bereich hinzufügen und mit den Pfeiltasten verschieben.
forms-move = Bereich { $name } verschieben
forms-zoom = Zoom { $zoom } %. Auf 100 % zurücksetzen.
forms-add = Bereich hinzufügen
forms-remove = Bereich entfernen
forms-zone-number = Bereich { $number }
forms-zone-name = Name des Bereichs
forms-target = Zielfeld
forms-missing-target = Ersatz für das gelöschte Feld wählen
forms-last = Letzte Seite
forms-x = Links
forms-y = Oben
forms-width = Breite
forms-height = Höhe
forms-languages = OCR-Sprachen
forms-languages-help = Verwenden Sie die auf dem Server installierten Sprachcodes. Für Englisch und Deutsch geben Sie eng+deu ein.
forms-transform = Text ändern
forms-strip = Leerzeichen am Rand entfernen
forms-original = Text übernehmen
forms-upper = Großbuchstaben
forms-lower = Kleinbuchstaben
forms-number = Zahl
forms-punctuation = Satzzeichen entfernen
forms-date = Datum lesen
forms-qr = QR-Code lesen
forms-format = Datumsformat
forms-format-help = Für 2026-03-17 geben Sie %Y-%m-%d ein.
forms-pattern = Prüfmuster
forms-test = Bereich testen
forms-raw = Gelesener Text
forms-value = Ergebnis
forms-no-text = Kein Text gefunden
forms-no-value = Kein Wert
forms-matches = Entspricht dem Muster
forms-not-matched = Entspricht nicht dem Muster
title-mail = E-Mail
title-trash = Papierkorb
title-settings = Einstellungen
title-configuration = Konfiguration
title-users = Benutzer und Gruppen
title-tasks = Aufgaben
title-logs = Protokolle
group-manage = Verwalten
group-administer = Administration

## User menu

user-menu = Ihr Konto und Hilfe
user-menu-of = { $name }: Ihr Konto und Hilfe
signed-in-as = Angemeldet als { $name }
account = Ihr Konto
account-user-name = Benutzername
account-name = Name

## Keys

keyboard = Tastatur
keys-everywhere = Überall
keys-document = Dokument
keys-ordinary = Bedienelemente
key-list-meaning = Diese Liste ein- oder ausblenden
key-list-escape = Die Auswahl aufheben, dann die Filter entfernen
key-list-menu = { $name }: die Liste filtern oder die ausgewählten Dokumente ändern
key-select-all = Alle Dokumente der Liste auswählen
key-open-first = Das erste ausgewählte Dokument öffnen, oder das erste der Liste
key-ctrl = Strg
key-shift = Umschalt
key-space = Leertaste
key-space-meaning = Drückt einen Knopf und wählt in der Liste ein Dokument aus.
single-keys = Einzelne Buchstaben und Zeichen als Tasten benutzen
single-keys-hint = Schalten Sie das aus, wenn Sie die Spracheingabe benutzen. Tasten mit Strg und Esc wirken weiterhin.
key-tab = Tab
key-tab-meaning = Zum nächsten Bedienelement. Mit Umschalt zum vorigen.
key-enter = Eingabe
key-enter-meaning = Öffnet einen Link, drückt einen Knopf, speichert ein Formular.
key-arrows = Pfeile
key-arrows-meaning = Bewegen sich in einem Menü, einer Liste oder einer Tabelle.
key-escape = Esc
key-escape-meaning = Schließt ein Menü oder einen Dialog.
key-f6 = F6
key-f6-meaning = Zu den Meldungen am Rand der Seite.
sign-out = Abmelden

## Notifications

notices = Mitteilungen
notices-new =
    { $count ->
        [one] Mitteilungen, { $count } neue
       *[other] Mitteilungen, { $count } neue
    }
notices-none = Keine Mitteilungen.
notices-remove-all = Alle entfernen
notices-more = { $count } weitere zeigen
notice-remove = Diese Mitteilung entfernen
notice-details = Einzelheiten
popups = Meldungen
time-in-words = { $words }, { $time }
file-size =
    { $unit ->
       *[B] { $size } B
        [KB] { $size } KB
        [MB] { $size } MB
        [GB] { $size } GB
        [TB] { $size } TB
        [PB] { $size } PB
    }
just-now = gerade eben
welcome = Hallo { $name }, Sie sind angemeldet.
no-right-for-page = Sie haben nicht das Recht, diese Seite zu öffnen: { $page }.
preference-not-saved = Ihre Auswahl konnte nicht gespeichert werden. Sie gilt, bis Sie diese Seite schließen.

## Session and connection

signed-out = Sie sind abgemeldet
signed-out-reason = Ihre Sitzung ist beendet.
signed-out-unsaved = Ihre letzte Änderung wurde nicht gespeichert. Alles, was Sie eingegeben haben, steht noch auf dieser Seite. Melden Sie sich an, und speichern Sie es erneut.
signed-out-help = Diese Seite bleibt, wie sie ist. Melden Sie sich an, um weiterzuarbeiten.
signed-out-uploads = Dateien, die noch nicht gesendet sind, werden nach der Anmeldung von selbst gesendet.
sign-in = Anmelden
leave-page = Diese Seite verlassen
sign-in-refused = Ihr Browser hat kein neues Fenster geöffnet. Benutzen Sie diesen Link. Ihre Eingaben bleiben hier.
sign-in-new-tab = In einem neuen Tab anmelden

unsaved-title = Ohne Speichern verlassen?
unsaved-reason = Diese Seite hat Eingaben, die nicht gespeichert sind. Sie gehen verloren, wenn Sie die Seite verlassen.
unsaved-stay = Hier bleiben
unsaved-leave = Verlassen und verwerfen
unsaved-save = Speichern und verlassen

# In diesem Tab geöffnete Dokumente.
open-storage = Dieser Tab kann Ihre letzten Änderungen nicht speichern. Speichern Sie sie, bevor Sie die Seite neu laden oder verlassen.
document-recover = Sie können Ihre ungespeicherten Eingaben noch kopieren
open-list = Offene Dokumente
open-close-all = Alle Dokumente schließen
open-unsaved = { $title }, ungespeicherte Änderungen
open-close = { $title } schließen
open-ask = „{ $title }“ schließen?
open-ask-all = Alle Dokumente schließen?
open-ask-sign-out = Abmelden und alle Dokumente schließen?
open-ask-oldest = Sie können { $count } Dokumente offen halten. Wenn Sie ein weiteres öffnen, schließen Sie das älteste und verwerfen dessen ungespeicherte Änderungen.
open-ask-reason =
    { $count ->
        [one] Ein Dokument hat ungespeicherte Änderungen. Beim Schließen gehen sie verloren.
       *[other] { $count } Dokumente haben ungespeicherte Änderungen. Beim Schließen gehen sie verloren.
    }
open-save = Speichern und schließen
open-sign-out = Änderungen verwerfen und abmelden
open-leave = Änderungen verwerfen und schließen
open-not-saved = „{ $title }“ konnte nicht gespeichert werden. Ihre Änderungen sind noch in diesem Tab.
document-changed = Dieses Dokument wurde geändert. Die aktuelle Fassung ist jetzt geöffnet.
document-newer = Dieses Dokument wurde am { $time } geändert. Ihre ungespeicherten Änderungen sind noch da.
document-load-newer = Eigene Änderungen verwerfen und neu laden

signed-in-again = Sie sind wieder angemeldet.
signed-in-unsaved = Sie sind wieder angemeldet. Ihre letzte Änderung wurde nicht gespeichert. Speichern Sie sie jetzt.
title-signed-in = Sie sind angemeldet
signed-in-page = Sie können dieses Fenster schließen und im anderen weiterarbeiten.
stay-here = In diesem Fenster weiterarbeiten
server-away = Der Server antwortet nicht. Depaper versucht es von selbst erneut.
imports-away = Der Stand der Importe lädt nicht. Depaper versucht es von selbst erneut.
part-away = Ein Teil dieser Seite lädt nicht. Depaper versucht es von selbst erneut.
try-now = Jetzt versuchen
title-start-failed = Depaper kann nicht starten
start-failed = Ihr Konto und Ihre Einstellungen konnten nicht geladen werden. Was Sie hier ändern, wird nicht gespeichert.
title-no-access = Sie können diese Seite nicht benutzen
no-access = Ihr Konto hat nicht das Recht, die Weboberfläche zu benutzen.
no-access-help = Bitten Sie einen Administrator um das Recht, die Einstellungen der Oberfläche anzusehen ({ $right }). Apps können das Konto ohne dieses Recht benutzen.

## Pages without a function

planned-page = Diese Funktion hat Depaper noch nicht. Sie ist geplant.
planned-page-data = Wenn Sie von paperless-ngx kommen, bleiben Ihre Daten dafür erhalten.
planned-page-task = Zum Plan (Aufgabe { $number })
open-documents = Dokumente öffnen
unknown-filters = Depaper kennt diese Filter der Adresse nicht: { $names }. Die Liste zeigt die Dokumente ohne sie.
wrong-filters = Depaper kann den Wert dieser Filter der Adresse nicht lesen: { $names }. Die Liste zeigt die Dokumente ohne sie.
title-missing = Hier ist nichts
missing-page = Diese Adresse gibt es nicht, oder Sie dürfen nicht sehen, was dort ist.
title-failed = Diese Seite lädt nicht
dialog-failed = Dieser Dialog konnte nicht geladen werden. Prüfen Sie die Verbindung, und versuchen Sie es noch einmal.
# After a change of the language. The page still has the old one.
language-failed = Die neue Sprache konnte nicht geladen werden. Laden Sie die Seite neu, um es noch einmal zu versuchen.
# In the place of a field, a calendar or a preview whose script did not load. The rest of the page still works.
part-failed = Dieser Teil der Seite wurde nicht geladen. Wenn ein neuer Versuch nicht hilft, wurde Depaper vielleicht aktualisiert: Speichern Sie Ihre Änderungen, und öffnen Sie die Seite neu.
failed-page = Die Verbindung ist unterbrochen, oder Depaper wurde inzwischen aktualisiert.
load-again = Neu laden

## Dashboard

# $name is the first name of the user, and $archive the title of the installation.
dashboard-hello = Hallo { $name }, das ist { $archive }.
dashboard-add = Dokumente hinzufügen
dashboard-choose-files = Dateien auswählen
dashboard-drop = Sie können Dateien auch überall auf eine Seite ziehen.
# On the dashboard, when a view has no document at the moment.
dashboard-view-empty = Diese Ansicht hat im Moment keine Dokumente.
# In the place of the documents of one view. The other views are there.
dashboard-view-failed = Die Dokumente dieser Ansicht konnten nicht geladen werden.
# Some filters of a view are unknown here, so the documents would not be the right ones.
dashboard-view-unusable = Diese Ansicht hat Filter, die Depaper nicht verwenden kann. Sie kann deshalb mehr Dokumente zeigen, als sie soll. Öffnen Sie die Ansicht, um sie zu sehen.
dashboard-no-views = Hier gibt es noch keine gespeicherten Ansichten
dashboard-no-views-help = Wählen Sie Filter in der Liste der Dokumente, und speichern Sie sie als Ansicht. Schalten Sie dann „Auf der Übersicht zeigen“ ein.
dashboard-choose-views = Aus Ihren gespeicherten Ansichten wählen
# On the dashboard, a list of numbers such as "Documents 1,234"
statistics = Das Archiv in Zahlen
statistics-failed = Die Zahlen des Archivs konnten nicht geladen werden.
statistics-serial = Höchste Archivnummer
statistics-characters = Zeichen in allen Texten
statistics-types = Arten von Dateien
# All types that have no line of their own
statistics-other = Andere
# For a user with the right to see the statistics of the whole archive
statistics-whole = Diese Zahlen gelten für das ganze Archiv. Die Listen zeigen nur, was Sie sehen dürfen.
# For a new user. It goes away when the user has a document and a view.
dashboard-welcome = Erste Schritte
dashboard-first-document = Fügen Sie ein Dokument hinzu. Dafür gibt es eine Schaltfläche auf dieser Seite, oder Sie ziehen eine Datei hierher.
dashboard-first-view = Legen Sie eine gespeicherte Ansicht hierher, zum Beispiel mit allem, was auf Sie wartet.
dashboard-welcome-end = Nicht mehr zeigen

tour-title = Rundgang durch das Archiv
tour-start = Rundgang starten
tour-unsaved = Speichern oder verwerfen Sie Ihre Änderungen, bevor Sie die Einstellungen verlassen.
tour-step = Schritt { $step } von { $count }
tour-back = Zurück
tour-next = Weiter
tour-end = Rundgang beenden
tour-finish = Fertig
tour-dashboard = Das ist Ihre Startseite. Mit gespeicherten Ansichten behalten Sie hier Dokumente im Blick, um die Sie sich noch kümmern möchten.
tour-upload = Wählen Sie eine oder mehrere Dateien für das Archiv aus. Hier können Sie auch den Fortschritt verfolgen.
tour-documents = Öffnen Sie ein Dokument, um es zu lesen. Hier können Sie die Liste sortieren oder die Darstellung ändern.
tour-filters = Grenzen Sie die Liste nach Datum, Schlagwort oder anderen Angaben ein. Kombinieren Sie mehrere Filter, um die passenden Dokumente zu finden.
tour-saved = Eine gespeicherte Ansicht führt Sie zurück zu einer gefilterten Liste. Wählen Sie, welche Ansichten auf der Startseite oder in der Navigation stehen.
tour-attributes = Hier sehen Sie, wie Dokumente gruppiert und beschrieben werden. Die Reiter zeigen die Angaben, auf die Sie Zugriff haben.
tour-mail = Ein E-Mail-Konto verbindet ein Postfach mit dem Archiv. Regeln bestimmen, welche Nachrichten und Anhänge ins Archiv kommen.
tour-workflows = Arbeitsabläufe erledigen wiederkehrende Aufgaben und vergeben zum Beispiel ein Schlagwort, wenn ein Dokument eintrifft.
tour-tasks = Sehen Sie nach, was noch läuft oder warum eine Aufgabe gescheitert ist. Hier wechseln Sie zwischen den Listen.
tour-settings = Hier ändern Sie unter anderem Sprache und Aussehen. Unter Allgemein können Sie den Rundgang wiederholen.

## Object pages

object-id = ID { $id }
copy-id = Die ID { $id } kopieren
id-copied = Die ID { $id } ist in der Zwischenablage.
id-not-copied = Der Browser hat die ID { $id } nicht kopiert.

## Upload

upload = Hochladen
upload-files = Dateien hochladen
drop-files = Dateien loslassen, um sie ins Archiv aufzunehmen
drop-unreadable =
    { $count ->
        [one] { $count } Datei oder Ordner konnte nicht gelesen werden und wurde nicht aufgenommen.
       *[other] { $count } Dateien oder Ordner konnten nicht gelesen werden und wurden nicht aufgenommen.
    }
uploads-open =
    { $count ->
        [one] { $count } Datei
       *[other] { $count } Dateien
    }
uploads-failed = { $count } fehlgeschlagen.
uploads-finished = Importstatus
uploads = Importstatus
uploads-summary = { $open } in Arbeit, { $failed } fehlgeschlagen, { $done } fertig
uploads-fold = Liste schließen. Der Knopf oben öffnet sie wieder.
uploads-remove-all = Fertige entfernen
upload-remove = { $name } aus der Liste entfernen
upload-progress-of = Fortschritt von { $name }
upload-repeat = Noch einmal senden
upload-step-queued = Wartet auf andere Dateien
upload-step-sending = Wird gesendet
upload-step-interrupted = Die Verbindung ist unterbrochen. Es geht von selbst weiter.
upload-step-waiting = Wartet auf den Server
upload-step-working = Wird gelesen und gespeichert
upload-step-new-file = Der Server fängt damit an
upload-step-parsing-document = Der Text wird gelesen
upload-step-generating-thumbnail = Die Vorschau wird erstellt
upload-step-parse-date = Das Datum wird im Text gesucht
upload-step-save-document = Wird gespeichert
upload-step-finished = Ist im Archiv
upload-step-handed-over = Der Server hat die Datei. Sie dürfen nicht sehen, wie es weitergeht.
upload-step-done = Fertig
upload-step-failed = Fehlgeschlagen
upload-copy = Das Archiv hat schon ein Dokument mit demselben Inhalt.
upload-missing = Das Dokument hat nicht alles aus dieser Datei
upload-duplicate = Das Archiv hat diese Datei schon.
upload-duplicate-in-trash = Diese Datei ist schon im Papierkorb. Stellen Sie sie dort wieder her, oder leeren Sie den Papierkorb und senden Sie sie noch einmal.
upload-refused = Der Server hat diese Datei nicht angenommen.
upload-number-taken = Ein anderes Dokument hat diese Archivnummer schon.
upload-number-in-trash = Ein Dokument im Papierkorb hat diese Archivnummer. Stellen Sie es dort wieder her, oder leeren Sie den Papierkorb und senden Sie die Datei noch einmal.
upload-number-out-of-range = Diese Archivnummer ist zu groß oder zu klein.
upload-unsupported = Dateien dieser Art können nicht aufgenommen werden.
upload-gone = Die Datei war weg, bevor der Server sie lesen konnte.
upload-no-first-script = Das Programm, das vor jedem Import läuft, fehlt auf dem Server. Ein Administrator kann das beheben.
upload-first-script = Das Programm, das vor jedem Import läuft, ist auf dem Server fehlgeschlagen. Der Grund steht im Protokoll des Servers.
upload-no-last-script = Das Programm, das nach jedem Import läuft, fehlt auf dem Server. Ein Administrator kann das beheben.
upload-last-script = Das Programm, das nach jedem Import läuft, ist auf dem Server fehlgeschlagen. Der Grund steht im Protokoll des Servers.
upload-too-large = Diese Datei ist größer, als der Server oder sein Proxy erlaubt.
upload-forbidden = Sie haben nicht das Recht, Dokumente hinzuzufügen.
upload-lost = Die Verbindung ist zweimal abgebrochen. Sie können die Datei noch einmal senden, sie wird trotzdem nur einmal aufgenommen. Wenn das bei jeder großen Datei passiert, begrenzt vielleicht ein Proxy die Größe oder die Zeit.
upload-incomplete = Der Browser hat nicht die ganze Datei gesendet, oder die Datei hat sich geändert. Senden Sie sie noch einmal. Wenn das nicht hilft, wählen Sie die Datei neu aus.
upload-unreadable = Der Browser kann diese Datei nicht mehr lesen. Vielleicht wurde sie verschoben oder gelöscht.
upload-broken = Der Server hatte ein Problem mit dieser Datei. Der Grund steht in seinem Protokoll.
upload-failed-notice = { $name } wurde nicht aufgenommen.
upload-lost-notice = Die Verbindung ist abgebrochen, während { $name } gesendet wurde.
upload-done-notice = { $name } ist im Archiv.
kept-notice = { $name } ist im Archiv, aber die alten Dokumente sind auch noch da.
kept-title = Die alten Dokumente sind noch da
kept-other-version = { $name }: Es hat inzwischen eine andere Version bekommen. Im neuen Dokument fehlt sie.
kept-no-right = { $name }: Sie dürfen es nicht mehr löschen.
kept-other-document = { $name }: Es bleibt, weil ein anderes der alten Dokumente bleiben muss.
kept-more =
    { $count ->
        [one] { $count } weiteres Dokument
       *[other] { $count } weitere Dokumente
    }

## Document list

document-count =
    { $count ->
        [one] { $count } Dokument
       *[other] { $count } Dokumente
    }
document-count-filtered =
    { $count ->
        [one] { $count } Dokument mit diesen Filtern
       *[other] { $count } Dokumente mit diesen Filtern
    }
documents-selected = { $selected } von { $count } ausgewählt
selection-count = { $count } ausgewählt
select = Auswählen
select-page = Alle Dokumente der Seite auswählen
select-page-of =
    { $count ->
        [one] Diese Seite ({ $count } Dokument)
       *[other] Diese Seite ({ $count } Dokumente)
    }
select-all =
    { $count ->
        [one] Die ganze Liste ({ $count } Dokument)
       *[other] Die ganze Liste ({ $count } Dokumente)
    }
select-nothing = Nichts
selection-not-checked = Depaper kann nicht sagen, welche der ausgewählten Dokumente zu diesen Filtern passen.
column-title = Titel
column-correspondent = Korrespondent
column-created = Datum
column-type = Art
column-tags = Schlagwörter
column-serial = Archivnr.
column-pages = Seiten
column-path = Speicherpfad
column-owner = Eigentümer
column-notes = Notizen
column-shared = Geteilt
column-added = Hinzugefügt
column-modified = Geändert
column-score = Relevanz
untitled = Dokument { $id } ohne Titel
document-number = Dokument { $id }
no-documents = Noch keine Dokumente.
no-documents-help = Laden Sie Dateien mit dem Knopf oben hoch, oder legen Sie sie auf dieser Seite ab.
no-matches = Kein Dokument passt zu diesen Filtern.
search-incomplete = Dieser Suche können im Moment Dokumente fehlen.
sort-by = Sortieren nach
direction = Richtung
order = Reihenfolge der Liste
order-is = Reihenfolge: { $field }, { $direction }
order-ascending = Aufsteigend
order-descending = Absteigend
more-tags = { $more } weitere
private = Privat
private-tags =
    { $count ->
        [one] { $count } privates Schlagwort
       *[other] { $count } private Schlagwörter
    }
filter-by = Nach { $name } filtern
pages =
    { $count ->
        [one] { $count } Seite
       *[other] { $count } Seiten
    }
notes =
    { $count ->
        [one] { $count } Notiz
       *[other] { $count } Notizen
    }
shared = Mit anderen geteilt
dates = Daten
dates-of = { $date }, Daten von { $title }
in-note = Notiz:
open = Öffnen
open-document = { $title } öffnen
download-document = { $title } herunterladen
relevance-low = Geringe Relevanz
relevance-medium = Mittlere Relevanz
relevance-high = Hohe Relevanz
pages-of-list = Seiten der Liste
pages-of-list-end = Seiten am Ende der Liste
previous-page = Vorige Seite
next-page = Nächste Seite
form = Form der Liste
form-table = Tabelle
form-small-cards = Kleine Karten
form-large-cards = Große Karten
display = Anzeige
visible-fields = Sichtbare Felder
page-size = Dokumente auf einer Seite

## Filters

filters = Filter
filters-in-use =
    { $count ->
        [0] Filter
       *[other] Filter ({ $count })
    }
more-filters = Weitere Filter
filter-of = Filter: { $name }
remove-filter = Filter entfernen: { $name }
remove-filters = Alle Filter entfernen
other-filters = Weitere Filter
search-in = Suchen in: { $name }
excluded = ausgeschlossen
gone-or-private = Gelöscht oder privat (ID { $id })
filter-no-tags = Keine Schlagwörter
filter-no-correspondent = Kein Korrespondent
filter-no-type = Keine Dokumentart
filter-no-path = Kein Speicherpfad
filter-any-value = Beliebiger Wert
filter-not = Nicht { $name }
filter-tags-mode = Dokumente brauchen
filter-tags-all = Alle diese Schlagwörter
filter-tags-any = Eines dieser Schlagwörter
filter-one-of-mode = Dokumente haben
filter-one-of = Eines davon
filter-none-of = Keines davon
filter-dates = Zeiten
period = Zeitraum
period-any = Jederzeit
similar-dates = Wählen Sie für ähnliche Dokumente feste Daten. Relative Zeiträume brauchen eine eigene Suche.
period-today = Heute
period-yesterday = Gestern
period-last-week = Seit 7 Tagen
period-last-month = Seit einem Monat
period-last-quarter = Seit 3 Monaten
period-last-year = Seit einem Jahr
period-this-month = Dieser Monat
period-this-year = Dieses Jahr
period-previous-week = Vorige Woche
period-previous-month = Voriger Monat
period-previous-quarter = Voriges Quartal
period-previous-year = Voriges Jahr
day-range = { $from } bis { $to }
days-from = ab { $from }
days-until = bis { $to }
days-since = Seit { $time }
day-from = Von
day-to = Bis
day-today = { $field }: heute
days-turned = Dieser Tag liegt vor dem ersten, darum passt kein Dokument.
period-and-days = Der Zeitraum und die Tage darunter gelten zusammen. Ein Dokument muss zu beiden passen.
days-of-server = Der Server zählt die Tage in der Zeitzone { $zone }. Dort ist jetzt der { $date }.
sharing-documents = Dokumente
sharing-all = Alle Dokumente
sharing-mine = Meine
sharing-with-me = Mit mir geteilt
sharing-by-me = Von mir geteilt
sharing-of = Eigentümer: { $names }
sharing-not-of = Eigentümer: nicht { $names }
sharing-by = Von { $names } geteilt
sharing-hide-unowned = Dokumente, die niemandem gehören, ausblenden
sharing-owners = Bestimmte Eigentümer
sharing-no-owners = Niemand ist ausgewählt.
filter-year = { $field } in { $date }
filter-after = { $field } nach dem { $date }
filter-from = { $field } ab { $date }
filter-before = { $field } vor dem { $date }
filter-until = { $field } bis { $date }
filter-month = { $field } im { $month } eines beliebigen Jahres
filter-day = { $field } am { $day }. Tag eines beliebigen Monats
filter-above = { $field } über { $value }
filter-at-least = { $field } ab { $value }
filter-below = { $field } unter { $value }
filter-at-most = { $field } bis { $value }
filter-is = { $field }: { $value }
filter-is-not = { $field }: nicht { $value }
filter-all-of = { $field }: alle von { $value }
filter-starts = { $field }: beginnt mit „{ $value }“
filter-ends = { $field }: endet mit „{ $value }“
filter-contains = { $field }: enthält „{ $value }“
filter-exactly = { $field }: genau „{ $value }“
filter-id = ID
filter-content = Text
filter-search = Suche
filter-file-name = Dateiname
filter-checksum = Prüfsumme
filter-shared-by = Geteilt von
filter-no-owner = Kein Eigentümer
filter-any-owner = Mit Eigentümer
filter-any-correspondent = Mit Korrespondent
filter-any-type = Mit Dokumentart
filter-any-path = Mit Speicherpfad
filter-no-serial = Keine Archivnummer
filter-any-serial = Mit Archivnummer
filter-custom-fields = Mit eigenen Feldern
filter-no-custom-fields = Keine eigenen Felder
filter-inbox = Im Posteingang
filter-not-inbox = Nicht im Posteingang
filter-tagged = Mit Schlagwörtern
search-what = Suchen in
search-what-is = Suchen in: { $mode }
search-title = Titel
search-text = Titel und Inhalt
search-serial = Archivnummer
search-type = Dateityp
search-query = Volltext
search-duplicates = Duplikate
search-hint = Suchbegriff eingeben
search-query-hint = Abfrage eingeben, dann Enter drücken
search-short = Ab drei Buchstaben. Enter sucht sofort.
serial-test = Archivnummer
serial-test-is = Archivnummer: { $test }
serial-is = ist
serial-empty = fehlt
serial-any = ist vorhanden
serial-above = ist größer als
serial-below = ist kleiner als
duplicates-with = Hat Duplikate
duplicates-without = Hat keine Duplikate
similar-to = Ähnlich wie { $title }
find-similar = Ähnliche Dokumente finden
find-similar-to = Ähnliche Dokumente wie { $title } finden

## Many documents at once

bulk-actions = Ausgewählte Dokumente ändern
bulk-menu = Für die ausgewählten Dokumente ändern: { $name }
entry-in-some = nur bei einem Teil der ausgewählten Dokumente
bulk-note-add = kommt dazu
bulk-note-remove = fällt weg
bulk-note-value = neuer Wert
bulk-apply = Anwenden
bulk-reset = Zurücksetzen
bulk-question =
    { $count ->
        [one] { $count } Dokument ändern?
       *[other] { $count } Dokumente ändern?
    }
bulk-confirm = Ändern
bulk-tags-added =
    { $count ->
        [one] Dieses Schlagwort kommt dazu: { $names }
       *[other] Diese Schlagwörter kommen dazu: { $names }
    }
bulk-tags-removed =
    { $count ->
        [one] Dieses Schlagwort fällt weg: { $names }
       *[other] Diese Schlagwörter fallen weg: { $names }
    }
bulk-tags-below =
    { $count ->
        [one] Dieses Schlagwort liegt darunter und wird auch entfernt, wo ein Dokument es hat: { $names }
       *[other] Diese Schlagwörter liegen darunter und werden auch entfernt, wo ein Dokument sie hat: { $names }
    }
bulk-tags-blocked = Ein Dokument würde ein Schlagwort verlieren, das in dieser Liste fehlt. Behalten Sie das übergeordnete Schlagwort oder bitten Sie einen Administrator, die Auswahl zu prüfen.
bulk-tags-below-private = Wenn ein Dokument ein für Sie unsichtbares Schlagwort verlieren würde, wird die Änderung für alle Dokumente abgebrochen.
bulk-all-names = Alle Namen
bulk-fields-removed =
    { $count ->
        [one] Dieses eigene Feld fällt mit seinen Werten weg: { $names }
       *[other] Diese eigenen Felder fallen mit ihren Werten weg: { $names }
    }
bulk-value-new = Neuer Wert für { $field }: { $name }
bulk-value-none = { $field }: Der bisherige Wert fällt weg.
bulk-values-help = Alle ausgewählten Dokumente bekommen diese Werte anstelle der bisherigen. Ein leeres Feld hat danach keinen Wert.
bulk-values-incomplete = Es wurde nichts gesendet. Einer der Werte ist nicht vollständig.
bulk-other-number = Es wurde noch nichts geändert. Zur Auswahl gehört inzwischen eine andere Zahl von Dokumenten: { $count }. Bitte prüfen Sie das, und bestätigen Sie noch einmal.
bulk-other-tags = Es wurde noch nichts geändert. Inzwischen wurde ein Schlagwort verschoben, angelegt oder gelöscht, deshalb ändern sich jetzt andere Schlagwörter. Bitte prüfen Sie die Namen, und bestätigen Sie noch einmal.
bulk-other-tags-repeated = Inzwischen wurde ein Schlagwort verschoben, angelegt oder gelöscht, deshalb ändern sich jetzt andere Schlagwörter. Der Server hat vorher nicht geantwortet und hat die Änderung vielleicht schon gemacht. Sehen Sie in der Liste nach, bevor Sie noch einmal bestätigen.
bulk-tags-unknown = Es wurde noch nichts geändert, weil die Schlagwörter nicht geladen wurden. Ohne sie kann Depaper nicht sagen, welche sich ändern. Bestätigen Sie noch einmal, um es erneut zu versuchen.
bulk-list-unknown = Es wurde noch nichts geändert, weil der Server nicht rechtzeitig gesagt hat, welche Dokumente in der Liste sind.
bulk-list-changing = Es wurde noch nichts geändert, weil sich die Liste ändert, während Depaper sie liest. Versuchen Sie es gleich noch einmal.
bulk-list-changed = Die Liste hat sich geändert, seit Sie sie gesehen haben. Die Frage betrifft die Dokumente, die jetzt darin sind.
bulk-other-number-repeated = Die Auswahl hat jetzt eine andere Anzahl von Dokumenten: { $count }. Der Server hat vorher nicht geantwortet und hat die Änderung vielleicht schon gemacht. Sehen Sie in der Liste nach, bevor Sie noch einmal bestätigen.
bulk-other-documents = Es wurde noch nichts geändert. Inzwischen sind andere Dokumente in der Liste. Prüfen Sie sie, und bestätigen Sie noch einmal.
bulk-other-documents-repeated = Jetzt sind andere Dokumente in der Liste. Der Server hat vorher nicht geantwortet und hat die Änderung vielleicht schon gemacht. Sehen Sie in der Liste nach, bevor Sie noch einmal bestätigen.
bulk-came = Neu in der Liste: { $names }.
bulk-left = Nicht mehr in der Liste: { $names }.
bulk-listing = Depaper sieht nach, welche Dokumente in der Liste sind.
bulk-closed-number = Zur Auswahl gehört inzwischen eine andere Zahl von Dokumenten: { $count }.
bulk-closed-documents = Inzwischen sind andere Dokumente in der Liste.
bulk-closed-tags = Inzwischen wurde ein Schlagwort verschoben, angelegt oder gelöscht, deshalb würden sich jetzt andere Schlagwörter ändern.
bulk-closed-unknown = Die Schlagwörter wurden nicht geladen, deshalb kann Depaper nicht sagen, welche sich ändern würden.
bulk-closed-list = Der Server hat nicht rechtzeitig gesagt, welche Dokumente in der Liste sind.
bulk-closed-changing = Die Liste ändert sich, während Depaper sie liest.
bulk-gone = Gelöscht oder für Sie nicht mehr sichtbar: { $names }.
bulk-no-right = Sie dürfen nicht alle ausgewählten Dokumente ändern.
bulk-old-day = Auf dem Server hat ein neuer Tag begonnen, darum ist die ganze Liste jetzt eine andere. Laden Sie die Liste zuerst neu.
bulk-not-owner = Eines der ausgewählten Dokumente gehört jemand anderem. Nur wem es gehört, kann den Zugriff ändern.
bulk-uncounted = Anwenden geht erst, wenn Depaper weiß, was die ausgewählten Dokumente haben. Ihre Auswahl bleibt.
bulk-counting = Depaper sieht noch nach, was die ausgewählten Dokumente haben. Danach geht es weiter.
bulk-nothing = Es gibt nichts zu ändern. Die ausgewählten Dokumente sind schon so, wie Sie es möchten.
bulk-not-applied = Es wurde nichts geändert. Depaper konnte nicht herausfinden, was die ausgewählten Dokumente haben.
bulk-waiting =
    { $count ->
        [one] Der Server muss { $count } Dokument noch ändern. Sie können weiterarbeiten.
       *[other] Der Server muss { $count } Dokumente noch ändern. Sie können weiterarbeiten.
    }
bulk-done =
    { $count ->
        [one] Die Änderung an { $count } Dokument ist fertig.
       *[other] Die Änderung an { $count } Dokumenten ist fertig.
    }
bulk-failed =
    { $count ->
        [one] Die Änderung an { $count } Dokument ist fehlgeschlagen. Es wurde nichts geändert.
       *[other] Die Änderung an { $count } Dokumenten ist fehlgeschlagen. Es wurde nichts geändert.
    }
bulk-unanswered =
    { $count ->
        [one] Der Server hat nicht geantwortet. Die Liste zeigt, ob er das { $count } Dokument geändert hat.
       *[other] Der Server hat nicht geantwortet. Die Liste zeigt, ob er die { $count } Dokumente geändert hat.
    }
bulk-unknown =
    { $count ->
        [one] Der Server hat die Änderung an { $count } Dokument. Die Liste zeigt die neuen Werte, sobald er fertig ist.
       *[other] Der Server hat die Änderung an { $count } Dokumenten. Die Liste zeigt die neuen Werte, sobald er fertig ist.
    }
bulk-more = Aktionen
download-selected = Herunterladen …
send-by-mail = Per E-Mail senden …
turn = Seiten drehen …
join = Zusammenfügen …
read-again = Neu einlesen …
zones-run = Formularfelder lesen …
zones-question =
    { $count ->
        [one] Formularfelder in { $count } Dokument lesen?
       *[other] Formularfelder in { $count } Dokumenten lesen?
    }
zones-template = Vorlage
zones-match = Alle passenden Vorlagen
zones-version = Dateiversion
zones-original = Originaldatei
zones-version-name = Version { $number }
pdf-continues = Die Anfrage läuft auch nach dem Schließen des Fensters weiter.
pdf-native = Schalten Sie „{ $setting }“ in den Einstellungen aus. Geben Sie das Passwort in der Dokumentvorschau ein und wählen Sie dann „PDF-Passwort entfernen“.
pdf-too-long = Der Editor kann PDF-Dateien mit 1 bis 100.000 Seiten öffnen.
document-actions = Dokumentaktionen
pdf-edit = PDF-Seiten bearbeiten
pdf-unlock = PDF-Passwort entfernen
pdf-enter = Geben Sie das Passwort zuerst in der Vorschau ein. Entfernen Sie dann das Passwort, um die Seiten zu bearbeiten.
pdf-unreadable = Depaper konnte diese PDF-Datei nicht lesen. Schließen Sie den Editor und versuchen Sie es erneut.
pdf-original = Der Editor verwendet die ursprüngliche PDF-Datei der ausgewählten Version.
pdf-page = Seite { $number }
pdf-part = Teil { $number }
pdf-order = Seiten in der neuen Reihenfolge
pdf-count = Verbleibende Seiten: { $pages } · Teile: { $parts }
pdf-all = Alle Seiten auswählen
pdf-none = Auswahl aufheben
pdf-left = Seite { $number } nach links drehen
pdf-right = Seite { $number } nach rechts drehen
pdf-remove = Seite { $number } entfernen
pdf-many-left = Ausgewählte Seiten nach links drehen
pdf-many-right = Ausgewählte Seiten nach rechts drehen
pdf-many-remove = Ausgewählte Seiten entfernen
pdf-cut = Nach Seite { $number } trennen
pdf-uncut = Trennung nach Seite { $number } aufheben
pdf-reset = Seiten zurücksetzen
pdf-empty = Behalten Sie mindestens eine Seite, um fortzufahren.
pdf-next = Weiter
pdf-back = Zurück
pdf-confirm = Bestätigen
pdf-review = PDF-Änderungen prüfen
pdf-result = Speichern als
pdf-create = Neue Dokumente
pdf-version = Neue Version
pdf-split-help = Jeder Teil wird zu einem eigenen Dokument. Heben Sie alle Trennungen auf, um eine neue Version zu erstellen.
pdf-copy = Felder und Zugriffsrechte übernehmen
pdf-trash = Das ursprüngliche Dokument mit allen Versionen nach dem Import in den Papierkorb verschieben
pdf-leave = Das ursprüngliche Dokument und seine Versionen bleiben erhalten.
pdf-keep = Die aktuelle Datei bleibt als frühere Version verfügbar.
pdf-unlock-help = Mit der Bestätigung senden Sie das Passwort für diesen Vorgang an Depaper. Der Server speichert es nicht. Alle mit Zugriff auf die neue Datei können sie ohne Passwort lesen. Das Original bleibt geschützt.
pdf-shared = Alle mit Zugriff auf dieses Dokument können die neue Version lesen. Links zur neuesten Datei zeigen diese Version ebenfalls.
pdf-unsaved = Speichern oder verwerfen Sie Ihre Änderungen vor dem Bearbeiten der PDF-Datei.
pdf-changed = Die Datei oder ihr Dokument hat sich geändert. Schließen Sie den Editor und prüfen Sie das Dokument.
pdf-discard = PDF-Änderungen verwerfen?
pdf-continue = Weiter bearbeiten
pdf-close = Änderungen verwerfen
pdf-waiting = Der Server bereitet die PDF-Datei vor. Sie können weiterarbeiten.
pdf-done = Die PDF-Datei ist für den Import bereit. Sie können die neuen Dateien unter Uploads verfolgen.
pdf-ended = Der Server hat die PDF-Aufgabe beendet. Prüfen Sie das Ergebnis unter Uploads.
pdf-failed = Der PDF-Vorgang ist fehlgeschlagen.
pdf-unanswered = Keine Antwort. Prüfen Sie die Aufgaben und Uploads, bevor Sie es erneut versuchen.
pdf-unknown = Depaper konnte die PDF-Aufgabe nicht prüfen. Prüfen Sie das Dokument und die Uploads.

file-versions = Dateiversionen
combine-attach = Ein anderes Dokument hinzufügen
combine-versions = Als Versionen zusammenführen
combine-confirm = Zusammenführen
combine-filter = Wählen Sie die Dokumente einzeln aus, um sie als Versionen zusammenzuführen.
combine-few = Wählen Sie mindestens zwei Dokumente für die Zusammenführung als Versionen aus.
combine-search = Dokument nach Titel suchen
combine-root = Felder übernehmen von
combine-order = Reihenfolge der hinzugefügten Dateien
combine-order-help = Die Dateien dieses Dokuments stehen am Anfang. Ordnen Sie die übrigen von alt nach neu. Die letzte Datei wird zur aktuellen Version.
combine-fields = „{ $title }“ behält seine Felder und Rechte. Fehlt die Archivnummer, erhält es die erste vorhandene der anderen Dokumente.
combine-access = Die anderen Dokumente verschwinden aus der Liste. Ihre Dateien werden zu Versionen. Wer dieses Dokument lesen darf, sieht auch die neuen Dateien und Notizen. Öffentliche Links behalten ihre Dateien.
combine-final = Die übrigen Titel, Schlagwörter und eingehenden Verweise gehen verloren. Sie können dies nicht rückgängig machen.
combine-owner = Alle Dokumente müssen Ihnen gehören oder ohne Eigentümer sein. Sie brauchen auch die Rechte zum Ändern und Löschen von Dokumenten.
combine-several = Ein Dokument mit mehreren Versionen können Sie nur als verbleibendes Dokument auswählen.
combine-unsaved = Speichern oder verwerfen Sie zuerst die Änderungen in den offenen Dokumenten.
combine-uploading = Warten Sie, bis der Upload abgeschlossen ist.
combine-gone = Ein Dokument ist nicht mehr verfügbar. Prüfen Sie die Auswahl.
combine-waiting = Der Server führt die Dokumente als Versionen zusammen.
combine-failed = Der Server konnte die Dokumente nicht als Versionen zusammenführen.
combine-unanswered = Der Server hat nicht geantwortet. Prüfen Sie vor einem erneuten Versuch die Dateiversionen.
combine-unknown = Der Server hat den Auftrag angenommen. Prüfen Sie später die Dateiversionen.
combine-done = Der Server hat { $count } Dokumente als Versionen zusammengeführt.
combine-open = Verbleibendes Dokument öffnen
file-upload = Version hochladen
file-choose = Datei auswählen
file-upload-help = Die neue Datei wird die neueste Version dieses Dokuments. Die anderen Dateien bleiben erhalten.
file-upload-name = Versionsname (optional)
file-viewing = Sie sehen eine ältere Datei. Unter „Dateiversionen“ können Sie die neueste Datei wieder auswählen.
file-rename = Version umbenennen
file-version-name = Versionsname
file-name-help = Lassen Sie das Feld leer, um den Namen zu entfernen.
file-delete = Version löschen
file-delete-ask = { $name } in den Papierkorb verschieben? Das Dokument und seine anderen Versionen bleiben erhalten.
file-discard-question = Textänderungen verwerfen?
file-discard = Textänderungen verwerfen
file-discard-help = Beim Wechsel der Datei gehen Ihre ungespeicherten Textkorrekturen verloren. Änderungen an den Dokumentfeldern bleiben erhalten.
zones-replace = Der Server liest die neueste Datei. Erkannte Werte ersetzen vorhandene Einträge im Dokument.
zones-replace-one = Werte aus dieser Datei ersetzen vorhandene Einträge im Hauptdokument.
zones-force = Die Vorlage wird auch angewendet, wenn ihre Regel nicht zutrifft.
zones-disabled = Diese Vorlage ist deaktiviert. Sie wird einmal angewendet, auch wenn ihre Regel nicht zutrifft.
zones-changed = Die Vorlage ist in dieser Form nicht mehr verfügbar. Schließen Sie diesen Dialog und prüfen Sie die Vorlage erneut.
zones-unsaved = Gespeichertes Dokument verwenden?
zones-draft = Sie haben ungespeicherte Änderungen. Der Server verwendet das gespeicherte Dokument. Ihre Eingaben bleiben zur Prüfung geöffnet.
zones-continue = Weiter
zones-confirm = Felder lesen
zones-skipped = Für dieses Dokument wurde keine passende Vorlage gefunden.
zones-waiting = Der Server liest die Formularfelder.
zones-done = Der Server hat das Lesen der Formularfelder abgeschlossen.
zones-failed = Der Server konnte nicht alle Formularfelder lesen. Prüfen Sie vor einem neuen Versuch, welche Dokumente geändert wurden.
zones-unanswered = Der Server hat nicht geantwortet. Prüfen Sie vor einem neuen Versuch, ob die Aufgabe gestartet wurde.
zones-unknown = Der Server hat die Anfrage erhalten. Prüfen Sie die Felder später.

run-workflow = Arbeitsablauf ausführen …
run-not-owner = Gehört ein Dokument jemandem, kann nur der Eigentümer dafür einen Arbeitsablauf starten.
run-question =
    { $count ->
        [one] Arbeitsablauf für { $count } Dokument ausführen?
       *[other] Arbeitsablauf für { $count } Dokumente ausführen?
    }
run-choice = Arbeitsablauf
run-ignore = Filter ignorieren
run-ignore-help = Den Arbeitsablauf auch für Dokumente ausführen, die nicht zu den Filtern passen.
run-latest = Der Server prüft für jedes Dokument den aktuellen Arbeitsablauf. Änderungen am Arbeitsablauf können sich auf noch wartende Dokumente auswirken.
run-trash = Dieser Arbeitsablauf verschiebt passende Dokumente in den Papierkorb.
run-trash-all = Dieser Arbeitsablauf verschiebt alle ausgewählten Dokumente in den Papierkorb.
run-changed = Der Arbeitsablauf hat sich geändert. Schließen Sie diesen Dialog und prüfen Sie den Ablauf vor einem neuen Versuch.
run-confirm = Ausführen
run-waiting = Der Server führt den Arbeitsablauf aus.
run-done = Der Auftrag für den Arbeitsablauf ist abgeschlossen.
run-failed = Der Arbeitsablauf konnte nicht abgeschlossen werden. Prüfen Sie vor einem neuen Versuch, welche Dokumente sich geändert haben.
run-failed-for = Der Arbeitsablauf ist bei diesen Dokumenten fehlgeschlagen: { $names }
run-uncertain-for = Prüfen Sie vor einem neuen Versuch diese Dokumente. Der Server konnte die Änderungen nicht bestätigen: { $names }
zones-failed-for = Die Formularfelder konnten nicht gelesen werden: { $names }
run-unanswered = Der Server hat nicht geantwortet. Prüfen Sie vor einem neuen Versuch, ob der Arbeitsablauf gelaufen ist.
run-unknown = Der Server hat den Auftrag erhalten. Prüfen Sie später das Ergebnis bei den Dokumenten.
delete-selected = Löschen …

## Documents in an e-mail

chosen-titles =
    { $count ->
        [one] Das Dokument
       *[other] Die Dokumente
    }
chosen-more =
    { $count ->
        [one] und { $count } weiteres
       *[other] und { $count } weitere
    }

mail-question =
    { $count ->
        [one] { $count } Dokument per E-Mail senden
       *[other] { $count } Dokumente per E-Mail senden
    }
mail-too-many = Eine E-Mail kann höchstens { $count } Dokumente haben. Bitte wählen Sie weniger aus.
mail-sender = Die E-Mail kommt von der Adresse dieser Installation und nicht von Ihnen. Antworten gehen auch dorthin.
mail-addresses = An
mail-addresses-hint = Mehrere Adressen trennen Sie mit Kommas. Alle sehen alle Adressen.
mail-message = Nachricht
mail-archive =
    { $count ->
        [one] Archivversion senden
       *[other] Archivversionen senden
    }
mail-archive-hint =
    { $count ->
        [one] Sonst wird die Originaldatei verschickt.
       *[other] Sonst werden die Originaldateien verschickt.
    }
mail-no-archive =
    { $count ->
        [one] Das Dokument hat keine Archivversion, deshalb wird die Originaldatei verschickt.
       *[other] Nicht jedes Dokument hat eine Archivversion, deshalb werden die Originaldateien verschickt.
    }
mail-size = Die meisten Mailserver nehmen keine großen E-Mails an, viele nicht mehr als 25 MB.
mail-confirm = Senden
mail-sending = Wird gesendet …
mail-wait = Die E-Mail ist auf dem Weg zum Mailserver. Mit großen Dateien kann das einige Minuten dauern. Sie können dieses Fenster schließen und weiterarbeiten.
mail-done =
    { $count ->
        [one] Die E-Mail mit { $count } Dokument ist verschickt.
       *[other] Die E-Mail mit { $count } Dokumenten ist verschickt.
    }
mail-failed =
    { $count ->
        [one] Die E-Mail mit { $count } Dokument wurde nicht verschickt.
       *[other] Die E-Mail mit { $count } Dokumenten wurde nicht verschickt.
    }
mail-open = Der Server hat den Versand nicht bestätigt. Wenn Sie die E-Mail erneut senden, kann sie zweimal ankommen. Prüfen Sie zuerst den Dokumentverlauf, sofern Sie darauf zugreifen können.
mail-missing-files = In der Auswahl fehlen Dokumente. Prüfen Sie vor dem Versand die Liste.
mail-too-often =
    { $minutes ->
        [one] Sie haben in der letzten Stunde viele Empfänger angeschrieben. Diese E-Mail können Sie in { $minutes } Minute senden.
       *[other] Sie haben in der letzten Stunde viele Empfänger angeschrieben. Diese E-Mail können Sie in { $minutes } Minuten senden.
    }

## Turning, joining and other work on the selected documents

names-and-more = { $names } und { $count } weitere
zip-question =
    { $count ->
        [one] { $count } Dokument herunterladen?
       *[other] { $count } Dokumente herunterladen?
    }
zip-help = Die Dateien kommen als eine ZIP-Datei. Wenn der Server eine davon nicht lesen kann, steht in missing-files.txt darin, welche es ist.
zip-files = Dateien
zip-archive = Archivversionen
zip-originals = Originale
zip-both = Archivversionen und Originale
zip-archive-help = Bei einem Dokument ohne Archivversion kommt das Original.
zip-folders = Ordner und Namen des Archivs verwenden
zip-folders-help = Ohne das hat der Name jeder Datei das Datum, den Korrespondenten und den Titel.
zip-confirm = Herunterladen
zip-started =
    { $count ->
        [one] Ihr Browser bekommt { $count } Dokument als ZIP-Datei und zeigt, wie weit er ist.
       *[other] Ihr Browser bekommt { $count } Dokumente als eine ZIP-Datei und zeigt, wie weit er ist.
    }
zip-failed = Das Herunterladen hat nicht begonnen.
turn-not-owner = Eines der ausgewählten Dokumente gehört jemand anderem. Nur wem es gehört, kann seine Seiten drehen.
turn-too-many = Depaper kann höchstens { $count } Dokumente auf einmal drehen. Bitte wählen Sie weniger aus.
turn-question =
    { $count ->
        [one] Seiten von { $count } Dokument drehen?
       *[other] Seiten von { $count } Dokumenten drehen?
    }
turn-confirm = Drehen
turn-left = Nach links drehen
turn-right = Nach rechts drehen
turn-none = Noch nicht gedreht
turn-by-90 = Um 90 Grad nach rechts gedreht
turn-by-180 = Um 180 Grad gedreht
turn-by-270 = Um 90 Grad nach links gedreht
turn-help = Nur PDF-Dateien lassen sich drehen. Jedes Dokument bekommt eine neue Version seiner Datei. Die alte Version bleibt.
join-may-not-add = Zum Zusammenfügen brauchen Sie das Recht, Dokumente hinzuzufügen.
join-whole-list = Zum Zusammenfügen wählen Sie die Dokumente bitte einzeln aus. Bei der ganzen Liste ist die Reihenfolge der Seiten nicht bekannt.
join-too-few = Zum Zusammenfügen wählen Sie bitte mindestens zwei Dokumente aus.
join-question =
    { $count ->
        [one] { $count } Dokument zusammenfügen?
       *[other] { $count } Dokumente zusammenfügen?
    }
join-confirm = Zusammenfügen
join-help = Das Archiv bekommt ein neues Dokument mit den Seiten dieser Dokumente, in dieser Reihenfolge.
join-order = Reihenfolge der Seiten
order-drag = { $title } verschieben
order-up = { $title } nach oben
order-down = { $title } nach unten
order-moved = { $title } ist jetzt Nummer { $position } von { $count }.
join-left-out = Keine PDF-Datei. Sie wird ausgelassen.
join-with-archive = Ist mit der Archivversion dabei.
join-too-few-files = Weniger als zwei dieser Dokumente können dabei sein.
join-gone =
    { $count ->
        [one] { $count } ausgewähltes Dokument ist nicht mehr im Archiv.
       *[other] { $count } ausgewählte Dokumente sind nicht mehr im Archiv.
    }
join-like = Felder übernehmen von
join-like-none = Keinem Dokument
join-like-one = { $position }. { $title }
join-like-help = Ohne ein Dokument wird das neue wie eine neue Datei behandelt.
join-archive = Bei Dateien, die keine PDF-Dateien sind, die Archivversion verwenden
join-archive-help = Sonst werden solche Dateien ausgelassen.
join-remove = Die alten Dokumente in den Papierkorb legen
join-remove-help = Das geschieht, sobald das neue Dokument im Archiv ist. Was ausgelassen wird, bleibt.
join-scans =
    { $count ->
        [one] Das neue Dokument bekommt nur die Archivversion von { $count } Datei. Ihr Original kommt in den Papierkorb.
       *[other] Das neue Dokument bekommt nur die Archivversionen von { $count } Dateien. Ihre Originale kommen in den Papierkorb.
    }
join-may-not-delete = Sie dürfen keine Dokumente löschen. Deshalb bleiben die alten.
join-not-owner = Eines der Dokumente gehört jemand anderem. Deshalb bleiben die alten.
turn-waiting =
    { $count ->
        [one] Der Server dreht die Seiten von { $count } Dokument. Sie können weiterarbeiten.
       *[other] Der Server dreht die Seiten von { $count } Dokumenten. Sie können weiterarbeiten.
    }
join-waiting =
    { $count ->
        [one] Der Server fügt { $count } Dokument zusammen. Sie können weiterarbeiten.
       *[other] Der Server fügt { $count } Dokumente zusammen. Sie können weiterarbeiten.
    }
turn-done =
    { $count ->
        [one] Die Seiten von { $count } Dokument sind gedreht. Das Archiv nimmt die neue Datei gerade auf.
       *[other] Die Seiten von { $count } Dokumenten sind gedreht. Das Archiv nimmt die neuen Dateien gerade auf.
    }
join-done =
    { $count ->
        [one] Die neue Datei hat die Seiten von { $count } Dokument. Das Archiv nimmt sie gerade auf.
       *[other] Die neue Datei hat die Seiten von { $count } Dokumenten. Das Archiv nimmt sie gerade auf.
    }
pages-nothing = Es gibt keine neue Datei, weil keines der Dokumente dabei sein konnte.
turn-ended = Der Server ist mit dem Drehen fertig. Bitte sehen Sie sich die Dokumente an, denn einige können ausgelassen worden sein.
join-ended = Der Server ist mit dem Zusammenfügen fertig. Bitte sehen Sie sich das neue Dokument an, bevor Sie die alten löschen, denn einige können ausgelassen worden sein.
turn-partly = Nicht alle Dokumente wurden gedreht. Depaper konnte diese nicht drehen: { $names }
turn-failed =
    { $count ->
        [one] Das Drehen der Seiten von { $count } Dokument ist fehlgeschlagen.
       *[other] Das Drehen der Seiten von { $count } Dokumenten ist fehlgeschlagen.
    }
join-failed =
    { $count ->
        [one] Das Zusammenfügen von { $count } Dokument ist fehlgeschlagen. Die alten bleiben.
       *[other] Das Zusammenfügen von { $count } Dokumenten ist fehlgeschlagen. Die alten bleiben.
    }
turn-unanswered =
    { $count ->
        [one] Der Server hat nicht geantwortet. Bitte sehen Sie bei dem { $count } Dokument nach, ob seine Seiten gedreht sind.
       *[other] Der Server hat nicht geantwortet. Bitte sehen Sie bei den { $count } Dokumenten nach, ob ihre Seiten gedreht sind.
    }
join-unanswered = Der Server hat nicht geantwortet. Bitte sehen Sie in der Liste nach, ob es ein neues Dokument gibt.
turn-unknown =
    { $count ->
        [one] Der Server dreht die Seiten von { $count } Dokument. Das Dokument zeigt es, sobald er fertig ist.
       *[other] Der Server dreht die Seiten von { $count } Dokumenten. Die Dokumente zeigen es, sobald er fertig ist.
    }
join-unknown = Der Server fügt die Dokumente zusammen. Das neue steht in der Liste, sobald er fertig ist.
pages-not-a-pdf = Ausgelassen, keine PDF-Datei: { $names }
pages-needs-password = Ausgelassen, mit einem Passwort geschützt: { $names }
pages-file-missing = Ausgelassen, die Datei fehlt auf dem Server: { $names }
pages-damaged = Ausgelassen, die Datei ist beschädigt: { $names }
pages-wrong-password = Ausgelassen, das Passwort ist falsch: { $names }
pages-no-password = Ausgelassen, die Datei hat kein Passwort: { $names }
pages-no-such-page = Ausgelassen, die angeforderte Seite fehlt: { $names }
pages-no-pages-left = Ausgelassen, die Datei hätte keine Seiten mehr: { $names }
pages-unknown-reason = Der Server hat diese Dokumente ausgelassen: { $names }
pages-unsure = Es können noch mehr Dokumente ausgelassen worden sein.
pages-without-bookmarks = In der neuen Datei fehlen die Lesezeichen von: { $names }
selection-clear = Auswahl aufheben

## Document page

section-details = Details
section-content = Inhalt
section-metadata = Dateiangaben
section-preview = Vorschau
section-notes = Notizen
section-history = Verlauf
section-duplicates = Duplikate

notes-tab = Notizen ({ $count })
notes-none = Zu diesem Dokument hat noch niemand eine Notiz geschrieben.
note-new = Neue Notiz
note-write = Schreiben
note-hint = Hier funktioniert Markdown, zum Beispiel **fett**, Listen und Links.
note-preview-empty = Es gibt noch keinen Text.
note-add = Notiz hinzufügen
note-kept = Ihre Notiz ist nicht hinzugefügt. Der Text steht noch im Feld.
note-not-allowed = Sie können diesem Dokument keine Notizen mehr hinzufügen. Ihr Text bleibt hier, bis Sie die Seite verlassen, damit Sie ihn kopieren können.
note-unanswered = Der Server hat nicht geantwortet. Noch weiß niemand, ob er Ihre Notiz hat. Der Text steht noch hier. Sehen Sie in der Liste nach, bevor Sie ihn noch einmal hinzufügen.
note-look = Notizen neu laden
note-more = Ganze Notiz zeigen
note-less = Weniger zeigen
note-delete = Notiz löschen
note-delete-one = Notiz löschen: { $text }
note-delete-title = Diese Notiz löschen?
note-delete-reason = Die Notiz von { $name } verschwindet für alle, und niemand kann sie zurückholen.
note-delete-reason-unknown = Diese Notiz verschwindet für alle, und niemand kann sie zurückholen.
person-unknown = Privater oder gelöschter Benutzer
markdown-done = Erledigt
markdown-open = Offen

history-created = Dokument angelegt
history-changed = Änderung
history-empty = Es ist keine Änderung verzeichnet.
history-by-nobody = Automatisch oder von einem gelöschten Benutzer
history-nothing = Kein Wert
history-before = Vorher: { $value }
history-tags-added = Schlagwörter hinzugefügt
history-tags-removed = Schlagwörter entfernt
history-hidden-tags =
    { $count ->
        [one] { $count } privates oder gelöschtes Schlagwort
       *[other] { $count } private oder gelöschte Schlagwörter
    }
history-private-field = Ein privates eigenes Feld
history-note-added = Notiz hinzugefügt
history-note-deleted = Notiz gelöscht
history-mail = Per E-Mail gesendet an
history-share-link-added = Freigabelink erstellt
history-share-link-deleted = Freigabelink gelöscht
history-version-added = Version hinzugefügt
history-version-deleted = Version gelöscht
history-version-label = Name einer Version
history-merged =
    { $count ->
        [one] { $count } Dokument wurde eine Version von diesem
       *[other] { $count } Dokumente wurden Versionen von diesem
    }
history-deleted-at = In den Papierkorb gelegt
history-restored-at = Aus dem Papierkorb geholt
history-more = Ältere Einträge zeigen (noch { $count })

file-original = Original
file-archive = Archivversion
file-original-name = Name beim Hochladen
file-place = Datei im Archiv
file-archive-place = Datei der Archivversion
file-type = Dateityp
file-size-name = Größe
file-missing = Die Datei ist nicht an ihrem Platz
file-checksum = SHA-256
file-archive-checksum = SHA-256 der Archivversion
file-original-properties = Angaben im Original
file-archive-properties = Angaben in der Archivversion
barcodes = Barcodes
barcode-page = Seite
barcode-type = Art
barcode-content = Inhalt
copy-value = Kopieren: { $name }
value-copied = In der Zwischenablage: { $name }
value-not-copied = Der Browser hat das nicht kopiert: { $name }

duplicates-help = Diese Dokumente haben dieselbe Datei.
duplicate-in-trash = Im Papierkorb
document-sections = Bereiche des Dokuments
field-title = Titel
field-serial = Archivnummer
field-serial-hint = Die Nummer auf dem Etikett des Papieroriginals.
next-serial = Nächste freie Nummer eintragen
field-created = Datum
field-correspondent = Korrespondent
field-type = Dokumentart
field-path = Speicherpfad
field-tags = Schlagwörter
no-tags = Keine Schlagwörter
default-path = Ohne Angabe gilt der Standardpfad des Servers.
private-value = Der jetzige Wert ist privat. Er bleibt, bis Sie einen anderen wählen.
no-value = kein Wert
no-content = Dieses Dokument hat keinen Text.
filter-by-new-tab = Dokumente mit { $name }, in neuem Tab
filter-by-tags-new-tab = Dokumente mit diesen Schlagwörtern, in neuem Tab
new-correspondent = Neuer Korrespondent
new-type = Neue Dokumentart
new-path = Neuer Speicherpfad
new-tag = Neues Schlagwort
new-without-owner = Nach Ihren Einstellungen bekommt es keinen Eigentümer. Alle mit dem Recht für diese Art von Objekten können es sehen und ändern.
new-for-other-owner = { $reader ->
    [administrator] Nach Ihren Einstellungen gehört es jemand anderem.
   *[user] Nach Ihren Einstellungen gehört es jemand anderem. Vielleicht können Sie es dann nicht sehen.
}
name-missing = Diesen Namen gibt es in der Liste nicht.
name-several = Mehrere Einträge haben diesen Namen. Wählen Sie einen aus der Liste.
create-name = „{ $name }“ anlegen
date-incomplete = Das ist kein vollständiges Datum. Schreiben Sie es so: { $form }.
date-form =
    { $order ->
        [mdy] MM{ $sign }TT{ $sign }JJJJ
        [dmy] TT{ $sign }MM{ $sign }JJJJ
       *[ymd] JJJJ{ $sign }MM{ $sign }TT
    }
date-no-day = Dieser Monat hat keinen { $day }. Tag.
date-year = Schreiben Sie ein Jahr von { $first } bis { $last }.
name = Name
create = Anlegen
cancel = Abbrechen
no-match = Kein Treffer.
show-choices = Auswahl zeigen
show-calendar = Kalender zeigen: { $field }
previous-month = Voriger Monat
next-month = Nächster Monat
remove = Entfernen:
save = Speichern
saving = Wird gespeichert
saved = Gespeichert.
save-next = Speichern und nächstes öffnen
save-close = Speichern und zur Liste
save-next-short = und nächstes öffnen
save-close-short = und zur Liste
discard = Änderungen verwerfen
inbox-skipped = Die Schlagwörter des Posteingangs wurden nicht automatisch entfernt, da die Liste der Schlagwörter unvollständig war. Ihre anderen Änderungen wurden gespeichert.
saved-title = Gespeichert: { $title }
saved-no-access = Gespeichert. Sie können dieses Dokument nicht mehr sehen.
entries-kept = Nichts wurde gespeichert. Ihre Eingaben sind noch hier.
save-tags-unknown = Nichts wurde gespeichert, weil die Namen der Schlagwörter nicht geladen wurden. Eines davon könnte mit einem Schlagwort wegfallen, das dieses Speichern entfernt. Ihre Eingaben sind noch hier.
save-with-inbox =
    { $count ->
        [one] Ihre Einstellungen entfernen Schlagwörter des Posteingangs bei jedem Speichern. Dieses Schlagwort liegt unter { $parents } und wird auch entfernt: { $tags }
       *[other] Ihre Einstellungen entfernen Schlagwörter des Posteingangs bei jedem Speichern. Diese Schlagwörter liegen unter { $parents } und werden auch entfernt: { $tags }
    }
save-more-tags = Nichts wurde gespeichert. Dieses Speichern würde auch ein Schlagwort unter einem Schlagwort des Posteingangs entfernen, das diese Seite vorher nicht genannt hat. Sehen Sie sich die Namen darunter an, und speichern Sie noch einmal.
# After a save. The connection broke before the answer came.
save-unanswered = Der Server hat nicht geantwortet. Noch ist nicht klar, ob er Ihre Änderungen hat. Ihre Eingaben sind noch hier.
# Above the form. $fields are the names of custom fields.
fields-deleted =
    { $count ->
        [one] Das eigene Feld { $fields } wurde gelöscht. Ihre Eingabe dort kann nicht gespeichert werden, alles andere schon.
       *[other] Diese eigenen Felder wurden gelöscht: { $fields }. Ihre Eingaben dort können nicht gespeichert werden, alles andere schon.
    }
# At a custom field that somebody has deleted.
field-deleted = Dieses eigene Feld wurde gelöscht. Sie können Ihre Eingabe noch kopieren.
reasons-at-fields = Nichts wurde gespeichert. Der Grund steht beim Feld: { $fields }
conflict = Jemand anderes hat dasselbe Feld geändert: { $fields }
conflict-stops = Nichts wurde gespeichert. Entscheiden Sie zuerst, was bleiben soll: { $fields }
open-stops = Nichts wurde gespeichert. Vervollständigen Sie zuerst diese Felder: { $fields }
show-field = Feld zeigen
conflict-value = Jemand anderes hat gespeichert: { $value }
conflict-take = Übernehmen
conflict-keep = Meine Eingabe behalten
# In the place of the value, when somebody else has taken the custom field away.
conflict-gone = Jemand anderes hat dieses Feld vom Dokument entfernt.
tags-new-below =
    { $count ->
        [one] Neu in der Zwischenzeit: { $tags } gehört zu etwas, das Sie entfernt haben: { $parents }
       *[other] Neu in der Zwischenzeit: { $tags } gehören zu etwas, das Sie entfernt haben: { $parents }
    }
tags-left-below =
    { $count ->
        [one] { $tags } gehört zu etwas, das Sie entfernt haben: { $parents }
       *[other] { $tags } gehören zu etwas, das Sie entfernt haben: { $parents }
    }
tags-keep-all = Alle behalten
tags-remove-all = Alle entfernen
tags-added = Vom Server ergänzt: { $tags }
tags-added-with = Zusammen mit { $others } ergänzt: { $tags }
tags-removed = Vom Server entfernt: { $tags }
tags-removed-with = Entfernt: { $tags }, zusammen mit: { $others }
tags-removed-inbox = Entfernt, weil Ihre Einstellungen Schlagwörter des Posteingangs bei jedem Speichern entfernen: { $tags }
tags-stay = Vom Server nicht entfernt: { $tags }
tags-stay-for = Wegen { $others } noch da: { $tags }
tags-stay-hidden =
    { $count ->
        [one] { $tags } bleibt, weil ein Schlagwort dazugehört, das Sie nicht sehen dürfen.
       *[other] Diese Schlagwörter bleiben, weil ein Schlagwort dazugehört, das Sie nicht sehen dürfen: { $tags }
    }
document-gone = Dieses Dokument wurde gelöscht, oder Sie dürfen es nicht mehr sehen. Ihre Eingaben sind noch auf dieser Seite.
document-file-gone = Diese Dateiversion ist nicht mehr verfügbar. Sie können Ihre Änderungen noch kopieren.
document-unbound = In diesem Entwurf fehlt die Angabe, welche Datei Sie bearbeitet haben. Kopieren Sie Ihre Änderungen, bevor Sie das Dokument schließen.
document-editing-earlier = Es gibt eine neuere Datei. Ihre Textänderungen gelten für die hier gezeigte ältere Datei.
document-missing = Dieses Dokument wurde gelöscht, oder Sie dürfen es nicht mehr sehen.
read-only = Sie können dieses Dokument lesen, aber nicht ändern.
close-document = Zurück zur Liste
previous-document = Voriges Dokument
next-document = Nächstes Dokument
document-of = { $position } von { $count }
download = Herunterladen
download-archive = Archivdatei (PDF)
download-original = Originaldatei
download-named = Mit dem Dateinamen des Speicherpfads
delete-document = Dieses Dokument löschen
delete-title = Dieses Dokument löschen?
delete-reason = { $title } kommt in den Papierkorb.
delete-entries = Die Eingaben auf dieser Seite, die nicht gespeichert sind, gehen verloren.
delete-confirm = In den Papierkorb
document-deleted = Im Papierkorb: { $title }
open-trash = Papierkorb öffnen

## Suggestions for the fields of a document

suggestions-ask = Vorschläge suchen
suggestions-asking = Vorschläge werden gesucht …
suggestions-again = Neu suchen
suggestions-count =
    { $count ->
        [0] Keine Vorschläge
        [one] { $count } Vorschlag
       *[other] { $count } Vorschläge
    }
suggestions-none-left = Keine Vorschläge mehr
suggestions-failed = Die Vorschläge wurden nicht geladen.
suggestions-for = Vorschläge für { $field }
suggestion-back = Zurück zu { $name }
suggestions-more = { $count } weitere

## Deleting selected documents, and reading them again

delete-not-owner = Eines der ausgewählten Dokumente gehört jemand anderem. Nur wem es gehört, kann es löschen.
delete-may-not = Sie haben nicht das Recht, Dokumente zu löschen.
delete-question =
    { $count ->
        [one] { $count } Dokument löschen?
       *[other] { $count } Dokumente löschen?
    }
delete-goes-to-trash =
    { $count ->
        [one] Es kommt mit allen seinen Versionen in den Papierkorb.
       *[other] Sie kommen mit allen ihren Versionen in den Papierkorb.
    }
delete-days =
    { $days ->
        [one] Der Papierkorb behält ein Dokument { $days } Tag. So lange können Sie es zurückholen. Danach löscht es der Server endgültig.
       *[other] Der Papierkorb behält ein Dokument { $days } Tage. So lange können Sie es zurückholen. Danach löscht es der Server endgültig.
    }
delete-no-days = Ein Dokument bleibt im Papierkorb, bis jemand es endgültig löscht. So lange können Sie es zurückholen.
delete-waiting =
    { $count ->
        [one] Der Server verschiebt { $count } Dokument in den Papierkorb.
       *[other] Der Server verschiebt { $count } Dokumente in den Papierkorb. Sie können weiterarbeiten.
    }
delete-done =
    { $count ->
        [one] { $count } Dokument ist im Papierkorb.
       *[other] { $count } Dokumente sind im Papierkorb.
    }
delete-done-one = Im Papierkorb: { $title }
undo = Rückgängig
undo-waiting =
    { $count ->
        [one] Der Papierkorb ist noch beschäftigt. Danach kommt { $count } Dokument zurück. Wenn Sie diesen Tab schließen, bleibt es im Papierkorb.
       *[other] Der Papierkorb ist noch beschäftigt. Danach kommen { $count } Dokumente zurück. Wenn Sie diesen Tab schließen, bleiben sie im Papierkorb.
    }
undo-progress =
    { $count ->
        [one] Depaper stellt { $count } Dokument wieder her.
       *[other] Depaper stellt { $count } Dokumente wieder her. Das geht weiter, wenn Sie diesen Tab schließen.
    }
undo-some =
    { $count ->
        [one] { $count } Dokument ist wieder da. Nicht mehr im Papierkorb: { $gone }.
       *[other] { $count } Dokumente sind wieder da. Nicht mehr im Papierkorb: { $gone }.
    }
undo-none = Keines dieser Dokumente ist noch im Papierkorb.
delete-failed =
    { $count ->
        [one] { $count } Dokument konnte nicht gelöscht werden. Es wurde nichts gelöscht.
       *[other] { $count } Dokumente konnten nicht gelöscht werden. Es wurde nichts gelöscht.
    }
delete-unanswered = Der Server hat nicht geantwortet. Der Papierkorb zeigt, ob die Dokumente dort sind.
delete-unknown = Der Server verschiebt die Dokumente in den Papierkorb. Danach sind sie nicht mehr in der Liste.
read-question =
    { $count ->
        [one] { $count } Dokument neu einlesen?
       *[other] { $count } Dokumente neu einlesen?
    }
read-help = Der Server liest das gespeicherte Original mit den jetzigen Einstellungen, zum Beispiel mit einer anderen Sprache. Der neue Text und das neue Vorschaubild ersetzen die alten, und auch die Archivversion wird ersetzt, wenn die Einstellungen eine vorsehen. Das Original und alle Felder bleiben.
read-corrected = Auch ein Text, den jemand von Hand korrigiert hat, wird ersetzt.
read-history = Der alte Text bleibt im Verlauf des Dokuments.
read-no-stop = Sobald es begonnen hat, kann niemand es anhalten. Neue Dateien kommen zuerst dran, bei vielen Dokumenten kann es also Stunden dauern.
read-confirm = Neu einlesen
read-waiting = Der Server bereitet das neue Einlesen vor.
read-progress =
    { $count ->
        [one] Der Server liest { $count } Dokument neu ein. Sie können weiterarbeiten.
       *[other] Der Server liest Dokumente neu ein: { $done } von { $count } sind fertig. Sie können weiterarbeiten oder diese Seite schließen.
    }
read-done =
    { $count ->
        [one] { $count } Dokument wurde neu eingelesen.
       *[other] { $count } Dokumente wurden neu eingelesen.
    }
read-canceled =
    { $count ->
        [one] { $count } ausstehender Lesevorgang wurde abgebrochen.
       *[other] { $count } ausstehende Lesevorgänge wurden abgebrochen.
    }
read-partly =
    { $count ->
        [one] { $count } von { $all } Dokumenten konnte nicht neu eingelesen werden. Es bleibt, wie es war.
       *[other] { $count } von { $all } Dokumenten konnten nicht neu eingelesen werden. Sie bleiben, wie sie waren.
    }
read-more-failed =
    { $count ->
        [one] { $count } weiteres Dokument konnte nicht eingelesen werden.
       *[other] { $count } weitere Dokumente konnten nicht eingelesen werden.
    }
read-failed =
    { $count ->
        [one] Das neue Einlesen von { $count } Dokument hat nicht begonnen. Es wurde nichts geändert.
       *[other] Das neue Einlesen von { $count } Dokumenten hat nicht begonnen. Es wurde nichts geändert.
    }
read-unanswered = Der Server hat nicht geantwortet, vielleicht liest er die Dokumente also neu ein. Sehen Sie sich nach einer Weile den Text von einem davon an.
read-unknown =
    { $count ->
        [one] Der Server liest { $count } Dokument neu ein. Danach hat es seinen neuen Text. Depaper kann hier nicht sagen, wann das ist und ob es fehlschlägt.
       *[other] Der Server liest { $count } Dokumente neu ein. Danach hat jedes seinen neuen Text. Depaper kann hier nicht sagen, wann das letzte fertig ist und ob eines fehlschlägt.
    }

## Lists and dialogs of tags, correspondents, document types and storage paths

# Below the title of a list. $kind is tags, correspondents, document_types or storage_paths.
label-count =
    { $kind ->
        [correspondents]
            { $count ->
                [one] { $count } Korrespondent
               *[other] { $count } Korrespondenten
            }
        [document_types]
            { $count ->
                [one] { $count } Dokumentart
               *[other] { $count } Dokumentarten
            }
        [storage_paths]
            { $count ->
                [one] { $count } Speicherpfad
               *[other] { $count } Speicherpfade
            }
       *[tags]
            { $count ->
                [one] { $count } Schlagwort
               *[other] { $count } Schlagwörter
            }
    }
labels-selected = { $selected } von { $count } ausgewählt
labels-deleting = Wird gelöscht
# The field above a list
labels-filter = Name enthält
rows-on-page = Zeilen pro Seite
# The name of a group of buttons
labels-choose = Auswahl
# On a button. $count is the number of entries on all pages.
labels-select-all = Alle auswählen ({ $count })
labels-clear = Auswahl aufheben
labels-share = Zugriff ändern
labels-delete = Löschen
# Somebody has selected entries that belong to others.
labels-locked =
    { $count ->
        [one] { $count } der ausgewählten Einträge gehört jemand anderem. Nur wem er gehört, kann ihn löschen oder den Zugriff ändern.
       *[other] { $count } der ausgewählten Einträge gehören jemand anderem. Nur wem sie gehören, kann sie löschen oder den Zugriff ändern.
    }
labels-none =
    { $kind ->
        [correspondents] Es gibt noch keine Korrespondenten.
        [document_types] Es gibt noch keine Dokumentarten.
        [storage_paths] Es gibt noch keine Speicherpfade.
       *[tags] Es gibt noch keine Schlagwörter.
    }
labels-none-help = Mit der Schaltfläche oben entsteht der erste Eintrag.
labels-no-match = Kein Name enthält „{ $name }“.
labels-no-match-help = Ändern Sie den Filter, oder leeren Sie ihn, um alles zu sehen.
labels-actions = Aktionen
# For screen readers, at a tag of a tree. $name is the tag above it.
label-below = unter { $name }
label-color = Farbe
# The title of a column: the date of the newest document of a correspondent
label-last = Letztes Dokument
# The buttons of one row. $name is the name of the entry.
label-edit = { $name } bearbeiten
label-delete = { $name } löschen
label-actions = Aktionen für { $name }
label-documents =
    { $count ->
        [one] { $count } Dokument mit { $name } anzeigen
       *[other] { $count } Dokumente mit { $name } anzeigen
    }
# In a menu
label-show =
    { $count ->
        [one] { $count } Dokument anzeigen
       *[other] { $count } Dokumente anzeigen
    }
edit = Bearbeiten
delete = Löschen
# Why a button of a row does nothing
label-not-changeable = Dieser Eintrag gehört jemand anderem, und Sie dürfen ihn nicht ändern.
label-not-deletable = Dieser Eintrag gehört jemand anderem. Nur wem er gehört, kann ihn löschen.
labels-ask = Endgültig löschen?
labels-ask-one =
    { $kind ->
        [correspondents] Der Korrespondent „{ $name }“ wird gelöscht.
        [document_types] Die Dokumentart „{ $name }“ wird gelöscht.
        [storage_paths] Der Speicherpfad „{ $name }“ wird gelöscht.
       *[tags] Das Schlagwort „{ $name }“ wird gelöscht.
    }
labels-ask-many =
    { $kind ->
        [correspondents]
            { $count ->
                [one] { $count } Korrespondent wird gelöscht.
               *[other] { $count } Korrespondenten werden gelöscht.
            }
        [document_types]
            { $count ->
                [one] { $count } Dokumentart wird gelöscht.
               *[other] { $count } Dokumentarten werden gelöscht.
            }
        [storage_paths]
            { $count ->
                [one] { $count } Speicherpfad wird gelöscht.
               *[other] { $count } Speicherpfade werden gelöscht.
            }
       *[tags]
            { $count ->
                [one] { $count } Schlagwort wird gelöscht.
               *[other] { $count } Schlagwörter werden gelöscht.
            }
    }
labels-ask-below =
    { $count ->
        [one] Auch { $count } weiteres Schlagwort, das darunter liegt, wird gelöscht.
       *[other] Auch { $count } weitere Schlagwörter, die darunter liegen, werden gelöscht.
    }
labels-ask-documents = Die Dokumente bleiben. Das lässt sich nicht rückgängig machen.
# The same for storage paths
paths-ask-documents = Die Dokumente bleiben, und ihre Dateien ziehen an den Standardort um. Das lässt sich nicht rückgängig machen.
# The user has pressed "Delete", and the server has found more tags than the question had.
labels-ask-again = Es ist noch nichts gelöscht. Inzwischen hat jemand weitere Schlagwörter darunter angelegt oder dorthin verschoben.
label-deleted = Gelöscht: { $name }
labels-deleted =
    { $kind ->
        [correspondents]
            { $count ->
                [one] { $count } Korrespondent gelöscht
               *[other] { $count } Korrespondenten gelöscht
            }
        [document_types]
            { $count ->
                [one] { $count } Dokumentart gelöscht
               *[other] { $count } Dokumentarten gelöscht
            }
        [storage_paths]
            { $count ->
                [one] { $count } Speicherpfad gelöscht
               *[other] { $count } Speicherpfade gelöscht
            }
       *[tags]
            { $count ->
                [one] { $count } Schlagwort gelöscht
               *[other] { $count } Schlagwörter gelöscht
            }
    }
labels-delete-open = Der Server hat nicht geantwortet. Deshalb ist noch nicht bekannt, ob die Einträge gelöscht sind. Die Liste zeigt den Stand, sobald der Server wieder antwortet.
# The server says why in its own words below.
labels-delete-changed = Es wurde nichts gelöscht. Die Einträge oder Ihre Rechte haben sich inzwischen geändert.
labels-delete-failed = Es wurde nichts gelöscht.
labels-shared =
    { $count ->
        [one] Zugriff auf { $count } Eintrag geändert.
       *[other] Zugriff auf { $count } Einträge geändert.
    }
labels-hidden =
    { $count ->
        [one] { $count } davon sehen Sie nicht mehr.
       *[other] { $count } davon sehen Sie nicht mehr.
    }
edit-tag = Schlagwort bearbeiten
edit-correspondent = Korrespondenten bearbeiten
edit-type = Dokumentart bearbeiten
edit-path = Speicherpfad bearbeiten
label-created = Angelegt: { $name }
label-saved = Gespeichert: { $name }
# The dialog is still open, because the user has typed while the server saved.
label-has-more = Gespeichert, aber ohne das, was Sie danach eingegeben haben. Speichern Sie noch einmal, um es zu behalten.
# These two come after the dialog is closed.
label-not-saved = Nicht gespeichert: { $name }
label-save-open = Der Server hat nicht geantwortet. Deshalb weiß noch niemand, ob er diesen Eintrag hat: { $name }
label-incomplete = Es wurde nichts gespeichert. Etwas in diesem Formular ist unvollständig, und das Feld sagt, was.
label-color-missing = Ein Schlagwort braucht eine Farbe.
# In the color of a new tag that has no name yet
label-sample = Beispiel
label-parent = Übergeordnet
label-parent-hint = Ein Dokument mit diesem Schlagwort bekommt auch das übergeordnete.
label-inbox = Schlagwort für den Posteingang
label-inbox-hint = Jedes neue Dokument bekommt dieses Schlagwort.
# A template has the names of the files of a storage path. $example is one, with signs that nobody translates.
template = Vorlage
template-hint = Die Ordner und der Name für jede Datei, zum Beispiel { $example }
template-moves = Nach einer Änderung der Vorlage oder des Namens oben ziehen die Dateien der Dokumente um.
template-help = Alles, was eine Vorlage verwenden kann
# A field where the user picks a document
template-try = Mit einem Dokument ausprobieren
template-try-hint = Zeigt den Namen, den seine Datei bekäme. Es zieht nichts um.
# In the place of that name
template-wrong = Diese Vorlage hat einen Fehler, oder sie führt aus dem Ordner für die Dokumente heraus.
template-empty = Die Vorlage ergibt für dieses Dokument keinen Namen. Die Datei würde ihren Standardnamen behalten.
label-conflict = Jemand anderes hat diesen Eintrag inzwischen geändert. Es wurde nichts gespeichert.
label-look-again = Jemand anderes hat diesen Eintrag inzwischen geändert, und es wurde nichts gespeichert. Lesen Sie den Hinweis neben dem Knopf und speichern Sie dann noch einmal.
label-conflict-value = { $field }: { $value }

## How the server finds the documents of a tag, a correspondent, a document type or a storage path

matching = Automatische Zuordnung
# $rule is one of the next names, and $pattern is what the user has typed.
matching-short = { $rule }: { $pattern }
matching-automatic = Automatisch
matching-automatic-help = Lernt aus den Dokumenten, die es schon haben.
matching-any = Ein Wort davon
matching-any-help = Eines der Wörter steht im Dokument.
matching-all = Alle Wörter
matching-all-help = Alle Wörter stehen im Dokument, in beliebiger Reihenfolge.
matching-exact = Genauer Text
matching-exact-help = Dieser Text steht wörtlich im Dokument.
matching-expression = Regulärer Ausdruck
matching-expression-help = Ein Teil des Dokuments passt zu diesem Ausdruck.
matching-similar = Ähnlicher Text
matching-similar-help = Im Dokument steht ein Text, der fast gleich ist.
matching-none = Keine
matching-none-help = Nur Menschen ordnen es zu.
matching-pattern = Muster
matching-ignore-case = Groß- und Kleinschreibung ignorieren

## The page of the background tasks

tasks-tab = { $name } ({ $count })
tasks-all = Alle
tasks-attention = Braucht Aufmerksamkeit
tasks-progress = In Arbeit
tasks-completed = Erledigt
tasks-list = Liste der Aufgaben
tasks-none = Es gibt keine Aufgaben.
tasks-none-help = Hier erscheinen Importe, Änderungen vieler Dokumente und regelmäßige Arbeiten.
tasks-no-match = Keine Aufgabe passt zu diesen Filtern.
tasks-no-match-help = Ändern Sie einen Filter, oder entfernen Sie alle, um alles zu sehen.
tasks-filter-type = Art
tasks-every-type = Alle Arten
tasks-filter-source = Gestartet von
tasks-every-source = Alles
tasks-search-in = Suchen in
tasks-in-name = Name
tasks-in-result = Ergebnis
tasks-in-number = ID der Aufgabe
tasks-search = Suche
tasks-no-filters = Alle Filter entfernen
tasks-live = Liste aktuell halten
tasks-choose-shown = Angezeigte auswählen ({ $count })
tasks-dismiss-chosen = Ausgewählte ausblenden ({ $count })
tasks-dismiss-all = Alle ausblenden ({ $count })
tasks-show-all =
    { $group ->
        [needs_attention] Alle { $count } zeigen, die Aufmerksamkeit brauchen
        [in_progress] Alle { $count } zeigen, die in Arbeit sind
       *[completed] Alle { $count } erledigten zeigen
    }
tasks-ask = Diese Einträge ausblenden?
tasks-ask-confirm = Ausblenden
tasks-ask-count =
    { $count ->
        [one] { $count } Eintrag verschwindet von dieser Seite, für alle Benutzer.
       *[other] { $count } Einträge verschwinden von dieser Seite, für alle Benutzer.
    }
tasks-ask-failed =
    { $count ->
        [one] { $count } davon ist fehlgeschlagen oder wurde abgebrochen.
       *[other] { $count } davon sind fehlgeschlagen oder wurden abgebrochen.
    }
tasks-ask-help = Dokumente bleiben, wie sie sind. Was noch läuft oder ab jetzt endet, bleibt auf der Seite.
tasks-gone =
    { $count ->
        [one] { $count } Eintrag ausgeblendet
       *[other] { $count } Einträge ausgeblendet
    }
tasks-dismiss-failed = Es wurde kein Eintrag ausgeblendet.
tasks-dismiss-open = Der Server hat nicht geantwortet, also weiß noch niemand, ob die Einträge ausgeblendet sind. Die Liste zeigt es, sobald der Server antwortet.

task-entry = { $name }, hinzugefügt { $time }
task-entry-number = { $name }, hinzugefügt { $time }, Nummer { $number }
task-type =
    { $type ->
        [consume_file] Import einer Datei
        [mail_fetch] Abruf von E-Mails
        [bulk_update] Änderung von Dokumenten
        [bulk_delete] Löschen von Dokumenten
        [bulk_restore] Wiederherstellung aus dem Papierkorb
        [reprocess_document] Neues Lesen eines Dokuments
        [apply_ai_suggestions] Vorschläge des Sprachmodells
        [build_share_link] Dateien für einen Freigabelink
        [check_workflows] Prüfung der Abläufe
        [empty_trash] Leeren des Papierkorbs
        [sanity_check] Prüfung der Dateien
        [train_classifier] Lernen der Zuordnungen
        [llm_index] Index des Sprachmodells
       *[other] { $name }
    }
task-source =
    { $source ->
        [web_ui] Weboberfläche
        [api_upload] Anderes Programm
        [folder_consume] Ordner für Importe
        [email_consume] E-Mail
        [scheduled] Zeitplan
        [manual] Von Hand
        [system] Server
       *[other] { $name }
    }
task-operation =
    { $operation ->
        [set_correspondent] Neuer Korrespondent
        [set_document_type] Neue Dokumentart
        [set_storage_path] Neuer Speicherpfad
        [add_tag] Neues Schlagwort
        [remove_tag] Schlagwort entfernt
        [modify_tags] Änderung von Schlagwörtern
        [modify_custom_fields] Änderung eigener Felder
        [set_permissions] Änderung des Zugriffs
        [run_workflow] Ablauf
        [delete] In den Papierkorb gelegt
        [reprocess] Neu lesen
        [rotate] Seiten gedreht
        [merge] Dokumente verbunden
        [edit_pdf] Seiten geändert
        [split] Dokument aufgeteilt
        [delete_pages] Seiten entfernt
        [remove_password] Passwort entfernt
       *[other] { $name }
    }
task-status =
    { $status ->
        [pending] Wartet
        [started] Läuft
        [success] Erledigt
        [failure] Fehlgeschlagen
        [revoked] Abgebrochen
       *[other] { $name }
    }
task-copy = Datei war schon da
task-dismissed = Ausgeblendet
task-document = Dokument öffnen
task-subject = Dokument zeigen
task-scan-download = Original herunterladen
task-older = Älteres Dokument mit dieser Datei öffnen
task-older-trash = Das ältere Dokument mit dieser Datei liegt im Papierkorb
task-choose = { $name } auswählen
task-details = Einzelheiten zu { $name }
task-dismiss = { $name } ausblenden
task-created = Hinzugefügt
task-started = Begonnen
task-ended = Beendet
task-number = ID der Aufgabe
task-input = Eingabe
task-result = Ergebnis

## Log files

logs-limit = Zeilen
logs-live = Alle fünf Sekunden neue Zeilen laden
logs-lines = Zeilen von { $name }
logs-to-end = Zur neuesten Zeile
logs-gap = Hier fehlen vielleicht Zeilen.
logs-file-empty = Diese Datei ist leer.
logs-none = Dieses Protokoll hat noch keine Zeilen.
logs-none-help = Der Server legt die Datei mit der ersten Meldung an.

## Trash

# Below the heading. $days is the setting of the server.
trash-help =
    { $days ->
        [one] Ein gelöschtes Dokument bleibt { $days } Tag hier. Danach löscht es der Server endgültig.
       *[other] Ein gelöschtes Dokument bleibt { $days } Tage hier. Danach löscht es der Server endgültig.
    }
trash-help-off = Gelöschte Dokumente bleiben hier, bis jemand sie endgültig löscht. Der Server macht das nicht von selbst.
trash-read-only = Sie haben nicht das Recht, diese Dokumente wiederherzustellen oder zu löschen.
trash-is-empty = Der Papierkorb ist leer.
trash-is-empty-help = Ein Dokument, das Sie löschen, kommt zuerst hierher. So können Sie es zurückholen.
trash-empty = Papierkorb leeren
trash-restore-all = Alle wiederherstellen
trash-selected = Ausgewählte Dokumente
trash-restore-selected = Wiederherstellen
trash-delete-selected = Endgültig löschen
trash-restore = { $title } wiederherstellen
trash-delete = { $title } endgültig löschen
select-rows = Alle Zeilen der Seite auswählen
trash-deleted-at = Gelöscht
trash-left = Restzeit
trash-actions = Aktionen
trash-days =
    { $days ->
        [one] noch { $days } Tag
       *[other] noch { $days } Tage
    }
trash-last-day = noch weniger als ein Tag
trash-due = Verschwindet beim nächsten Aufräumen
trash-version = Eine Version dieses Dokuments
trash-version-file = Eine Version dieses Dokuments: { $file }
trash-ask = Endgültig löschen?
trash-ask-one = { $title } verschwindet mit seiner Datei und allen Daten.
trash-ask-version = Eine Version von { $title } verschwindet mit ihrer Datei. Das Dokument bleibt.
trash-ask-many =
    { $count ->
        [one] { $count } Dokument verschwindet mit seiner Datei und allen Daten.
       *[other] { $count } Dokumente verschwinden mit ihren Dateien und allen Daten.
    }
trash-ask-only-versions =
    { $count ->
        [one] { $count } Version verschwindet mit ihrer Datei. Ihr Dokument bleibt.
       *[other] { $count } Versionen verschwinden mit ihren Dateien. Ihre Dokumente bleiben.
    }
trash-ask-versions =
    { $versions ->
        [one] { $versions } davon ist nur eine Version. Ihr Dokument bleibt.
       *[other] { $versions } davon sind nur Versionen. Ihre Dokumente bleiben.
    }
trash-ask-forever = Niemand kann das rückgängig machen.
trash-confirm = Endgültig löschen
trash-ask-restore = Alles wiederherstellen?
trash-ask-restore-all =
    { $count ->
        [one] { $count } Dokument kommt aus dem Papierkorb zurück.
       *[other] { $count } Dokumente kommen aus dem Papierkorb zurück, auch die, die Sie vor einiger Zeit gelöscht haben.
    }
trash-restoring = Wird wiederhergestellt
trash-deleting = { $done } von { $total } endgültig gelöscht
trash-progress = Fortschritt beim Löschen
trash-progress-help = Sie können inzwischen andere Seiten öffnen. Wenn Sie diesen Tab schließen, bleibt der Rest im Papierkorb.
trash-restored = Wiederhergestellt: { $title }
trash-restored-version = Wiederhergestellt: eine Version von { $title }
trash-restored-many =
    { $count ->
        [one] { $count } Dokument wiederhergestellt
       *[other] { $count } Dokumente wiederhergestellt
    }
trash-restored-versions =
    { $count ->
        [one] { $count } Version wiederhergestellt
       *[other] { $count } Versionen wiederhergestellt
    }
trash-deleted = Endgültig gelöscht: { $title }
trash-deleted-version = Endgültig gelöscht: eine Version von { $title }
trash-deleted-many =
    { $count ->
        [one] { $count } Dokument endgültig gelöscht
       *[other] { $count } Dokumente endgültig gelöscht
    }
trash-deleted-versions =
    { $count ->
        [one] { $count } Version endgültig gelöscht
       *[other] { $count } Versionen endgültig gelöscht
    }
trash-less-deleted = { $done } von { $total } Dokumenten endgültig gelöscht. Die anderen waren nicht mehr im Papierkorb.
trash-delete-changed =
    { $done ->
        [0] Nichts wurde gelöscht, weil sich der Papierkorb inzwischen geändert hat. Sehen Sie sich die Liste noch einmal an.
       *[other] { $done } von { $total } Dokumenten sind endgültig gelöscht. Der Rest wurde nicht gelöscht, weil sich der Papierkorb inzwischen geändert hat. Sehen Sie sich die Liste noch einmal an.
    }
trash-restore-failed = Nichts wurde wiederhergestellt.
trash-delete-failed =
    { $done ->
        [0] Nichts wurde gelöscht.
       *[other] { $done } von { $total } Dokumenten sind endgültig gelöscht. Der Rest wurde nicht gelöscht.
    }
trash-restore-open = Der Server hat nicht geantwortet. Deshalb weiß noch niemand, ob die Dokumente wiederhergestellt sind. Sehen Sie sich die Liste gleich noch einmal an.
trash-delete-open =
    { $done ->
        [0] Der Server hat nicht geantwortet. Deshalb weiß noch niemand, ob etwas gelöscht wurde. Sehen Sie sich die Liste gleich noch einmal an.
       *[other] { $done } von { $total } Dokumenten sind endgültig gelöscht. Dann hat der Server nicht mehr geantwortet, und über die anderen weiß noch niemand etwas. Sehen Sie sich die Liste gleich noch einmal an.
    }
trash-restore-broken = Beim Wiederherstellen hatte der Server einen Fehler.
trash-delete-broken =
    { $done ->
        [0] Beim Löschen hatte der Server einen Fehler.
       *[other] { $done } von { $total } Dokumenten sind endgültig gelöscht. Dann hatte der Server einen Fehler.
    }
trash-loaded-again = Die Liste wurde neu geladen. Sie zeigt, was noch im Papierkorb ist.
trash-not-loaded = Die Liste konnte nicht neu geladen werden. Deshalb weiß noch niemand, was noch im Papierkorb ist. Sehen Sie sie sich gleich noch einmal an.

## Fields for all kinds of values

# Button in a field that takes the value away. $field is the name of the field.
empty-field = Feld leeren: { $field }
# Question before something goes away that this user cannot see.
remove-hidden-title = Entfernen, was Sie nicht sehen?
# $entry is for example "2 private tags".
remove-hidden-reason = { $entry }: Sie sehen nicht, was Sie entfernen, und können es deshalb nicht wieder hinzufügen.
remove-hidden-confirm = Entfernen
# For screen readers, after the last entry of a field was removed with a key.
removed = Entfernt: { $names }
yes = Ja
no = Nein
# $example is a number with the signs of the language, for example 1,234.5.
number-unclear = Diese Zahl ist nicht eindeutig. Schreiben Sie sie so: { $example }
number-whole = Geben Sie eine ganze Zahl ein.
# $first and $last are numbers.
number-range = Geben Sie eine Zahl von { $first } bis { $last } ein.
# $count is the most digits that a number can have.
number-digits = Diese Zahl hat zu viele Stellen. Möglich sind { $count }.
money-decimals = Ein Betrag hat höchstens zwei Nachkommastellen.
money-currency = Geben Sie die Währung mit drei Buchstaben ein, zum Beispiel EUR.
# At an amount that another program or an old version has stored in another form.
money-unreadable = Dieser gespeicherte Betrag hat eine Form, die Depaper nicht kennt. Er bleibt, wie er ist, bis Sie ihn ändern.
# The small field in front of an amount. $field is the name of the amount.
money-currency-of = Währung: { $field }
# $field is the name of a field with an address.
open-link = In neuem Tab öffnen: { $field }
# At a field with fixed choices, when somebody has deleted the chosen one.
option-gone = Diese Auswahl gibt es nicht mehr. Sie bleibt, bis Sie eine andere treffen.
option-unknown = Unbekannte Auswahl
no-links = Keine verknüpften Dokumente
links-type = Geben Sie mindestens { $count } Buchstaben eines Titels ein.
links-failed = Die Suche ist fehlgeschlagen. Ändern Sie den Text, um es noch einmal zu versuchen.
# Below the results of a search. A link appears in both documents.
links-left-out =
    { $count ->
        [one] { $count } Dokument fehlt hier, weil Sie es nicht ändern dürfen.
       *[other] { $count } Dokumente fehlen hier, weil Sie sie nicht ändern dürfen.
    }
links-more = Es gibt weitere Dokumente. Geben Sie mehr vom Titel ein.
unavailable-documents =
    { $count ->
        [one] { $count } nicht verfügbares Dokument
       *[other] { $count } nicht verfügbare Dokumente
    }
linked-documents =
    { $count ->
        [one] { $count } verknüpftes Dokument
       *[other] { $count } verknüpfte Dokumente
    }

## Custom fields

# Button that opens a list of the custom fields that a document does not have.
add-field = Feld hinzufügen
# For screen readers. $name is the name of a custom field.
field-added = Hinzugefügt: { $name }
remove-field = Feld { $name } entfernen
# In the place of a field that the user has removed, while somebody else has changed it.
field-removed = Sie haben das Feld { $name } entfernt.
no-more-fields = Es gibt kein weiteres Feld.
# To a user who may not see the names of custom fields.
custom-fields-hidden =
    { $count ->
        [one] Dieses Dokument hat { $count } eigenes Feld, das Sie nicht sehen dürfen.
       *[other] Dieses Dokument hat { $count } eigene Felder, die Sie nicht sehen dürfen.
    }
new-field = Neues eigenes Feld
edit-field = Eigenes Feld ändern
field-kind = Typ
field-kind-hint = Der Typ kann später nicht geändert werden.
field-kind-fixed = Der Typ eines Felds bleibt, denn die Werte der Dokumente gehören dazu.
field-options = Auswahl
choice-number = Eintrag { $number }
choice-add = Eintrag hinzufügen
choice-remove = Eintrag { $name } entfernen
choice-empty = Dieser Eintrag braucht einen Namen.
choice-double = Ein anderer Eintrag heißt auch so.
# In the dialog, after three tries to save. Each time, somebody else had added a choice right before.
field-outrun = Andere ändern gerade die Einträge dieses Feldes. Es wurde nichts gespeichert. Versuchen Sie es in einer Minute noch einmal.
choice-ask = Diesen Eintrag entfernen?
choice-ask-reason = Jedes Dokument mit dem Eintrag „{ $name }“ verliert diesen Wert, wenn Sie speichern. Das Feld bleibt am Dokument.
choice-ask-count =
    { $count ->
        [0] Kein Dokument außerhalb des Papierkorbs hat den Eintrag „{ $name }“.
        [one] { $count } Dokument hat den Eintrag „{ $name }“ und verliert diesen Wert, wenn Sie speichern. Das Feld bleibt am Dokument.
       *[other] { $count } Dokumente haben den Eintrag „{ $name }“ und verlieren diesen Wert, wenn Sie speichern. Das Feld bleibt an den Dokumenten.
    }
choice-ask-least =
    { $count ->
        [0] Kein Dokument, das Sie sehen können, hat den Eintrag „{ $name }“. Andere können ihn haben, und sie verlieren diesen Wert, wenn Sie speichern.
        [one] Mindestens { $count } Dokument hat den Eintrag „{ $name }“ und verliert diesen Wert, wenn Sie speichern. Das Feld bleibt am Dokument.
       *[other] Mindestens { $count } Dokumente haben den Eintrag „{ $name }“ und verlieren diesen Wert, wenn Sie speichern. Das Feld bleibt an den Dokumenten.
    }
choice-ask-confirm = Eintrag entfernen
choice-ask-keep = Behalten
choice-renamed = Sie haben den Eintrag „{ $before }“ in „{ $own }“ umbenannt. Jemand anders nennt ihn jetzt „{ $other }“. Es wurde nichts gespeichert.
choice-renamed-take = Den anderen Namen nehmen
choice-renamed-keep = Meinen Namen behalten
choice-removed-renamed = Sie entfernen den Eintrag „{ $before }“. Jemand anders nennt ihn jetzt „{ $other }“. Es wurde nichts gespeichert.
choice-gone = Jemand anders hat den Eintrag entfernt, den Sie „{ $name }“ genannt haben. Seine Dokumente haben den Wert verloren.
choice-gone-take = Weglassen
choice-gone-keep = Als neuen Eintrag hinzufügen
fields-count =
    { $count ->
        [one] { $count } eigenes Feld
       *[other] { $count } eigene Felder
    }
fields-none = Es gibt noch keine eigenen Felder.
fields-none-help = Ein eigenes Feld nimmt auf, wofür Dokumente sonst keinen Platz haben, zum Beispiel die Nummer einer Rechnung oder ein Fälligkeitsdatum.
fields-ask =
    { $count ->
        [0] Das Feld „{ $name }“ geht verloren. Kein Dokument, das Sie sehen können, hat es.
        [one] Das Feld „{ $name }“ geht verloren, mit seinem Wert in { $count } Dokument.
       *[other] Das Feld „{ $name }“ geht verloren, mit seinen Werten in { $count } Dokumenten.
    }
fields-ask-hidden = Auch Dokumente, die Sie nicht sehen dürfen, verlieren es.
fields-ask-views = Gespeicherte Ansichten verlieren die Spalte. Eine Ansicht mit einem Filter nach diesem Feld funktioniert erst wieder, wenn jemand den Filter ändert.
field-currency = Übliche Währung
field-currency-hint = Drei Buchstaben, zum Beispiel EUR. Leer bedeutet die Währung der Sprache.
type-text = Text
type-long-text = Langer Text
type-link = Link
type-date = Datum
type-yes-no = Ja oder nein
type-whole-number = Ganze Zahl
type-number = Zahl
type-money = Geldbetrag
type-documents = Links zu Dokumenten
type-choice = Auswahl

## Shared access

# Button on the page of a document.
access = Eigentümer und Zugriff
# $name is the title or the name of an object.
access-title = Eigentümer und Zugriff: { $name }
access-title-many =
    { $count ->
        [one] Eigentümer und Zugriff für { $count } Objekt
       *[other] Eigentümer und Zugriff für { $count } Objekte
    }
access-no-owner = Ohne Eigentümer sehen und ändern es alle, die das Recht für diese Art von Objekten haben.
access-given-away = Wenn Sie dies jemand anderem geben, können Sie Ihren eigenen Zugriff verlieren.
access-view = Wer darf es sehen?
access-change = Wer darf es ändern?
access-change-hint = Wer es ändern darf, darf es auch sehen.
access-users = Benutzer
access-groups = Gruppen
no-users = Keine Benutzer
no-groups = Keine Gruppen
unknown-users =
    { $count ->
        [one] { $count } unbekannter Benutzer
       *[other] { $count } unbekannte Benutzer
    }
unknown-groups =
    { $count ->
        [one] { $count } unbekannte Gruppe
       *[other] { $count } unbekannte Gruppen
    }
# To a user who may not see the names of all accounts. $lists says which ones.
access-unseen =
    { $lists ->
        [users] Sie dürfen die Liste der Benutzer nicht sehen. Die bisherigen Benutzer behalten ihren Zugriff.
        [groups] Sie dürfen die Liste der Gruppen nicht sehen. Die bisherigen Gruppen behalten ihren Zugriff.
       *[both] Sie dürfen die Listen der Benutzer und Gruppen nicht sehen. Die bisherigen behalten ihren Zugriff.
    }
access-unseen-lists =
    { $lists ->
        [users] Sie dürfen die Liste der Benutzer nicht sehen.
        [groups] Sie dürfen die Liste der Gruppen nicht sehen.
       *[both] Sie dürfen die Listen der Benutzer und Gruppen nicht sehen.
    }
access-unseen-lost =
    { $lists ->
        [users] Alle Benutzer, für die diese Objekte bisher freigegeben sind, verlieren den Zugriff. Sie dürfen nicht sehen, wer das ist.
        [groups] Alle Gruppen, für die diese Objekte bisher freigegeben sind, verlieren den Zugriff. Sie dürfen nicht sehen, welche das sind.
       *[both] Alle Benutzer und Gruppen, für die diese Objekte bisher freigegeben sind, verlieren den Zugriff. Sie dürfen nicht sehen, wer das ist.
    }
# A switch for several objects. The two hints say what it does in each state.
access-merge = Bisherigen Zugriff behalten und ergänzen
access-merge-hint = Die Benutzer und Gruppen kommen dazu, und niemand verliert den Zugriff. Nur Objekte ohne Eigentümer bekommen den neuen.
access-replace-hint = Alle Objekte bekommen genau diesen Eigentümer und diese Listen. Ein leeres Feld nimmt die bisherigen Einträge weg.
access-open-warning = Ohne Eigentümer sind diese Objekte für alle Benutzer sichtbar.
access-saved = Zugriff gespeichert: { $title }
access-incomplete = Es wurde nichts gespeichert. Einer der Namen steht nicht in seiner Liste.
access-entries = Auf der Seite stehen noch andere Eingaben, die nicht gespeichert sind. Nach dieser Änderung können Sie sie vielleicht nicht mehr speichern.
access-entries-stay = Die Seite kann zurzeit nicht alle davon speichern. Brechen Sie hier ab, um dort den Grund zu lesen.
access-save-entries = Zuerst die Eingaben speichern
access-lose-entries = Fortfahren und die Eingaben verlieren
# $owner is a name.
access-other-owner = Es wurde nichts gespeichert. Jemand anderes hat einen anderen Eigentümer eingetragen: { $owner }

## Settings page

settings-parts = Bereiche der Einstellungen
settings-general = Allgemein
settings-documents = Dokumente
settings-permissions = Rechte
settings-notifications = Benachrichtigungen
settings-read-only = Sie können Ihre Einstellungen sehen, aber nicht ändern. Bitten Sie einen Administrator um das Recht, Einstellungen der Oberfläche anzulegen ({ $right }).
settings-planned = Diese Funktion hat Depaper noch nicht. Ihre Auswahl wird dafür aufgehoben.
settings-saved = Ihre Einstellungen sind gespeichert.
settings-language-saved = Frühere Meldungen bleiben in der alten Sprache, bis Sie die Seite neu laden.
settings-switch-title = Änderungen zuerst speichern?
settings-switch-reason = Ihre Änderungen sind noch nicht gespeichert. Wenn Sie später speichern, bleiben sie erhalten, und einmal Speichern genügt für alle Bereiche der Einstellungen.
settings-switch-save = Speichern und weiter
settings-switch-later = Später speichern

settings-appearance = Aussehen
theme-system = Hell oder dunkel wie Ihr System
theme-dark = Dunkler Modus
theme-invert = Bilder in der Liste im dunklen Modus umkehren
theme-invert-hint = Weißes Papier ist dann dunkel. Ein geöffnetes Dokument ändert sich nicht.
theme-color = Farbe für Knöpfe und Links
theme-color-hint = Depaper macht sie heller oder dunkler, wo sie schlecht lesbar wäre.
color-unclear = Schreiben Sie eine Farbe so: { $example }
color-pick = Aus einer Palette wählen: { $field }
color-random = Zufällige Farbe

settings-navigation = Navigation
settings-entries = Sichtbare Einträge
settings-entries-hint = Eine ausgeblendete Seite öffnet sich weiterhin über ihre Adresse.
settings-keys = Tastatur

settings-search = Suche in der Leiste oben
search-by-title = Dokumente nur nach ihrem Titel finden
search-by-title-hint = Sonst sieht die Suche auch in ihrem Text nach.
search-more = Liste aller Treffer
search-more-hint = Die Enter-Taste öffnet sie mit dieser Art der Suche. Gibt es nur einen Treffer, öffnet sie diesen Treffer.

views-warn = Fragen, bevor Änderungen einer Ansicht verloren gehen
views-count = Anzahl der Dokumente bei jeder Ansicht in der Navigation zeigen

settings-updates = Neue Versionen von Depaper
updates-check = Nach neuen Versionen suchen
updates-undecided = Nicht entschieden
updates-server = Wie der Server: { $answer }
updates-reason = Wenn Sie Depaper öffnen, fragt Ihr Server bei GitHub nach der neuesten Version von Depaper. GitHub sieht die IP-Adresse Ihres Servers. Die Anfrage enthält keine Angaben zu Ihrem Konto oder Ihren Dokumenten.

settings-list = Liste der Dokumente
tags-with-path = Auch die Schlagwörter über einem Schlagwort zeigen
tags-with-path-hint = Zum Beispiel „Wohnung › Küche“ statt „Küche“.

settings-document = Seite eines Dokuments
settings-fields = Sichtbare Felder
settings-fields-hint = Ein ausgeblendetes Feld behält seinen Wert.
save-without-inbox = Schlagwörter des Posteingangs bei jedem Speichern entfernen
notes-on = Notizen benutzen
notes-on-hint = Sonst sind Ihre Notizen ausgeblendet. Sie werden nicht gelöscht.

settings-preview = Vorschau von Dateien
viewer-native = PDF-Dateien mit dem Betrachter Ihres Browsers zeigen
viewer-zoom = Zoom am Anfang
viewer-zoom-hint = Nur im Betrachter von Depaper.
viewer-thumbnail = Ein kleines Bild zeigen, bis die Datei geladen ist

settings-suggestions = Vorschläge
suggestions-auto = Nach Vorschlägen fragen, wenn Sie ein Dokument aus dem Posteingang öffnen
suggestions-source = Quelle der Vorschläge
suggestions-changed = Abweichend von Ihrer Einstellung
suggestions-new = Neue Namen
suggestions-learned = Ihre abgelegten Dokumente
suggestions-ai = Sprachmodell
suggestions-both = Beide

settings-bulk = Änderungen an vielen Dokumenten
bulk-ask = Vor jeder Änderung fragen
bulk-on-close = Eine Änderung beginnen, sobald sich ihr Menü schließt

settings-editor = Bearbeiten von PDF-Dateien
editor-result = Ergebnis einer Bearbeitung
editor-new-document = Neues Dokument
editor-new-version = Neue Version desselben Dokuments

access-of-new = Neue Objekte, die Sie hier anlegen, bekommen diesen Eigentümer und diesen Zugriff, zum Beispiel Schlagwörter und Korrespondenten. Neue Dokumente bekommen sie nicht.
access-of-new-open = Ein Objekt ohne Eigentümer ist für alle offen.

settings-imports = Neue Dateien
notify-done = Melden, wenn eine Datei im Archiv ist
notify-done-hint = Die Meldung steht in der Liste hinter der Glocke. Auf der Seite erscheint nichts.
notify-failed = Melden, wenn eine Datei nicht aufgenommen werden konnte
notify-failed-hint = Eine Meldung erscheint sofort auf der Seite.

## Anwendungskonfiguration

config-parts = Teile der Konfiguration
config-ocr = Texterkennung
config-barcodes = Barcodes
config-ai = KI
config-read-only = Sie können die Konfiguration sehen, aber nicht ändern. Bitten Sie einen Administrator um das Recht, die Anwendungskonfiguration zu ändern ({ $right }).
config-saved = Die Konfiguration ist gespeichert.
config-incomplete = Vervollständigen Sie zuerst diese Felder, dann können Sie speichern: { $fields }
config-refused = Es wurde nichts gespeichert. Der Server nimmt diese Felder nicht an: { $fields }
config-field-of = { $group }: { $field }
config-counts-for-new = Eine Änderung hier gilt für neue Dokumente. Damit sie auch für Dokumente im Archiv gilt, markieren Sie diese in der Liste und wählen Sie „{ $action }“.

config-not-set = Hier nicht festgelegt
config-reset = Hier nicht festlegen
config-reset-one = Hier nicht festlegen: { $field }
config-on = Ein
config-off = Aus
config-none = nichts
config-no-limit = keine Grenze

config-now-here = Jetzt: { $value }, hier gespeichert.
config-now-outside = Jetzt: { $value }, aus { $variable }.
config-now-default = Jetzt: { $value }, die Voreinstellung.
config-now-options = Jetzt: { $value }. Das entscheidet ein Eintrag in „{ $field }“ und nicht dieses Feld.
config-now-options-outside = Jetzt: { $value }. Das entscheidet ein Eintrag in PAPERLESS_OCR_USER_ARGS und nicht dieses Feld.
config-hidden-here = Hier ist ein ausgeblendeter Wert gespeichert.
config-hidden-outside = Der Server verwendet einen ausgeblendeten Wert aus { $variable }.
config-options-here = Die Optionen hier gelten.
config-options-outside = Die Optionen in { $variable } gelten. Diese Seite zeigt sie nicht, weil sie ein Passwort enthalten können.
config-ignored = Der gespeicherte Wert hat keine Wirkung, weil Depaper ihn nicht kennt.
config-wins = { $variable } ist auch gesetzt. Es gilt der Wert von hier.
config-options-win = Auch { $variable } ist gesetzt. Die OCR-Optionen haben Vorrang.
config-outside-wrong = { $variable } hat einen falschen Wert, der keine Wirkung hat. Im Protokoll des Servers steht, wie er sein muss.
config-set-outside = { $variable } ist auf dem Server gesetzt. Ein Wert von hier geht vor.

config-from = Die Zahl muss mindestens { $first } sein.
config-between = Die Zahl muss zwischen { $first } und { $last } liegen.
config-json-wrong = Das ist kein JSON. Ein Beispiel: { $example }
config-json-object = Das muss ein JSON-Objekt mit geschweiften Klammern sein. Ein Beispiel: { $example }
config-json-texts = Jeder Wert muss ein Text in Anführungszeichen sein. Ein Beispiel: { $example }

config-title = Titel
config-title-hint = In der Leiste oben, im Fenster des Browsers und auf der Seite für die Anmeldung.
config-title-none = Depaper
config-logo = Logo
config-logo-present = Das jetzige Logo
config-logo-none = Es gibt kein Logo.
config-logo-outside = Dieses Logo kommt aus { $variable }. Eine Datei von dieser Seite geht vor.
config-logo-hint = Eine JPEG-, PNG-, GIF- oder SVG-Datei. Sie wird sofort gespeichert, ohne die Schaltfläche „Speichern“. Alle, die die Seite für die Anmeldung öffnen können, sehen sie.
config-logo-choose = Logo auswählen
config-logo-sending = Wird gesendet …
config-logo-remove = Logo entfernen
config-logo-saved = Das Logo ist gespeichert.
config-logo-removed = Das Logo ist entfernt.
config-logo-refused = Es wurde nichts geändert. { $reason }

config-reading = Lesen
config-mode = Den Text aus dem Bild einer Seite lesen
config-mode-auto = Wenn die Datei keinen Text hat
config-mode-redo = Immer, und sichtbaren Text behalten
config-mode-force = Immer, und jede Seite zu einem Bild machen
config-mode-off = Nie
config-languages = Sprachen
config-languages-hint = Kürzel von Tesseract, zum Beispiel deu+eng. Der Import eines Scans schlägt fehl, wenn der Server für eine Sprache keine Daten hat.
config-pages = Nur die ersten Seiten lesen
config-pages-hint = Die Anzahl der Seiten. Die anderen Seiten bleiben ohne Texterkennung.
config-pages-all = alle Seiten
config-pages-selection = Seitenauswahl { $value }
config-archive-file = Archivdatei
config-archive = Eine Archivdatei erstellen
config-archive-auto = Für Bilder und Dateien ohne Text
config-archive-always = Immer
config-archive-never = Nie
config-output = Format
config-output-hint = PDF/A ist für die Aufbewahrung über viele Jahre gemacht.
config-colors = Farben
config-colors-keep = Farben behalten
config-colors-gray = Grau
config-scans = Scans
config-deskew = Schiefe Seiten gerade ausrichten
config-rotate = Seiten drehen, die auf der Seite liegen oder auf dem Kopf stehen
config-rotate-from = Wie sicher die Richtung sein muss
config-rotate-from-hint = Mit einer kleineren Zahl dreht Depaper mehr Seiten, und mehr davon falsch.
config-clean = Punkte und dunkle Ränder entfernen
config-clean-none = Nein
config-clean-reading = Nur für die Texterkennung
config-clean-final = Auch in der Archivdatei
config-dpi = Auflösung von Bildern
config-dpi-hint = In Punkten pro Zoll, für ein Bild, das selbst keine nennt.
config-pixels = Größtes Bild
config-pixels-hint = In Pixeln. Depaper lehnt eine Datei ab, die ein Bild mit mehr als dem Doppelten hat.
config-more = Weitere Optionen
config-options = Optionen als JSON
config-options-hint = Verwenden Sie die Optionsnamen von OCRmyPDF. Die Optionen haben Vorrang vor den einzelnen Einstellungen. Eine ausdrücklich gesetzte Pixelgrenze hat jedoch Vorrang vor max_image_mpixels.

config-remote = Externe Texterkennung
config-remote-note = Bei aktiver Texterkennung erhält Azure die gesamte Datei. Depaper behält das Original und verwendet den zurückgegebenen Text und das PDF.
config-remote-approval = Depaper verwendet lokale Texterkennung. Für den Versand muss ein Serveradministrator diese Adresse und diesen Modus mit DEPAPER_REMOTE_OCR_APPROVAL freigeben.
config-remote-incomplete = Depaper verwendet lokale Texterkennung. Prüfen Sie Dienst, Adresse und API-Schlüssel.
config-remote-key = Depaper verwendet lokale Texterkennung. Geben Sie einen Schlüssel für diese Dienstadresse ein.
config-remote-off = Die externe Texterkennung ist aus. Depaper verwendet lokale Texterkennung.
config-service = Dienst
config-address = Adresse
config-key = API-Schlüssel
config-key-stored = Ein Schlüssel ist gespeichert, und niemand kann ihn wieder lesen. Geben Sie einen anderen ein, um ihn zu ersetzen.
config-key-goes = Der gespeicherte Schlüssel wird entfernt, wenn Sie speichern.
config-key-hidden = Ein Schlüssel braucht etwas anderes als Sternchen.
config-remote-mode = Dokumente senden
config-remote-mode-hint = Ein Workflow kann die Texterkennung beim Import anfordern. Benutzer können sie auch beim erneuten Einlesen eines Dokuments anfordern.
config-remote-always = Alle unterstützten Bilder und PDFs, die eine Archivkopie benötigen
config-remote-workflow = Nur auf Anforderung

config-separators = Dokumente in einem Stapel trennen
config-separator = Bei jeder Trennseite ein neues Dokument beginnen
config-separator-text = Text des Barcodes auf einer Trennseite
config-separator-keep = Die Trennseiten behalten
config-barcode-search = Suche nach Barcodes
config-barcode-tiff = Auch in TIFF-Dateien
config-barcode-upscale = Die Seite um diesen Faktor vergrößern
config-barcode-dpi = Auflösung der Seite in Punkten pro Zoll
config-barcode-pages = Nur auf den ersten Seiten suchen
config-asn-group = Archivnummer
config-asn = Die Nummer aus einem Barcode übernehmen
config-asn-prefix = Anfang eines solchen Barcodes
config-tag-group = Schlagwörter
config-tags = Schlagwörter aus Barcodes hinzufügen
config-tag-mapping = Welcher Barcode welches Schlagwort ergibt
config-tag-mapping-hint = Ein JSON-Objekt mit einem regulären Ausdruck und dem Namen eines Schlagworts für jede Art von Barcode.
config-tag-split = Bei einem Barcode mit einem Schlagwort ein neues Dokument beginnen
config-barcode-contents = Inhalte von Barcodes
config-barcode-values = Die Inhalte beim Dokument aufbewahren

config-llm = Sprachmodell
config-llm-note = Für Vorschläge kann Depaper den Dateinamen, den Dokumenttext und Auszüge mit sichtbaren Merkmalen aus bis zu fünf ähnlichen Dokumenten senden. Das Öffnen eines Dokuments im Posteingang kann eine Anfrage auslösen. Prüfen Sie den Dienst mit depaper check --ai und geben Sie ihn auf dem Server mit DEPAPER_AI_LLM_APPROVAL frei.
chat-title = Fragen zu Dokumenten
chat-one = Dieses Dokument
chat-all = Alle für Sie sichtbaren Dokumente
chat-notice = Beide Dienste erhalten jede Frage. Das Sprachmodell kann auch bis zu fünf Textstellen mit für Sie sichtbaren Notizen, eigenen Feldwerten und Merkmalen erhalten.
chat-question = Ihre Frage
chat-independent = Jede Frage steht für sich. Frühere Nachrichten bleiben nur in diesem Tab.
chat-send = Fragen
chat-stop = Anhalten
chat-clear = Chat leeren
chat-pending = Suche nach einer Antwort…
chat-long = Das Modell antwortet noch nicht. Sie können jederzeit anhalten.
chat-sources = Quellen
chat-more = Alle Quellen anzeigen
chat-less = Weniger Quellen anzeigen
chat-failed = Die Antwort wurde unterbrochen. Versuchen Sie es erneut.
chat-stopped = Angehalten
chat-limit = Die Frage darf höchstens 4.000 Zeichen enthalten.
chat-unnamed = Dokument { $id }

config-ai-on = Ein Sprachmodell verwenden
config-model = Modell
config-context = Längster Text für das Modell, in Tokens
config-timeout = Sekunden, bis eine Anfrage endet
config-answer-language = Sprache der Antworten
config-embedding = Suche nach Bedeutung
config-embedding-note = Die Indexierung sendet Text, Notizen und eigene Felder aller aktiven Dokumente an diesen Dienst. Ein Modellwechsel kann sie erneut senden. Prüfen Sie Adresse und Dokumentanzahl mit depaper check --ai und setzen Sie DEPAPER_AI_EMBEDDING_APPROVAL auf dem Server. Eine neue Adresse erfordert eine neue Freigabe. Verwenden Sie für die lokale Indexierung Ollama. Das integrierte Modell von Hugging Face ist nicht verfügbar.
config-chunk = Geschätzte Token pro Textabschnitt

## Preview

viewer = Seiten des Dokuments
viewer-tools = Werkzeuge der Vorschau
page = Seite
page-of = von { $count }
page-number = Seite { $page }
zoom = Zoom
zoom-in = Vergrößern
zoom-out = Verkleinern
zoom-page-width = Seitenbreite
zoom-page-fit = Ganze Seite
find = Im Dokument suchen
find-next = Nächster Treffer
find-previous = Voriger Treffer
find-result =
    { $total ->
        [0] Keine Treffer
       *[other] { $current } von { $total }
    }
preview-failed = Diese Datei kann nicht angezeigt werden.
preview-partly = Ein Teil dieser Datei kann nicht angezeigt werden.
preview-missing = Die Datei dieses Dokuments fehlt auf dem Server.
preview-none = Für diese Art von Datei gibt es keine Vorschau.
preview-cut = Dieser Text ist lang. Hier sehen Sie nur den Anfang.
preview-download = Datei herunterladen
file-protected = Diese Datei ist mit einem Passwort geschützt.
file-password-note = Beim Anzeigen und Drucken bleibt das Passwort im Speicher dieser Seite. Erst wenn Sie das Entfernen bestätigen, wird es an Depaper gesendet. Der Server speichert es nicht.
file-password = Passwort der Datei
file-password-wrong = Dieses Passwort ist falsch. Versuchen Sie es erneut.
file-open = Datei öffnen
preview-open = Die Datei von { $title } in einem neuen Tab öffnen
preview-of = Vorschau von { $title }
print = Drucken
print-document = { $title } drucken
print-stop = Drucken abbrechen
print-prepares = Die Seiten werden für den Druck vorbereitet.
print-page = Seite { $page } von { $pages }
print-failed = { $title } kann nicht gedruckt werden.
print-long = Dieser Text ist zu lang, um ihn von hier zu drucken. Laden Sie stattdessen die Datei herunter.
print-changed = { $title } wurde nicht gedruckt, weil sich die Datei inzwischen geändert hat. Drucken Sie noch einmal.

## Failures

try-again = Erneut versuchen
failure-away = Der Server antwortet nicht.
failure-signed-out = Ihre Sitzung ist beendet. Melden Sie sich erneut an.
failure-forbidden = Sie haben nicht das Recht dazu.
failure-missing = Das gibt es nicht, oder Sie dürfen es nicht sehen.
failure-refused = Der Server nimmt das nicht an.
failure-too-large = Das ist mehr, als der Server oder ein Proxy davor in einer Anfrage annimmt. Es wurde nichts geändert. Ein Administrator kann eine höhere Grenze einstellen.
failure-list-changing = Die Liste ändert sich, während Depaper sie liest. Versuchen Sie es gleich noch einmal.
failure-busy = Der Server kann das gerade nicht tun. Versuchen Sie es gleich noch einmal.
failure-full = Die Festplatte des Servers ist voll.
failure-broken = Der Server hat ein Problem. Der Grund steht in seinem Protokoll.
failure-here = Auf dieser Seite ist etwas schiefgegangen.

## Saved views

views = Ansichten
views-changed = Gespeicherte Ansichten, diese ist geändert
open-view = Ansicht öffnen
all-saved-views = Alle gespeicherten Ansichten
view-changed = Geändert
view-save = Ansicht speichern
view-save-as = Als neue Ansicht speichern …
view-back-to-saved = Zurück zur gespeicherten Ansicht
view-filters-back = Zurück zu den Filtern der Ansicht
view-saved = Die Ansicht „{ $name }“ ist gespeichert.
view-not-saved = Die Ansicht „{ $name }“ wurde nicht gespeichert.
view-unanswered = Der Server hat nicht geantwortet. Depaper lädt die Ansicht „{ $name }“ noch einmal. Bitte sehen Sie nach, ob sie noch als geändert markiert ist.
view-changed-meanwhile = Die Ansicht „{ $name }“ wurde inzwischen geändert. Es wurde nichts gespeichert. Vergleichen Sie Ihre Liste mit dem neuen Stand, und speichern Sie noch einmal, wenn Sie es weiterhin möchten.
view-foreign = Sie dürfen diese Ansicht nicht ändern. Ihre Änderungen gelten nur für Sie, und Sie können sie als neue Ansicht speichern.
view-leave = Die geänderte Ansicht „{ $name }“ verlassen?
view-leave-reason = Die Liste zeigt etwas anderes als die gespeicherte Ansicht. Sie können sie speichern oder ohne Speichern verlassen.
view-leave-foreign = Die Liste zeigt etwas anderes als die gespeicherte Ansicht, und Sie dürfen diese Ansicht nicht ändern. Um die Liste zu behalten, bleiben Sie hier und speichern Sie sie als neue Ansicht.
view-leave-impossible = Die Liste hat einen Filter, den keine Ansicht behalten kann. Um die Ansicht zu speichern, bleiben Sie hier und lassen Sie diesen Filter zuerst weg.
view-cannot-keep =
    { $count ->
        [one] Eine Ansicht kann diesen Filter nicht behalten. Ohne ihn würde sie mehr Dokumente zeigen.
       *[other] Eine Ansicht kann diese Filter nicht behalten. Ohne sie würde sie mehr Dokumente zeigen.
    }
view-leave-out = Diesen Filter weglassen
view-leave-out-of = Diesen Filter weglassen: { $name }
view-unusable =
    { $count ->
        [one] Depaper kann eine Regel dieser Ansicht noch nicht verwenden. Die Liste kann mehr Dokumente zeigen, als die Ansicht meint. Die Regel bleibt in der Ansicht.
       *[other] Depaper kann { $count } Regeln dieser Ansicht noch nicht verwenden. Die Liste kann mehr Dokumente zeigen, als die Ansicht meint. Die Regeln bleiben in der Ansicht.
    }
view-leaving =
    { $count ->
        [one] Eine Regel dieser Ansicht hatte bisher keine Wirkung. Ohne den Filter, den Sie entfernt haben, würde sie anfangen zu filtern. Deshalb fällt sie weg, wenn Sie die Ansicht speichern.
       *[other] { $count } Regeln dieser Ansicht hatten bisher keine Wirkung. Ohne den Filter, den Sie entfernt haben, würden sie anfangen zu filtern. Deshalb fallen sie weg, wenn Sie die Ansicht speichern.
    }
view-take-out = Diese Regel herausnehmen
view-take-out-of = Diese Regel herausnehmen: { $name }
view-rule-similar = Ähnlich wie das Dokument mit der ID { $id }
view-rule-fields = Eine Abfrage eigener Felder
view-rule-unknown = Regel mit der Nummer { $number }
view-other-order = Depaper kennt die Reihenfolge dieser Ansicht noch nicht, deshalb stehen die neuesten Dokumente oben. Die Reihenfolge bleibt in der Ansicht, bis Sie eine andere wählen.
view-gone-tag =
    { $count ->
        [one] Der Filter nennt ein Schlagwort, das gelöscht wurde oder das Sie nicht sehen dürfen.
       *[other] Der Filter nennt { $count } Schlagwörter, die gelöscht wurden oder die Sie nicht sehen dürfen.
    }
view-gone-correspondent =
    { $count ->
        [one] Der Filter nennt einen Korrespondenten, der gelöscht wurde oder den Sie nicht sehen dürfen.
       *[other] Der Filter nennt { $count } Korrespondenten, die gelöscht wurden oder die Sie nicht sehen dürfen.
    }
view-gone-type =
    { $count ->
        [one] Der Filter nennt einen Dokumenttyp, der gelöscht wurde oder den Sie nicht sehen dürfen.
       *[other] Der Filter nennt { $count } Dokumenttypen, die gelöscht wurden oder die Sie nicht sehen dürfen.
    }
view-gone-path =
    { $count ->
        [one] Der Filter nennt einen Speicherpfad, der gelöscht wurde oder den Sie nicht sehen dürfen.
       *[other] Der Filter nennt { $count } Speicherpfade, die gelöscht wurden oder die Sie nicht sehen dürfen.
    }
view-remove-gone =
    { $count ->
        [one] Aus dem Filter entfernen
       *[other] Aus dem Filter entfernen
    }
view-remove-gone-of =
    { $count ->
        [one] Aus dem Filter entfernen: { $name }
       *[other] Aus dem Filter entfernen: { $name }
    }

save-view-title = Liste als Ansicht speichern
save-view-help = Eine Ansicht behält die Filter, die Reihenfolge, die Form und die sichtbaren Felder dieser Liste.
view-in-sidebar = In der Seitenleiste zeigen
view-on-dashboard = Auf der Übersicht zeigen
view-shelf-not-saved = Sie dürfen keine Einstellungen speichern.
view-created = Die Ansicht „{ $name }“ ist gespeichert.
view-not-shown = Die Ansicht „{ $name }“ ist gespeichert, aber Depaper konnte sie nicht in die Seitenleiste oder auf die Übersicht legen.
view-create-unanswered = Der Server hat nicht geantwortet. Sehen Sie im Menü „Ansichten“ nach, ob die neue Ansicht da ist, bevor Sie noch einmal speichern.

picture = Bild
picture-is = Bild: { $name }
picture-archive = Schachtel
picture-bank = Bank
picture-basket = Korb
picture-bell = Glocke
picture-bookmark = Lesezeichen
picture-boxes = Kisten
picture-briefcase = Aktentasche
picture-building = Gebäude
picture-calculator = Taschenrechner
picture-calendar = Kalender
picture-camera = Kamera
picture-card-checklist = Karte mit Häkchen
picture-cash = Geld
picture-chat-left-text = Sprechblase
picture-check-circle = Häkchen im Kreis
picture-clipboard = Klemmbrett
picture-clock-history = Uhr
picture-credit-card = Kreditkarte
picture-download = Herunterladen
picture-envelope = Brief
picture-exclamation-triangle = Warnung
picture-file-earmark = Leeres Blatt
picture-file-earmark-check = Blatt mit Häkchen
picture-file-earmark-lock = Blatt mit Schloss
picture-file-earmark-medical = Blatt mit Kreuz
picture-file-earmark-person = Blatt mit Person
picture-file-earmark-spreadsheet = Blatt mit Tabelle
picture-file-text = Blatt mit Text
picture-files = Zwei Blätter
picture-folder = Ordner
picture-funnel = Trichter
picture-gear = Zahnrad
picture-globe2 = Globus
picture-hash = Rautezeichen
picture-heart = Herz
picture-house = Haus
picture-inbox = Posteingang
picture-journals = Hefte
picture-list-task = Liste
picture-newspaper = Zeitung
picture-paperclip = Büroklammer
picture-people = Personen
picture-person = Person
picture-printer = Drucker
picture-receipt = Kassenzettel
picture-safe = Tresor
picture-search = Lupe
picture-send = Papierflieger
picture-shop = Laden
picture-stack = Stapel
picture-stars = Sterne
picture-tag = Anhänger
picture-tags = Zwei Anhänger
picture-telephone = Telefon
picture-truck = Lastwagen
picture-upc-scan = Strichcode
picture-wallet2 = Geldbörse

## The page with all saved views

views-none = Es gibt noch keine gespeicherten Ansichten.
views-none-help = Öffnen Sie die Dokumente, setzen Sie die Filter, die Sie brauchen, und speichern Sie die Liste mit „Ansichten“. Die Ansicht erscheint dann hier.
views-help = Hier ändern Sie den Namen einer Ansicht, ihr Aussehen und wo sie erscheint. Ihre Filter ändern Sie in der Liste der Ansicht selbst. Alles auf dieser Seite wartet, bis Sie speichern.
views-order = Reihenfolge in der Seitenleiste
views-order-help = Ziehen Sie eine Ansicht an eine andere Stelle, oder nehmen Sie die beiden Schaltflächen daneben. Auch die Reihenfolge wartet auf „Speichern“.
views-number =
    { $count ->
        [one] { $count } Ansicht
       *[other] { $count } Ansichten
    }
views-changed-count =
    { $count ->
        [one] { $count } Ansicht ist geändert.
       *[other] { $count } Ansichten sind geändert.
    }
views-places-changed = Die Plätze der Ansichten sind geändert.
views-not-saved = Nicht gespeichert: { $names }. Der Grund steht bei der Ansicht.
views-show-failed = Ansicht zeigen
views-places-not-saved = Depaper konnte nicht speichern, wo die Ansichten erscheinen.
view-lost = Die Ansicht „{ $name }“ gibt es nicht mehr, oder Sie dürfen sie jetzt nicht sehen. Ihre Änderungen daran sind weg.
view-fixed = Sie dürfen diese Ansicht nicht ändern. Sie können aber wählen, wo sie bei Ihnen erscheint.
view-conflict = Das hat jemand anderes inzwischen gespeichert.
view-page-size = Dokumente in der Übersicht
view-page-size-help = Ohne eine Zahl sind es 10. Im Moment hat die Übersicht nur einen Link zu der Ansicht.
form-usual = Übliche Form
columns-help = Ein Klick oder die Eingabetaste bringt ein Feld in die andere Gruppe, und Sie können es auch ziehen. Die Reihenfolge in einer Gruppe hat keine Wirkung.
columns-shown = Sichtbar
columns-hidden = Ausgeblendet
columns-usual = Nichts ist ausgewählt, also zeigt die Liste ihre üblichen Felder.
column-shown = { $name } ist jetzt sichtbar.
column-hidden = { $name } ist jetzt ausgeblendet.
column-unknown = Ein Feld, das Sie nicht sehen dürfen
view-save-first = Speichern oder verwerfen Sie zuerst Ihre Änderungen an dieser Ansicht.
view-access-help = Das teilt nur die Ansicht. Alle sehen weiterhin nur ihre eigenen Dokumente und die, die mit ihnen geteilt sind.
view-no-access = Gespeichert. Sie können die Ansicht „{ $title }“ nicht mehr sehen.
view-delete = Ansicht { $name } löschen
view-delete-title = Diese Ansicht löschen?
view-delete-reason = Die Ansicht „{ $name }“ verschwindet aus der Seitenleiste und der Übersicht. Ihre Dokumente bleiben.
view-delete-of-all = Die Ansicht gehört niemandem, also verlieren alle sie.
view-delete-shared = Auch diese verlieren sie: { $names }.
view-delete-others =
    { $count ->
        [one] Auch { $count } anderer Benutzer oder eine andere Gruppe verliert sie.
       *[other] Auch { $count } andere Benutzer und Gruppen verlieren sie.
    }
view-delete-unknown = Depaper konnte nicht herausfinden, wer diese Ansicht noch hat. Auch diese Personen verlieren sie.
view-deleted = Gelöscht: die Ansicht „{ $name }“

## The page with the users and the groups

users = Benutzer
new-user = Neuer Benutzer
edit-user = Benutzer ändern
new-group = Neue Gruppe
edit-group = Gruppe ändern
user-inactive = Ausgeschaltet
user-superuser = Superuser
superuser-fixed = Nur ein Superuser kann einen Superuser ändern oder löschen.
groups-none = Es gibt noch keine Gruppen.
groups-none-help = Eine Gruppe gibt ihre Rechte an alle Benutzer in ihr weiter. Dokumente können Sie auch für eine Gruppe freigeben.
user-ask = { $name } kann sich danach nicht mehr anmelden, und niemand kann das Konto zurückholen.
user-ask-own = Das ist Ihr eigenes Konto. Sie werden sofort abgemeldet.
user-ask-objects = Was diesem Benutzer gehört, wird nicht gelöscht. Wenn es noch etwas gibt, zum Beispiel ein Dokument oder ein Schlagwort, bleibt das Konto, und Depaper sagt, was es ist. Sie können das Konto stattdessen auch ausschalten.
group-ask = Die Gruppe { $name } verschwindet.
group-ask-users = Ihre Benutzer bleiben. Sie verlieren die Rechte, die nur diese Gruppe ihnen gibt, und sehen nichts mehr, was nur für diese Gruppe freigegeben ist.

user-name-hint = Buchstaben, Ziffern und @ . + - _
user-email = E-Mail-Adresse
user-email-hint = Kann leer bleiben. Mit einer Adresse kann der Benutzer ohne Ihre Hilfe ein neues Passwort anfordern.
user-password = Passwort
user-password-hint = Ohne Passwort kann sich niemand mit einem Passwort bei diesem Konto anmelden.
user-new-password = Neues Passwort
user-new-password-hint = Wenn das Feld leer bleibt, gilt das jetzige weiter. Ein neues meldet den Benutzer überall ab.
password-rules = Mindestens 8 Zeichen und nicht nur Ziffern. Häufige Wörter und der Name des Benutzers gehen nicht.
secret-show = Passwort zeigen
secret-show-again = Wiederholtes Passwort zeigen
password-hidden-text = Ein Passwort braucht noch etwas anderes als Sternchen.
own-password-note = Das ist Ihr eigenes Passwort. Nach dem Speichern melden Sie sich mit dem neuen wieder an.
user-first-name = Vorname
user-last-name = Nachname
user-active = Aktiv
user-active-hint = Ein Konto, das nicht aktiv ist, bleibt mit allem, was ihm gehört. Anmelden kann sich damit niemand.
own-rights-note = Das ist Ihr eigenes Konto. Nach dem Speichern hat es weniger Rechte, und nur jemand anders kann sie zurückgeben.
own-inactive-note = Das ist Ihr eigenes Konto. Nach dem Speichern sind Sie abgemeldet und können sich nicht wieder anmelden.
user-staff = Administrator
user-staff-hint = Sieht die Aufgaben aller Benutzer und die Protokolle des Servers. Darin stehen Namen und Titel aller Dokumente, auch wenn sie nicht freigegeben sind. Die Rechte unten bleiben, wie sie sind.
user-superuser-hint = Darf alles und sieht jedes Dokument. Kein Recht wird mehr geprüft.
user-rank-fixed = Nur ein Superuser kann das ändern.
user-factor = Zweiter Schritt der Anmeldung
user-factor-on = Dieser Benutzer braucht nach dem Passwort einen Code aus einer App.
user-factor-off = Code ausschalten
user-factor-ask = Tun Sie das nur, wenn { $name } das Telefon und die Wiederherstellungscodes verloren hat. Es wirkt sofort, ohne „Speichern“. Danach genügt das Passwort.
user-factor-gone = Der Code ist ausgeschaltet. Für { $name } genügt jetzt das Passwort.
user-factor-open = Der Server hat nicht geantwortet. Deshalb weiß noch niemand, ob der Code ausgeschaltet ist. Sie können es noch einmal versuchen.
account-refused = Es wurde nichts gespeichert. Der Grund steht bei dem Feld mit dem Problem.

rights = Rechte
rights-help = Ein Recht öffnet eine Funktion. Welche Dokumente jemand sieht, hängt auch davon ab, wem sie gehören und wer sie freigibt.
rights-superuser = Ein Superuser hat alle Rechte. Wenn Sie das ausschalten, gelten wieder die Rechte des Kontos selbst.
rights-limited = Sie können nur Rechte geben, die Sie selbst haben.
rights-unseen =
    { $count ->
        [one] { $count } weiteres Recht, das nicht in dieser Tabelle steht, bleibt, wie es ist.
       *[other] { $count } weitere Rechte, die nicht in dieser Tabelle stehen, bleiben, wie sie sind.
    }
rights-everything = Alles
rights-documents = Dokumente und Merkmale
rights-sharing = Freigabe
rights-automation = E-Mail und Automatik
rights-people = Personen
rights-server = Server und Oberfläche
right-type = Für
right-all = Alle
right-add = Anlegen
right-change = Ändern
right-delete = Löschen
right-view = Ansehen
right-box = { $type }: { $action }
right-from-groups =
    { $count ->
        [one] Aus der Gruppe { $names }
       *[other] Aus den Gruppen { $names }
    }
right-from-unseen-groups = Aus einer Gruppe
right-interface = Einstellungen der Oberfläche
right-interface-note = Ohne „Ansehen“ öffnet sich die Weboberfläche nicht.
right-history = Verlauf
right-history-note = Wer ein Dokument geändert hat, und wie.
right-notes = Notizen
right-mail-accounts = E-Mail-Konten
right-mail-rules = E-Mail-Regeln
right-users = Benutzer
right-groups = Gruppen
right-share-bundles = Freigabelinks für mehrere Dokumente
right-processed-mail = Gelesene E-Mails
right-processed-mail-note = Was die E-Mail-Regeln mit jeder E-Mail gemacht haben.
right-statistics = Statistik
right-statistics-note = Wie viele Dokumente es gibt, für die Übersicht.
right-monitoring = Zustand des Servers
right-monitoring-note = Auch mit Zahlen zu den Aufgaben aller Benutzer.
right-tasks-note = Importe und andere Arbeit im Hintergrund.
right-configuration-warning = Diese Einstellungen gelten für den ganzen Server.
right-workflows-warning = Ein Ablauf ändert auch Dokumente anderer Benutzer und kann sie verschicken.

global-search = Archiv durchsuchen
global-search-list = Alle passenden Dokumente anzeigen
global-search-mail-accounts = E-Mail-Konten
global-search-mail-rules = E-Mail-Regeln
global-search-wait = Suche läuft…
global-search-empty = Keine Treffer.
global-search-failed = Die Suche konnte nicht abgeschlossen werden.
global-search-count = { $count ->
    [one] Ein Treffer.
   *[other] { $count } Treffer.
  }
global-search-edit = { $name } bearbeiten
global-search-download = { $name } herunterladen
global-search-rename = Namen ändern in { $group }

## Mail accounts and mail rules

mail-accounts = Mailkonten
new-mail-account = Neues Mailkonto
mail-connect-gmail = Gmail verbinden
mail-connect-outlook = Outlook verbinden
mail-connected = Postfach verbunden. Tragen Sie die vollständige E-Mail-Adresse als Benutzernamen ein und speichern Sie das Konto.
mail-connected-readonly = Postfach verbunden. Bitten Sie die Administration, die E-Mail-Adresse im Konto einzutragen.
mail-connect-failed = Depaper konnte das Postfach nicht verbinden. Versuchen Sie es erneut oder bitten Sie die Administration, das Serverprotokoll zu prüfen.
edit-mail-account = Mailkonto bearbeiten
mail-accounts-none = Es gibt noch keine Mailkonten.
mail-accounts-none-help = Mit einem Konto holt Depaper Dokumente aus einem Postfach.
mail-kind =
    { $kind ->
        [2] Gmail
        [3] Outlook
       *[1] IMAP
    }
mail-account-name-hint = Nur für Sie, zum Beispiel „Rechnungen zu Hause“.
mail-server = Mailserver
mail-server-hint = Ihr Mailanbieter nennt ihn in seiner Hilfe zu „IMAP“, zum Beispiel imap.example.com.
mail-server-address = Das sieht wie eine Mailadresse aus. Der Server hat einen Namen wie imap.example.com.
mail-port = Port
mail-port-missing = Geben Sie den Port ein. Meistens ist es 993.
mail-security = Verschlüsselung
mail-security-tls = TLS von Anfang an
mail-security-starttls = STARTTLS
mail-security-none = Keine
mail-security-none-hint = Dann kann jeder im Netzwerk das Passwort und die Mails lesen.
mail-user = Benutzername
mail-user-hint = Bei den meisten Anbietern ist das die ganze Mailadresse.
mail-password = Passwort
mail-password-hint = Manche Anbieter verlangen ein Passwort, das Sie nur für Depaper anlegen.
mail-password-stored = Depaper hat ein Passwort. Lassen Sie das Feld leer, um es zu behalten.
mail-check-destination = Der Mailserver, der Port oder die Verschlüsselung hat sich geändert. Prüfen Sie vor dem erneuten Speichern, wohin Ihr Passwort gesendet wird.
mail-password-again = Das gespeicherte Passwort gehört zum alten Server, Port oder zur alten Verschlüsselung. Geben Sie es noch einmal ein, damit es nur an einen Server geht, den Sie meinen.
mail-password-missing = Geben Sie das Passwort ein.
mail-token-field = Zugriffstoken
mail-provider-token-hint = Lassen Sie das Feld leer, um das aktuelle Token zu behalten. Wenn Sie ein anderes Token speichern, endet die automatische Verlängerung.
mail-token = Das Passwort ist ein Zugriffstoken
mail-token-hint = Nur für Anbieter mit OAuth2.
mail-character-set = Zeichensatz
mail-character-set-hint = Für die Suche im Postfach. UTF-8 passt für fast jeden Server.
mail-test = Verbindung testen
mail-testing = Depaper meldet sich am Postfach an. Das kann zwei Minuten dauern.
mail-test-good = Die Verbindung funktioniert. Ihre Änderungen sind noch nicht gespeichert.
mail-test-help = Ihr Mailanbieter nennt den Server, den Port und die Verschlüsselung in seiner Hilfe zu „IMAP“. Bei manchen müssen Sie IMAP erst erlauben oder ein Passwort nur für Depaper anlegen.
mail-fetch = Mails jetzt holen
mail-fetch-of = Mails von { $name } jetzt holen
mail-fetch-owner = Nur der Eigentümer eines Kontos kann dessen Mails holen.
mail-fetch-no-rule = Dieses Konto hat keine Regel, die an ist. Also würde keine Mail zu einem Dokument.
mail-fetch-no-rule-seen = Sie sehen keine Regel für dieses Konto, die an ist. Ohne Regel wird keine Mail zu einem Dokument.
mail-fetch-started = Depaper holt die Mails von { $name }. Die Aufgaben zeigen das Ergebnis.
mail-fetch-failed = Depaper holt die Mails von { $name } nicht.
mail-not-shareable = Nur der Eigentümer kann diesen Eintrag teilen.
mail-of-other = Das gehört jemand anderem, und Sie können es nur ansehen.
mail-access-account = Wer dieses Konto ändern darf, kann es für eigene Regeln verwenden und so dessen Mails lesen, verschieben und löschen.
mail-access-rule = Wer diese Regel sehen darf, sieht auch ihre Bedingungen.
mail-no-access = Gespeichert. Sie sehen „{ $title }“ nicht mehr.
mail-account-ask = Möchten Sie das Mailkonto „{ $name }“ löschen?
mail-account-ask-rules =
    { $count ->
        [one] Diese Regel verschwindet mit:
       *[other] Diese { $count } Regeln verschwinden mit:
    }
mail-account-ask-others = Regeln anderer Benutzer für dieses Konto verschwinden auch, selbst wenn Sie sie nicht sehen.
mail-account-ask-all = Alle Regeln dieses Kontos verschwinden mit, auch die, die Sie nicht sehen.
mail-account-ask-documents = Die Dokumente und die Mails im Postfach bleiben. Depaper vergisst, welche Mails es schon geholt hat.

mail-rules = Mailregeln
new-mail-rule = Neue Mailregel
edit-mail-rule = Mailregel bearbeiten
mail-rules-none = Es gibt noch keine Mailregeln.
mail-rules-none-help = Eine Regel sagt, welche Mails eines Kontos zu Dokumenten werden. Ohne Regel holt Depaper nichts.
mail-rules-need-account = Eine Regel braucht ein Mailkonto. Legen Sie zuerst eines an.
mail-rule-ask = Möchten Sie die Mailregel „{ $name }“ löschen?
mail-rule-ask-records = Ihre Einträge über verarbeitete Mails verschwinden mit. Die Dokumente und die Mails bleiben.
mail-copy = Kopieren
mail-copy-of = { $name } kopieren
mail-copy-name = Kopie von { $name }
mail-rule-on = An
mail-rule-off = Aus
mail-rule-unknown = Niemand weiß, ob diese Regel an ist. Die Liste wird neu geladen.
mail-afterward = Danach
mail-turn-on-ask = Diese Regel einschalten?
mail-turn-on-confirm = Einschalten
mail-turn-on-name = Das ist die Mailregel „{ $name }“.
mail-turn-on-soon = Depaper sieht alle zehn Minuten im Postfach nach, wenn niemand das geändert hat.
mail-turn-on = { $name } ist an
mail-account = Mailkonto
mail-account-missing = Wählen Sie ein Mailkonto.
mail-part-which = Welche Mails
mail-part-which-hint = Eine Mail muss zu allem passen, was Sie ausfüllen. Der Mailserver sucht, und viele Server finden nur ganze Wörter.
mail-folder = Ordner
mail-age = Höchstes Alter in Tagen
mail-age-hint = Ältere Mails kommen nicht. Mit 0 kommen alle.
mail-age-missing = Geben Sie eine Zahl von Tagen ein, oder 0 für alle Mails.
mail-from = Absender
mail-to = Empfänger
mail-subject = Betreff
mail-text = Text der Mail
mail-part-what = Was zu einem Dokument wird
mail-scope = Übernehmen
mail-scope-files = Die Dateien in der Mail
mail-scope-mail = Die Mail selbst
mail-scope-both = Die Mail selbst und ihre Dateien
mail-files = Welche Dateien
mail-files-attached = Nur angehängte Dateien
mail-files-all = Auch Dateien im Text, zum Beispiel Bilder
mail-names-in = Nur Dateien mit diesen Namen
mail-names-hint = Der ganze Name zählt. *rechnung* findet jeden Namen mit diesem Wort, *.pdf jede PDF-Datei. Trennen Sie mehrere Muster mit Kommas.
mail-names-out = Keine Dateien mit diesen Namen
mail-layout = Seiten einer Mail
mail-layout-usual = Wie auf dem Server eingestellt
mail-layout-text-html = Text, dann die formatierte Mail
mail-layout-html-text = Die formatierte Mail, dann der Text
mail-layout-html = Nur die formatierte Mail
mail-layout-text = Nur der Text
mail-part-then = Was danach mit der Mail geschieht
mail-action = Aktion
mail-action-delete = Die Mail löschen
mail-action-move = In einen Ordner verschieben
mail-action-read = Als gelesen markieren
mail-action-flag = Kennzeichnen
mail-action-keyword = Ein Stichwort hinzufügen
mail-target = Ordner oder Stichwort
mail-target-folder = Ordner für diese Mails
mail-target-keyword = Stichwort
mail-target-missing = Diese Aktion braucht hier einen Eintrag.
mail-delete-files = Depaper löscht die Mail auf dem Server, wenn das Archiv alle Dateien hat, die diese Regel übernimmt. Der Text der Mail und alle anderen Dateien sind dann weg. Fehlt etwas, bleibt die Mail.
mail-delete-mail = Depaper löscht die Mail auf dem Server, wenn das Archiv die ganze Mail hat. Fehlt etwas, bleibt die Mail.
mail-move-note = Den Ordner muss es im Postfach geben, mit seinem ganzen Namen, zum Beispiel Archiv/2026. Ohne ihn importiert die Regel nichts.
mail-read-note = Diese Regel übernimmt nur ungelesene Mails. Liest jemand eine Mail vorher, kommt sie nicht.
mail-flag-note = Diese Regel übernimmt nur Mails ohne Kennzeichnung.
mail-keyword-note = Diese Regel übernimmt nur Mails ohne dieses Stichwort. Bei Gmail ist das Stichwort ein Label.
mail-deletes-all = Ohne Bedingung löscht diese Regel jede Mail im Ordner { $folder }, aus der sie etwas importiert hat. Mails ohne Datei bleiben.
mail-deletes-every =
    { $days ->
        [0] Ohne Bedingung löscht diese Regel jede Mail im Ordner { $folder }.
        [one] Ohne Bedingung löscht diese Regel jede Mail im Ordner { $folder }, die nicht älter als { $days } Tag ist.
       *[other] Ohne Bedingung löscht diese Regel jede Mail im Ordner { $folder }, die nicht älter als { $days } Tage ist.
    }
mail-moves-all = Ohne Bedingung verschiebt diese Regel jede Mail im Ordner { $folder }, aus der sie etwas importiert hat. Mails ohne Datei bleiben.
mail-moves-every =
    { $days ->
        [0] Ohne Bedingung verschiebt diese Regel jede Mail im Ordner { $folder }.
        [one] Ohne Bedingung verschiebt diese Regel jede Mail im Ordner { $folder }, die nicht älter als { $days } Tag ist.
       *[other] Ohne Bedingung verschiebt diese Regel jede Mail im Ordner { $folder }, die nicht älter als { $days } Tage ist.
    }
mail-part-document = Was das Dokument bekommt
mail-title-subject = Den Betreff der Mail
mail-title-file = Den Namen der Datei
mail-title-none = Keinen Titel aus der Mail
mail-correspondent-none = Keinen
mail-correspondent-address = Die Adresse des Absenders
mail-correspondent-name = Den Namen des Absenders
mail-correspondent-fixed = Immer denselben
mail-correspondent-hint = Depaper legt den Korrespondenten an, wenn es keinen mit diesem Namen gibt.
mail-fixed-correspondent = Dieser Korrespondent
mail-correspondent-missing = Wählen Sie einen Korrespondenten.
mail-owner = Die Dokumente gehören dem Eigentümer dieser Regel
mail-owner-hint = Sonst gehören sie niemandem, und alle können sie sehen.
mail-part-order = Mehrere Regeln
mail-order = Reihenfolge
mail-order-hint = Die Regel mit der kleinsten Zahl kommt zuerst. Eine Mail ist nur für die erste Regel, die etwas daraus übernimmt.
mail-order-missing = Geben Sie eine Zahl ein, zum Beispiel 0.
mail-stop = Keine andere Regel nach dieser
mail-stop-hint = Hat diese Regel etwas gefunden, laufen die späteren Regeln des Kontos nicht.

mail-records = Verarbeitete Mails
mail-records-of = Verarbeitete Mails von { $name }
mail-records-none = Diese Regel hat noch keine Mail übernommen.
mail-records-none-help = Depaper sieht alle zehn Minuten im Postfach nach, wenn niemand das geändert hat.
mail-records-count =
    { $count ->
        [one] { $count } Mail
       *[other] { $count } Mails
    }
mail-received = Empfangen
mail-no-date = Kein Datum
mail-no-subject = Kein Betreff
mail-processed = Verarbeitet
mail-result = Ergebnis
mail-result-good = Importiert
mail-result-failed = Fehlgeschlagen
mail-result-nothing = Nichts zu importieren
mail-records-delete = Einträge löschen
mail-records-ask =
    { $count ->
        [one] Diesen Eintrag löschen? Depaper kann die Mail dann noch einmal übernehmen, wenn sie noch im Postfach ist und zur Regel passt. Das Dokument bleibt.
       *[other] Diese { $count } Einträge löschen? Depaper kann die Mails dann noch einmal übernehmen, wenn sie noch im Postfach sind und zur Regel passen. Die Dokumente bleiben.
    }
mail-records-deleted =
    { $count ->
        [one] { $count } Eintrag ist gelöscht.
       *[other] { $count } Einträge sind gelöscht.
    }

## The own account

profile-fixed-name = Nur ein Administrator kann ihn ändern.
profile-links = Verknüpfte Konten
profile-connect = { $provider } verbinden
profile-connect-save = Speichern oder verwerfen Sie Ihre Änderungen, bevor Sie ein Konto verknüpfen.
profile-disconnect-from = { $provider } trennen
profile-disconnect = Trennen
profile-disconnect-ask = Die Verbindung von { $name } mit { $provider } trennen? Danach können Sie sich nicht mehr mit diesem Konto anmelden.
profile-disconnected = Die Verbindung zum Konto ist getrennt.
profile-last-link = Nur mit diesem Konto können Sie sich anmelden. Vergeben Sie zuerst ein Passwort, dann können Sie es trennen.
profile-passwords-off = Die Anmeldung mit Passwort ist deaktiviert. Verbinden Sie zuerst ein anderes Konto, bevor Sie dieses trennen.
profile-email-hint = Links für ein neues Passwort gehen an diese Adresse.
profile-email-again = E-Mail-Adresse noch einmal
profile-password-hint = Lassen Sie das Feld leer, um das jetzige zu behalten.
profile-password-again = Passwort noch einmal
profile-differs = Das ist nicht dasselbe wie oben.
profile-password-token = Ihr API-Token gilt weiter. Wenn jemand Fremdes in Ihrem Konto war, erstellen Sie vor dem Speichern auch ein neues Token.
profile-password-saved = Ihr neues Passwort ist gespeichert. Melden Sie sich jetzt damit an.
token = API-Token
token-hint = Apps und Skripte benutzen Ihr Konto mit diesem Text statt mit dem Passwort. Wer ihn hat, kann alles tun, was Sie tun können.
token-present = Ihr Token
token-hidden = Es ist verborgen.
token-none = Sie haben noch kein Token. Manche Apps legen eines an, wenn Sie sich dort anmelden.
token-show = Zeigen
token-hide = Verbergen
token-copy = Kopieren
token-copied = Das Token ist in der Zwischenablage.
token-not-copied = Das Token ließ sich nicht kopieren. Zeigen Sie es an, und kopieren Sie es von Hand.
token-create = Token anlegen
token-renew = Neues Token anlegen
token-renew-ask = Das jetzige Token gilt dann sofort nicht mehr. Jede App und jedes Skript damit muss sich neu anmelden.
token-renewed = Das neue Token gilt jetzt.
factor = Zweiter Schritt der Anmeldung
factor-hint = Nach dem Passwort fragt die Anmeldung nach einem Code aus einer App auf Ihrem Telefon. Ein gestohlenes Passwort reicht dann nicht.
factor-is-off = Er ist aus. Zum Anmelden reicht das Passwort.
factor-begin = Einrichten
factor-scan = Öffnen Sie eine Authenticator-App auf Ihrem Telefon, und scannen Sie dieses Bild.
factor-picture = QR-Code mit dem Schlüssel für die App. Derselbe Schlüssel steht darunter als Text.
factor-by-hand = Oder tippen Sie diesen Schlüssel in die App:
factor-secret = Schlüssel
factor-code = Code aus der App
factor-code-hint = Sechs Ziffern. Die App zeigt alle 30 Sekunden einen neuen Code.
factor-wrong-code = Dieser Code stimmt nicht, und es hat sich nichts geändert. Warten Sie auf den nächsten, und prüfen Sie die Uhr Ihres Telefons.
factor-turn-on = Einschalten
factor-codes = Wiederherstellungscodes
factor-codes-only-now = Der zweite Schritt ist an. Sichern Sie diese Codes jetzt. Niemand kann sie Ihnen noch einmal zeigen.
factor-codes-help = Ohne Ihr Telefon kommen Sie mit jedem dieser Codes einmal hinein. Bewahren Sie sie woanders auf als das Telefon.
factor-codes-done = Ich habe sie gesichert
factor-codes-lost = Der zweite Schritt ist an, aber Ihre Wiederherstellungscodes sind nicht angekommen. Schalten Sie ihn aus, und richten Sie ihn neu ein, um neue zu bekommen.
factor-is-on = Er ist an. Die Anmeldung fragt nach dem Passwort nach einem Code.
factor-turn-off = Ausschalten
factor-turn-off-ask = Danach reicht das Passwort zum Anmelden. Ihre Wiederherstellungscodes gelten nicht mehr.

## Der Zustand des Servers (#174)

server-state = Zustand des Servers
server-state-good = Alles funktioniert.
server-state-warning = Etwas braucht Aufmerksamkeit.
server-state-problem = Es gibt ein Problem.
server-state-loading = Wird geladen
server-state-old = Die Zustände darunter sind aus der letzten Antwort.
server-newer = Der Server hat jetzt die Version { $server }, und diese Seite stammt von { $page }. Laden Sie sie neu.
page-load-again = Seite neu laden
server-report-copy = Für einen Fehlerbericht kopieren
server-report-copied = Der Bericht ist in der Zwischenablage. Er enthält keine Namen von Benutzern oder Dokumenten.
server-report-not-copied = Der Browser hat den Bericht nicht kopiert.
state-good = Funktioniert
state-warning = Braucht Aufmerksamkeit
state-problem = Problem
state-off = Aus
server-installation = Installation
server-database = Datenbank
server-tasks = Hintergrundaufgaben
server-health = Gesundheit
server-folders = Ordner
fact-version = Version von Depaper
fact-contract = Folgt paperless-ngx
fact-installation = Art der Installation
fact-system = Betriebssystem
install-system = Direkt auf dem System
install-docker = Docker
install-kubernetes = Kubernetes
fact-type = Art
fact-name = Name oder Datei
fact-migration = Neueste Änderung der Tabellen
pending-migrations = Ausstehende Migrationen
fact-broker = Nachrichtenbroker
broker-not-needed = Nicht erforderlich
fact-imports = Dateien, die auf ihren Import warten
fact-oldest = Die älteste kam
fact-tasks =
    { $days ->
        [one] Aufgaben des letzten Tages
       *[other] Aufgaben der letzten { $days } Tage
    }
fact-succeeded = Erfolgreich
fact-failed = Fehlgeschlagen
fact-waiting = Wartend
part-database = Verbindung
part-queue = Warteschlange
part-imports = Importe
part-index = Suchindex
part-training = Lernen aus Dokumenten
part-file-check = Prüfung der Dateien
part-mail = Abholen der Mails
part-live = Live-Verbindung dieser Seite
part-data = Daten
part-media = Dokumente
part-scratch = Temporäre Dateien
part-consumption = Eingangsordner
part-program = Programme für Dokumente
space-free = { $free } von { $total } frei
job-start-now = Jetzt starten
job-start = Jetzt starten: { $name }
job-runs = Läuft
job-runs-of = Läuft: { $name }
job-not-started = Das wurde nicht gestartet: { $name }
job-unconfirmed = Der Server hat den Start von „{ $name }“ nicht bestätigt. Prüfen Sie vor einem erneuten Start die Aufgabenliste.
job-unknown = Der Stand der Aufgabe ist unbekannt.
job-retry = Stand von „{ $name }“ erneut abfragen

## Links for people without an account

share-title = Freigabelinks
share-help = Wer die Adresse eines Links kennt, kann die Datei ohne Konto lesen. Behandeln Sie die Adresse wie ein Passwort.
share-links = Links zu diesem Dokument
share-none = Es gibt noch keinen Link.
share-new = Neuer Link
share-pinned = Der Link zeigt die Datei mit der ID { $id }. Auch nach einem neuen Upload bleibt es diese Datei.
share-period = Der Link endet
share-after =
    { $count ->
        [one] Nach { $count } Tag
       *[other] Nach { $count } Tagen
    }
share-never = Nie
share-never-note = Ein solcher Link funktioniert, bis ihn jemand löscht. Wer die Adresse in einigen Jahren findet, kann die Datei immer noch lesen.
share-archive = Archivversion
share-archive-help = Die PDF-Datei, die Depaper erstellt hat. Ohne sie bekommt der Besucher das Original.
share-no-archive = Dieses Dokument hat keine Archivversion, deshalb bekommt der Besucher das Original.
share-create = Erstellen und kopieren
share-created-copied = Der Link ist erstellt, und seine Adresse ist in der Zwischenablage.
share-create-open = Der Server hat nicht geantwortet. Deshalb weiß noch niemand, ob es einen neuen Link gibt. Sehen Sie in der Liste nach, bevor Sie es erneut versuchen.
share-address = Adresse des Links
share-copy-by-hand = Der Browser hat sie nicht kopiert. Kopieren Sie den markierten Text selbst.
share-endless = Endet nie
share-ends =
    { $count ->
        [one] Endet innerhalb eines Tages
       *[other] Endet in { $count } Tagen
    }
share-ends-at = Endet am { $time }
share-ended = Abgelaufen
share-of-archive = Archivversion
share-of-original = Original
share-of-version = Immer die Version { $id }
share-until = Bis { $time }
share-made = Erstellt { $time }
share-by = Von { $name }
share-stopped = Funktioniert nicht
share-stopped-creator = Funktioniert nicht, weil der Benutzer, der ihn erstellt hat, das Dokument nicht mehr öffnen kann.
share-stopped-file = Funktioniert nicht, weil der Server die Datei nicht findet.
share-copy = Adresse kopieren: { $link }
share-give = Adresse mit einer anderen App senden: { $link }
share-delete = Link löschen: { $link }
share-copied = Die Adresse ist in der Zwischenablage.
share-delete-ask = Die Adresse funktioniert sofort nicht mehr, für alle, die sie haben.
share-delete-now = Link löschen
share-deleted = Der Link ist gelöscht.
share-delete-open = Depaper konnte das Löschen nicht bestätigen. Der Link funktioniert möglicherweise noch. Prüfen Sie die Liste oder fragen Sie einen Administrator.
share-visit = Der Freigabelink funktioniert nicht. Bitten Sie den Absender um einen neuen.

bundle-share = Als einen Link teilen …
bundle-title =
    { $count ->
        [one] Ein Link zu { $count } Dokument
       *[other] Ein Link zu { $count } Dokumenten
    }
bundle-help = Der Server packt die Dateien in eine ZIP-Datei. Wer die Adresse des Links kennt, kann sie ohne Konto herunterladen.
bundle-documents = Dokumente
bundle-more =
    { $count ->
        [one] Und { $count } weiteres
       *[other] Und { $count } weitere
    }
bundle-link = Link zur ZIP-Datei
bundle-created-copied = Die Adresse ist in der Zwischenablage. Sie funktioniert, sobald die ZIP-Datei fertig ist.
bundle-wait = Sie können diesen Dialog schließen. Der Server arbeitet weiter.
bundle-on-page = Wählen Sie für einen gemeinsamen Link nur Dokumente auf dieser Seite aus.
bundle-changed = Der Link hat sich geändert. Prüfen Sie vor der Freigabe die aktuellen Dokumente.
bundle-pending = Wartet auf den Server
bundle-processing = Der Server packt die Dateien
bundle-ready = Fertig
bundle-failed = Fehlgeschlagen
bundle-again = Erneut packen
bundle-failed-help = Der Server konnte die Dateien nicht packen. Der Grund steht in seinem Protokoll.
bundle-file-missing = Der Server findet die Datei eines der Dokumente nicht. Die Einzelheiten stehen in seinem Protokoll.
bundle-interrupted = Der Server wurde mitten in der Arbeit beendet.
bundle-no-documents = Alle Dokumente dieses Links sind gelöscht oder im Papierkorb.
bundle-no-right = Der Benutzer, der diesen Link erstellt hat, kann nicht mehr alle seine Dokumente öffnen.
bundle-disk-full = Auf dem Datenträger des Servers ist kein Platz für die ZIP-Datei.
bundle-quarantined = Die alte ZIP-Datei konnte nicht mit den verbliebenen Dokumenten abgeglichen werden. Der öffentliche Zugriff ist gesperrt.
bundle-restore = Diesen öffentlichen Download wieder freigeben?
bundle-current = Aktuelle Dokument- oder Versionsnummern: { $ids }
bundle-public = Wer die ursprüngliche Adresse kennt, kann die neue ZIP-Datei herunterladen. Sie kann neuere Versionen enthalten. Die alte ZIP-Datei bleibt gesperrt.
bundle-publish = Neu packen und freigeben

shares-help = Wer die Adresse eines Links kennt, kann seine Dateien ohne Konto lesen. Löschen Sie die Links, die niemand mehr braucht.
shares-documents = Ein Dokument
shares-bundles = Mehrere Dokumente
shares-created = Erstellt
shares-ends = Ende
shares-version = Version
shares-state = Zustand
shares-built = Gepackt
shares-content = Inhalt
shares-over = Abgelaufen { $time }
shares-count =
    { $count ->
        [one] { $count } Link
       *[other] { $count } Links
    }
shares-no-documents = Keine Dokumente
shares-bundle = ZIP-Datei { $id } vom { $time }
shares-link = { $title }, Link { $id }
shares-explain = Warum es nicht ging: { $name }
shares-again = Erneut packen: { $name }
shares-ask = Diesen Link löschen?
shares-ask-link = Dieser Link wird gelöscht: { $name }. Das Dokument bleibt.
shares-ask-bundle = Dieser Link wird gelöscht, und mit ihm seine Datei: { $name }. Die Dokumente bleiben.
share-links-none = Es gibt keinen Link zu einem Dokument.
share-links-none-help = Sie erstellen einen auf der Seite eines Dokuments, mit dem Knopf „Freigabelinks“.
bundles-none = Es gibt keinen Link zu mehreren Dokumenten.
bundles-none-help = Wählen Sie Dokumente in der Liste aus, und dann „Als einen Link teilen“ im Menü „Aktionen“.
bundle-why = Warum es keine ZIP-Datei gibt
bundle-why-time = Zeit
bundle-why-words = Meldung des Servers

## Workflows

new-workflow = Neuer Ablauf
edit-workflow = Ablauf bearbeiten
workflows-help = Ein Ablauf ändert Dokumente von selbst. Abläufe wirken auf die Dokumente aller Benutzer.
workflows-none = Es gibt noch keine Abläufe.
workflows-none-help = Legen Sie fest, wann ein Ablauf startet, welche Dokumente er betrifft und was er tut.
workflow-state = Zustand
workflow-on = An
workflow-off = Aus
workflow-unknown = Depaper konnte nicht bestätigen, ob dieser Ablauf an ist. Die Liste wird neu geladen.
workflow-trashes-all = Ohne Filter verschiebt dieser Ablauf jedes Dokument in den Papierkorb.
workflow-turn-on-ask = Diesen Ablauf einschalten?
workflow-restored-schedule = Der Ausführungsverlauf fehlt. Exporte enthalten ihn nicht. Dieser Ablauf ist ausgeschaltet, weil er dieselben Dokumente erneut verarbeiten könnte.
workflow-mail-paused = Der Mailversand ist angehalten. Ein Administrator muss die Mailaktionen auf diesem Server prüfen und freigeben.
workflow-hook-paused = Webhooks sind angehalten. Ein Administrator muss auf diesem Server die Ziele, Felder und Dateien prüfen.
workflow-hook-no-file = Keine Datei angehängt
workflow-hook-approve = Ich habe alle Ziele, Kopfzeilen, Felder und Dateien geprüft. Diese Webhooks dürfen ausgeführt werden.
workflow-hook-form = Das Original und alle Parameter werden zusammen als Formulardaten gesendet, auch bei Auswahl von JSON.
workflow-hook-text-only = Ein Text wird ohne Datei gesendet. Verwenden Sie Parameter, um das Original anzuhängen.
workflow-mail-original = Originaldatei im Anhang
workflow-mail-text = Nur Text
workflow-mail-approve = Ich habe Empfänger und Anhänge geprüft. Dieser Ablauf darf beim Ausführen Mails senden.
workflow-due = Jetzt fällige Dokumente: { $count }
workflow-due-visible = Gezählt wurden nur Dokumente, die Sie sehen können. Der Ablauf kann auch andere Dokumente ändern.
workflow-due-unknown = Der Server konnte die Dokumente nicht zählen. Lassen Sie den Ablauf ausgeschaltet und prüfen Sie die Filter vor dem nächsten Versuch.
workflow-turn-on-name = Das ist der Ablauf „{ $name }“.
workflow-no-trigger = Nie
workflow-ask = Möchten Sie den Ablauf „{ $name }“ löschen?
workflow-ask-documents = Die Dokumente bleiben, wie sie sind.
workflow-runs-partly = Nur ein Teil dieses Ablaufs läuft.
workflow-runs-not = Dieser Ablauf läuft noch nicht.
workflow-parts-missing = Das hat Depaper noch nicht: { $names }.
workflow-trash-waits = „In den Papierkorb verschieben“ wartet auf die anderen Aktionen.
workflow-skip-import = Beim Importstart speichert „In den Papierkorb verschieben“ das Original bei der Aufgabe. Es entsteht weder ein Dokument noch ein Eintrag im Papierkorb. Eine frühere Aktion mit Anhang kann dies verhindern.
workflow-skip-needs-document = Ein Anhang erfordert ein gespeichertes Dokument. Der Import wird fortgesetzt und „In den Papierkorb verschieben“ in diesem Schritt übersprungen.
workflow-trash-at-start = „In den Papierkorb verschieben“ wird beim Start des Imports übersprungen. Die Aktion kann nach dem Hinzufügen oder Ändern eines Dokuments ausgeführt werden.
workflow-changed = Der Ablauf wurde geändert. Prüfen Sie ihn, bevor Sie ihn einschalten.
workflow-header-again = Geben Sie einen Wert für die neue Adresse ein oder entfernen Sie diese Kopfzeile.
workflows-can-turn-off = Wenn ein Ablauf danach filtert, wird er ausgeschaltet.
workflows-turn-off =
    { $count ->
        [one] Dieser Ablauf filtert danach und wird ausgeschaltet: { $names }
       *[other] Diese Abläufe filtern danach und werden ausgeschaltet: { $names }
    }
workflow-enabled = Dieser Ablauf ist an
workflow-order-hint = Der Ablauf mit der kleinsten Zahl läuft zuerst. Jeder sieht, was die vor ihm geändert haben.
workflow-lists-missing = Diese Listen wurden nicht geladen: { $names }. Alles andere können Sie ändern und speichern.
workflow-other-entries =
    { $count ->
        [one] { $count } Eintrag von jemand anderem
       *[other] { $count } Einträge von jemand anderem
    }
workflow-triggers = Auslöser
workflow-actions = Aktionen
workflow-triggers-count = Wann er läuft ({ $count })
workflow-actions-count = Was er tut ({ $count })
workflow-triggers-hint = Einer davon genügt. Ohne Auslöser läuft der Ablauf nie.
workflow-actions-hint = Sie laufen von oben nach unten.
workflow-entry = { $number }. { $name }
workflow-id = ID { $id }
workflow-waits = Läuft noch nicht
workflow-trigger-waits = Depaper speichert diesen Auslöser, aber noch startet ihn nichts.
workflow-action-waits = Depaper speichert diese Aktion, führt sie aber noch nicht aus. Die anderen Aktionen laufen, außer „In den Papierkorb verschieben“.
workflow-add-trigger = Auslöser hinzufügen
workflow-add-action = Aktion hinzufügen
workflow-entry-remove = Entfernen
workflow-trigger-remove = Diesen Auslöser entfernen
workflow-action-remove = Diese Aktion entfernen
workflow-entry-remove-of = { $action }: { $name }
workflow-trigger-ask = Diesen Auslöser mit allen Filtern entfernen?
workflow-action-ask = Diese Aktion mit allen Eingaben entfernen?
workflow-sort = Reihenfolge ändern
workflow-sorted = Die Reihenfolge stimmt
workflow-order = Reihenfolge der Aktionen

## Triggers of a workflow

workflow-trigger-type = Wann
workflow-started = Import begonnen
workflow-started-help = Eine Datei beginnt ihren Import. Ihr Text ist noch nicht gelesen, also zählt nur die Datei.
workflow-added = Dokument hinzugefügt
workflow-added-help = Ein neues Dokument hat seinen Text, sein Datum und seine Zuordnungen. Niemand sieht es, bevor der Ablauf gelaufen ist.
workflow-updated = Dokument geändert
workflow-updated-help = Jemand hat ein Dokument geändert. Eine Änderung durch einen Ablauf zählt nicht.
workflow-scheduled = Nach Zeitplan
workflow-scheduled-help = Einige Tage vor oder nach einem Datum des Dokuments.
workflow-manual = Von Hand
workflow-manual-help = Jemand startet ihn für ausgewählte Dokumente.
workflow-started-filters = Füllen Sie mindestens eines davon aus: den Namen, den Pfad oder die Mailregel. Eine Datei muss zu allem passen.
workflow-filename = Name der Datei
workflow-filename-hint = Der ganze Name zählt. *rechnung* findet jeden Namen mit diesem Wort, *.pdf jede PDF-Datei.
workflow-path = Pfad im Importordner
workflow-path-hint = Zum Beispiel */Bank/*. Groß- und Kleinschreibung sind hier verschieden.
workflow-mail-rule = Mailregel
workflow-sources = Dateien aus
workflow-source-folder = Dem Importordner
workflow-source-api = Anderen Programmen
workflow-source-mail = Mails
workflow-source-page = Dieser Weboberfläche
workflow-text = Text des Dokuments
workflow-any-text = Jeder Text
workflow-date = Datum
workflow-date-added = Wann es hinzugefügt wurde
workflow-date-created = Das Datum des Dokuments
workflow-date-modified = Wann es geändert wurde
workflow-date-field = Ein eigenes Feld
workflow-date-custom = Feld mit dem Datum
workflow-offset = Tage
workflow-direction = Davor oder danach
workflow-after = Nach dem Datum
workflow-before = Vor dem Datum
workflow-repeat = Wiederholen
workflow-repeat-hint = Sonst läuft er für jedes Dokument einmal.
workflow-interval = Tage bis zum nächsten Lauf
workflow-filter-missing = Geben Sie einen Namen oder einen Pfad ein, oder wählen Sie eine Mailregel. Sonst gilt der Ablauf für jede Datei.
workflow-match-missing = Geben Sie ein Muster ein, oder wählen Sie „Keine“. Ohne Muster passt kein Dokument.
workflow-days-missing = Geben Sie eine Zahl von Tagen ein.
workflow-field-missing = Wählen Sie ein Feld.
conditions = Bedingungen
conditions-none = Ohne Bedingung läuft er für jedes Dokument.
conditions-help = Ein Dokument muss zu allen passen.
condition-add = Bedingung hinzufügen
condition-remove = Bedingung entfernen: { $name }
condition-tags-any = Hat eines dieser Tags
condition-tags-all = Hat alle diese Tags
condition-tags-none = Hat keines dieser Tags
condition-correspondent = Der Korrespondent ist
condition-correspondents-any = Der Korrespondent ist einer von
condition-correspondents-none = Der Korrespondent ist keiner von
condition-type = Die Dokumentart ist
condition-types-any = Die Dokumentart ist eine von
condition-types-none = Die Dokumentart ist keine von
condition-path = Der Speicherpfad ist
condition-paths-any = Der Speicherpfad ist einer von
condition-paths-none = Der Speicherpfad ist keiner von
condition-fields = Eigene Felder
field-filter-field = Feld
field-filter-choose = Feld auswählen
field-filter-unknown = Unbekanntes Feld ({ $field })
field-filter-operator = Vergleich
field-filter-exists = Feld vorhanden
field-filter-isnull = Ohne Wert
field-filter-exact = Ist gleich
field-filter-icontains = Enthält Text
field-filter-gt = Größer als
field-filter-gte = Mindestens
field-filter-lt = Kleiner als
field-filter-lte = Höchstens
field-filter-since = Am oder nach
field-filter-through = Am oder vor
field-filter-in = Ist eines von
field-filter-contains = Verweist auf alle
field-filter-value = Wert auswählen
field-filter-join = Übereinstimmung
field-filter-or = Eine der Bedingungen
field-filter-and = Alle Bedingungen
field-filter-not = Nicht
field-filter-group = Bedingungsgruppe
field-filter-row = Bedingung { $number }
field-filter-subgroup = Gruppe { $number }
field-filter-add-group = Gruppe hinzufügen
field-filter-drop-group = Gruppe entfernen
field-filter-drop = Bedingung entfernen
field-filter-pending = Füllen Sie alle Bedingungen aus, um den Filter anzuwenden.
field-filter-date = Datum
field-filter-fixed = Bestimmter Tag
field-filter-past = Vergangenheit
field-filter-future = Zukunft
field-filter-offset = Anzahl
field-filter-unit = Einheit
field-filter-days = Tage
field-filter-weeks = Wochen
field-filter-months = Monate
field-filter-years = Jahre
field-filter-amount = Geben Sie einen Betrag mit höchstens zwei Nachkommastellen ein.
field-filter-json = Diese Bedingung verwendet das Abfrageformat der API. Sie können das JSON bearbeiten oder die Bedingung entfernen.
nothing-chosen = Nichts ausgewählt
private-names =
    { $count ->
        [one] { $count } privater Eintrag
       *[other] { $count } private Einträge
    }

## Actions of a workflow

workflow-action-type = Was
workflow-assign = Zuweisen
workflow-assign-help = Das Dokument bekommt diese Werte. Ein leeres Feld ändert nichts.
workflow-remove = Entfernen
workflow-remove-help = Das Dokument verliert diese Werte.
workflow-mail = Mail senden
workflow-mail-help = Für jedes Dokument an dieselben Adressen.
workflow-webhook = Webhook senden
workflow-webhook-help = Eine Anfrage an ein anderes Programm.
workflow-passwords = Passwort entfernen
workflow-passwords-help = Eine geschützte PDF-Datei bekommt eine Version ohne Passwort.
workflow-trash = In den Papierkorb verschieben
workflow-trash-help = Immer der letzte Schritt, egal wo in der Liste. Danach läuft kein Ablauf mehr für das Dokument.
workflow-ocr = Text mit einem Dienst lesen
workflow-ocr-help = Ein anderer Computer liest den Text der Datei.
workflow-suggestions = Vorschläge verwenden
workflow-suggestions-help = Nach dem Speichern muss ein Administrator die Regel und die Modelladresse mit depaper check --ai prüfen. Das Modell kann den Dateinamen, den Dokumenttext und bis zu fünf Beispiele erhalten. Beim Importstart entfällt diese Aktion.
workflow-suggestions-paused = Automatische Vorschläge sind ausgesetzt. Ein Administrator muss die Regel und die Modelladresse mit depaper check --ai prüfen und auf dem Server freigeben.
workflow-suggestions-start = Vorschläge brauchen einen Auslöser nach dem Import.
workflow-title-hint = Zum Beispiel { $example }. Ein leeres Feld lässt den Titel, wie er ist.
workflow-placeholders = Alle Platzhalter
workflow-values = Werte dieser Felder
workflow-values-hint = Ein Feld ohne Wert behält den, den das Dokument hat.
workflow-people = Eigentümer und Zugriff
workflow-owner-hint = Ohne Eintrag bleibt der Eigentümer.
workflow-view-users = Benutzer, die es sehen dürfen
workflow-view-groups = Gruppen, die es sehen dürfen
workflow-change-users = Benutzer, die es ändern dürfen
workflow-change-groups = Gruppen, die es ändern dürfen
workflow-keep = Behalten
workflow-remove-some = Einige entfernen
workflow-remove-all = Alle entfernen
workflow-chosen = Zu entfernen: { $kind }
workflow-access = Zugriff von Benutzern und Gruppen
workflow-owners = Eigentümer
workflow-remove-tags-hint = Die Tags darunter verschwinden mit.
workflow-remove-owner-warning = Ohne Eigentümer sehen alle das Dokument, die Dokumente ansehen dürfen.
workflow-all-permissions-hint = Der Eigentümer bleibt.
workflow-mail-to = Empfänger
workflow-mail-to-hint = Trennen Sie mehrere Adressen mit Kommas.
workflow-mail-body = Text
workflow-attach = Das Dokument anhängen
workflow-url = Adresse
workflow-url-hint = Alle, die diesen Ablauf sehen, können die Adresse lesen. Schreiben Sie ein Geheimnis in einen Header.
workflow-use-params = Parameter senden und keinen eigenen Text
workflow-params = Parameter
workflow-params-hint = Die Werte können Platzhalter haben. Alle, die diesen Ablauf sehen, können sie lesen.
workflow-hook-body = Text
workflow-as-json = Als JSON senden
workflow-headers = Header
workflow-headers-hint = Nur wer Abläufe ändern darf, kann die Werte lesen. Geben Sie sie erneut ein, wenn Sie die Adresse ändern.
pair-name = Name { $number }
pair-value = Wert { $number }
pair-remove = Zeile { $number } entfernen
pair-double = Dieser Name steht schon darüber. Nur einer davon würde zählen.
pair-missing = Dieser Wert hat keinen Namen.
workflow-password-list = Passwörter
workflow-password-list-hint = Eines pro Zeile. Depaper probiert sie von oben nach unten.
workflow-passwords-note = Alle, die Abläufe ändern dürfen, können diese Passwörter lesen.
workflow-suggested = Auszufüllende Felder
workflow-create-missing = Namen anlegen, die es noch nicht gibt
workflow-overwrite = Werte ersetzen, die ein Dokument schon hat
workflow-to-missing = Geben Sie mindestens eine Adresse ein.
workflow-text-missing = Dieses Feld darf nicht leer sein.
workflow-url-missing = Geben Sie eine Adresse ein.
workflow-pairs-wrong = Korrigieren Sie die markierten Zeilen.
workflow-passwords-missing = Geben Sie mindestens ein Passwort ein.
workflow-suggested-missing = Wählen Sie mindestens ein Feld.
