## Frame

skip-to-content = Zum Inhalt springen
navigation = Hauptnavigation
dashboard = Übersicht
documents = Dokumente
page-title = { $page } – Depaper
loading = Wird geladen
back-to-documents = Zurück zu den Dokumenten

## Dashboard

signed-in-as = Angemeldet als { $name }.
sign-out = Abmelden

## Document list

document-count =
    { $count ->
        [one] { $count } Dokument
       *[other] { $count } Dokumente
    }
column-title = Titel
column-correspondent = Korrespondent
column-created = Datum
column-type = Art
column-tags = Schlagwörter
column-serial = Archivnr.
column-pages = Seiten
untitled = Dokument { $id } ohne Titel
no-documents = Noch keine Dokumente.
sort-by = Sortieren nach
sort-descending = Neueste oder höchste zuerst
more-tags = { $more } weitere

## Document page

section-details = Angaben
section-preview = Vorschau
document-sections = Bereiche des Dokuments
field-title = Titel
field-serial = Archivnummer
field-serial-hint = Die Nummer auf dem Etikett des Papieroriginals.
field-created = Datum
field-correspondent = Korrespondent
field-type = Dokumentart
field-tags = Schlagwörter
no-tags = Keine Schlagwörter
no-match = Kein Treffer.
show-choices = Auswahl zeigen
show-calendar = Kalender zeigen
previous-month = Voriger Monat
next-month = Nächster Monat
remove = Entfernen:
save = Speichern
saving = Wird gespeichert
saved = Gespeichert.
discard = Änderungen verwerfen
document-missing = Dieses Dokument gibt es nicht, oder Sie dürfen es nicht sehen.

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

## Failures

request-failed = Der Server hat nicht wie erwartet geantwortet. Ihre Eingaben sind noch da. Versuchen Sie es erneut.
load-failed = Der Server hat nicht wie erwartet geantwortet.
try-again = Erneut versuchen
page-missing = Unter dieser Adresse gibt es keine Seite.
page-failed = Diese Seite konnte nicht geladen werden.
page-failed-reason = Die Verbindung ist unterbrochen, oder Depaper wurde inzwischen aktualisiert.
load-again = Neu laden
