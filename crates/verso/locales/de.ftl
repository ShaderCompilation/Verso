### Verso UI Localization (German)
### To add a new language, copy this file to `crates/verso/locales/<code>.ftl`,
### set `locale-name` to its autonym, and translate the messages.
### TRANSLATING.md at the top of the repository explains the details.

## Locale Metadata

locale-name = Deutsch
# Between the whole and the fractional part of a number: 6.1 MB.
decimal-separator = ,

## Common Actions & Switches

action-cancel = Abbrechen
action-done = Fertig
action-ok = OK
action-reset-default = Auf Standard zurücksetzen
action-save = Speichern
common-cancel = Abbrechen
common-cancelling = Wird abgebrochen…
common-close = Schließen
common-details = Details
common-ok = OK
common-try-again = Erneut versuchen
switch-off = Aus
switch-on = Ein

## Shared Formatting: Months & Dates

month-short-1 = Jan
month-short-2 = Feb
month-short-3 = Mär
month-short-4 = Apr
month-short-5 = Mai
month-short-6 = Jun
month-short-7 = Jul
month-short-8 = Aug
month-short-9 = Sep
month-short-10 = Okt
month-short-11 = Nov
month-short-12 = Dez
month-long-1 = Januar
month-long-2 = Februar
month-long-3 = März
month-long-4 = April
month-long-5 = Mai
month-long-6 = Juni
month-long-7 = Juli
month-long-8 = August
month-long-9 = September
month-long-10 = Oktober
month-long-11 = November
month-long-12 = Dezember
# A month after the day in a full date: 5 May 2026.
month-genitive-1 = Januar
month-genitive-2 = Februar
month-genitive-3 = März
month-genitive-4 = April
month-genitive-5 = Mai
month-genitive-6 = Juni
month-genitive-7 = Juli
month-genitive-8 = August
month-genitive-9 = September
month-genitive-10 = Oktober
month-genitive-11 = November
month-genitive-12 = Dezember
date-release = { $day }. { $month } { $year }
clock-date = { $day }. { $month } { $year }
clock-date-short = { $day }. { $month }
clock-am = { $time } vorm.
clock-pm = { $time } nachm.
clock-since-today = heute um { $time }
clock-since-yesterday = gestern um { $time }
clock-since-month-day = am { $day }. { $month }
clock-since-date = am { $day }. { $month } { $year }
clock-ago-today = heute
clock-ago-yesterday = gestern
clock-ago-days =
    { $count ->
        [one] vor { $count } Tag
       *[other] vor { $count } Tagen
    }

## Shared Formatting: Durations, Sizes & Domain Labels

duration-under-min = < 1 min
duration-min = { $minutes } min
duration-hours = { $hours } h
duration-hours-min = { $hours } h { $minutes } min
size-gb = { $value } GB
size-mb = { $value } MB
book-series-number = { $series } · Band { $number }
browse-folders = Ordner
browse-all-books = Alle Bücher
browse-authors = Autoren
browse-series = Buchreihen
browse-genres = Genres
browse-status = Status
browse-count-folders =
    { $count ->
        [one] { $count } Ordner
       *[other] { $count } Ordner
    }
browse-count-books =
    { $count ->
        [one] { $count } Buch
       *[other] { $count } Bücher
    }
browse-count-authors =
    { $count ->
        [one] { $count } Autor
       *[other] { $count } Autoren
    }
browse-count-series =
    { $count ->
        [one] { $count } Reihen
       *[other] { $count } Reihen
    }
browse-count-genres =
    { $count ->
        [one] { $count } Genre
       *[other] { $count } Genres
    }
browse-count-groups =
    { $count ->
        [one] { $count } Gruppe
       *[other] { $count } Gruppen
    }
status-reading = Wird gelesen
status-unread = Ungelesen
status-finished = Beendet
status-did-not-finish = Abgebrochen
library-unknown-author = Unbekannter Autor
library-standalones = Einzelbände
library-count-standalones =
    { $count ->
        [one] { $count } Einzelband
       *[other] { $count } Einzelbände
    }
library-language-unknown = Unbekannt
library-language-detected = { $language } (erkannt)
library-language-detected-tagged = { $language } (erkannt; markiert als { $tagged })
language-name-af = Afrikaans
language-name-ak = Akan
language-name-sq = Albanisch
language-name-am = Amharisch
language-name-ar = Arabisch
language-name-hy = Armenisch
language-name-az = Aserbaidschanisch
language-name-eu = Baskisch
language-name-be = Belarussisch
language-name-bn = Bengalisch
language-name-bs = Bosnisch
language-name-br = Bretonisch
language-name-bg = Bulgarisch
language-name-my = Birmanisch
language-name-ca = Katalanisch
language-name-zh = Chinesisch
language-name-hr = Kroatisch
language-name-cs = Tschechisch
language-name-da = Dänisch
language-name-nl = Niederländisch
language-name-en = Englisch
language-name-eo = Esperanto
language-name-et = Estnisch
language-name-fo = Färöisch
language-name-fi = Finnisch
language-name-fr = Französisch
language-name-fy = Friesisch
language-name-gl = Galicisch
language-name-ka = Georgisch
language-name-de = Deutsch
language-name-el = Griechisch
language-name-gu = Gujarati
language-name-he = Hebräisch
language-name-hi = Hindi
language-name-hu = Ungarisch
language-name-is = Isländisch
language-name-id = Indonesisch
language-name-ga = Irisch
language-name-it = Italienisch
language-name-ja = Japanisch
language-name-jv = Javanisch
language-name-kn = Kannada
language-name-kk = Kasachisch
language-name-km = Khmer
language-name-ko = Koreanisch
language-name-ky = Kirgisisch
language-name-lo = Laotisch
language-name-la = Lateinisch
language-name-lv = Lettisch
language-name-lt = Litauisch
language-name-lb = Luxemburgisch
language-name-mk = Mazedonisch
language-name-ms = Malaiisch
language-name-ml = Malayalam
language-name-mt = Maltesisch
language-name-mr = Marathi
language-name-mn = Mongolisch
language-name-ne = Nepalesisch
language-name-no = Norwegisch
language-name-nb = Norwegisch (Bokmål)
language-name-nn = Norwegisch (Nynorsk)
language-name-oc = Okzitanisch
language-name-or = Odia
language-name-fa = Persisch
language-name-pl = Polnisch
language-name-pt = Portugiesisch
language-name-pa = Punjabi
language-name-ro = Rumänisch
language-name-ru = Russisch
language-name-gd = Schottisch-Gälisch
language-name-sr = Serbisch
language-name-sn = Shona
language-name-si = Singhalesisch
language-name-sk = Slowakisch
language-name-sl = Slowenisch
language-name-es = Spanisch
language-name-sw = Suaheli
language-name-sv = Schwedisch
language-name-tl = Tagalog
language-name-tg = Tadschikisch
language-name-ta = Tamil
language-name-tt = Tatarisch
language-name-te = Telugu
language-name-th = Thailändisch
language-name-tr = Türkisch
language-name-tk = Turkmenisch
language-name-uk = Ukrainisch
language-name-ur = Urdu
language-name-uz = Usbekisch
language-name-vi = Vietnamesisch
language-name-cy = Walisisch
language-name-yi = Jiddisch
language-name-zu = Zulu
sort-title = Titel
sort-author = Autor
sort-series = Buchreihe
sort-recently-read = Zuletzt gelesen
sort-recently-added = Zuletzt hinzugefügt
bar-item-chapter-title = Kapiteltitel
bar-item-chapter-pages-left = Kapitel & Seiten übrig
bar-item-book-title = Buchtitel
bar-item-author = Autor
bar-item-pages-left = Kapitelseiten übrig
bar-item-page-in-chapter = Seite im Kapitel
bar-item-time-left-chapter = Zeit im Kapitel übrig
bar-item-percent = Prozent
bar-item-page = Seite
bar-item-page-total = Seite / Gesamt
bar-item-book-page = Buchseite
bar-item-time-left-book = Zeit im Buch übrig
bar-item-clock-24 = Uhrzeit (24 Std.)
bar-item-clock-12 = Uhrzeit (12 Std.)
bar-item-battery = Akku
reader-bar-pages-left =
    { $count ->
        [one] noch { $count } Seite
       *[other] noch { $count } Seiten
    }
# Pages left after the chapter title in "Chapter and pages left"; keep it short.
reader-bar-chapter-pages-left =
    { $count ->
        [one] noch { $count } Seite
       *[other] noch { $count } Seiten
    }
reader-bar-time-left-chapter = { $time } im Kapitel übrig
reader-bar-time-left-book = { $time } im Buch übrig
annotation-style-highlight = Markieren
annotation-style-underline = Unterstreichen
annotation-style-strikethrough = Gestrichen
color-yellow = Gelb
color-orange = Orange
color-blue = Blau
color-pink = Rosa
color-green = Grün
auto-rotate-off = Aus
auto-rotate-portrait = Hochformat
auto-rotate-landscape = Querformat
auto-rotate-all = Alle

## Shared Formatting: Errors (Updates, Dictionaries, Sync, Network, SSH)

update-err-wifi-off = WLAN ist ausgeschaltet. Schalte es für die Prüfung ein.
update-err-not-connected = WLAN ist noch mit keinem Netzwerk verbunden.
update-err-no-connection = Keine WLAN-Verbindung möglich. Prüfe, ob ein gespeichertes Netzwerk in Reichweite ist.
update-err-timeout = Der Update-Server hat zu lange nicht geantwortet.
update-err-unreachable = Update-Server nicht erreichbar. Besteht eine Internetverbindung?
update-err-tls = Keine sichere Verbindung möglich. Prüfe Datum und Uhrzeit auf dem { $device }.
update-err-not-found = Auf dem Update-Server wurde keine Version gefunden.
update-err-http-status = Problem auf dem Update-Server (Fehler { $code }).
update-err-too-large = Der Update-Server hat eine unerwartet große Datei gesendet.
update-err-insecure = Die Update-Adresse ist nicht sicher (HTTPS erforderlich).
update-err-fetch-other = Versionsinformationen konnten nicht heruntergeladen werden.
update-err-no-keys = Diese Version enthält keine Update-Schlüssel und kann daher keine Updates prüfen.
update-err-needs-newer = Diese Version benötigt ein neueres Verso. Installiere es manuell.
update-err-manifest = Die Versionsinformationen sind beschädigt.
update-err-unsigned = Die Version ist nicht von Verso signiert und wurde ignoriert.
update-err-stale = Der Server hat eine ältere Version angeboten. Sie wurde ignoriert.
update-err-unread = Die Update-Daten konnten nicht gelesen werden. Versuche es erneut.
update-err-unknown = Die letzte Prüfung ist fehlgeschlagen.
update-status-checking = Wird geprüft…
# $error is one of the update-err-* sentences; $tried and $checked are clock-since-* times.
update-status-error-tried = Versucht { $tried }: { $error }
update-status-error-checked = { $error } Zuletzt geprüft: { $checked }.
update-status-error-tried-checked = Versucht { $tried }: { $error } Zuletzt geprüft: { $checked }.
update-status-available = Verso { $version } verfügbar, Downloadgröße { $size }.
update-status-available-checked = Verso { $version } verfügbar, Downloadgröße { $size }. Geprüft: { $checked }.
update-status-available-skipped = Verso { $version } verfügbar, Downloadgröße { $size }. Übersprungen.
update-status-available-skipped-checked = Verso { $version } verfügbar, Downloadgröße { $size }. Übersprungen. Geprüft: { $checked }.
update-status-from-file = Verso { $version } kann von einer Datei auf deinem { $device } installiert werden.
update-status-from-file-blocked = Verso { $version } liegt auf deinem { $device }, benötigt zur Installation aber weitere Dateien.
update-status-up-to-date = Aktuell. Geprüft: { $checked }.
update-status-never-checked = Noch nicht geprüft
update-dl-title-wifi-off = WLAN ist ausgeschaltet
update-dl-title-not-connected = WLAN ist nicht verbunden
update-dl-title-no-connection = Keine WLAN-Verbindung möglich
update-dl-title-tls = Keine sichere Verbindung möglich
update-dl-title-server = Update-Server nicht erreichbar
update-dl-title-verification = Update konnte nicht überprüft werden
update-dl-title-refused = Dieses Update kann nicht installiert werden
update-dl-title-unread = Update-Daten konnten nicht gelesen werden
update-dl-title-low-battery = Akkustand zu niedrig
update-dl-title-no-space = Nicht genügend Speicherplatz
update-dl-title-up-to-date = Bereits aktuell
update-dl-title-newer = Eine neuere Version ist erschienen
update-dl-title-update-first = Verso zuerst aktualisieren
update-dl-title-already-installed = Bereits installiert
update-dl-title-unavailable = Nicht verfügbar
update-dl-title-already-removed = Bereits entfernt
update-dl-title-stopped = Download wurde angehalten
update-dl-title-save = Update konnte nicht gespeichert werden
update-dl-title-cancelled = Update abgebrochen
update-dl-err-wifi-off = Aktiviere WLAN unter Einstellungen → WLAN & Übertragung und versuche es erneut.
update-dl-err-not-connected = WLAN ist eingeschaltet, aber noch nicht verbunden. Versuche es gleich erneut.
update-dl-err-manifest = Die Versionsinformationen sind beschädigt. Es wurde nichts heruntergeladen. Versuche es später erneut.
update-dl-err-unsigned = Die Version ist nicht von Verso signiert. Es wurde nichts heruntergeladen.
update-dl-err-low-battery = Der Akku hat { $percent } %. Lade ihn auf { $min } % oder schließe ein Ladegerät an.
update-dl-err-no-space = Das Update benötigt { $size } zusätzlichen Speicher auf dem { $device }. Entferne einige Bücher und versuche es erneut.
update-dl-err-disk-full = Der Speicher des { $device } wurde beim Download voll. Entferne einige Bücher und versuche es erneut.
update-dl-err-up-to-date = Verso ist bereits aktuell.
update-dl-err-release-changed = Inzwischen ist Verso { $version } erschienen. Aktualisiere erneut.
update-dl-err-module-update-first = Dieser Download benötigt die neueste Verso-Version. Aktualisiere Verso zuerst.
update-dl-err-module-installed = Dieser Download ist bereits installiert.
update-dl-err-module-unknown = Dieser Download wird nicht mehr angeboten.
update-dl-err-not-installed = Dieser Download ist nicht installiert.
update-dl-err-network = Der Download wurde unterbrochen. Versuche es erneut, um fortzufahren.
update-dl-err-damaged = Das heruntergeladene Update ist beschädigt. Es wurde nichts geändert. Versuche es später erneut.
update-dl-err-storage = Das Update konnte nicht auf dem { $device } gespeichert werden.
update-dl-err-cancelled = Update abgebrochen.
update-dl-title-part-damaged = Eine kopierte Datei ist beschädigt
update-dl-title-files-changed = Eine Datei wurde geändert
update-dl-title-blocked = Dateien fehlen
update-dl-err-part-damaged = { $file } ist beschädigt. Es wurde nichts geändert. Kopiere die Datei erneut.
update-dl-err-files-changed = Die Datei wurde geändert oder entfernt. Kopiere sie erneut auf dein { $device }.
update-dl-err-blocked = Kopiere zuerst { $files } neben das Update.
dict-dl-err-not-found = Die Wörterbuchliste wurde auf dem Server nicht gefunden.
dict-dl-err-http-status = Problem auf dem Wörterbuchserver (Fehler { $code }).
dict-dl-err-unreachable = Wörterbuchserver nicht erreichbar. Besteht eine Internetverbindung?
dict-dl-err-catalog-newer = Die Wörterbuchliste benötigt ein neueres Verso.
dict-dl-err-catalog-damaged = Die Wörterbuchliste ist beschädigt.
dict-dl-err-catalog-unsigned = Die Wörterbuchliste ist nicht von Verso signiert und wurde ignoriert.
dict-dl-err-stale = Der Server hat eine ältere Wörterbuchliste gesendet. Sie wurde ignoriert.
dict-dl-err-not-offered = Dieses Wörterbuch wird nicht mehr angeboten.
dict-dl-err-update-verso = Dieses Wörterbuch benötigt Verso { $version } oder neuer.
dict-dl-err-low-battery = Der Akku hat { $percent } %. Lade ihn auf { $min } % oder schließe ein Ladegerät an.
dict-dl-err-no-space = Benötigt: { $needed }, frei: { $free }. Entferne zuerst Bücher oder Wörterbücher.
dict-dl-err-disk-full = Der Speicher ist voll. Gib Speicherplatz frei und versuche es erneut.
dict-dl-err-download = Der Download wurde angehalten. Versuche es erneut, um fortzufahren.
dict-dl-err-damaged = Der Download ist beschädigt. Es wurde nichts installiert. Versuche es erneut.
dict-dl-err-storage = Wörterbuch konnte nicht gespeichert werden: { $error }
dict-dl-err-not-installed = Dieses Wörterbuch ist nicht installiert.
dict-dl-err-not-set-aside = Es gibt nichts wiederherzustellen.
dict-dl-err-cancelled = Abgebrochen.
sync-err-unauthorized = Falscher Benutzername oder falsches Passwort
sync-err-forbidden = Der Server hat den Zugriff verweigert
sync-err-too-many-requests = Der Server ist beschäftigt
sync-err-status = Der Server hat mit { $code } geantwortet
sync-err-network = Server nicht erreichbar: { $error }
sync-err-unreadable = Die Serverantwort konnte nicht gelesen werden
sync-err-not-sync-server = Die Adresse antwortet, aber nicht als Sync-Server. Prüfe die Adresse.
sync-err-conflict = Ein anderes Gerät hat eine neuere Leseposition
sync-err-conflict-at = { $device } hat neuere Position ({ $percent } %): { $book }
sync-err-conflict-in = { $device } hat eine neuere Position: { $book }
sync-err-not-kept = Der Server hat die Position nicht gespeichert. Prüfe Adresse und Benutzernamen.
sync-err-off = Fortschrittssynchronisierung ist ausgeschaltet
sync-err-no-login = Serveranmeldung ist nicht eingerichtet
sync-err-storage = Gespeicherter Synchronisierungsstatus konnte nicht gelesen werden
sync-addr-spaces = Eine Adresse darf keine Leerzeichen enthalten
sync-addr-scheme = Die Adresse muss mit https:// oder http:// beginnen
translate-key-too-long = Der API-Schlüssel ist zu lang.
translate-key-invalid = Das sieht nicht wie ein DeepL-API-Schlüssel aus.
net-err-wifi-off = WLAN konnte nicht ausgeschaltet werden
net-err-wifi-on = WLAN konnte nicht eingeschaltet werden
net-err-bluetooth-switch = Bluetooth konnte nicht umgeschaltet werden
net-err-bluetooth-on = Bluetooth konnte nicht eingeschaltet werden
net-err-bluetooth-off = Bluetooth konnte nicht ausgeschaltet werden
net-err-wifi-ssh = WLAN oder SSH konnte nicht umgeschaltet werden
net-err-ssh-stop-wifi-on = SSH konnte nicht beendet werden. WLAN bleibt eingeschaltet.
net-err-ssh-start = SSH konnte nicht gestartet werden
net-err-ssh-stop = SSH konnte nicht beendet werden
ssh-not-installed = Nicht installiert ({ $path } fehlt)
ssh-no-keys = Keine SSH-Schlüssel vorhanden: Füge einen unter { $path } hinzu

## App Shell, Prompts, Sleep, Reports & Screenshots

exit-title = Verso beenden?
exit-button = Beenden
exit-message = Du kehrst zur Startseite des { $device } zurück.
exit-ssh-title = SSH läuft noch
exit-ssh-message = SSH läuft nach dem Beenden von Verso weiter. Stoppe SSH, um Fernverbindungen zu schließen, oder beende Verso und lasse SSH laufen.
exit-ssh-stopping = SSH wird beendet…
exit-stop-and-exit = Stoppen und beenden
exit-stop-ssh-failed = SSH konnte nicht beendet werden. Versuche es erneut oder wähle Beenden.
exit-dictionary-busy = Wörterbucheinstellungen werden noch gespeichert. Versuche es gleich erneut.
usb-title = USB verbunden
usb-message =
    { $device ->
        [Kindle] Verso hält deine Bücher während des Ladens verfügbar. Beende Verso, um Bücher vom Computer zu übertragen.
       *[other] Verso hält deine Bücher beim Laden verfügbar. Beende Verso auf { $device }, um den Computer zu verbinden und Bücher zu übertragen.
    }
usb-exit-button =
    { $device ->
        [Kindle] Beenden, um Computer zu verbinden
       *[other] Beenden auf { $device }
    }
usb-keep-reading = Weiterlesen
sleep-refused-downloading = Während eines Update-Downloads ist kein Ruhezustand möglich
sleep-refused-kept-awake = Ruhezustand nicht möglich, solange „Wach halten“ aktiv ist
sleep-refused-failed = { $device } konnte nicht in den Ruhezustand versetzt werden
report-failed = Problembericht konnte nicht erstellt werden
report-sheet-title = Problembericht gespeichert
report-sheet-details =
    Gespeichert unter:
    { $path }

    Sende den Bericht und die letzten Protokolle an Verso oder kopiere die Datei per USB oder WLAN-Übertragung. Buchtitel werden entfernt.
report-send = Bericht senden
report-sending = Wird gesendet…
report-sent = Bericht gesendet
report-send-offline = Verbinde dich mit WLAN und versuche es erneut.
report-send-private = Private Angaben konnten nicht entfernt werden. Senden abgebrochen.
report-send-failed = Bericht konnte nicht gesendet werden. Versuche es erneut.
screenshot-countdown =
    { $count ->
        [one] Screenshot in { $count } Sekunde – tippen zum Abbrechen
       *[other] Screenshot in { $count } Sekunden – tippen zum Abbrechen
    }
screenshot-still-saving = Der letzte Screenshot wird noch gespeichert
screenshot-save-failed = Screenshot konnte nicht gespeichert werden
screenshot-saved = Screenshot gespeichert: { $name }
screenshot-no-space = Nicht genügend Speicherplatz für einen Screenshot
screenshot-frozen = Während des Verso-Neustarts kann nicht gespeichert werden
toast-save-auto-rotate-failed = Automatische Drehung konnte nicht gespeichert werden
toast-save-auto-brightness-failed = Automatische Helligkeit konnte nicht gespeichert werden
toast-auto-brightness-refused = Der Kindle konnte die automatische Helligkeit nicht aktivieren
toast-save-dark-mode-failed = Dunkelmodus konnte nicht gespeichert werden
toast-save-page-animation-failed = Seitenwechselanimation konnte nicht gespeichert werden
toast-save-page-buttons-failed = Blättertasten konnten nicht gespeichert werden
toast-save-orientation-failed = Ausrichtung konnte nicht gespeichert werden
toast-creating-report = Problembericht wird erstellt…
toast-sync-setup-first = Richte zuerst die Fortschrittssynchronisierung in den Einstellungen ein
toast-syncing = Wird synchronisiert…
toast-synced = Synchronisiert
untested-title = Auf diesem { $device } noch nicht getestet
untested-message = Verso wurde auf { $model } noch nicht getestet. Bei Problemen: Einstellungen → Hilfe → Problembericht erstellen.
developer-title = Entwickler
developer-keep-awake = Wach halten
developer-keep-awake-note = Kein automatischer Ruhezustand bis zum Neustart des { $device }. Einschalttaste und Schlafhülle funktionieren währenddessen nicht.
developer-keep-awake-error = „Wach halten“ konnte nicht geändert werden

## Top Drawer & Rotation

tile-dark-mode = Dunkel
tile-orientation = Drehen
tile-refresh = Erneuern
tile-transfer = WLAN-Übertragung
tile-transfer-short = Übertragen
tile-calibre = Calibre
tile-settings = Optionen
tile-sleep = Standby
tile-exit = Beenden
tile-report = Bericht
tile-page-animation = Seitenwechselanimation
tile-swap-page-buttons = Tasten tauschen
tile-sync = Sync
tile-screenshot = Screenshot
tile-about = Info
drawer-turning-on = Wird eingeschaltet…
drawer-turning-off = Wird ausgeschaltet…
drawer-auto = Automatisch
drawer-on = Ein
drawer-off = Aus
drawer-checking = Wird geprüft…
drawer-unknown = Unbekannt
drawer-starting = Wird gestartet…
drawer-stopping = Wird gestoppt…
drawer-unavailable = Nicht verfügbar
drawer-locked = Gesperrt
drawer-clear-screen = Bildschirm aktualisieren
drawer-web-app = Web-App
drawer-books-files = Bücher & Dateien
drawer-calibre-sub = Bücher empfangen
drawer-all-options = Alle Optionen
drawer-now = Jetzt
drawer-to-device = An { $device }
drawer-problem-report = Problembericht
drawer-ram-cpu = RAM und CPU
drawer-tile-animation = Animation
drawer-tile-swap-keys = Tauschen
drawer-tile-sync = Sync
drawer-in-seconds = In { $seconds } Sekunden
drawer-wifi-off = WLAN ist ausgeschaltet
drawer-waiting-wifi = Warte auf WLAN…
drawer-light = Licht
drawer-auto-brightness = Automatisch
drawer-warmth = Farbtemperatur
drawer-rotation = Drehung
drawer-problems = Probleme
orientation-portrait = Hochformat
orientation-landscape = Querformat
orientation-flipped = Umgedreht
orientation-upside-down = Auf dem Kopf
orientation-left = Links
orientation-landscape-left = Querformat links
orientation-portrait-flipped = Hochformat auf dem Kopf
orientation-landscape-flipped = Querformat auf dem Kopf
rotation-tap-top = Tippe auf die Seite, die oben sein soll.
rotation-auto-rotate = Auto-Drehung
keyboard-search = Suchen
pager-counter = { $current } von { $total }

## Contents, Footnote & Page View

# A note, synopsis or release notes that couldn't be laid out; $error is technical.
paged-text-error = Dieser Text konnte nicht formatiert werden: { $error }
contents-title = Inhalt
contents-leave-notes-out = Anmerkungen nicht mitzählen
contents-loading = Inhaltsverzeichnis wird geladen…
contents-empty = Dieses Buch hat kein Inhaltsverzeichnis
contents-count-in = Zum Fortschritt zählen
contents-leave-out = Nicht zum Fortschritt zählen
contents-page-position = S. { $label }
footnote-title = Anmerkung
footnote-title-numbered = Anmerkung { $label }
footnote-go-to = Zur Anmerkung
footnote-empty = Diese Anmerkung enthält keinen Text.
page-view-title = Seitenansicht
page-view-view = Ansicht
page-view-crop = Ränder zuschneiden
page-view-contrast = Kontrast
page-view-page = Seite
page-view-width = Breite
page-view-columns = Spalten
page-view-grid = Raster
page-view-panels = Panels
page-view-direction = Rechts nach links

## Folders, Folder Choice, Dictionary Folders & KOReader Import

folder-storage = Speicher des { $device }
folder-add-action = Diesen Ordner hinzufügen
folder-use-instead = Stattdessen diesen Ordner verwenden
folder-overridden = Bibliotheksordner werden durch VERSO_BOOKS festgelegt.
folder-library-add-note = Bücher in diesem Ordner und seinen Unterordnern erscheinen in deiner Bibliothek.
folder-library-narrow-note = Deine Bibliothek zeigt nur diesen Ordner statt { $outer } an.
folder-library-already = Dieser Ordner ist bereits in deiner Bibliothek.
folder-added = { $name } hinzugefügt
folder-library-uses = Die Bibliothek verwendet jetzt { $name }
folder-save-library-error = Bibliotheksordner konnten nicht gespeichert werden
folder-picker-title = Ordner hinzufügen
folder-open-error = Dieser Ordner konnte nicht geöffnet werden.
folder-up-to = Bis { $folder }
folder-no-subfolders = Keine Unterordner
folder-choice-no-books = Keine Bücher auf dem { $device }. Verso öffnet EPUB, PDF, FB2, TXT, Comics, Markdown, aber nicht Amazons AZW3, KFX, MOBI. Sende welche per WLAN vom Computer oder Handy.
folder-choice-loose-cap = Über 1.000 Bücher liegen direkt auf dem { $device }, außerhalb von Ordnern. Verso findet sie dort nicht. Verschiebe sie per USB oder über „Dateien“ (WLAN) in einen Ordner.
folder-choice-loose =
    { $count ->
        [one] { $count } Buch liegt direkt auf dem { $device }, außerhalb von Ordnern. Verso findet es dort nicht. Verschiebe es per USB oder über „Dateien“ (WLAN) in einen Ordner.
       *[other] { $count } Bücher liegen direkt auf dem { $device }, außerhalb von Ordnern. Verso findet sie dort nicht. Verschiebe sie per USB oder über „Dateien“ (WLAN) in einen Ordner.
    }
folder-choice-zero-books = Keine Bücher
folder-choice-cap-books = Über 1.000 Bücher
folder-choice-books-count =
    { $count ->
        [one] { $count } Buch
       *[other] { $count } Bücher
    }
folder-choice-koreader-home = KOReader-Startordner
folder-choice-looking = Suche Bücher auf diesem { $device }…
folder-choice-inside-chosen = Liegt im ausgewählten Ordner { $folder }
folder-choice-keep-one = Mindestens einen Ordner behalten
dict-folder-verso-always = Dies ist der Wörterbuchordner von Verso. Er ist immer enthalten.
dict-folder-already = Bereits als „{ $name }“ in deinen Wörterbuchordnern vorhanden.
dict-folder-max = Verso kann höchstens { $max } Ordner durchsuchen. Entferne zuerst einen.
dict-folder-search-note = Verso durchsucht diesen Ordner und seine Unterordner nach StarDict-Wörterbüchern.
dict-folder-already-simple = Bereits in deinen Wörterbuchordnern vorhanden.
dict-folder-save-error = Wörterbuchordner konnten nicht gespeichert werden
dict-folders-title = Wörterbuchordner
dict-folders-add-koreader = KOReader-Ordner hinzufügen
dict-folders-rescan = Erneut suchen
dict-folders-downloads = Downloads
dict-folders-zero = Keine Wörterbücher
dict-folders-count =
    { $count ->
        [one] { $count } Wörterbuch
       *[other] { $count } Wörterbücher
    }
dict-folders-not-installed = Nicht installiert
dict-folders-not-found = Nicht gefunden
dict-folders-unreadable = Nicht alles lesbar · { $count }
dict-folders-limit = Zu viele Dateien · { $count }
dict-folders-always-included = Immer enthalten · { $status }
dict-folders-limit-detail = Verso hat die Suche hier abgebrochen. Einige Wörterbücher fehlen möglicherweise.
dict-folders-verso-detail = Verso durchsucht immer seinen eigenen Ordner. Kopiere StarDict-Wörterbücher hierher, auch in Unterordner.
dict-folders-downloads-detail = Wörterbücher aus „Wörterbücher herunterladen“ werden hier installiert. Entferne sie dort.
dict-folders-list-heading = Wörterbücher:
dict-folders-config-error = Wörterbuchordner-Einstellungen konnten nicht gelesen werden. Nur Versos Ordner wird durchsucht. Wenn du einen Ordner hinzufügst, werden die Einstellungen ersetzt. { $error }
dict-folders-note = Verso durchsucht diese Ordner und ihre Unterordner. Beim Entfernen eines Ordners wird nichts gelöscht. Tippe für Details auf einen Ordner.
dict-folder-removed = { $name } entfernt
ko-import-title = Aus KOReader importieren
ko-import-action = Importieren
ko-import-read-failed = KOReader-Daten konnten nicht gelesen werden.
ko-import-failed = Import aus KOReader fehlgeschlagen.
ko-import-save-failed =
    { $imported }, dann konnte nicht gespeichert werden: { $error }.
ko-import-scanning = KOReader-Daten werden gelesen…
ko-import-scanning-progress = KOReader-Daten werden gelesen… { $done } von { $total }
ko-import-importing-progress = Lesefortschritt wird importiert… { $done } von { $total }
ko-import-importing-highlights = Markierungen werden importiert… { $done } von { $total }
ko-import-done-none = Nichts aus KOReader importiert
ko-import-done-progress =
    { $count ->
        [one] Lesefortschritt aus KOReader für { $count } Buch importiert
       *[other] Lesefortschritt aus KOReader für { $count } Bücher importiert
    }
ko-import-done-highlights =
    { $count ->
        [one] Markierungen aus KOReader für { $count } Buch importiert
       *[other] Markierungen aus KOReader für { $count } Bücher importiert
    }
ko-import-done-both =
    { $progress ->
        [one] Lesefortschritt aus KOReader für { $progress } Buch und Markierungen für { $highlights } importiert
       *[other] Lesefortschritt aus KOReader für { $progress } Bücher und Markierungen für { $highlights } importiert
    }
ko-import-partial-progress =
    { $total ->
        [one] Fortschritt für { $done } von { $total } Buch importiert
       *[other] Fortschritt für { $done } von { $total } Büchern importiert
    }
ko-import-partial-highlights =
    { $highlights-total ->
        [one] Markierungen für { $highlights-done } von { $highlights-total } Buch importiert
       *[other] Markierungen für { $highlights-done } von { $highlights-total } Büchern importiert
    }
ko-import-partial-both =
    { $total ->
        [one] Fortschritt für { $done } von { $total } Buch importiert
       *[other] Fortschritt für { $done } von { $total } Büchern importiert
    } und { $highlights-total ->
        [one] Markierungen für { $highlights-done } von { $highlights-total } Buch importiert
       *[other] Markierungen für { $highlights-done } von { $highlights-total } Büchern importiert
    }
ko-import-empty = Kein Fortschritt und keine Markierungen aus KOReader gefunden.
ko-import-empty-note = KOReader speichert Fortschritt und Markierungen jedes Buchs in einem .sdr-Ordner daneben.
ko-import-found-progress =
    { $count ->
        [one] KOReader-Stand für { $count } Buch:
       *[other] KOReader-Stand für { $count } Bücher:
    }
ko-import-not-started =
    { $count ->
        [one] { "    " }{ $count } in Verso nicht begonnen
       *[other] { "    " }{ $count } in Verso nicht begonnen
    }
ko-import-newer-ko =
    { $count ->
        [one] { "    " }{ $count } neuer in KOReader
       *[other] { "    " }{ $count } neuer in KOReader
    }
ko-import-newer-verso =
    { $count ->
        [one] { "    " }{ $count } in Verso neuer (behalten)
       *[other] { "    " }{ $count } in Verso neuer (behalten)
    }
ko-import-up-to-date =
    { $count ->
        [one] { "    " }{ $count } bereits aktuell
       *[other] { "    " }{ $count } bereits aktuell
    }
ko-import-open-skipped =
    { $count ->
        [one] { "    " }{ $count } im Reader offen (übersprungen)
       *[other] { "    " }{ $count } im Reader offen (übersprungen)
    }
ko-import-finished-only =
    { $count ->
        [one] { "    " }{ $count } als beendet markiert
       *[other] { "    " }{ $count } als beendet markiert
    }
ko-import-dnf-only =
    { $count ->
        [one] { "    " }{ $count } als abgebrochen markiert
       *[other] { "    " }{ $count } als abgebrochen markiert
    }
ko-import-finished-and-dnf = { "    " }{ $finished } als beendet markiert, { $dnf } abgebrochen
ko-import-hl-count =
    { $count ->
        [one] { $count } Markierung
       *[other] { $count } Markierungen
    }
ko-import-note-count =
    { $count ->
        [one] { $count } Notiz
       *[other] { $count } Notizen
    }
ko-import-bm-count =
    { $count ->
        [one] { $count } Lesezeichen
       *[other] { $count } Lesezeichen
    }
ko-import-with-highlights =
    { $books ->
        [one] Neu in { $books } Buch: { $kinds }
       *[other] Neu in { $books } Büchern: { $kinds }
    }
ko-import-unreadable =
    { $count ->
        [one] { $count } nicht lesbar: { $names }
       *[other] { $count } nicht lesbar: { $names }
    }
ko-import-unreadable-more =
    { $count ->
        [one] { $count } nicht lesbar: { $names } und { $more } weitere
       *[other] { $count } nicht lesbar: { $names } und { $more } weitere
    }
ko-import-note-up-to-date = Nichts zu importieren: Verso hat bereits alles.
ko-import-note-one-way = Nur Import; KOReader bleibt unverändert.

update-blocked = Starte Verso normal, um Updates zu installieren.
update-action = Aktualisieren
update-later = Später
update-skip = Diese Version überspringen
update-no-notes = Keine Hinweise zu dieser Version.
update-meta-line = { $size } Download · veröffentlicht am { $date }
update-meta-two-lines = { $size } Download Veröffentlicht am { $date }
update-meta-file-line = Von einer Datei auf deinem { $device } · veröffentlicht am { $date }
update-meta-file-two-lines =
    Aus einer Datei auf deinem { $device }
    Veröffentlicht am { $date }
update-file-parts = Installiert außerdem: { $names }
update-file-blocked = Kopiere zuerst { $files } neben die ZIP-Datei oder entferne den Download unter Downloads.
update-whats-new = Neuigkeiten
update-title = Aktualisieren
downloads-title = Downloads
update-installing-module = { $name } wird installiert
update-removing-module = { $name } wird entfernt
update-waiting-check = Warte auf das Ende der Update-Prüfung…
update-refused-title = Neustart nicht möglich
update-refused-body = Verso konnte deinen Lesestand nicht speichern und blieb daher geöffnet. Das Update ist heruntergeladen und wird beim nächsten Versuch installiert.
update-preparing = Wird vorbereitet…
update-downloading-progress = Download läuft… { $done } von { $total }
update-checking-files = Heruntergeladene Dateien werden geprüft…
update-updating = Wird aktualisiert…
update-restarting = Wird neu gestartet…
update-restarts-soon = Verso startet gleich neu.
update-to-version = Auf { $version } aktualisieren
update-note-unchanged = Nichts wurde geändert: Verso { $version } bleibt installiert.
update-note-kept = Deine Bücher, Einstellungen und Lesepositionen bleiben erhalten.
update-note-restarts = Verso startet nach dem Download automatisch neu. Bücher, Einstellungen und Lesepositionen bleiben erhalten.
go-back-title = Zu Verso { $version } zurückkehren?
go-back-confirm = Zurück
go-back-message = Verso startet mit Version { $previous } neu und bietet { $current } nicht mehr an. Bücher, Einstellungen und Lesepositionen bleiben erhalten.
go-back-going = Wird zurückgesetzt…
rollback-reason-exit = Beim Start mit Fehler { $code } beendet.
rollback-reason-abort = Beim Start ist ein interner Fehler aufgetreten.
rollback-reason-signal = Beim Start abgestürzt (Signal { $signal }).
rollback-reason-hang = Es öffnete sich innerhalb von zwei Minuten nicht.
rollback-reason-interrupted = Der Start wurde zweimal unterbrochen, etwa durch einen Neustart.
rollback-reason-install = Die Dateien konnten nicht installiert werden.
rollback-reason-other = Der Launcher gab folgenden Grund an: „{ $reason }“.
rollback-new-version = die neue Version
rollback-previous-version = die vorherige Version
rollback-download-undone = Download rückgängig gemacht
rollback-module-requested = Die Änderung an deinen Downloads wurde wie gewünscht rückgängig gemacht. { $version } bleibt installiert.
rollback-module-failed = Verso startete nach der Änderung deiner Downloads nicht. Die Änderung wurde rückgängig gemacht. { $version } bleibt installiert.
rollback-title-previous = Zurück zur vorherigen Version
rollback-title-version = Zurück zu Verso { $version }
rollback-summary-requested = Verso wurde wie gewünscht auf { $version } zurückgesetzt.
rollback-summary-failed = { $from } startete nicht. Verso wurde auf { $to } zurückgesetzt.
rollback-wont-offer-again = { $version } wird nicht erneut angeboten.
whats-new-from = Ab Verso { $version }
whats-new-updated-title = Auf Verso { $version } aktualisiert
whats-new-title = Neu in Verso { $version }

## Settings: Top-Level, Pages & Shared

settings-title = Einstellungen
settings-search-placeholder = Einstellungen durchsuchen
settings-no-match = Keine passenden Einstellungen
settings-save-failed = { $what } konnte nicht gespeichert werden
settings-summary-lookup = Übersetzung: { $translate }
settings-summary-help = Einrichtung, Problemberichte und Info
settings-summary-about = Modell, Arbeitsspeicher, Speicher und CPU
settings-page-about = Über dieses { $device }
settings-page-reading = Lesen
settings-page-display = Anzeige
settings-page-library = Bibliothek
settings-page-lookup = Wörterbücher & Übersetzung
settings-page-wifi = WLAN & Übertragung
settings-page-updates = Updates & Downloads
settings-page-help = Hilfe
settings-page-advanced = Erweitert
settings-page-dark-mode = Dunkelmodus
settings-page-sleep-screen = Ruhebildschirm
settings-page-sleep-options = Bilder
settings-page-sleep-picture = Ruhebild
settings-page-language = Sprache
settings-page-translate = Übersetzen
settings-page-library-folders = Bibliotheksordner
settings-page-home = Startseite
settings-page-home-card = Weiterlesen
settings-page-covers = Cover
settings-page-progress-bars = Fortschritt
settings-page-top-drawer = Schnellmenü
settings-page-keyboard-layouts = Tastaturlayouts
settings-page-text = Text
settings-page-page-layout = Seitenlayout
settings-page-pages = Seiten
settings-page-tap-zones = Tippbereiche
settings-page-highlights = Markierungen
settings-page-text-files = Textdateien
settings-page-interface = Oberfläche
settings-page-interface-font = Oberflächenschrift
settings-page-progress-sync = Fortschritts-Sync
settings-page-sync-server = Server
settings-page-sync-options = Sync-Optionen
settings-page-refresh = Vollständige Aktualisierung
settings-page-catalogs = Kataloge
settings-page-catalog-one = Katalog
settings-page-catalog-folder = Bücher speichern unter
settings-page-calibre = Calibre
settings-page-calibre-folder = Bücher senden an
settings-page-catalog-preset = Katalogvorlage
settings-short-lookup = Wörterbücher
settings-short-updates = Updates
settings-short-about = Info
settings-short-keyboard-layouts = Tastaturlayouts
settings-short-sync-options = Sync-Optionen
settings-kw-display = Bildschirm, Anzeige, Ausrichtung
settings-kw-library = Bücher, Speicherort, Ordner
settings-kw-lookup = Nachschlagen, Definitionen, Wörterbücher, Übersetzen
settings-kw-wifi = drahtlos, Netzwerk, Übertragung
settings-kw-updates = Version, Aktualisierung, Updates
settings-kw-help = Hilfe, Fehler, Bericht
settings-kw-dark-mode = Nacht, Invertieren, Dunkel
settings-kw-sleep-screen = Bildschirmschoner, Hintergrundbild, Cover, Ruhebildschirm
settings-kw-sleep-options = Bildschirmschoner, Hintergrundbild, Reihenfolge, Einpassen, Hintergrund, Bilder, Zufall, Ausgewählt
settings-kw-sleep-picture = Bildschirmschoner, Hintergrundbild, Bild, Foto, Bild, Ausgewählt, Fest, Einzeln
settings-kw-language = Sprache, Englisch, Russisch, Oberfläche
settings-kw-translate = deepl, google, Übersetzen
settings-kw-top-drawer = Kacheln, Schnelleinstellungen, Schnellmenü
settings-kw-home = Zuletzt, Statistik, Lesestatistik, Lesen beginnen
settings-kw-home-card = Weiterlesen, Karte, Felder, Zeilen, Inhaltsangabe, Reihe
settings-kw-covers = Vorschaubilder, Kennzeichen, Strecken, Seitenverhältnis, Ränder
settings-kw-progress-bars = Lesen, Prozent, Punkte
settings-kw-keyboard-layouts = Tippen, Sprache, Tastatur, Layout
settings-kw-text = Schriftart, Schrift, Größe, Strichstärke, Fett, Zeilenabstand, Wortabstand, Kontrast, Ausrichtung, Blocksatz, Absätze, Einzug, Silbentrennung, Buchstile, css, Typografie
settings-kw-page-layout = Ränder, Leisten, obere Leiste, untere Leiste, Kopfzeile, Fußzeile, Fortschrittslinie, Kapitelmarkierungen, Statusleiste, zwei Seiten, Querformat, seitlich, zweites Layout, Comics, Leisten ausblenden, Vollbild
settings-kw-pages = Seitenzahlen, Buchseite, Verlag, Originalseiten, Nummerierung, Fußnoten, Endnoten, Notizen
settings-kw-tap-zones = Berührung, Umblättern, Linkshändig, Hälften, Lesezeichen, rtl, Arabisch, Hebräisch, Rechts nach links
settings-kw-highlights = Unterstreichen, Durchstreichen, Markierungen
settings-kw-text-files = txt, Klartext, readme
settings-kw-interface = Darstellung, Sprache, Oberfläche
settings-kw-interface-font = Schrift, ui, Menüs, inter
settings-kw-progress-sync = Synchronisieren, bookorbit, koreader, crosspoint, Server, kosync, Position
settings-kw-sync-server = Synchronisieren, bookorbit, koreader, crosspoint, kosync, Adresse, Anmeldung, Passwort, Details, Titel, Metadaten
settings-kw-sync-options = Synchronisieren, Öffnen, Aufwachen, Intervall, WLAN, Akku, Abgleichen
settings-kw-refresh = Geisterbilder, Aufblitzen, Aktualisieren, E-Ink
settings-kw-catalogs = opds, calibre, Bücher herunterladen
settings-kw-catalog-one = OPDS-Katalog
settings-kw-catalog-folder = Downloads, Speicherort für Bücher
settings-kw-calibre = calibre, Drahtloses Gerät, An Gerät senden, Computer
settings-kw-calibre-folder = calibre, Speicherort für Bücher
settings-kw-catalog-preset = Voreinstellung, calibre, kavita, komga
settings-kw-about = Gerät, System, Modell, Arbeitsspeicher, ram, Speicher, cpu, Firmware, Betriebszeit, Überwachen, Version
settings-what-auto-rotate = automatische Drehung
settings-what-auto-wifi = automatisches WLAN
settings-what-corner-tap = Tippen auf die Ecke
settings-what-reading-mark = Lesemarkierung
settings-what-dark-mode = Dunkelmodus
settings-what-deepl-key = DeepL-API-Schlüssel
settings-what-drawer-tiles = Kacheln im Schnellmenü
settings-what-exit-confirm = Bestätigung beim Beenden
settings-what-folder-previews = Ordnervorschau
settings-what-hanging = hängende Satzzeichen
settings-what-highlight-colour = Markierungsfarbe
settings-what-highlight-style = Markierungsstil
settings-what-home = Startseite
settings-what-home-card = Weiterlesen-Karte
settings-what-interface-font = Oberflächenschrift
settings-what-keyboard-layouts = Tastaturlayouts
settings-what-kindle-store = Kindle-Shop-Einstellung
settings-what-koreader = KOReader-Lesefortschritt
settings-what-language = Sprache
settings-what-notes-progress = Anmerkungen nicht mitzählen
settings-what-orientation = Ausrichtung
settings-what-page-animation = Seitenwechselanimation
settings-what-page-buttons = Blättertasten
settings-what-double-tap = Doppeltippen
settings-what-page-layout = Seitenlayout
settings-what-page-chars = Zeichen pro Seite
settings-what-page-numbers = Seitenzahlen
settings-what-page-refresh = Seitenaktualisierung
settings-what-screen-refresh = Menüaktualisierung
settings-what-progress-bars = Fortschrittsbalken
settings-what-progress-sync = Fortschritt synchronisieren
settings-what-provider = Übersetzungsdienst
settings-what-rtl-turns = Umblättern von rechts nach links
settings-what-series-numbers = Reihennummern
settings-what-format-tags = Formatkennzeichen
settings-what-settings = Einstellungen
settings-what-skip-hidden = versteckte Abschnitte überspringen
settings-what-sleep-screen = Ruhebildschirm
settings-what-store-books = Bücher aus dem Shop
settings-what-stretch-covers = Cover strecken
settings-what-sync-address = Synchronisierungsadresse
settings-what-sync-options = Sync-Optionen
settings-what-sync-password = Synchronisierungspasswort
settings-what-sync-server = Synchronisierungsserver
settings-what-sync-username = Synchronisierungsbenutzername
settings-what-tap-zones = Tippbereiche
settings-what-footer-tap = Tippen auf den unteren Rand
settings-what-transfer-code = Übertragungscode
settings-what-text = Texteinstellungen
settings-what-text-files = Textdateien
settings-what-prelayout = Vorabformatierung im Hintergrund
settings-what-text-shaping = Textformung
settings-what-font-hinting = Schrifthinting
settings-what-update-checks = Update-Prüfungen

## Settings: About

about-note-off = Die Werte werden beim Öffnen der Seite erfasst.
about-note-3s = Alle 3 Sekunden erneut messen. Die Messwerte berücksichtigen den Aufwand dafür.
about-interval-3s = 3s
about-model = Modell
about-firmware = Firmware
about-uptime = Betriebszeit
about-ip-address = IP-Adresse
about-not-connected = Nicht verbunden
about-ram-pair = { $avail } / { $total } MB
about-ram-pair-est = { $avail } / { $total } MB (geschätzt)
about-ram-free-total = RAM frei / gesamt
about-verso-ram = Von Verso verwendeter RAM
about-storage-free-total = Speicher frei / gesamt
about-system-cpu = System-CPU
about-verso-cpu = Verso-CPU
about-load = Auslastung
about-mib = { $value } MB
about-with-share = { $value } · { $percent }%
about-uptime-under-min = <1 min
about-uptime-min = { $minutes } min
about-uptime-hours-min = { $hours } h { $minutes } min
about-uptime-days-hours = { $days } T. { $hours } h
about-storage-gb = { $free } / { $total } GB
about-storage-mb = { $free } / { $total } MB
about-device = Gerät
about-resources = Ressourcen
about-auto-refresh = Automatisch aktualisieren
about-refresh = Aktualisieren
about-refresh-search = Systeminformationen aktualisieren
about-kw-device = Modell, Firmware, Version, Betriebszeit, IP, Adresse, Netzwerk
about-kw-resources = Arbeitsspeicher, ram, Speicher, cpu, Auslastung
about-kw-interval = Live, Intervall, Takt
about-kw-refresh = Aktualisieren, Erneut lesen

## Settings: Advanced

advanced-shaping-full = Vollständig
advanced-shaping-light = Leicht
advanced-shaping-full-note = HarfBuzz mit Ligaturen wie „fi“ und „Th“ sowie voller Unterstützung für Schriftsysteme wie Arabisch oder Hindi. Die langsamste Buchformatierung.
advanced-shaping-light-note = HarfBuzz mit Kerning, aber ohne Ligaturen. Bücher werden 10–30 % schneller formatiert; für Arabisch, Hebräisch und andere komplexe Schriften wird automatisch die vollständige Formung verwendet. Standard.
advanced-shaping-freetype-note = Einfachste Textformung. Bücher werden etwa dreimal schneller formatiert, aber ohne Ligaturen; Abstände und Silbentrennung können ungleichmäßig aussehen.
advanced-summary-shaping = Textformung: { $shaping }
advanced-summary-hanging = hängende Satzzeichen
advanced-summary-confirm-exit = Bestätigung beim Beenden
advanced-summary-kindle-store-kept = Kindle-Shop läuft weiter
advanced-summary-developer = Entwicklermodus
advanced-shaping = Textformung
advanced-hanging = Hängende Satzzeichen
advanced-hanging-note = Satzzeichen am Zeilenende ragen in den Rand.
advanced-next-book = Beide Einstellungen gelten ab dem nächsten geöffneten Buch.
advanced-prelayout = Vorabformatierung im Hintergrund
advanced-prelayout-auto = Automatisch
advanced-prelayout-charging = Nur beim Laden
advanced-prelayout-note = Bereitet Bücher im Leerlauf vor, damit sie schneller öffnen.
advanced-kw-prelayout = Akku, Laden, Bücher vorbereiten, Zwischenspeicher, Leistung
advanced-confirm-exit = Vor dem Beenden nachfragen
advanced-confirm-exit-note = Vor dem Beenden von Verso nachfragen, auch ob laufendes SSH gestoppt werden soll.
advanced-kindle-store = Kindle-Shop beenden
advanced-kindle-store-note = Gibt etwa 10 MB frei, solange Verso läuft. Ab dem nächsten Start.
advanced-developer = Entwickler
advanced-kw-shaping = Ligaturen, Schriftsysteme, Schriftarten
advanced-kw-hanging = Typografie, Rand
advanced-kw-confirm-exit = Beenden, Schließen, SSH
advanced-kw-kindle-store = Speicher, RAM, Amazon, gespeichert, Dienste
advanced-kw-developer = Fehlersuche

## Settings: Dark Mode & Display & Interface

dark-preset-fewer-flashes = Weniger blitzen
dark-preset-fewer-flashes-note = Im Dunkelmodus wird nie aufgeblitzt. Geisterbilder sammeln sich über Seiten und Bilder an.
dark-preset-balanced = Ausgewogen
dark-preset-balanced-note = Blitzt so häufig wie im hellen Modus auf, bei Bildern aber nur in geänderten Bereichen. Standard.
dark-preset-less-ghosting = Wenig Schatten
dark-preset-less-ghosting-note = Blitzt alle 12 Seiten, am Kapitelanfang und bei Bildern auf. Die wenigsten Geisterbilder.
dark-preset-custom = Eigene
dark-preset-custom-note = Deine eigene Kombination. Tippe auf eine Voreinstellung, um neu zu beginnen.
dark-use = Dunkelmodus verwenden
dark-preset = Voreinstellung
dark-preset-search = Dunkelmodus-Voreinstellung
dark-full-refresh = Vollständige Aktualisierung
dark-refresh-as-light = Wie Hell
dark-refresh-every-6 = Alle 6
dark-refresh-every-12 = Alle 12
dark-refresh-every-24 = Alle 24
dark-refresh-never = Nie
dark-full-refresh-search = Vollständige Aktualisierung im Dunkelmodus
dark-chapter-flash = Bei Kapitelanfang aufblitzen
dark-chapter-flash-search = Bei Kapitelanfang im Dunkelmodus aufblitzen
dark-pictures = Bilder und Cover
dark-pictures-no-flash = Kein Aufblitzen
dark-pictures-changed = Geänderter Bereich
dark-pictures-full = Vollständiges Aufblitzen
dark-pictures-search = Bilder und Cover im Dunkelmodus
dark-kw-use = Nacht
dark-kw-refresh = Geisterbilder, Aufblitzen
dark-kw-pictures = Aufblitzen, Bilder
display-auto-rotate-portrait = Im Hochformat automatisch drehen
display-auto-rotate-landscape = Im Querformat automatisch drehen
display-summary-no-refresh = keine vollständige Aktualisierung
display-summary-refresh-every-page = vollständige Aktualisierung auf jeder Seite
display-summary-refresh-every-pages =
    { $count ->
        [one] vollständige Aktualisierung nach jeder { $count } Seite
       *[other] vollständige Aktualisierung nach jeweils { $count } Seiten
    }
display-summary-dark = Dunkelmodus
display-orientation = Ausrichtung
display-auto-rotate-note = Hoch- und Querformat behalten ihre Ausrichtung und drehen sich nur auf den Kopf.
display-refresh-every-page = Jede Seite
display-full-refresh-note = Entfernt Geisterbilder. Kapitel und Bilder blitzen immer auf.
refresh-pages = Buchseiten
refresh-pages-search = Buchseiten vollständig aktualisieren
refresh-screens = Menüs und Bibliothek
refresh-screens-search = Menüs und Bibliothek vollständig aktualisieren
refresh-screens-note = Zählt jeden geöffneten oder geschlossenen Bildschirm und jede Listenseite. Bibliothekscover blitzen bereits auf.
refresh-every-screen = Jeder Bildschirm
refresh-every-3 = Alle 3
refresh-summary-screens =
    { $count ->
        [one] Menüs auf jedem Bildschirm
       *[other] Menüs alle { $count } Bildschirme
    }
display-page-animation = Seitenwechselanimation
display-page-animation-note = Eine Wischbewegung beim Umblättern.
display-hinting = Schrifteigenes Hinting
display-hinting-note = Zeichnet Buchstaben mit dem Hinting, das der Schriftdesigner festgelegt hat.
display-kw-hinting = scharf, klar, Pixel, Raster, Glyphen
display-kw-orientation = Drehen, Querformat, Hochformat
display-kw-auto-rotate = Sensor, Ausrichtung, Hochformat, Querformat, Sperre
display-kw-flash = Geisterbilder, Aufblitzen
display-kw-animation = Animation, Wischen, Umblättern
interface-font-not-found = { $font } nicht gefunden, Inter wird verwendet
interface-page-sub = Schriftart, Dunkelmodus, Schnellmenü, Tastaturlayouts und Sprache
interface-kw-keyboard = Sprache, Tippen, Russisch, Dänisch
keyboard-kw-layout = Tastatur, Layout, Sprache
keyboard-layouts-note = Sind mehrere Layouts aktiv, wechselt die Globustaste auf der Tastatur zwischen ihnen.

## Settings: Drawer, Help, Library, Lookup & Text Files

drawer-tile-wifi-note = WLAN ein- oder ausschalten
drawer-tile-bluetooth-note = Bluetooth ein- oder ausschalten
drawer-tile-ssh-note = Entwicklerzugriff über WLAN
drawer-tile-dark-note = Dunkelmodus ein- oder ausschalten
drawer-tile-orientation-note = Bildschirm drehen
drawer-tile-refresh-note = Geisterbilder entfernen
drawer-tile-transfer-note = Bücher und Dateien aus dem Browser
drawer-tile-calibre-note = Bücher aus Calibre auf deinem Computer
drawer-tile-settings-note = Alle Optionen
drawer-tile-sleep-note = Wie die Einschalttaste
drawer-tile-exit-note = Zur Startseite des { $device }
drawer-tile-report-note = Problembericht speichern
drawer-tile-page-animation-note = Animation ein- oder ausschalten
drawer-tile-swap-buttons-note = Jede Taste blättert in die andere Richtung
drawer-tile-sync-note = Leseposition jetzt synchronisieren
drawer-tile-screenshot-note =
    { $count ->
        [one] Tippen, um nach { $count } Sekunde aufzunehmen
       *[other] Tippen, um nach { $count } Sekunden aufzunehmen
    }
drawer-tile-about-note = Gerät, Arbeitsspeicher, Speicher und CPU
drawer-tiles-count =
    { $count ->
        [one] { $count } Kachel
       *[other] { $count } Kacheln
    }
drawer-shown-count = { $shown } von { $max }
drawer-shown = Angezeigt
drawer-more-tiles = Weitere Kacheln
drawer-always-last = Immer zuletzt
drawer-full = Bis zu 12 Kacheln. Deaktiviere zuerst eine.
help-create-report = Problembericht erstellen
help-creating-report = Bericht wird erstellt…
help-open-guide = Benutzerhandbuch
help-open-guide-note = Versos Handbuch für diese Version: Installation, Lesen, Bibliothek, Wörterbücher und Einstellungen. Es ist auf Englisch.
help-kw-guide = Handbuch, Anleitung, Hilfe
help-run-setup = Einrichtung erneut starten
help-run-setup-note = Die Einrichtungsseiten erneut: Bibliotheksordner, Umblättern, „Deine Seite“ und KOReader.
help-create-report-note = Textdatei mit Version, Einstellungen und letztem Protokoll für einen Fehlerbericht. Buchtitel werden ausgelassen.
help-kw-setup = Ersteinrichtung, Willkommen
help-kw-report = Fehler, Protokoll, Rückmeldung, Hilfe
# The user guide's title in the reader. The guide is in English, so this one is never translated.
user-guide-title = Verso User Guide
library-preview-stack = Stapel
library-preview-latest = Zuletzt gelesen
library-preview-icon = Symbol
library-preview-covers-note = Vier Cover im Raster, zuletzt gelesen zuerst.
library-preview-stack-note = Drei gestapelte Cover, das zuletzt gelesene vorne.
library-preview-latest-note = Cover des zuletzt gelesenen Buchs.
library-preview-icon-note = Ordnersymbol und Buchanzahl.
library-folders-note = Verso zeigt EPUB-, PDF-, FB2-, Comic-, Markdown- und Textbücher aus den hier aktivierten Ordnern und ihren Unterordnern. Beim Deaktivieren bleiben Bücher und Lesefortschritt auf dem { $device }.
library-folders-count =
    { $count ->
        [one] { $count } Ordner
       *[other] { $count } Ordner
    }
library-store-books = Bücher aus dem Shop
library-store-books-folder = Bücher aus dem Shop
library-store-books-note =
    { $count ->
        [one] { $count } DRM-geschütztes Buch ist ausgeblendet.
       *[other] { $count } DRM-geschützte Bücher sind ausgeblendet.
    }
library-covers-grids = Coverraster
library-covers-stacked = Gestapelte Cover
library-covers-latest = Neueste Cover
library-covers-icons = Ordnersymbole
library-summary-grids = Coverraster
library-summary-stacked = gestapelte Cover
library-summary-latest = neueste Cover
library-summary-icons = Ordnersymbole
library-covers-stretched = gestreckt
library-covers-series = Reihennummern
library-covers-formats = Formate
library-koreader-import = KOReader-Import
library-kw-folders = Bücher, Speicherort, Ordner hinzufügen
library-kw-text-files = txt, Klartext
library-kw-store-books = Kobo, KEPUB, DRM, geschützt, versteckt
library-kw-home = Zuletzt, Statistik, Lesestatistik
library-kw-covers = Vorschaubilder, Kennzeichen, Strecken, Seitenverhältnis, Ränder
library-kw-koreader = Fortschritt, Positionen, KOReader
library-kw-calibre = calibre, Drahtloses Gerät, An Gerät senden
library-reset-stats = Lesestatistik zurücksetzen
library-reset-stats-note = Löscht Lesezeit, Seiten und Sitzungen aller Bücher. Abschlussdaten bleiben erhalten.
library-reset-stats-title = Gesamte Lesestatistik zurücksetzen?
library-reset-stats-message = Lesezeit, Seiten und Sitzungen aller Bücher werden gelöscht, ebenso deine Lesetage in Folge und der Kalender. Abschlussdaten und Tagesziel bleiben erhalten. Dies kann nicht rückgängig gemacht werden.
library-kw-reset-stats = Statistik, Lesezeit, Lesetage in Folge, Löschen, Zurücksetzen, Neuanfang
catalog-none = Keine
catalog-count-one = 1 Katalog
catalog-count =
    { $count ->
        [one] { $count } Katalog
       *[other] { $count } Kataloge
    }
catalog-add = Katalog hinzufügen
catalog-empty-note = Füge einen Katalog hinzu, um Bücher per WLAN auf dieses Gerät herunterzuladen.
catalog-save-to = Bücher speichern unter
catalog-folder-default = Ordner mit den meisten Büchern
catalog-folder-default-row = Ordner mit den meisten Büchern
catalog-folder-auto = Integrierter Standard
catalog-preset = Voreinstellung
catalog-preset-other = Andere
catalog-name = Name
catalog-address = Adresse
catalog-username = Benutzername
catalog-password = Passwort
catalog-login = Anmeldung
catalog-test-connection = Verbindung testen
catalog-test-idle = Prüft Adresse und Anmeldung, ohne etwas herunterzuladen.
catalog-testing = Verbindung wird geprüft…
catalog-test-ok = Verbunden: Adresse und Anmeldung funktionieren.
catalog-test-error = { $error }.
catalog-test-login = Falscher Benutzername oder falsches Passwort
catalog-test-forbidden = Der Server hat diesen Katalog abgelehnt
catalog-test-not-a-catalog = Diese Adresse ist kein OPDS-Katalog
catalog-test-unreachable = Server unter dieser Adresse nicht erreichbar.
catalog-connected-toast = Verbunden: Adresse und Anmeldung funktionieren.
catalog-enter-password = Passwort eingeben
catalog-not-set = Nicht festgelegt
catalog-remove = Entfernen
catalog-remove-title = Katalog entfernen?
catalog-remove-message = „{ $name }“ entfernen? Heruntergeladene Bücher bleiben in der Bibliothek. Dies kann nicht rückgängig gemacht werden.
catalog-removed-elsewhere = Dieser Katalog wurde an anderer Stelle entfernt.
catalog-save-failed = Katalog konnte nicht gespeichert werden
catalog-http-warning = Dieser Katalog ist nicht verschlüsselt: Deine Anmeldedaten können im Netzwerk gelesen werden.
catalog-kw-open = OPDS, Calibre, Bücher online, Bücher herunterladen
catalog-kw-add = Neuer Katalog, OPDS
catalog-kw-save-to = Downloadordner, Speicherort für Bücher
catalog-kw-preset = Calibre, Calibre-Web, COPS, Kavita, Komga, Gutenberg, Standard Ebooks
catalog-kw-name = Katalogname
catalog-kw-address = OPDS-URL, Serveradresse
catalog-kw-login = Benutzername, Passwort
catalog-kw-test = Verbindung prüfen
catalog-kw-remove = Katalog löschen
catalog-kw-folder = Downloadordner
catalog-kw-folder-default = automatischer Ordner
settings-what-catalog-folder = Speicherort heruntergeladener Bücher
settings-what-calibre-address = Calibre-Adresse
settings-what-calibre-password = Calibre-Passwort
settings-what-calibre-folder = Zielordner für Calibre-Bücher
catalog-prev = Zurück
catalog-next = Weiter
catalog-loading = Wird geladen…
catalog-truncated = Die ersten { $limit } Einträge werden angezeigt; die Liste wird auf dem Server fortgesetzt
catalog-search-failed = Suche in diesem Katalog konnte nicht geladen werden
catalog-search-placeholder = Diesen Katalog durchsuchen
catalog-download = Herunterladen
catalog-download-format = { $format } herunterladen
catalog-sample = Leseprobe
catalog-not-available = In Verso nicht verfügbar
catalog-in-library = In Bibliothek
catalog-book-gone = Dieses Buch ist nicht mehr in der Bibliothek
catalog-state-waiting = Warten
catalog-state-preparing = Wird vorbereitet…
catalog-state-downloading = Wird heruntergeladen: { $percent } %
catalog-state-finishing = Wird abgeschlossen…
catalog-state-downloaded = Heruntergeladen
catalog-sheet-error = { $error }
catalog-err-login = Falscher Benutzername oder falsches Passwort
catalog-err-wifi-off = Aktiviere WLAN, um dieses Buch herunterzuladen
catalog-err-not-connected = WLAN-Verbindung wird hergestellt…
catalog-err-no-connection = Keine WLAN-Verbindung möglich
catalog-err-unreachable = Katalog nicht erreichbar
catalog-err-timeout = Der Katalog hat zu lange nicht geantwortet
catalog-err-busy = Der Katalog ist beschäftigt. Versuche es später erneut
catalog-err-status = Der Server hat mit { $code } geantwortet
catalog-err-forbidden = Der Server hat diesen Download abgelehnt
catalog-err-not-found = Dieses Buch ist im Katalog nicht mehr vorhanden
catalog-err-too-large = Dieses Buch ist zu groß zum Herunterladen
catalog-err-space = Nicht genügend Speicherplatz auf dem { $device }
catalog-err-unreadable = Heruntergeladenes Buch konnte nicht gelesen werden
catalog-err-live-edited = Die Daten haben sich geändert. Lade das Buch erneut herunter
catalog-err-unsupported = Verso kann dieses Format nicht lesen
catalog-err-unknown-catalog = Dieser Katalog ist nicht mehr gespeichert
catalog-err-disk = Buch konnte nicht gespeichert werden
catalog-web-invalid = Prüfe Name, Adresse und Anmeldung und versuche es erneut.
catalog-web-not-found = Dieser Katalog ist nicht mehr gespeichert
catalog-web-save-failed = Katalog konnte nicht gespeichert werden.
home-recent-books-summary = zuletzt geöffnete Bücher
home-reading-stats-summary = Lesestatistik
home-continue-only = Nur weiterlesen
home-card-hint = Tippe auf einen Bereich, um seinen Inhalt festzulegen. Manche Details erscheinen erst, nachdem das Buch einmal geöffnet wurde.
home-item-series = Reihen
home-item-synopsis = Inhaltsangabe
home-card-sample-title = Ein Sommer am Meer
home-card-sample-author = Ada Lovelace
home-card-sample-series = Die Meer-Trilogie
home-card-sample-chapter = Der Hafen im Winter
home-card-sample-synopsis = Eine stille Geschichte über einen Sommer am Wasser und die Menschen, die jedes Jahr dorthin zurückkehren.
home-recent-books = Zuletzt geöffnete Bücher
home-recent-books-note = Zeigt zuletzt geöffnete Bücher oder ungeöffnete Bücher, wenn du gerade keines liest.
home-reading-stats = Lesestatistik
home-reading-stats-note = Zeigt die Lesestatistik-Karte unten auf der Startseite. Die Lesezeit wird weiterhin erfasst.
home-kw-recent = Lesen beginnen, Bücherregal, Cover
home-kw-stats = Statistik, Zeit, Lesetage in Folge, Karte
covers-folder-previews = Ordnervorschau
covers-stretch = Cover auf volle Größe strecken
covers-stretch-note = Füllt den Coverrahmen ohne Ränder aus.
covers-series-badges = Reihennummern auf Covern
covers-series-badges-note = Aus den Reihen-Metadaten der Bücher.
covers-kw-previews = Vorschaubilder
covers-kw-stretch = Seitenverhältnis, Ränder, Rahmen, Einpassen
covers-kw-series = Kennzeichen
covers-format-tags = Formate auf Büchern
covers-format-tags-note = Zeigt PDF, CBZ, FB2 und weitere Formate auf Covern und in der Listenansicht. Das häufigste Format EPUB wird nicht angezeigt.
covers-kw-formats = PDF, EPUB, CBZ, FB2, Dateityp, Endung, Kennzeichen
progress-style-solid = Durchgehend
progress-style-dotted = Gepunktet
progress-by-length = nach Länge
progress-style = Stil
progress-style-search = Stil des Fortschrittsbalkens
progress-length = Balkenlänge richtet sich nach Buchlänge
progress-length-note = Längere Bücher erhalten längere Balken.
progress-kw-style = Lesen, Prozent, Punkte
progress-kw-length = Größe, Seiten
folders-add = Ordner hinzufügen
lookup-dictionaries = Wörterbücher
lookup-page-sub = Wörterbücher, Wörterbücher herunterladen und Übersetzen
lookup-dictionaries-sub = StarDict-Sets, Reihenfolge und Ordner
lookup-get-dictionaries = Wörterbücher herunterladen
lookup-get-dictionaries-sub = Kostenlose Wörterbücher zum Herunterladen
lookup-kw-dictionaries = StarDict, Nachschlagen, Definitionen, Wörter, Sprachen, Textgröße, Schriftgröße
lookup-kw-get-dictionaries = Herunterladen, Installieren, Wiktionary, Thesaurus
text-files-any-size = Beliebige Größe
text-files-over-kb = Über { $kb } KB
text-files-min-heading = Mindestgröße in KB
text-files-min-placeholder = Größe in KB
text-files-range-error = Wert zwischen 0 und 100.000 eingeben
text-files-show = Textdateien anzeigen
text-files-kb = { $kb } KB
text-files-min-size = Mindestgröße
text-files-note = Verso zeigt .txt-Dateien ab dieser Größe an. Dateien namens README, LICENSE und ähnliche bleiben immer ausgeblendet. Mit 0 werden alle Größen angezeigt.
text-files-kw-show = txt, Klartext
text-files-kw-min = txt, kb, klein, readme

## Settings: Reading, Page Layout, Text, Tap Zones, Highlights

page-layout-top-bottom = Obere und untere Leiste
page-layout-top = Obere Leiste
page-layout-bottom = Untere Leiste
page-layout-progress-only = Nur Fortschrittsanzeige
page-layout-none = Keine Leisten
zones-standard = Standard
zones-left-handed = Für Linkshänder
zones-halves = Hälften
zones-standard-note = Links tippen, um zurückzublättern, und an anderer Stelle, um vorwärtszublättern.
zones-left-handed-note = Rechts tippen, um zurückzublättern, und an anderer Stelle, um vorwärtszublättern.
zones-halves-note = Auf die linke Hälfte tippen, um zurückzublättern, und auf die rechte Hälfte, um vorwärtszublättern.
zones-swipe-tail = Durch Wischen nach links oder rechts kannst du ebenfalls umblättern. Tippe in die Mitte, um das Lesemenü zu öffnen.
zones-rtl-turned-off = RTL-Umblättern aus
zones-summary-corner = Lesezeichen per Eckentipp aus
zones-summary-footer = Unterer Rand wechselt Layouts
zones-summary-mark = Lesemarkierung aus
zones-label = Tippbereiche
zones-corner = Oben rechts tippen, um ein Lesezeichen zu setzen
zones-footer = Tippe auf den unteren Rand, um das Seitenlayout zu wechseln
zones-reading-mark = Seitenrand lange drücken, um eine Zeile zu markieren
zones-rtl = Blätterrichtung für RTL-Bücher umkehren
zones-rtl-note = Bei arabischen, hebräischen und anderen von rechts nach links geschriebenen Büchern laufen Tippen, Wischen, Seitenanimation, Fortschrittsanzeige und Menüregler von rechts nach links.
zones-kw-label = Berührung, Umblättern, Linkshändig
zones-kw-corner = Lesezeichen entfernen
zones-kw-footer = Fußzeile, Leisten ausblenden, Vollbild
zones-kw-reading-mark = Lesemarkierung, Punkt, Leseposition
zones-kw-rtl = rtl, arabisch, hebräisch, von rechts nach links, Richtung
tap-zone-back = Zurück
tap-zone-next = Weiter
tap-zone-menu = Menü
pages-screen = Bildschirmseiten
pages-book = Buchseiten
pages-summary-notes-out = Anmerkungen nicht mitzählen
pages-summary-notes-skipped = Anmerkungen übersprungen
pages-numbers = Seitenzahlen
pages-numbers-note = Wird im Inhaltsverzeichnis, im Lesemenü und in den Listen der Markierungen und Suchergebnisse verwendet. Buchseiten stammen vom Verlag, wenn das Buch sie hat.
pages-hide-notes = Anmerkungen nicht mitzählen
pages-hide-notes-note = Für Bücher mit entsprechend gekennzeichneten Anmerkungen. Im Inhaltsverzeichnis lässt sich dies für einzelne Bücher festlegen.
pages-skip-hidden = Ausgeblendete Abschnitte beim Blättern überspringen
pages-skip-hidden-note = Beim Blättern im Haupttext werden Anmerkungen übersprungen, die vom Fortschritt ausgenommen sind.
pages-chars = Zeichen pro Seite
pages-chars-note = Anzahl der Zeichen pro erzeugter Seite in Büchern ohne Seitenzahlen des Verlags.
pages-kw-chars = erzeugt, Zeichen, Buchseite, feste Seiten
pages-kw-numbers = Buchseite, Verlag, Originalseiten, Nummerierung
pages-kw-hide-notes = Fußnoten, Endnoten, ausgeblendet, nicht linear, Prozent
pages-kw-skip-hidden = Fußnoten, Endnoten, Anmerkungen, nicht linear, umblättern
reading-summary-zones = Tippbereiche: { $zone }
reading-summary-font = { $font } { $size } pt
reading-summary-koreader = KOReader-Prüfung
reading-summary-sync = Lesefortschritt synchronisieren
reading-swap-buttons = Blättertasten tauschen
reading-swap-buttons-note = Jede Taste blättert dann in die andere Richtung.
reading-double-tap = Mit Doppeltippen umblättern
reading-double-tap-note = Tippe zweimal auf die Rückseite oder den Rand des Kindle, um zur nächsten Seite zu wechseln.
reading-koreader = KOReader-Lesefortschritt prüfen
reading-koreader-note = Beim Öffnen eines Buches die neuere Leseposition aus KOReader anbieten.
reading-kw-sync = bookorbit, Server, Position
reading-kw-swap = umkehren, Tasten
reading-kw-double-tap = tippen, Rückseite, Rahmen, Geste, nächste Seite
reading-kw-koreader = Synchronisieren, Position, koreader
highlights-style = Stil
highlights-colour = Farbe
highlights-note-colour = Neue Markierungen werden mit diesem Stil und dieser Farbe gespeichert. Wenn du Stil oder Farbe in den Details einer Markierung oder durch langes Drücken auf „Markieren“ auswählst, werden sie auch hier geändert.
highlights-note-mono = Neue Markierungen werden mit diesem Stil gespeichert. Wenn du den Stil in den Details einer Markierung oder durch langes Drücken auf „Markieren“ auswählst, wird er auch hier geändert.
highlights-kw-style = Unterstreichen, Durchstreichen
highlights-kw-colour = Farbe
text-summary = { $font } · { $size } pt
text-applies-all-books = Gilt für alle Bücher
text-sample-1 = Das Meer lag flach und blass im frühen Licht, während eine Reihe Möwen langsam über der Hafenmauer kreiste.
text-sample-2 = Sie faltete den Brief zweimal, steckte ihn zwischen die Seiten und ging den Klippenpfad entlang, bevor sich der Nebel lichtete.

## Settings: Sleep Screen

sleep-show-book-cover = Buchcover
sleep-show-pictures = Bilder
sleep-show-cover-while-reading = Cover beim Lesen
sleep-order-shuffle = Zufällig
sleep-order-in-order = Der Reihe nach
sleep-order-selected = Ausgewählt
sleep-fit-fill = Ausfüllen
sleep-fit-fit = Einpassen
sleep-bg-transparent = Transparent
sleep-bg-white = Weiß
sleep-bg-black = Schwarz
sleep-cover-note = Das Cover des aktuellen oder zuletzt gelesenen Buches. Für eigene Bilder wähle „Bilder“.
sleep-summary-cover-fill = Cover bildschirmfüllend
sleep-summary-cover-on-white = weißer Hintergrund
sleep-folder-note = Lege PNG- oder JPEG-Bilder per USB in verso/sleep ab oder über WLAN-Übertragung → Dateien → Ruhebilder.
sleep-subfolders-note = Bilder in Unterordnern von verso/sleep werden nicht verwendet.
sleep-show = Anzeigen
sleep-show-search = Ruhebildschirm zeigt
sleep-cover-fill = Bildschirm mit Cover füllen
sleep-cover-fill-search = Cover füllt den Ruhebildschirm
sleep-cover-background = Cover-Hintergrund
sleep-cover-background-search = Hintergrund des Covers auf dem Ruhebildschirm
sleep-order = Reihenfolge
sleep-order-search = Reihenfolge der Ruhebilder
sleep-picture = Bild
sleep-none = Keine
# $folder is sleep-folder-note.
sleep-picture-empty = Noch keine Bilder verfügbar. { $folder }
sleep-fit = Einpassen
sleep-fit-search = Anpassung des Ruhebilds
sleep-background = Hintergrund
sleep-background-search = Hintergrund des Ruhebilds
sleep-background-note = Wird durch transparente Bildbereiche und die Balken bei „Einpassen“ sichtbar. „Transparent“ zeigt den vorherigen Bildschirminhalt.
# $folder is sleep-folder-note.
sleep-pictures-note =
    { $ready ->
        [0] Keine Bilder verfügbar: Stattdessen wird das Buchcover angezeigt
        [one] { $ready } Bild verfügbar
       *[other] { $ready } Bilder verfügbar
    }. { $folder }
sleep-pictures-note-skipped =
    { $ready ->
        [0] Keine Bilder verfügbar: Stattdessen wird das Buchcover angezeigt
        [one] { $ready } Bild verfügbar
       *[other] { $ready } Bilder verfügbar
    }, { $skipped } übersprungen. { $folder }
sleep-kw-show = Bildschirmschoner, Hintergrundbild, Cover, Bilder
sleep-kw-cover-fill = Bildschirmschoner, zuschneiden, zoomen, skalieren, Balken, einpassen
sleep-kw-cover-background = Bildschirmschoner, weiß, schwarz, Balken
sleep-kw-order = Bildschirmschoner, mischen, zufällig, einzeln, fest
sleep-kw-fit = Bildschirmschoner, zuschneiden, skalieren
sleep-kw-background = Bildschirmschoner, transparent, Überlagerung, weiß, schwarz

## Settings: Translate, Updates, Wi-Fi & Progress Sync

translate-summary-deepl-tier = DeepL ({ $tier })
translate-summary-deepl-no-key = DeepL (kein Schlüssel)
translate-note-google = Google Übersetzer funktioniert ohne Einrichtung.
translate-note-google-with-key = Google Übersetzer ist aktiv. Dein gespeicherter DeepL-{ $tier }-Schlüssel bleibt für einen späteren Wechsel erhalten.
translate-note-deepl-with-key = Dein gespeicherter DeepL-{ $tier }-API-Schlüssel wird verwendet. Nicht unterstützte Sprachen werden mit Google übersetzt.
translate-note-deepl-no-key = Kein DeepL-API-Schlüssel gespeichert. Bis du einen hinzufügst, wird Google Übersetzer verwendet. Füge ihn unter WLAN-Übertragung → Übersetzen ein.
translate-enter-key = DeepL-API-Schlüssel eingeben
translate-deepl-key = DeepL-API-Schlüssel
translate-type-key = Schlüssel eingeben
translate-key-saved = DeepL-API-Schlüssel gespeichert
translate-enter-api-key = API-Schlüssel eingeben
translate-provider = Anbieter
translate-provider-search = Übersetzungsdienst
translate-remove-key = Schlüssel entfernen
translate-remove-key-search = DeepL-Schlüssel entfernen
translate-wifi-transfer = WLAN-Übertragung
translate-key-removed = DeepL-API-Schlüssel entfernt
translate-kw-provider = deepl, google
translate-kw-key = Token
translate-kw-transfer = Einfügen, Schlüssel
updates-summary-available = Verso { $version } ist verfügbar
updates-summary-auto = prüft automatisch
updates-summary-manual = prüft auf Anfrage
updates-button = Aktualisieren
updates-card-download = { $size } Download
updates-card-download-skipped = { $size } Download · Übersprungen
updates-card-download-checked = { $size } Download · Geprüft { $when }
updates-card-from-file = Bereit zur Installation aus einer Datei auf deinem { $device }
updates-card-from-file-blocked = Auf deinem { $device }, weitere Dateien fehlen
updates-refused-older = { $name } ist für eine ältere Verso-Version.
updates-refused-not-release = { $name } ist kein Verso-Release-ZIP ab Version 0.6.0.
updates-refused-needs-newer = { $name } benötigt ein neueres Verso.
updates-refused-not-signed = { $name } ist nicht von Verso signiert und wurde ignoriert.
updates-refused-damaged = { $name } ist beschädigt.
updates-dev-on = Entwicklermodus ein
updates-dev-off = Entwicklermodus aus
updates-dev-off-restart = Entwicklermodus aus. Starte das { $device } neu, damit es in den Ruhezustand wechseln kann.
updates-install-search = Update installieren
updates-version = Version
updates-check = Auf Updates prüfen
updates-whats-new = Neuigkeiten
updates-auto-off = Aus. Verso prüft nur auf Anfrage.
updates-auto-dev = Bei Entwicklerinstallationen ausgeschaltet.
updates-auto-every = Alle { $hours } Stunden beim Starten oder Aufwachen, wenn WLAN aktiv ist.
updates-auto-check = Automatisch prüfen
updates-auto-check-search = Automatisch auf Updates prüfen
updates-go-back = Zurück zu { $version }
updates-downloads = Downloads
updates-installed-version = Installiert: Verso { $version }
updates-kw-version = Info, Build
updates-kw-check = Updates, neue Version
updates-kw-whats-new = Versionshinweise, Änderungen
updates-kw-go-back = Downgrade, Zurücksetzen, vorherige Version
wifi-summary-on = an
wifi-summary-off = aus
wifi-summary-auto = automatisch
wifi-note-turning-on = Wird eingeschaltet…
wifi-note-turning-off = Wird ausgeschaltet…
wifi-note-checking = WLAN wird geprüft…
wifi-note-manual-until-sleep = Ein bis zum Ruhezustand des { $device }, danach automatisch.
wifi-note-auto-on = Automatisch. Ein, solange es benötigt wird.
wifi-note-auto-off = Automatisch. Aus, bis es benötigt wird.
wifi-note-on-ssh = Ein. Wenn WLAN ausgeschaltet wird, endet auch SSH.
wifi-note-on-saved = Ein. Verwendet Netzwerke aus den Einstellungen des { $device }.
wifi-note-off = Aus. Schalte WLAN ein, um ein gespeichertes Netzwerk zu verwenden.
wifi-note-unknown = WLAN-Status konnte nicht gelesen werden. Öffne die Einstellungen erneut.
wifi-auto-note-90s = Schaltet WLAN bei Bedarf ein und 90 Sekunden später wieder aus.
wifi-auto-note-later = Wird beim nächsten Öffnen von Verso aktiviert.
wifi-auto-label = Automatisches WLAN
wifi-transfer = WLAN-Übertragung
wifi-transfer-code-label = Code erforderlich
wifi-transfer-code-note = Wenn ausgeschaltet, kann jeder im selben WLAN die Übertragung öffnen. Nur in vertrauenswürdigen Netzwerken deaktivieren.
wifi-section-developers = Für Entwickler
wifi-ssh-label = SSH-Server
wifi-kw-wifi = WLAN, Netzwerk, Internet
wifi-kw-auto = drahtlos, Netzwerk
wifi-kw-transfer = Hochladen, Senden, Computer, Browser
wifi-kw-code = Code, PIN, Passwort, Koppeln, Anmelden
wifi-kw-ssh = Terminal, Fernzugriff, Entwickler
ssh-note-starting = Wird gestartet…
ssh-note-stopping = Wird gestoppt…
ssh-note-port-keys = Port { $port }, Anmeldung nur mit Schlüssel
ssh-note-host-ip =
    ssh -p { $port } root@{ $host }.local
    oder root@{ $ip }. Läuft auch nach dem Schließen von Verso weiter. Zum Stromsparen deaktivieren.
ssh-note-ip =
    ssh -p { $port } root@{ $ip }
    Läuft auch nach dem Schließen von Verso weiter. Zum Stromsparen deaktivieren.
ssh-note-waiting-wifi = Aktiv. Warten auf WLAN-Verbindung …
ssh-note-no-wifi-connection = Aktiv, aber keine WLAN-Verbindung. Prüfe das Netzwerk in den Einstellungen von { $device }.
ssh-note-no-network = Aktiv, aber kein Netzwerk verfügbar. Aktiviere WLAN, um eine Verbindung herzustellen.
sync-dir-auto = Automatisch
sync-dir-manual = Manuell
sync-preset-other = Andere
sync-summary-check-only = { $server } · nur prüfen
sync-summary-send-only = { $server } · nur senden
sync-summary-manual = { $server } · manuell
sync-ago-just-now = gerade eben
sync-ago-minutes =
    { $count ->
        [one] vor { $count } Minute
       *[other] vor { $count } Minuten
    }
sync-ago-hours =
    { $count ->
        [one] vor { $count } Stunde
       *[other] vor { $count } Stunden
    }
sync-ago-earlier = früher
sync-note-wrong-login = Falscher Benutzername oder falsches Passwort. Automatische Synchronisierung pausiert bis zur Änderung der Anmeldedaten.
sync-note-synced = Synchronisiert { $when }.
sync-note-unreachable = Server nicht erreichbar. Versucht { $when }.
sync-note-error = { $error }. Versucht { $when }.
sync-note-idle = Sendet noch nicht übertragene Positionen und prüft das geöffnete Buch.
sync-now = Jetzt synchronisieren
sync-label = Synchronisieren
sync-search = Lesefortschritt synchronisieren
sync-off-note = Lies auf einem Smartphone, im Webreader oder auf einem anderen E-Reader weiter, mit einem BookOrbit- oder KOReader-Sync-Server.
sync-check-server = Server prüfen
sync-send-position = Meine Position senden
# The row on Progress sync that opens Sync options; a short form of its title.
sync-options-row = Sync-Optionen
sync-kw-sync = Synchronisieren, Position, BookOrbit, KOReader, CrossPoint, Readest, Server
sync-kw-check = Synchronisieren, automatisch, manuell, abrufen
sync-kw-send = Synchronisieren, automatisch, manuell, senden
sync-kw-actions = Prüfen, Senden
sync-http-warning = Dieser Server ist nicht verschlüsselt: Deine Anmeldung und Lesepositionen können im Netzwerk gelesen werden.
sync-http-warning-highlights = Dieser Server ist nicht verschlüsselt: Deine Anmeldung, Lesepositionen und Markierungen können im Netzwerk gelesen werden.
sync-koreader-note = Öffentlicher KOReader-Server. Erstelle zuerst ein Konto in KOReader.
sync-crosspoint-library-note = Erstelle zuerst ein Konto in der CrossPoint-Sync-App oder auf deren Website. Die App blendet Bücher ohne Titel oder Dateinamen standardmäßig aus.
sync-server-login-missing = { $server } · Anmeldung fehlt
sync-username = Benutzername
sync-password = Passwort
sync-test-connection = Verbindung testen
sync-server-address-heading = Serveradresse
sync-enter-password = Passwort eingeben
sync-server-search = Synchronisierungsserver
sync-not-set = Nicht festgelegt
sync-address = Adresse
sync-address-search = Adresse des Synchronisierungsservers
sync-login = Benutzername und Passwort
sync-testing = Verbindung wird geprüft…
sync-test-ok = Verbunden: Adresse und Anmeldung funktionieren.
sync-test-unreachable = Server nicht erreichbar.
sync-test-error = { $error }.
sync-test-bookorbit-login = Falscher Benutzername oder falsches Passwort. Verwende die Anmeldung aus Einstellungen → KOReader in BookOrbit, nicht deine BookOrbit-Anmeldung.
sync-test-idle = Prüft Adresse und Anmeldung ohne Synchronisierung.
sync-connected-toast = Verbunden
sync-server-kw-preset = BookOrbit, KOReader, CrossPoint, Readest, KoSync
sync-server-kw-address = Server, URL
sync-server-kw-login = Anmeldung, Konto, Benutzername, Anmelden, Abmelden
sync-server-kw-test = Prüfen, Anmeldung
sync-readest-note = Nur EPUB-Lesepositionen. Readest übernimmt sie beim nächsten Öffnen des Buchs.
sync-readest-sign-in = Mit Readest anmelden
sync-readest-sign-in-again = Erneut anmelden
sync-readest-account = Angemeldet als { $username }
sync-readest-test-idle = Prüft die Anmeldung ohne Synchronisierung.
sync-readest-getting-code = Code wird angefordert…
# { $link } is a short web address, such as web.readest.com/link. The code is shown below in large letters.
sync-readest-open = Scanne den QR-Code oder öffne { $link } und gib diesen Code ein:
sync-readest-waiting = Warte auf Bestätigung…
sync-readest-sign-out = Abmelden
sync-readest-signing-out = Wird abgemeldet…
sync-readest-sign-out-anyway = Trotzdem abmelden
sync-readest-signed-out = Readest hat dieses { $device } abgemeldet
sync-readest-note-signed-out = Readest hat dieses { $device } abgemeldet. Die automatische Synchronisierung pausiert bis zur erneuten Anmeldung.
sync-readest-err-expired = Anmeldecode abgelaufen
sync-readest-err-refused = Readest hat die Anmeldung abgelehnt
sync-readest-err-network = Readest nicht erreichbar: { $error }
sync-readest-err-status = Readest antwortete mit { $code }
sync-readest-err-unreadable = Readest-Antwort konnte nicht gelesen werden
sync-readest-err-storage = Readest-Anmeldung konnte nicht gespeichert werden
sync-readest-err-key-id = Gespeicherte Readest-Schlüssel-ID ist ungültig
sync-send-details = Buchdetails senden
sync-send-details-note = Sendet Titel, Autor, Sprache und Dateinamen jedes Buchs mit seiner Leseposition, damit der Server es benennen kann.
sync-server-kw-details = Synchronisieren, Metadaten, Titel, Autor, Dateiname
sync-send-highlights = Markierungen senden
sync-send-highlights-note = Sendet deine Markierungen und ihre Notizen an den Server. Nichts wird zurückübertragen. Der Server kann sie an verbundene Dienste weitergeben.
sync-send-highlights-readest-note = Notizen, Farben und Änderungen werden nicht übernommen.
sync-send-highlights-unsupported = Der Server unterstützt keine Markierungen.
sync-server-kw-highlights = Synchronisieren, Markierungen, Notizen, Auszüge
sync-opt-minutes =
    { $count ->
        [one] { $count } Min.
       *[other] { $count } Min.
    }
sync-opt-never = Nie
sync-opt-always = Immer
sync-opt-open-only = nur beim Öffnen
sync-opt-wake-only = nur beim Aufwachen
sync-opt-checks-off = Prüfungen aus
sync-opt-no-reading-send = nicht während des Lesens senden
sync-opt-every-min =
    { $count ->
        [one] alle { $count } Min.
       *[other] alle { $count } Min.
    }
sync-opt-wifi-never = WLAN nie
sync-opt-wifi-always = WLAN immer
sync-opt-default = Standard
sync-opt-check-open = Beim Öffnen eines Buchs prüfen
sync-opt-check-wake = Beim Aufwachen des { $device } prüfen
sync-opt-check-manual-note = Nur wenn die Serverprüfung auf Automatisch steht.
sync-opt-both-checks-off-note = Sind beide aus, gilt dasselbe wie bei „Manuell“: Geprüft wird nur bei „Jetzt synchronisieren“.
sync-opt-send-reading = Während des Lesens senden
sync-opt-send-every-note = Sendet beim Umblättern nach dieser Zeit. Beim Schließen und beim Wechsel in den Ruhezustand wird immer gesendet.
sync-opt-send-manual-note = Nur wenn „Meine Position senden“ auf Automatisch steht.
sync-opt-turn-wifi = WLAN zum Syncen einschalten
sync-opt-wifi-auto-note = Beim Öffnen, Aufwachen oder Schließen eines Buchs ab diesem Akkustand oder beim Laden. „Jetzt synchronisieren“ aktiviert WLAN immer.
sync-opt-wifi-manual-note = Nur mit automatischem WLAN (Einstellungen → WLAN & Übertragung).
sync-opt-kw-check-open = Synchronisieren, Prüfen, Öffnen, Buch
sync-opt-kw-check-wake = Synchronisieren, Prüfen, Aufwachen, Ruhezustand
sync-opt-kw-send-every = Synchronisieren, Senden, Intervall, Lesen, Minuten
sync-opt-kw-wifi = Synchronisieren, drahtlos, Akku
sync-opt-match = Bücher abgleichen nach
sync-opt-match-contents = Dateiinhalt
sync-opt-match-filename = Dateiname
sync-opt-match-note = Verwende dieselbe Einstellung wie auf deinen anderen Geräten.
sync-opt-by-filename = nach Dateiname
sync-opt-kw-match = Synchronisieren, Abgleichen, Dokument, Binärdaten, Dateiname, Calibre

## Dictionaries & Lookup (#19)

# $error is a technical reason; $folder a path.
dicts-warn-folder-settings = Wörterbuchordner-Einstellungen konnten nicht gelesen werden. Nur Versos Ordner wird durchsucht. { $error }
dicts-warn-folder-absent = { $folder } ist nicht verfügbar.
dicts-warn-folder-limit = { $folder } enthält zu viele Dateien. Einige Wörterbücher fehlen möglicherweise.
dicts-warn-sets-not-added = Neue Wörterbücher konnten den Sets nicht hinzugefügt werden. { $error }
dicts-warn-prefs-unreadable = Wörterbucheinstellungen konnten nicht gelesen werden. Daher sind alle Wörterbücher in der gefundenen Reihenfolge aktiv. Wenn du ein Wörterbuch änderst, werden die gespeicherten Einstellungen ersetzt. { $error }
dicts-err-forget-present = Nur fehlende Wörterbücher können vergessen werden. Suche zuerst erneut.
dicts-err-delete-failed = Wörterbuch konnte nicht gelöscht werden. { $error }
dicts-err-delete-missing = Dieses Wörterbuch ist nicht mehr installiert.
dicts-err-delete-not-native = Hier können nur Wörterbücher aus Versos Ordner gelöscht werden.
dicts-err-delete-read-detail = Installierte Wörterbücher konnten nicht gelesen werden.
dicts-err-delete-stopped = Der Wörterbuchdienst wurde beendet. Versuche es erneut.
dicts-err-prefs-reread = Wörterbucheinstellungen konnten wieder gelesen werden. Es wurde nichts geändert. Wiederhole die Änderung.
dicts-err-prefs-too-big = Wörterbucheinstellungen überschreiten 1 MiB. Entferne ungenutzte Sets oder vergiss fehlende Wörterbücher.
dicts-assigned-to = Zugewiesen zu { $name }
dicts-built-in = Integriert
dicts-card-always-bottom = Immer unten
dicts-card-away-from-word = Öffnet sich abseits des Worts
dicts-card-away-sub = Aus: Die kleine Karte öffnet sich abseits des Worts
dicts-card-text-size = Textgröße
dicts-card-text-size-hint = Automatisch folgt der Buchschriftgröße zwischen 9 und 14 pt. Auf der Karte kannst du die Größe auch mit Aa ändern.
dicts-delete = Löschen
dicts-delete-dictionary = Löschen…
dicts-delete-dictionary-message = „{ $name }“ löschen? Seine Dateien werden aus Versos Wörterbuchordner entfernt, und es wird in allen Sets vergessen. Dies kann nicht rückgängig gemacht werden.
dicts-delete-dictionary-title = Wörterbuch löschen
dicts-delete-set-message = „{ $name }“ löschen? Wörterbuchreihenfolge, Ein/Aus-Auswahl und Sprachen werden entfernt. Betroffene Bücher verwenden danach das Set ihrer Sprache oder Standard.
dicts-delete-set-title = Set löschen
dicts-deleting = Wird gelöscht…
dicts-detail-from-pack = Aus „Wörterbücher herunterladen“: { $name }.
dicts-detail-read-error = Lesefehler:
dicts-detail-source = Quelle:
dicts-detail-source-path = Quellpfad:
dicts-details = Details
dicts-details-title = Wörterbuchdetails
dicts-disable = Deaktivieren
dicts-edit-language-codes = Sprachcodes bearbeiten
dicts-editor-languages-placeholder = Sprachcodes
dicts-editor-set-placeholder = Set-Name
dicts-enable = Aktivieren
dicts-enter-set-name = Set-Namen eingeben
dicts-folders = Ordner
dicts-forget = Wörterbuch vergessen
dicts-forget-sub = Einstellungen aus allen Sets entfernen
dicts-get-dictionaries = Wörterbücher laden
dicts-hint-languages = Sprachcodes durch Kommas getrennt: en, ru, fr. Leer lassen, um sie zu entfernen. Eine Sprache wird ihrem bisherigen Set entzogen.
dicts-hint-new = In neuen Sets sind zunächst alle Wörterbücher aus. Aktiviere sie in der gewünschten Reihenfolge.
dicts-hint-rename = Wähle einen Namen für dieses Wörterbuch-Set.
dicts-invalid-language-tag = Ungültiges Sprachkennzeichen
dicts-languages = Sprachen
dicts-loc-needs-preparation = Vorbereitung erforderlich · { $location }
dicts-loc-read-error = Lesefehler · { $location }
dicts-lookup-card = Nachschlagekarte
dicts-missing = Fehlt
dicts-missing-details = Dieses Wörterbuch ist nicht mehr auf dem Datenträger. Reihenfolge und Ein/Aus-Auswahl bleiben in jedem Set erhalten, bis du es vergisst.
dicts-missing-title = Fehlendes Wörterbuch
dicts-move-error = Wörterbuch konnte nicht verschoben werden. Tippe auf „Erneut durchsuchen“ und versuche es erneut.
dicts-new-set = Neues Set
dicts-no-read-error = Kein Lesefehler.
dicts-not-installed = Nicht installiert
dicts-note-card = Die Karte öffnet sich in der zuletzt verwendeten Größe. Die Schaltfläche neben × wechselt sie. Im Querformat bedeutet unten die rechte Seite.
dicts-note-checking = Wörterbücher werden geprüft…
dicts-note-dictionary-other = Dieses Wörterbuch liegt in einem anderen Ordner und kann hier nur deaktiviert werden.
dicts-note-dictionary-pack = Dieses Wörterbuch stammt aus „Wörterbücher herunterladen“. Entferne es dort.
dicts-remove-in-get-dictionaries = Unter „Wörterbücher herunterladen“ entfernen
dicts-note-empty-set = Keine Wörterbücher gefunden. Füge einen Ordner hinzu oder kopiere StarDict-Dateien in Versos Wörterbuchordner.
dicts-note-set = Beim Nachschlagen werden die nummerierten Wörterbücher der Reihe nach durchsucht. Tippe auf einen Kreis, um eines ein- oder auszuschalten.
dicts-note-sets = Änderungen werden sofort gespeichert. Tippe auf eine Zeile, um sie zu verwalten.
dicts-note-warnings = Einige Ordner oder Einstellungen haben Probleme. Tippe hier für Details.
dicts-note-wordforms = Ermittelt Grundformen, wenn ein Wörterbuch keinen Eintrag für ein Wort hat. Tippe auf eine Zeile für Details.
dicts-problems-title = Wörterbuchprobleme
dicts-rename = Umbenennen
dicts-rescan = Erneut suchen
dicts-retry-reading = Erneut lesen
dicts-save-prefs-error = Wörterbucheinstellungen konnten nicht gespeichert werden: { $error }
dicts-save-setting-error = Einstellung konnte nicht gespeichert werden
dicts-section-options = Optionen
dicts-set-default = Standard
dicts-set-fallback-sub = Ersatz für Bücher ohne zugewiesenes Set
dicts-set-languages-sub = Sprachen: { $languages }
dicts-set-no-languages = Keine Sprachen zugewiesen
dicts-title = Wörterbücher
dicts-title-dictionary = Wörterbuch
dicts-title-new-set = Neues Set
dicts-title-rename-set = Set umbenennen
dicts-title-set = Wörterbuch-Set
dicts-title-set-languages = Set-Sprachen
dicts-unassigned = Nicht zugewiesen
dicts-unavailable = Dieses Wörterbuch ist nicht mehr verfügbar
dicts-unreadable-tap = Nicht lesbar · Für Details tippen
dicts-wordforms = Wortformen
dicts-wordforms-builtin-detail = In Verso integriert.
dicts-wordforms-details-title = { $language }-Wortformen
dicts-wordforms-error-detail = Nicht lesbar, daher keine Grundformen für { $language }. Erneutes Durchsuchen versucht es erneut.
dicts-wordforms-files = Dateien im Hunspell-Ordner: { $files }
dicts-wordforms-footer = Wenn ein Wörterbuch für ein ausgewähltes Wort auf { $language } keinen Eintrag hat, sucht Verso nach dessen Grundformen.
dicts-wordforms-hunspell-detail = Quelle: Hunspell-Wörterbuch { $dictionary } ({ $encoding }).
dicts-wordforms-need-attention =
    { $count ->
        [one] { $count } benötigt Aufmerksamkeit
       *[other] { $count } benötigen Aufmerksamkeit
    }
dicts-wordforms-none = Keine installiert
dicts-wordforms-not-installed-detail = Nicht installiert. Wenn eine Version sie anbietet, findest du { $language }-Wortformen unter Einstellungen → Updates & Downloads → Downloads.
dicts-wordforms-not-used = Nicht verwendet ({ $why }): { $files }
dicts-wordforms-offer-sub = Nicht installiert · Download: { $size }
dicts-wordforms-pack-detail = Quelle: { $source }
dicts-wordforms-row-title = { $language }-Wortformen
dicts-wordforms-russian-available = Russisch verfügbar
dicts-wordforms-unsupported-detail = Das Hunspell-Wörterbuch { $dictionary } nutzt die nicht unterstützte Kodierung { $encoding }. Für { $language } gibt es deshalb keine Grundformen. Installiere eine UTF-8-Version und tippe auf „Erneut durchsuchen“.
dicts-wordforms-unsupported-sub = Nicht unterstützte Kodierung { $encoding } · UTF-8-Version verwenden
dicts-wordforms-unused-first = nur das erste nach Namen wird verwendet
dicts-wordforms-unused-own = { $language } verwendet eigene Wortformen
lookup-action-extend = Erweitern
lookup-action-highlight = Markieren
lookup-action-note = Notiz
lookup-action-search = Suchen
lookup-bar-dict = Wörterb.
lookup-bar-extend = Erweitern
lookup-bar-highlight = Markieren
lookup-bar-note = Notiz
lookup-bar-search = Suchen
lookup-bar-translate = Übersetzen
lookup-bar-wiki = Wiki
lookup-base-forms-of =
    { $count ->
        [one] Grundform von „{ $query }“
       *[other] Grundformen von „{ $query }“
    }
lookup-char-count =
    { $count ->
        [one] { $count } Zeichen
       *[other] { $count } Zeichen
    }
lookup-choice-chosen = Ausgewählt
lookup-choice-this-book = Dieses Buch
lookup-choose-language = Sprache auswählen
lookup-connecting-wifi = WLAN-Verbindung wird hergestellt…
lookup-dict-current = Aktuell
lookup-download = Herunterladen
lookup-download-size = Herunterladen ({ $size })
lookup-empty-query = Wort nachschlagen
lookup-entry-count =
    { $count ->
        [one] { $count } Eintrag
       *[other] { $count } Einträge
    }
lookup-forms-hint = Russische Wortformen finden Grundformen wie читать für читала.
lookup-found-count = { $count } gefunden
lookup-layout-error = Dieser Text konnte nicht formatiert werden: { $error }
lookup-looking-up = Wird nachgeschlagen…
lookup-entry-no-text = Dieser Eintrag enthält keine unterstützte Textdefinition.
lookup-entries-omitted = [Weitere Einträge ausgelassen]
lookup-manage = Wörterbücher verwalten
lookup-match-base-form = { $headwords } (Grundform)
lookup-match-current = Aktuell
lookup-match-parts = { $headwords } (Bestandteile)
lookup-msg-disabled = Alle Wörterbücher sind deaktiviert. Öffne Wörterbücher, um eines zu aktivieren.
lookup-msg-incomplete = Suche unvollständig: Einige Wörterbücher konnten nicht gelesen werden. Details unter „Wörterbücher verwalten“.
lookup-msg-missing = Keine Wörterbücher gefunden. Füge ein StarDict-Wörterbuch in Versos Ordner dictionaries/ ein und tippe unter Wörterbücher auf „Erneut durchsuchen“.
lookup-msg-no-result = Keine Definition gefunden. Bearbeite das Wort oben oder wechsle das Wörterbuch-Set.
lookup-msg-no-result-long = Keine Definition gefunden. Versuche ein anderes Wörterbuch-Set.
lookup-msg-read-error = Dieser Eintrag konnte nicht gelesen werden. Öffne „Wörterbücher verwalten“ oder wähle ein anderes Ergebnis.
lookup-parts-of = Bestandteile von „{ $query }“
lookup-picker-back = Zurück
lookup-picker-choose-set = Set für dieses Buch auswählen
lookup-picker-no-languages = Keine zugewiesenen Sprachen
lookup-picker-set-change = Set: { $set } · Ändern
lookup-preparing = Wird vorbereitet…
lookup-provider-deepl-api-key = Mit deinem API-Schlüssel
lookup-provider-deepl-no-from = DeepL übersetzt nicht aus { $language }; Google übernimmt
lookup-provider-deepl-no-into = DeepL übersetzt nicht nach { $language }; Google übernimmt
lookup-provider-google = Google Übersetzer
lookup-provider-google-sub = Keine Einrichtung nötig
lookup-retry = Erneut versuchen
lookup-save-prefs-error = Wörterbucheinstellungen konnten nicht gespeichert werden
lookup-searching = Suche läuft…
lookup-size-automatic = Automatisch
lookup-submit = Nachschlagen
lookup-tab-dictionary = Wörterbuch
lookup-tab-translate = Übersetzen
lookup-tab-wikipedia = Wikipedia
lookup-title-dictionary = Wort nachschlagen
lookup-title-translate = Text übersetzen
lookup-title-wikipedia = Wikipedia durchsuchen
lookup-translate-already-in = Dies ist bereits { $language }
lookup-translate-already-in-body = Der Text ist bereits in der Zielsprache. Wähle eine andere.
lookup-translate-auto = Automatisch
lookup-translate-auto-detected = Automatisch ({ $language })
lookup-translate-detect-auto = Automatisch erkennen
lookup-translate-fallback-from = { $service } · DeepL übersetzt nicht aus { $language }
lookup-translate-fallback-into = { $service } · DeepL übersetzt nicht nach { $language }
lookup-translate-fallback-no-key = { $service } · Kein DeepL-Schlüssel gespeichert
lookup-translate-into-which = In welche Sprache übersetzen?
lookup-translate-unasked = Bearbeite die Wörter oben, um sie zu übersetzen.
lookup-translate-waiting = Wird übersetzt…
lookup-wiki-empty-article = Dieser Artikel enthält keinen anzeigbaren Text.
lookup-wiki-no-article-edit = Bearbeite die Wörter oben oder wähle eine andere Sprache.
lookup-wiki-no-exact = Kein genauer Treffer · { $count }
lookup-wiki-opening = „{ $title }“ wird geöffnet…
lookup-wiki-other-matches = Weitere Treffer
lookup-wiki-redirected = Weitergeleitet von „{ $from }“
lookup-wiki-result-count =
    { $count ->
        [one] { $count } Ergebnis
       *[other] { $count } Ergebnisse
    }
lookup-wiki-searching = Wikipedia auf { $language } wird durchsucht…
lookup-wiki-unasked = Bearbeite die Wörter oben, um sie nachzuschlagen.
lookup-word-placeholder = Wort
online-err-busy = Zu viele Anfragen aus diesem Netzwerk. Versuche es in einer Minute erneut.
online-err-choose-another-language = Wähle eine andere Sprache.
online-err-connecting = Versuche es gleich noch einmal.
online-err-no-article = Der Artikel wurde möglicherweise verschoben oder gelöscht.
online-err-no-connection = Prüfe, ob ein gespeichertes Netzwerk in Reichweite ist, und versuche es erneut.
online-err-query-too-long = Schlage jeweils nur wenige Wörter nach.
online-err-quota = Du hast dein monatliches Zeichenlimit erreicht. Wechsle in den Einstellungen zu Google oder versuche es später erneut.
online-err-refused = Antwort: „{ $code }“. Versuche es später erneut.
online-err-status = Antwort mit Fehler { $code }. Versuche es später erneut.
online-err-text-too-long = Wähle höchstens 4.000 Zeichen auf einmal aus.
online-err-timeout = Die Verbindung ist möglicherweise langsam.
online-err-title-busy = { $service } ist ausgelastet
online-err-title-connecting = WLAN-Verbindung wird noch hergestellt
online-err-title-language = { $service } unterstützt diese Sprache nicht
online-err-title-no-article = Kein Artikel gefunden
online-err-title-no-connection = WLAN-Verbindung fehlgeschlagen
online-err-title-problem = Problem bei { $service }
online-err-title-query-too-long = Suchanfrage zu lang
online-err-title-quota = Kontingent von { $service } überschritten
online-err-title-same-language = Quell- und Zielsprache sind identisch
online-err-title-text-too-long = Text zum Übersetzen zu lang
online-err-title-timeout = { $service } antwortet zu langsam
online-err-title-tls = Sichere Verbindung fehlgeschlagen
online-err-title-unauthorized = { $service } hat den API-Schlüssel abgelehnt
online-err-title-unreachable = { $service } nicht erreichbar
online-err-title-wifi-off = WLAN ist ausgeschaltet
online-err-tls = Prüfe Datum und Uhrzeit auf { $device } und versuche es erneut.
online-err-too-large = Die Antwort ist zu groß, um angezeigt zu werden.
online-err-unauthorized = Prüfe deinen DeepL-API-Schlüssel unter Einstellungen → Wörterbücher & Übersetzung → Übersetzen oder füge ihn in der WLAN-Übertragung ein.
online-err-unreachable = Dieses Netzwerk hat möglicherweise keinen Internetzugang.
online-err-unreadable = Die Antwort konnte nicht gelesen werden.
online-err-wifi-off = Aktiviere WLAN über die obere Schnellleiste oder in den Einstellungen von { $device } und versuche es erneut.

## Setup, Wi-Fi Transfer, Downloads & Get Dictionaries (#20)

setup-page-welcome = Willkommen
setup-page-library = Bibliothek
setup-page-turning = Umblättern
setup-page-layout = Deine Seite
setup-page-koreader = Aus KOReader
setup-page-ready = Fertig
setup-skip = Überspringen
setup-back = Zurück
setup-next = Weiter
setup-finish = Lesen beginnen
setup-skip-setup = Einrichtung überspringen
setup-start = Starten
setup-add-folder = Weiteren Ordner hinzufügen…
setup-welcome-subtitle = Ein paar Einstellungen vor dem Start. Du kannst sie später jederzeit in den Einstellungen ändern.
setup-library-intro = Verso zeigt EPUB-, PDF-, FB2-, Comic-, Markdown- und Textbücher aus den hier aktivierten Ordnern und ihren Unterordnern an.
setup-library-store-books = DRM-freie Bücher aus dem Shop von { $device } werden automatisch aufgenommen.
setup-turning-hint-portrait = Tippe oben auf die Seite, um es auszuprobieren. Wischen nach links oder rechts blättert ebenfalls um.
setup-turning-hint-landscape = Tippe links auf die Seite, um es auszuprobieren. Wischen nach links oder rechts blättert ebenfalls um.
setup-zone-back = Zurück: zur vorherigen Seite.
setup-zone-next = Weiter: zur nächsten Seite.
setup-zone-menu = Menü: Inhaltsverzeichnis, Notizen, Schriftgröße und mehr.
setup-zone-bookmark = Lesezeichen: markiert die Seite oder entfernt die Markierung.
setup-corner-note = Tippe erneut darauf, um das Lesezeichen zu entfernen.
setup-gesture-menu = Tippe in die Seitenmitte, um das Menü zu öffnen.
setup-gesture-drawer = Wische von oben nach unten, um Beleuchtung, WLAN und Einstellungen zu öffnen.
setup-gesture-lookup = Halte ein Wort gedrückt, um es im Wörterbuch nachzuschlagen.
setup-gesture-bookmark = Tippe oben rechts, um ein Lesezeichen zu setzen.
setup-updates-every = Alle { $hours } Stunden, aber nur bei bereits aktiviertem WLAN.
setup-ready-rerun = Einrichtung erneut starten: Einstellungen → Hilfe.
setup-koreader-intro = Übernimm aus KOReader Fortschritt, Markierungen, Notizen und Lesezeichen aller Bücher.
setup-waiting-library = Bibliothek wird noch eingelesen …
setup-page-count = { $current } von { $total }
transfer-stop-title = WLAN-Übertragung beenden?
transfer-stop-message = Eine Datei wird noch empfangen. Wenn du jetzt stoppst, wird die Übertragung abgebrochen.
transfer-keep-waiting = Weiter warten
transfer-stop-button = Stoppen
transfer-restart-title = Verso neu starten, um Änderungen zu übernehmen
transfer-restart-button = Neustarten
transfer-exit-button = Beenden
transfer-restart-message = Du hast Verso-Daten über WLAN geändert. Verso liest sie beim Start ein. Bis dahin könnte es deine Änderungen überschreiben. Starte Verso neu, um sie zu übernehmen.
transfer-exit-message = Du hast Verso-Daten über WLAN geändert. Beende Verso und öffne es erneut, um die Änderungen zu übernehmen. Bis dahin könnte Verso sie überschreiben. „Beenden“ speichert nicht.
transfer-later-toast = Bis zum Neustart kann Verso deine Änderungen überschreiben.
transfer-restarting = Neustart …
transfer-stopping = Wird gestoppt…
transfer-start-again = Erneut starten
transfer-saved-networks = Verso verwendet die in den Einstellungen von { $device } gespeicherten Netzwerke.
transfer-starting-title = WLAN wird aktiviert …
transfer-waiting-title = Warten auf WLAN-Verbindung …
transfer-no-network-title = Keine WLAN-Verbindung hergestellt
transfer-no-network-note = Prüfe das Netzwerk in den Einstellungen von { $device } und versuche es erneut.
transfer-stopped-title = WLAN-Übertragung beendet
transfer-stopped-idle-note = Um den Akku zu schonen, endet die Übertragung nach 10 Minuten ohne Aktivität.
transfer-stopped-slept-note = Die Übertragung endet, wenn { $device } in den Ruhemodus wechselt.
transfer-failed-wifi-title = WLAN konnte nicht aktiviert werden
transfer-failed-wifi-note = Versuche es erneut oder aktiviere WLAN in den Einstellungen von { $device }.
transfer-failed-port-title = Port 80 wird bereits verwendet
transfer-failed-port-note = Ein anderes Programm auf { $device } verwendet diesen Port.
transfer-failed-server-title = WLAN-Übertragung konnte nicht gestartet werden
transfer-failed-server-note = Versuche es erneut. Einzelheiten stehen in verso.log.
transfer-open-prompt = Öffne auf deinem Smartphone oder Computer
transfer-or-ip = oder { $ip }
transfer-code-label = Code
transfer-code-note = Nur im selben WLAN. Der QR-Code enthält den Zugangscode.
transfer-locked-label = Anmeldung gesperrt
transfer-locked-note = Zu viele falsche Codes. Tippe auf „Fertig“ und öffne die WLAN-Übertragung erneut, um einen neuen Code zu erhalten.
transfer-no-code-label = Kein Code erforderlich
transfer-no-code-note = Alle in diesem WLAN können darauf zugreifen. Aktiviere den Code wieder unter Einstellungen → WLAN & Übertragung.
transfer-received-label = Empfangen
transfer-received-empty = Gesendete Bücher und Wörterbücher erscheinen hier.
transfer-activity-receiving = wird empfangen …
transfer-activity-deleted = Gelöscht: { $name }
transfer-activity-dictionary = Wörterbuch: { $name }
transfer-setting-catalogs-saved = Über die Webseite gespeicherte Kataloge
transfer-setting-sync-saved = Synchronisierungsanmeldung gespeichert
transfer-setting-translate = Übersetzung: { $provider }
calibre-title = Calibre
calibre-disconnect = Verbindung trennen
calibre-slept-title = Getrennt
calibre-slept-note = Die Verbindung endet, wenn { $device } in den Ruhemodus wechselt.
calibre-searching-title = Calibre wird gesucht …
calibre-start-note = Klicke in Calibre auf „Verbinden/Teilen“ und dann auf „Drahtlose Geräteverbindung starten“.
calibre-connecting-title = Verbindung zu { $host } wird hergestellt …
calibre-connected-title = Mit „{ $library }“ verbunden
calibre-connected-note = Auf { $host }. Von Calibre gesendete Bücher erscheinen in deiner Bibliothek.
calibre-not-found-title = Calibre nicht gefunden
calibre-not-found-note = Klicke in Calibre auf „Verbinden/Teilen“ und dann auf „Drahtlose Geräteverbindung starten“. Dein Computer muss im selben WLAN sein. Falls Calibre weiterhin nicht gefunden wird, gib seine Adresse unter Einstellungen → Bibliothek → Calibre ein.
calibre-failed-address-title = Ungültige Calibre-Adresse
calibre-failed-address-note = Prüfe die Adresse unter Einstellungen → Bibliothek → Calibre. Sie sieht beispielsweise so aus: 192.168.1.20:9090.
calibre-failed-connect-title = Verbindung zu { $host } fehlgeschlagen
calibre-failed-connect-note = Prüfe, ob die drahtlose Geräteverbindung in Calibre noch aktiviert ist, und versuche es erneut.
calibre-failed-connect-typed-note = Prüfe die Calibre-Adresse unter Einstellungen → Bibliothek → Calibre und ob die drahtlose Geräteverbindung aktiviert ist.
calibre-failed-library-title = Bücher können nicht empfangen werden
calibre-failed-lost-title = Verbindung verloren
calibre-failed-lost-note = Calibre oder das WLAN antwortet nicht mehr.
calibre-ended-title = Verbindung zu Calibre getrennt
calibre-ended-note = Calibre hat die Verbindung beendet.
calibre-wrong-password-title = Falsches Passwort
calibre-wrong-password-note = Calibre verlangt ein Passwort. Prüfe es unter Einstellungen → Bibliothek → Calibre.
calibre-busy-title = Calibre ist beschäftigt
calibre-busy-note = Calibre ist mit { $device } verbunden. Trenne dort die Verbindung und versuche es erneut.
calibre-busy-another = einem anderen Gerät
calibre-received-label = Empfangen
calibre-received-empty = Von Calibre gesendete Bücher erscheinen hier.
calibre-receiving = „{ $title }“ wird empfangen
calibre-receiving-count = { $this } von { $total }
calibre-received =
    { $count ->
        [one] { $count } Buch empfangen
       *[other] { $count } Bücher empfangen
    }
calibre-deleted =
    { $count ->
        [one] { $count } Buch gelöscht
       *[other] { $count } Bücher gelöscht
    }
calibre-not-received = nicht empfangen
calibre-connect = Mit Calibre verbinden
calibre-connect-note = Klicke zuerst in Calibre auf „Verbinden/Teilen“ und dann auf „Drahtlose Geräteverbindung starten“.
calibre-kw-connect = calibre, drahtlos, An Gerät senden
calibre-address = Calibre-Adresse
calibre-address-automatic = Automatisch
calibre-address-note = „Automatisch“ sucht Calibre in deinem WLAN. Falls das nicht klappt, gib die Adresse ein, die Calibre anzeigt, zum Beispiel 192.168.1.20:9090.
calibre-kw-address = IP, Host, Port, Server
calibre-address-invalid = Gib eine Adresse wie 192.168.1.20:9090 ein.
calibre-address-is-catalog = Katalogadressen gehören unter Bibliothek → Kataloge.
calibre-password = Passwort
calibre-password-none = Keine
calibre-kw-password = Passwort
calibre-folder-default = Im ersten Bibliotheksordner
calibre-folder-default-sub = Im Ordner { $folder }
calibre-err-no-library-folder = Füge zuerst einen Bibliotheksordner hinzu.
calibre-err-records-read = Die von Calibre gesendete Bücherliste konnte nicht gelesen werden.
calibre-err-records-save = Die von Calibre gesendete Bücherliste konnte nicht gespeichert werden: { $error }
calibre-err-file-name = Dateiname konnte nicht festgelegt werden: { $error }
calibre-err-make-folder = Ordner { $folder } konnte nicht erstellt werden.
calibre-err-folder = Bücher können nicht nach { $folder } gesendet werden: { $error }.
calibre-err-restart-first = Starte Verso auf { $device } zuerst neu.
calibre-err-name-taken = Ein anderes Buch von Calibre liegt auf { $device } bereits unter diesem Namen vor.
calibre-err-format = Verso kann dieses Buchformat nicht lesen.
calibre-err-write = Buch konnte nicht geschrieben werden: { $error }
calibre-err-save-book = Buch konnte nicht gespeichert werden: { $error }
calibre-err-delete = { $name } konnte nicht gelöscht werden: { $error }
downloads-install = Installieren
downloads-remove = Entfernen
downloads-row-installed = Installiert · { $size }
downloads-row-available = Download: { $size }
downloads-row-from-file = Aus einer Datei auf { $device } · { $size }
downloads-row-update-first = Download: { $size } · Zuerst Verso aktualisieren
downloads-checking = Downloads werden geprüft …
downloads-note = Das Installieren oder Entfernen von Schriftarten oder Wortformen startet Verso neu. Deine Bücher, Einstellungen und Lesepositionen bleiben unverändert.
downloads-empty-title = Noch keine Downloads
downloads-empty-note = Optionale Schriftarten und Wortformen erscheinen hier, sobald sie in einer Version angeboten werden.
downloads-update-first = Zuerst Verso aktualisieren
downloads-update-first-note = Downloads stammen aus der neuesten Version, Verso { $version }. Aktualisiere unter Einstellungen → Updates & Downloads.
module-remove-title = { $name } entfernen?
module-remove-message = Verso startet zur Startseite neu, um es zu entfernen. Seine Dateien ({ $size }) werden beim nächsten Update oder Download gelöscht.
module-install-message = { $about }Download: { $download }, nach Installation: { $unpacked }. Verso startet zur Startseite neu.
module-install-from-file-message = { $about }Aus der Datei ({ $size }) auf { $device }, ohne Download. Danach { $unpacked }. Verso startet dazu zur Startseite neu.
module-fonts-reopen-note = Verso muss die Bücher neu umbrechen. Beim ersten Öffnen kann das länger dauern.
module-blocked-remove = Starte Verso normal, um Downloads zu entfernen.
module-blocked-install = Starte Verso normal, um Downloads zu installieren.
get-dicts-heading-books = In den Sprachen deiner Bücher
get-dicts-heading-others = Weitere Sprachen
get-dicts-state-installed = Installiert
get-dicts-state-update = Aktualisieren
get-dicts-state-waiting = Warten
get-dicts-state-preparing = Wird vorbereitet…
get-dicts-state-downloading = Wird heruntergeladen: { $percent } %
get-dicts-state-unpacking = Wird entpackt…
get-dicts-state-installing = Wird installiert…
get-dicts-state-removing = Wird entfernt…
get-dicts-thesaurus = Thesaurus für { $language }
get-dicts-licence = Lizenz: { $licence }.
get-dicts-source = Quelle: { $url }
get-dicts-search-placeholder = Sprache oder Wörterbuch
get-dicts-needs-newer = Verso aktualisieren
get-dicts-failed = Fehlgeschlagen
get-dicts-note-fetching = Wörterbuchliste wird geladen …
get-dicts-note-stale = Liste vom { $date } wird angezeigt. { $error }
get-dicts-note-checking = Neue Wörterbücher werden gesucht …
get-dicts-note-ready = Wörterbücher werden im Hintergrund installiert und sind sofort verfügbar. Tippe auf eines, um Details zu sehen.
get-dicts-toast-removed = { $name } entfernt
get-dicts-toast-ready = { $name } ist bereit
get-dicts-empty-search = Keine passenden Wörterbücher
get-dicts-empty = Keine Wörterbücher vorhanden
pack-sheet-installed = Installiert: { $unpacked }.
pack-sheet-removing = Entfernt: { $unpacked }.
pack-sheet-large = Großer Download: { $download }, installiert { $unpacked }. Schließe zuerst das Ladegerät an.
pack-sheet-update = Update: Download { $download }, installiert { $unpacked }.
pack-sheet-available = Download { $download }, installiert { $unpacked }.
pack-sheet-needs-newer = Benötigt Verso { $version } oder neuer. Aktualisiere Verso unter Einstellungen → Updates & Downloads.
get-dicts-action-update = Aktualisieren
get-dicts-action-stop = Stoppen

## Weekdays & Reading Stats (#25)

weekday-short-1 = Mo
weekday-short-2 = Di
weekday-short-3 = Mi
weekday-short-4 = Do
weekday-short-5 = Fr
weekday-short-6 = Sa
weekday-short-7 = So
weekday-initial-1 = M
weekday-initial-2 = D
weekday-initial-3 = M
weekday-initial-4 = D
weekday-initial-5 = F
weekday-initial-6 = S
weekday-initial-7 = S
stats-books-count =
    { $count ->
        [one] { $count } Buch
       *[other] { $count } Bücher
    }
stats-books-empty-all = Noch keine Bücher gelesen.
stats-books-empty-finished = Noch keine Bücher beendet.
stats-books-finished-count =
    { $count ->
        [one] { $count } beendet
       *[other] { $count } beendet
    }
stats-calendar-landscape-note = { $duration } · { $days } T.
stats-calendar-tap-hint = Tippe auf einen Tag, um die Lesesitzungen anzuzeigen
stats-cell-hours-min = { $hours }h{ $minutes }
stats-chart-daily = Täglich gelesen
stats-chart-days-read =
    { $days ->
        [one] { $days } Lesetag
       *[other] { $days } Lesetage
    }
stats-chart-days-read-goal =
    { $days ->
        [one] { $days } Lesetag · Ziel: { $goal }
       *[other] { $days } Lesetage · Ziel: { $goal }
    }
stats-chart-monthly = Monatlich gelesen
stats-chart-weekly = Wöchentlich gelesen
stats-chart-yearly = Jährlich gelesen
stats-chart-pages-goal =
    { $days ->
        [one] { $days } Lesetag · Seitenziel: { $goal }
       *[other] { $days } Lesetage · Seitenziel: { $goal }
    }
stats-compact-min = { $minutes } min
stats-compact-pages = { $pages } S.
stats-daily-goal-heading = Tägliches Leseziel
stats-daily-goal-label = Tagesziel
stats-day-empty = Für diesen Tag wurde keine Lesezeit erfasst.
stats-day-summary = { $duration }·{ $pages }·{ $sessions }
stats-day-title = { $weekday }, { $date }
stats-days =
    { $count ->
        [one] { $count } Tag
       *[other] { $count } Tage
    }
stats-days-compact = { $days } T.
stats-empty-note = Öffne ein Buch und lies ein paar Seiten. Deine Lesezeit, deine Lesetage in Folge und dein Verlauf erscheinen dann hier.
stats-empty-title = Noch keine Lesestatistik
stats-filter-all = Alle
stats-filter-finished = Beendet
stats-finished-date = Beendet: { $date }
stats-finished-on = Beendet am { $date }
stats-first-read = Zuerst gelesen: { $date }
stats-goal-kind-pages = Seiten
stats-goal-kind-time = Zeit
stats-goal-left = Noch { $duration }
stats-goal-met = Ziel erreicht
stats-goal-pages-label =
    { $count ->
        [one] { $formatted } Seite
       *[other] { $formatted } Seiten
    }
stats-goal-pages-left =
    { $count ->
        [one] noch { $formatted } Seite
       *[other] noch { $formatted } Seiten
    }
stats-goal-pages-pill =
    { $count ->
        [one] Ziel: { $goal } Seite
       *[other] Ziel: { $goal } Seiten
    }
stats-goal-pages-today-progress =
    { $count ->
        [one] Heute: { $done } / { $goal } Seite
       *[other] Heute: { $done } / { $goal } Seiten
    }
stats-goal-pill = Ziel: { $goal }
stats-goal-today-progress = Heute: { $done } / { $goal }
stats-group-by-book = Nach Buch gruppieren
stats-kpi-avg-day = Ø pro Lesetag
stats-kpi-books-finished = Bücher beendet
stats-kpi-days-read = Lesetage
stats-kpi-pages-read = Gelesene Seiten
stats-kpi-reading-pace = Lesetempo
stats-kpi-time-read = Lesezeit
stats-legend-less = Weniger
stats-legend-more = Mehr
stats-longest-label = Längste
stats-month-finished =
    { $count ->
       *[other] { $count } beendet
    }
stats-no-sessions = Keine Sitzungen
stats-no-time-logged = Keine Lesezeit erfasst
stats-pace-wpm = { $wpm } Wörter/Min.
stats-pages =
    { $count ->
        [one] { $formatted } Seite
       *[other] { $formatted } Seiten
    }
stats-period-month = { $month } { $year }
stats-period-range = { $y1 } – { $y2 }
stats-period-week = { $d1 } { $m1 } – { $d2 } { $m2 } { $year }
stats-reading-sessions = Lesesitzungen ({ $count })
stats-removed-from-library = Aus Bibliothek entfernt
stats-removed-tag = Entfernt
stats-reset = Zurücksetzen
stats-reset-book = Zurücksetzen
stats-reset-book-title = Lesestatistik zurücksetzen?
stats-reset-book-message = Lesezeit, Seiten und Sitzungen für { $title } werden gelöscht. Das Abschlussdatum bleibt erhalten. Das kann nicht rückgängig gemacht werden.
stats-reset-done = Lesestatistik zurückgesetzt
stats-reset-error = Lesestatistik konnte nicht zurückgesetzt werden
stats-save-goal-error = Ziel konnte nicht gespeichert werden
stats-save-setting-error = Einstellung konnte nicht gespeichert werden
stats-sessions-count =
    { $count ->
        [one] { $count } Sitzung
       *[other] { $count } Sitzungen
    }
stats-set-goal = Ziel festlegen
stats-short-hours = { $hours }h
stats-short-hours-min = { $hours }h { $minutes }m
stats-short-kpages = { $thousands }k
stats-span-all-time = Gesamt
stats-span-month = Monat
stats-span-week = Woche
stats-span-year = Jahr
stats-status-finished = Beendet
stats-status-rereading = Wird erneut gelesen
stats-streak-label = Lesetage in Folge
stats-tab-books = Bücher
stats-tab-calendar = Kalender
stats-tab-overview = Übersicht
stats-thousands-sep = .
stats-title = Lesestatistik
stats-under-min-short = <1 min
stats-untimed-finished = Als beendet markiert. In Verso wurde keine Lesezeit erfasst (importiert oder früher beendet).
stats-untimed-finished-on = Am { $date } als beendet markiert. In Verso wurde keine Lesezeit erfasst (importiert oder früher beendet).
stats-untitled = Ohne Titel
stats-zero-mins = 0 min

web-book-added = „{ $title }“ hinzugefügt.
web-book-added-as = „{ $title }“ hinzugefügt (gespeichert als { $filename }).
web-book-dnf = abgebrochen
web-book-dnf-progress = abgebrochen · { $percent } %
web-book-done = beendet
web-book-done-rereading = beendet · wird erneut gelesen: { $percent } %
web-book-download-title = { $name } herunterladen
web-book-finished-title = Beendet am { $date }
web-book-invalid-header = { $name }: Keine gültige { $format }-Datei. Verwende für andere Dateien die Registerkarte „Dateien“.
web-book-new = neu
web-book-unsupported = { $name }: Hier können nur Bücher in EPUB, PDF, FB2, Comics (CBZ, CBT), Markdown und Text (TXT) hinzugefügt werden. Nutze für andere Dateien die Registerkarte „Dateien“.
web-book-word = Buch
web-books-drop = Bücher hier ablegen oder
web-books-empty = Noch keine Bücher in der Bibliothek.
web-books-formats = Unterstützt .epub, .pdf, .fb2, .fbz, .fb2.zip, .cbz, .cbt, .md, .markdown und .txt
web-books-group-loose = Bücher ohne Ordner
web-books-group-root-loose = { $root } (ohne Ordner)
web-books-group-store-books = Bücher aus dem Shop
web-books-readonly = Bücher sind bis zum Neustart von Verso schreibgeschützt, weil du Versos Daten unter „Dateien“ geändert hast. Tippe auf { $device } auf „Fertig“, dann auf „Neustart“.
web-books-search-empty = Keine Bücher zu „{ $query }“ gefunden.
web-cancel = Abbrechen
web-catalog-add = Katalog hinzufügen
web-catalog-address = Adresse
web-catalog-confirm-delete = Der Katalog wird aus Verso entfernt. Bereits heruntergeladene Bücher bleiben in der Bibliothek.
web-catalog-delete-failed = Katalog konnte nicht entfernt werden.
web-catalog-edit = { $name } bearbeiten
web-catalog-empty = Noch keine Kataloge. Füge einen hinzu, um Bücher daraus auf { $device } herunterzuladen.
web-catalog-http-hint = Dieser Katalog verwendet keine Verschlüsselung. Deine Zugangsdaten können im Netzwerk mitgelesen werden.
web-catalog-name = Name
web-catalog-password = Passwort
web-catalog-password-hint = Das Passwort wird nie wieder angezeigt: Lasse es leer, um das gespeicherte zu behalten. Diese Seite ist nicht verschlüsselt, sodass andere im Netzwerk die Anmeldung lesen könnten: Gib sie nur in einem Netzwerk ein, dem du vertraust.
web-catalog-password-placeholder = Gespeichert (leer lassen, um es zu behalten)
web-catalog-preset = Voreinstellung
web-catalog-readonly = Kataloge sind bis zum Neustart von Verso schreibgeschützt, weil du Versos Daten unter „Dateien“ geändert hast. Tippe auf { $device } auf „Fertig“, dann auf „Neustart“.
web-catalog-remove = Entfernen
web-catalog-save = Katalog hinzufügen
web-catalog-save-edited = Katalog gespeichert.
web-catalog-save-failed = Katalog konnte nicht gespeichert werden.
web-catalog-saved = „{ $name }“ hinzugefügt.
web-catalog-username = Benutzername
web-choose-dest-first = Wähle zuerst einen Zielordner.
web-choose-files = Dateien auswählen
web-close = Schließen
web-confirm-delete-all-title = Alles aus „{ $name }“ löschen?
web-confirm-delete-book = Die Buchdatei und dein Lesefortschritt werden von { $device } entfernt.
web-confirm-delete-dict = Das Wörterbuch und sein Index-Cache werden entfernt.
web-confirm-delete-file = Die Datei wird von { $device } entfernt.
web-confirm-delete-folder-fallback = Der Ordner und sein gesamter Inhalt werden gelöscht.
web-confirm-delete-koreader = KOReader mit allen Einstellungen, dem Lesefortschritt und den Markierungen wird gelöscht. Dies kann nicht rückgängig gemacht werden.
web-confirm-delete-library = Dieser Ordner ist ein Bibliotheksordner oder enthält einen. Alle darin enthaltenen Bücher und ihr Lesefortschritt werden gelöscht.
web-confirm-delete-link = Die Verknüpfung wird von { $device } entfernt (das Ziel bleibt erhalten).
web-confirm-delete-shot = Dieser Screenshot wird von { $device } entfernt.
web-confirm-delete-title = „{ $name }“ löschen?
web-create = Erstellen
web-deepl-key-hint = Kostenlose Schlüssel (bis zu 500.000 Zeichen pro Monat bei deepl.com) enden auf :fx. Pro-Schlüssel werden automatisch erkannt. Für nicht unterstützte Sprachen wird Google Übersetzer verwendet. Dein Schlüssel wird nur auf { $device } gespeichert und nicht in Problemberichte aufgenommen. Diese Seite ist unverschlüsselt; füge den Schlüssel nur in einem vertrauenswürdigen Netzwerk ein.
web-deepl-key-label = DeepL-API-Schlüssel
web-deepl-key-placeholder = DeepL-API-Schlüssel einfügen (kostenlose Schlüssel enden auf :fx)
web-deepl-key-removed = DeepL-API-Schlüssel entfernt.
web-deepl-key-saved = DeepL-API-Schlüssel gespeichert und zu DeepL gewechselt.
web-deepl-paste-first = Füge zuerst einen DeepL-API-Schlüssel ein.
web-deepl-remove = Schlüssel entfernen
web-deepl-save = Schlüssel speichern
web-deepl-saved-badge = ✓ Gespeichert
web-delete = Löschen
web-delete-book-failed = Buch konnte nicht gelöscht werden.
web-delete-dict-failed = Wörterbuch konnte nicht gelöscht werden.
web-delete-everything = Alles löschen
web-delete-failed = Löschen fehlgeschlagen.
web-delete-label = { $name } löschen
web-delete-shot-failed = Screenshot konnte nicht gelöscht werden.
web-deleted-item = „{ $name }“ gelöscht.
web-dict-fallback-name = Wörterbuch
web-dict-incomplete = Wörterbuchdateien sind unvollständig.
web-dict-installed = { $name } installiert.
web-dict-start-failed = Wörterbuch-Upload konnte nicht gestartet werden.
web-dict-unpacking = Wird entpackt…
web-dict-unsupported-archive = { $name }: Nicht unterstütztes Archivformat. Entpacke es zuerst oder packe es erneut als .zip, .tar.gz oder .tar.bz2.
web-dict-unsupported-file = { $name }: Sende ein Archiv (.zip, .tar.gz oder .tar.bz2) oder einzelne StarDict-Dateien. Nutze für andere Dateien die Registerkarte „Dateien“.
web-dict-upload-cancelled = Wörterbuch-Upload abgebrochen.
web-dict-upload-incomplete = Der Wörterbuch-Upload wurde nicht abgeschlossen. Versuche es erneut.
web-dict-words =
    { $count ->
        [one] { $formatted } Wort
       *[other] { $formatted } Wörter
    }
web-dicts-drop = StarDict-Archiv oder einzelne Dateien hier ablegen oder
web-dicts-empty = Noch keine Wörterbücher installiert.
web-dicts-formats = Unterstützt .zip, .tar.gz, .tar.bz2 oder einzelne .ifo-, .idx-, .dict- und .syn-Dateien.
web-dicts-installed =
    { $count ->
        [one] { $count } Wörterbuch installiert
       *[other] { $count } Wörterbücher installiert
    }
web-dismiss = Schließen
web-download = Herunterladen
web-download-all-zip = Alle herunterladen (.zip)
web-download-label = { $name } herunterladen
web-enter-name = Namen eingeben.
web-files-drop = Dateien hier ablegen oder
web-files-files-count =
    { $count ->
        [one] { $count } Datei
       *[other] { $count } Dateien
    }
web-files-folders-count =
    { $count ->
        [one] { $count } Ordner
       *[other] { $count } Ordner
    }
web-files-locked = Schreibgeschützt: Verso oder der Jailbreak benötigt dies unverändert. Zum Ändern schalte auf dem { $device } den Entwicklermodus ein: Tippe in „Einstellungen → Updates & Downloads“ fünfmal auf die Versionszeile.
web-files-locked-system = Auch im Entwicklermodus schreibgeschützt: Das System von { $device } benötigt diese Datei.
web-files-live-note = Verso übernimmt Änderungen hier erst nach einem Neustart: Tippe auf { $device } auf „Fertig“, dann auf „Neustart“. Bis dahin ist die Registerkarte „Bücher“ schreibgeschützt.
web-restart-first = Starte Verso zuerst neu, um deine Änderungen zu übernehmen: Tippe auf { $device } auf „Fertig“.
web-files-protected = Du kannst diesen Ordner öffnen und Dateien hinzufügen, ihn aber auf { $device } nicht umbenennen, verschieben oder löschen.
web-files-show-hidden = Versteckte Dateien anzeigen
web-files-shortcut-books = Bücher
web-files-shortcut-fonts = Schriftarten
web-files-shortcut-dictionaries = Wörterbücher
web-files-shortcut-exports = Exporte
web-files-shortcut-screenshots = Screenshots
web-files-shortcut-sleep = Ruhebilder
web-files-shortcut-reports = Berichte
web-files-shortcut-everything = Alles
web-folder-create-failed = Ordner konnte nicht erstellt werden.
web-folder-created = Ordner „{ $name }“ erstellt.
web-folder-empty = Dieser Ordner ist leer.
web-folder-holds = Dieser Ordner enthält { $files } und { $folders } ({ $size }). Sein gesamter Inhalt wird gelöscht.
web-folder-holds-more = Dieser Ordner enthält mehr als { $files } und { $folders } ({ $size }). Sein gesamter Inhalt wird gelöscht.
web-folder-name-placeholder = Ordnername
web-folder-open-failed = Der Ordner konnte nicht geöffnet werden.
web-folder-readonly = Dieser Ordner ist schreibgeschützt.
web-footer-source = Quellcode (AGPLv3)
web-gone-body = Öffne die WLAN-Übertragung auf { $device } erneut und lade diese Seite neu.
web-gone-title = WLAN-Übertragung wurde beendet
web-hl-all = Alle Markierungen
web-hl-all-error = Markierungen konnten nicht geladen werden.
web-hl-all-filter-empty = Keine Markierungen entsprechen diesen Filtern.
web-hl-all-results =
    { $count ->
        [one] { $count } Ergebnis
       *[other] { $count } Ergebnisse
    }
web-hl-all-search-label = Alle Markierungen durchsuchen
web-hl-all-search-placeholder = Alle Markierungen durchsuchen …
web-hl-books-count =
    { $count ->
        [one] { $count } Buch mit Markierungen
       *[other] { $count } Bücher mit Markierungen
    }
web-hl-bookmarks-count =
    { $count ->
        [one] { $count } Lesezeichen
       *[other] { $count } Lesezeichen
    }
web-hl-by-book = Nach Buch
web-hl-chip-bookmarks = Lesezeichen
web-hl-chip-notes = Notizen
web-hl-color-blue = Blau
web-hl-color-green = Grün
web-hl-color-orange = Orange
web-hl-color-pink = Rosa
web-hl-color-yellow = Gelb
web-hl-count =
    { $count ->
        [one] { $count } Markierung
       *[other] { $count } Markierungen
    }
web-hl-copy = Kopieren
web-hl-copied = Kopiert
web-hl-download-label = Markierungen für { $name } herunterladen
web-hl-download-title = Markdown-Markierungen herunterladen
web-hl-empty = Noch keine Markierungen.
web-hl-filter-label = Markierungen filtern
web-hl-notes-count =
    { $count ->
        [one] { $count } Notiz
       *[other] { $count } Notizen
    }
web-hl-preview-bookmark = Lesezeichen
web-hl-preview-error = Markierungen dieses Buches konnten nicht geladen werden.
web-hl-preview-label = Vorschau der Markierungen für { $name }
web-hl-preview-loading = Markierungen werden geladen …
web-hl-preview-note = Notiz
web-hl-preview-search-empty = Keine Markierungen zu „{ $query }“ gefunden.
web-hl-preview-search-label = Markierungen dieses Buches durchsuchen
web-hl-preview-search-placeholder = Markierungen durchsuchen…
web-hl-preview-title = Markierungsvorschau
web-hl-preview-untitled = Ohne Titel
web-hl-preview-untitled-chapter = Kapitel ohne Titel
web-hl-search-empty = Keine markierten Bücher zu „{ $query }“ gefunden.
web-hl-show-more = Mehr anzeigen ({ $count } übrig)
web-hl-style-highlight = Markieren
web-hl-style-strikethrough = Durchstreichen
web-hl-style-underline = Unterstreichen
web-hl-view-label = Markierungsansicht
web-kept-existing = Vorhandene Datei beibehalten: { $name }.
web-loading = Wird geladen…
web-login-busy = Versuche es gleich erneut.
web-login-locked = Zu viele falsche Codes. Die Anmeldung ist gesperrt. Tippe auf { $device } auf „Fertig“ und öffne die WLAN-Übertragung erneut.
web-login-new-code = Zu viele Versuche. { $device } zeigt jetzt einen neuen Code an.
web-login-wrong = Dieser Code war falsch. Prüfe den Code auf { $device }.
web-more-queued =
    { $count ->
       *[other] { $count } weitere in der Warteschlange
    }
web-move = Verschieben
web-move-confirm-title = „{ $name }“ verschieben?
web-move-dialog-title = „{ $name }“ verschieben
web-move-failed = Verschieben fehlgeschlagen.
web-move-here = Hierher verschieben
web-move-label = { $name } verschieben
web-needs-documents-move = { $device } speichert Bücher in „documents“. Nach dem Verschieben findet die Startseite von { $device } die Bücher nicht mehr.
web-needs-documents-rename = { $device } speichert Bücher in „documents“. Nach dem Umbenennen findet die Startseite von { $device } die Bücher nicht mehr.
web-needs-koreader-move = KOReader benötigt diesen Ordner. Nach dem Verschieben startet KOReader nicht mehr.
web-needs-koreader-rename = KOReader benötigt diesen Ordner. Nach dem Umbenennen startet KOReader nicht mehr.
web-needs-library-move = Dieser Ordner ist ein Bibliotheksordner von Verso oder enthält einen. Nach dem Verschieben zeigt Verso die darin enthaltenen Bücher nicht mehr an.
web-needs-library-rename = Das ist einer von Versos Bibliotheksordnern oder enthält einen: Nach dem Umbenennen zeigt Verso seine Bücher erst wieder an, wenn du den neuen Ort unter „Einstellungen → Bibliothek“ hinzufügst.
web-new-folder-btn = + Neuer Ordner
web-new-folder-label = Neuer Ordnername
web-new-name-label = Neuer Name
web-no-folders-here = Hier gibt es keine Ordner.
web-ok = OK
web-provider-google = Google Übersetzer
web-rename = Umbenennen
web-rename-confirm-title = „{ $name }“ umbenennen?
web-rename-dialog-title = „{ $name }“ umbenennen
web-rename-failed = Umbenennen fehlgeschlagen.
web-rename-label = { $name } umbenennen
web-replace = Ersetzen
web-replace-body = In diesem Ordner gibt es bereits eine Datei mit diesem Namen.
web-replace-title = „{ $name }“ ersetzen?
web-save = Speichern
web-save-to = Speichern unter:
web-search-books-label = Bücher suchen
web-search-books-placeholder = Bücher suchen…
web-search-highlighted-label = Markierte Bücher durchsuchen
web-settings-catalogs = Kataloge
web-settings-sync = Synchronisierung
web-settings-translation = Übersetzung
web-shot-close = Vorschau schließen
web-shot-next = Nächster Screenshot
web-shot-prev = Vorheriger Screenshot
web-shot-view = { $name } anzeigen
web-shot-viewer-label = Screenshot-Vorschau: Mit den Pfeiltasten links und rechts blättern, mit Escape schließen
web-shots-count =
    { $count ->
        [one] { $count } Screenshot
       *[other] { $count } Screenshots
    }
web-shots-empty = Noch keine Screenshots. Tippe auf { $device } in der oberen Schnellleiste auf „Screenshot“, um nach 3 Sekunden einen aufzunehmen.
web-shots-newest = Neueste zuerst
web-shots-oldest = Älteste zuerst
web-shots-sort-label = Screenshots sortieren
web-signin-code-label = Code
web-signin-connect = Verbinden
web-signin-prompt = Gib den auf { $device } angezeigten Code ein.
web-signin-warning = Diese Seite ist nicht verschlüsselt. Verwende die WLAN-Übertragung nur in einem vertrauenswürdigen Netzwerk.
web-size-b = { $value } B
web-size-gb = { $value } GB
web-size-kb = { $value } KB
web-size-mb = { $value } MB
web-status-battery = Akku: { $percent } %
web-status-battery-charging = Akku: { $percent } %, wird geladen
web-status-free = { $size } frei
web-sync-address = Serveradresse
web-sync-address-needs-password = Gib das Passwort für den neuen Server erneut ein.
web-sync-enter-password = Gib zuerst das Passwort ein.
web-sync-http-hint = Dieser Server verwendet keine Verschlüsselung. Deine Zugangsdaten und Lesepositionen können im Netzwerk mitgelesen werden.
web-sync-koreader-hint = Der öffentliche KOReader-Server wird auf { $device } ausgewählt. Deshalb wird die Adresse nicht verwendet.
web-sync-crosspoint-hint = Der gehostete CrossPoint-Sync-Server wird auf { $device } ausgewählt. Deshalb wird die Adresse nicht verwendet.
web-sync-readest-hint = Die Anmeldung bei Readest erfolgt auf { $device } unter Einstellungen → Lesen → Fortschritts-Sync.
web-sync-readest-signed-in-hint = Bei Readest angemeldet. Die Anmeldung erfolgt auf { $device } unter Einstellungen → Lesen → Fortschritts-Sync.
web-sync-login = Anmeldung für Fortschrittssynchronisierung
web-sync-mode-off = Fortschrittssynchronisierung ist deaktiviert. Aktiviere sie und wähle den Server auf { $device } unter Einstellungen → Lesen → Fortschritts-Sync.
web-sync-mode-on = Aktiviere oder deaktiviere die Synchronisierung und wähle den Server auf { $device } unter Einstellungen → Lesen → Fortschritts-Sync.
web-sync-password = Passwort
web-sync-password-hint = Auf diesem { $device } wird nur ein Hash des Passworts gespeichert und er wird nie wieder angezeigt: Lasse das Passwort leer, um das gespeicherte zu behalten. Diese Seite ist nicht verschlüsselt, sodass andere im Netzwerk die Anmeldung lesen könnten: Gib sie nur in einem Netzwerk ein, dem du vertraust.
web-sync-password-placeholder = Gespeichert (leer lassen, um es zu behalten)
web-sync-readonly = Die Synchronisierungseinstellungen sind bis zum Neustart von Verso schreibgeschützt, weil du Versos Daten unter „Dateien“ geändert hast. Tippe auf { $device } auf „Fertig“, dann auf „Neustart“.
web-sync-save-failed = Synchronisierungseinstellungen konnten nicht gespeichert werden.
sync-web-address-too-long = Die Adresse ist zu lang.
sync-web-address-spaces = Eine Adresse darf keine Leerzeichen enthalten.
sync-web-address-scheme = Die Adresse muss mit https:// oder http:// beginnen.
sync-web-address-needs-password = Gib das Passwort für den neuen Server erneut ein.
sync-web-invalid-username = Ungültiger Benutzername.
sync-web-password-empty = Gib ein Passwort ein.
sync-web-password-too-long = Das Passwort ist zu lang.
web-sync-saved = Synchronisierungsanmeldung gespeichert. Tippe auf { $device } auf „Verbindung testen“, um sie zu prüfen.
web-sync-username = Benutzername
web-tab-books = Bücher
web-tab-dictionaries = Wörterbücher
web-tab-files = Dateien
web-tab-highlights = Markierungen
web-tab-screenshots = Screenshots
web-tab-settings = Einstellungen
web-translate-hint-deepl = DeepL ({ $tier }) ist für unterstützte Sprachen aktiv. Für andere Sprachen wird Google Übersetzer verwendet.
web-translate-hint-deepl-no-key = DeepL ist ausgewählt, aber noch kein API-Schlüssel gespeichert. Bis du unten einen eingibst, wird Google Übersetzer verwendet.
web-translate-hint-google = Google Übersetzer ist aktiv und funktioniert ohne API-Schlüssel.
web-translate-readonly = Die Übersetzungseinstellungen sind bis zum Neustart von Verso schreibgeschützt, weil du Versos Daten unter „Dateien“ geändert hast. Tippe auf { $device } auf „Fertig“, dann auf „Neustart“.
web-translate-save-failed = Übersetzungseinstellungen konnten nicht gespeichert werden.
web-translate-switched-deepl = Zu DeepL gewechselt.
web-translate-switched-google = Zu Google Übersetzer gewechselt.
web-translation-provider = Übersetzungsdienst
web-upload-cancelled = { $name } abgebrochen.
web-upload-failed-status = Hochladen fehlgeschlagen ({ $status }).
web-upload-incomplete = { $name }: Der Upload wurde nicht abgeschlossen. Versuche es erneut.
web-uploaded-file = { $name } hochgeladen.
web-uploading = Wird hochgeladen

## Text Sheet, Reader Menu, Layout, Reader, Search & Notes (#29)

text-sheet-tab-text = Text
text-sheet-tab-format = Formatierung
text-sheet-font = Schriftart
text-sheet-font-cap = SCHRIFTART
text-sheet-size-cap = GRÖSSE
text-sheet-weight-cap = SCHRIFTSTÄRKE
text-sheet-line-spacing-cap = ZEILENABSTAND
text-sheet-contrast-cap = KONTRAST
text-sheet-word-spacing-cap = WORTABSTAND
text-sheet-word-spacing = Wortabstand
text-sheet-alignment-cap = AUSRICHTUNG
text-sheet-paragraphs-cap = ABSÄTZE
# Under Paragraphs: the gap between paragraphs with Spaced or Both.
text-sheet-paragraph-spacing = Abstand
text-sheet-paragraph-spacing-cap = ABSATZABSTAND
text-sheet-hyphenation = Silbentrennung
text-sheet-book-styles = Buchformatierung
text-sheet-book-margins = Buchränder
# A switch: whether the book's own line heights count.
text-sheet-book-line-spacing = Zeilenabstand des Buches
text-sheet-align-book = Buch
text-sheet-align-left = Links
text-sheet-align-justify = Blocksatz
text-sheet-para-book = Buch
text-sheet-para-indent = Einzug
text-sheet-para-spaced = Mit Abstand
text-sheet-para-both = Beides
text-sheet-pt = { $value } pt
font-publisher = Schriftart des Verlags
font-inter-default = Inter (Standard)
font-loading = Schriftarten werden geladen …
font-more = Weitere Schriftarten…
font-more-faces = { $faces } · Download: { $size }
font-more-size = Download: { $size }
reader-menu-contents = Inhalt
reader-menu-notes = Notizen
reader-menu-view = Seite
reader-menu-layout = Layout
layout-title = Seitenlayout
layout-bar-top = Obere Leiste
layout-bar-bottom = Untere Leiste
layout-margin-side = Seite
layout-margin-top = Oben
layout-margin-bottom = Unten
layout-progress-off = Aus
layout-progress-top = Oben
layout-progress-bottom = Unten
layout-margin-mm = { $value } mm
layout-picker-nothing = Nichts
layout-bars-cap = LEISTEN
layout-progress-line-cap = FORTSCHRITTSLINIE
layout-chapter-marks = Kapitelmarkierungen
layout-margins-cap = RÄNDER
layout-margins-mm-cap = RÄNDER (MM)
layout-reset = Zurücksetzen
layout-two-pages = Zwei Seiten im Querformat
layout-text-to-footer = Text bis zur Fußzeile ausdehnen
layout-tap-slot-hint = Tippe auf einen Bereich, um dessen Inhalt zu ändern
reader-opening-book = Buch wird geöffnet
reader-laying-out = Wird formatiert…
reader-book-fallback = Buch
reader-save-place-error = Leseposition konnte nicht gespeichert werden
reader-save-text-error = Texteinstellungen konnten nicht gespeichert werden
reader-open-picture-error = Bild konnte nicht geöffnet werden
reader-no-panels-found = Keine Panels auf dieser Seite gefunden
reader-select-text-error = Text konnte nicht ausgewählt werden
reader-highlight-style-error = Markierungsstil konnte nicht gespeichert werden
reader-save-dict-set-error = Wörterbuchauswahl für dieses Buch konnte nicht gespeichert werden
reader-save-wiki-lang-error = Wikipedia-Sprache für dieses Buch konnte nicht gespeichert werden
reader-save-translate-lang-error = Übersetzungssprache konnte nicht gespeichert werden
reader-save-translate-service-error = Übersetzungsdienst konnte nicht gespeichert werden
reader-save-card-size-error = Kartengröße konnte nicht gespeichert werden
reader-save-lookup-text-size-error = Schriftgröße konnte nicht gespeichert werden
reader-back-previous = Zurück zur vorherigen Leseposition
reader-back-page = Zurück zu S. { $page }
end-read-in = Gelesen in { $time }
end-read-in-days =
    Gelesen: { $time } an { $days } { $days ->
        [one] Tag
       *[other] Tage
    }
end-undo = Rückgängig
end-home = Startseite
end-next-book = Nächstes Buch: { $title }
end-finished = Beendet
offer-lost = Deine KOReader-Position wurde nicht gefunden. Das Buch wurde am Anfang geöffnet.
offer-another-device = Anderes Gerät
offer-card-title = { $device }: S. { $page } · { $percent } %
offer-ahead = Nach dieser Seite
offer-behind = Vor dieser Seite
offer-ahead-at = { $age } · nach dieser Seite
offer-behind-at = { $age } · vor dieser Seite
offer-go-there = Dorthin
offer-stay-here = Hier bleiben
sync-pill-go-there = { $device }: S. { $page } · Dorthin
image-fit = Einpassen
bookmark-remove-title = Lesezeichen und zugehörige Notiz entfernen?
bookmark-remove-several-message = Diese Seite hat mehrere Lesezeichen, eines davon mit einer Notiz. Beim Entfernen wird auch die Notiz gelöscht.
bookmark-remove-one-message = Dieses Lesezeichen enthält eine Notiz. Beim Entfernen wird auch die Notiz gelöscht.
bookmark-remove-action = Entfernen
search-title = Im Buch suchen
search-placeholder = Wort oder Ausdruck
search-submit = Suchen
search-return = Zurück
search-return-page = Zurück zu Seite { $page }
search-result-page = { $chapter } · Seite { $page }
search-results = Treffer
search-show-bar = Leiste anzeigen
search-counter = { $current } von { $total }
search-prompt = Wort oder Ausdruck eingeben
search-error = Dieses Buch konnte nicht durchsucht werden: { $error }
search-searching = Suche läuft… { $percent }%
search-searching-matches =
    { $count ->
        [one] { $count } Treffer
       *[other] { $count } Treffer
    } bisher · { $percent } %
search-no-matches = Keine Treffer für „{ $query }“
search-matches =
    { $count ->
        [one] { $count } Treffer
       *[other] { $count } Treffer
    }
search-first-matches =
    { $count ->
        [one] Erster Treffer
       *[other] Erste { $count } Treffer
    }
notes-title = Notizen
notes-note-title = Notiz
notes-bookmark-label = Lesezeichen
notes-not-ready = Markierungen können noch nicht gespeichert werden. Versuche es gleich erneut.
notes-highlight-missing = Diese Markierung ist nicht mehr vorhanden.
notes-filter-all = Alle
notes-filter-highlights = Markierungen
notes-filter-bookmarks = Lesezeichen
notes-import-button = Aus KOReader importieren
notes-export = Exportieren
notes-exporting = Wird exportiert…
notes-exported-to = Exportiert nach { $path }
notes-export-error = Export fehlgeschlagen: { $error }
notes-jump-passage = Zur Textstelle springen
notes-jump-page = Zur Seite springen
notes-remove = Entfernen
notes-add-note = Notiz hinzufügen
notes-edit-note = Notiz bearbeiten
notes-delete-note = Notiz löschen
notes-adjust = Anpassen
notes-retry-saving = Speichern erneut versuchen
notes-koreader-path-placeholder = Pfad zu KOReader-Metadaten
notes-write-placeholder = Notiz schreiben
notes-locating = Position wird gesucht …
notes-unresolved = Nicht zugeordnet
notes-row-note = Notiz: { $note }
notes-blank-page = Seite ohne Text
notes-page-short = S. { $page }
notes-page-with-book = S. { $screen } (Buch { $book })
notes-no-color-highlights = Keine { $color } Markierungen
notes-empty-highlights = Noch keine Markierungen
notes-empty-bookmarks = Noch keine Lesezeichen
notes-empty-all = Noch keine Markierungen oder Lesezeichen
notes-loading = Notizen werden geladen…
notes-load-error = Markierungen konnten nicht geladen werden: { $error }
notes-saved = Gespeichert
notes-saved-after-retry = Nach erneutem Versuch gespeichert
notes-save-error = Markierungen und Notizen konnten nicht gespeichert werden: { $error }
notes-bookmark-error = Lesezeichen konnte nicht gesetzt werden: { $error }
notes-limit-note = Eine Notiz darf höchstens { $limit } Zeichen enthalten.
notes-import-validating = Wird gelesen und geprüft …
notes-import-error =
    Vorschau dieses Imports fehlgeschlagen: { $error }

    Erstelle erneut eine Vorschau, um fortzufahren.
notes-import-path-changed = Der Pfad wurde geändert. Sieh dir die neue Datei in der Vorschau an.
notes-import-choose-file = Wähle eine metadata.epub.lua-Datei und prüfe den Import in der Vorschau.
notes-import-confirm = Import bestätigen
notes-import-preview = Importvorschau
notes-import-text-changed = Das Textlayout wurde geändert. Prüfe den Import erneut in der Vorschau.
notes-import-highlights-changed = Die Markierungen wurden geändert. Prüfe den Import erneut in der Vorschau.
notes-import-summary =
    Neu: { $highlights ->
        [one] { $highlights } Markierung
       *[other] { $highlights } Markierungen
    }, { $bookmarks ->
        [one] { $bookmarks } Lesezeichen
       *[other] { $bookmarks } Lesezeichen
    } · { $duplicates } bereits importiert · { $unresolved } nicht zugeordnet · { $unsupported } nicht unterstützt
notes-import-unresolved-highlights = Nicht zugeordnete Markierungen werden ohne Seitenangabe importiert.
notes-import-unresolved-bookmarks = Nicht zugeordnete Lesezeichen werden ausgelassen.
notes-import-one-way = Einmaliger Import. Die KOReader-Dateien bleiben unverändert.
extend-previous = Zurück
extend-next = Weiter
extend-done = Fertig
extend-save = Speichern
extend-cancel = Abbrechen

## Home, Books, Library & Book Details (#31)

common-delete = Löschen
book-author-unknown = Unbekannter Autor
book-details-author = Autor: { $author }
book-details-file = Datei: { $path }
book-details-format = Format: { $format }
book-details-language = Sprache: { $language }
book-details-metadata-error = Metadatenfehler: { $error }
book-details-series = Reihe: { $series }
book-details-status = Status: { $status }
book-details-status-pinned = Status: { $status } (auf Startseite angeheftet)
book-details-status-removed = Status: { $status } (von Startseite entfernt)
book-details-title = Details
book-stats-days-read = Lesetage: { $days }
book-stats-first-read = Zuerst gelesen: { $date }
book-stats-heading = Lesestatistik
book-stats-pace = Lesetempo: { $pace } Wörter/Min.
book-stats-pages-read = Gelesene Seiten: { $pages }
book-stats-time-read = Lesezeit: { $duration }
book-status-did-not-finish = Abgebrochen
book-status-finished = Beendet
book-status-new = Neu
book-status-rereading = wird erneut gelesen: { $percent } %
home-card-library = Bibliothek
home-card-stats = Lesestatistik
home-card-stats-short = Statistik
home-choose-folders = Ordner auswählen
home-continue-reading = Weiterlesen
home-crash-details = Details
home-crash-dismiss = Schließen
home-crash-notice = Verso wurde unerwartet beendet. Ein Fehlerbericht wurde gespeichert.
home-crash-title = Verso wurde unerwartet beendet
home-finding-books = Bücher werden gesucht
home-finding-books-ellipsis = Bücher werden gesucht …
home-folder-missing = Verso kann deinen Bibliotheksordner nicht finden. Möglicherweise wurde er umbenannt, verschoben oder gelöscht.
home-no-books = Noch keine Bücher. Verso unterstützt EPUB-, PDF-, FB2-, Comic-, Markdown- und Textdateien.
home-open-library-prompt = Öffne ein Buch aus der Bibliothek, um mit dem Lesen zu beginnen.
home-recent-heading = Zuletzt geöffnet
home-send-books = Bücher über WLAN senden
home-start-reading = Lesen beginnen
home-stats-goal-met = Ziel erreicht · { $amount }
home-stats-goal-met-short = Tagesziel erreicht
home-stats-goal-min = Heute: { $done } / { $goal }
home-stats-goal-min-short = { $done }/{ $goal }
home-stats-goal-pages-short =
    { $count ->
        [one] { $done }/{ $goal } Seite
       *[other] { $done }/{ $goal } Seiten
    }
home-stats-goal-pages-today =
    { $count ->
        [one] { $done } / { $goal } Seite heute
       *[other] { $done } / { $goal } Seiten heute
    }
home-stats-none-week = Diese Woche keine
home-stats-none-yet = Noch nichts gelesen
home-stats-pages-week = Woche: { $amount }
home-stats-today = Heute { $duration }
home-stats-week = Woche: { $duration }
home-title = Startseite
home-update-action = Aktualisieren
home-update-available = Verso { $version } ist verfügbar
home-update-from-file = Verso { $version } aus Datei
library-action-delete = Löschen
library-action-delete-dots = Löschen…
library-action-details = Details
library-action-folder-details = Details
library-action-mark-all-finished = Alle als beendet markieren
library-action-mark-all-unfinished = Alle als nicht beendet markieren
library-action-mark-dnf = Als abgebrochen markieren
library-action-mark-finished = Als beendet markieren
library-action-mark-unfinished = Als nicht beendet markieren
library-action-move = Wohin
library-action-new-folder = Neuer Ordner …
library-action-open = Öffnen
library-action-paste = Einfügen
library-action-pin = An Startseite anheften
library-action-remove-home = Von Startseite entfernen
library-action-rename = Umbenennen…
library-action-search-folder = In diesem Ordner suchen
library-action-search-group = In dieser Gruppe suchen
library-action-select = Auswählen
library-action-select-all = Alle
library-action-synopsis = Inhaltsangabe
library-action-unpin = Von Startseite lösen
library-add-books-hint = Füge Bücher hinzu und tippe dann auf „Erneuern“.
library-clash-apply-all = Auf verbleibende anwenden
library-clash-book = „{ $name }“ oder die zugehörigen KOReader-Daten sind hier bereits vorhanden.
library-clash-file = „{ $name }“ ist hier bereits vorhanden.
library-clash-folder = Ein Ordner namens „{ $name }“ ist hier bereits vorhanden.
library-clash-keep-both = Beide behalten
library-clash-skip = Überspringen
library-clash-title = Name bereits vergeben
library-count-items =
    { $count ->
        [one] 1 Element
       *[other] { $count } Elemente
    }
library-count-other-files =
    { $count ->
        [one] 1 andere Datei
       *[other] { $count } weitere Dateien
    }
library-count-results =
    { $count ->
        [one] 1 Ergebnis
       *[other] { $count } Ergebnisse
    }
library-counting-folder = Ordnerinhalt wird gezählt …
library-counting-selection = Ausgewählte Elemente werden gezählt …
library-create-button = Erstellen
library-delete-book-body = „{ $title }“ und der Lesefortschritt werden von diesem Gerät entfernt.
library-delete-book-error = Buch konnte nicht gelöscht werden: { $error }
library-delete-book-title = Buch löschen?
library-delete-books-with-progress =
    { $count ->
        [one] 1 Buch samt Lesefortschritt
       *[other] { $count } Bücher samt Lesefortschritt
    }
library-delete-folder-body = „{ $name }“ und sein gesamter Inhalt werden von diesem Gerät entfernt: { $items }.
library-delete-folder-empty =
    { $count ->
        [0] Der leere Ordner „{ $name }“ wird von diesem Gerät entfernt.
        [1] „{ $name }“ und der darin enthaltene leere Ordner werden von diesem Gerät entfernt.
       *[other] „{ $name }“ und die { $count } darin enthaltenen leeren Ordner werden von diesem Gerät entfernt.
    }
library-delete-folder-partial = { $error }. Vor dem Abbruch wurden { $books } entfernt.
library-delete-folder-title = Ordner löschen?
library-delete-selection-body = { $items } werden von diesem Gerät entfernt.
library-delete-selection-title = Auswahl löschen?
library-delete-selection-with-folders = Die Auswahl und der gesamte Inhalt ihrer Ordner werden von diesem Gerät entfernt: { $items }.
library-deleted-book-keep-sidecar = „{ $name }“ gelöscht, aber die KOReader-Daten konnten nicht entfernt werden.
library-deleted-items = { $items } gelöscht
library-deleted-items-sidecars = { $items } gelöscht (KOReader-Daten für { $books } behalten)
library-deleted-name = „{ $name }“ gelöscht
library-deleted-partial-header = { $deleted } von { $total } gelöscht:
library-deleted-sidecars-stayed = Gelöscht, aber die KOReader-Daten blieben erhalten:
library-deleting = Wird gelöscht…
library-deleting-items = { $items } werden gelöscht …
library-deletion-incomplete-title = Löschen unvollständig
library-empty = Leer
library-empty-books = Noch keine Bücher
library-empty-folder = Dieser Ordner ist leer
library-empty-genres = Keine Genres vorhanden. Sie stammen aus den Schlagwörtern der Bücher: EPUB-Themen, Calibre-Tags und Markdown-Tags.
library-empty-group = Diese Gruppe ist leer
library-empty-series = Keine Buchreihen vorhanden. Sie stammen aus EPUB-, FB2- und Calibre-Metadaten.
library-finding-books = Bücher werden gesucht
library-finding-books-ellipsis = Bücher werden gesucht …
library-folder-books-including-subfolders = { $books }, einschließlich Unterordner
library-folder-created = Ordner erstellt
library-folder-details-title = Ordnerdetails
library-folder-name-placeholder = Ordnername
library-folder-path = Ordnerpfad
library-folder-renamed = Ordner umbenannt
library-go-to-page = Zur Seite springen
library-loading-states = Lesestatus werden geladen …
library-mark-confirm-finished = Als beendet markieren
library-mark-confirm-unfinished = Als nicht beendet markieren
library-mark-folder-finished-body =
    { $count ->
        [one] 1 Buch in „{ $name }“ und dessen Unterordnern als beendet markieren? Lesepositionen bleiben erhalten.
       *[other] { $count } Bücher in „{ $name }“ und dessen Unterordnern als beendet markieren? Lesepositionen bleiben erhalten.
    }
library-mark-folder-finished-title = Ordner als beendet markieren?
library-mark-folder-finished-unknown-body = Alle Bücher in „{ $name }“ und seinen Unterordnern als beendet markieren? Lesepositionen bleiben erhalten.
library-mark-folder-unfinished-body =
    { $count ->
        [one] 1 Buch in „{ $name }“ und dessen Unterordnern als nicht beendet markieren? Es öffnet sich wieder an der letzten Leseposition.
       *[other] { $count } Bücher in „{ $name }“ und dessen Unterordnern als nicht beendet markieren? Sie öffnen sich wieder an der letzten Leseposition.
    }
library-mark-folder-unfinished-title = Ordner als nicht beendet markieren?
library-mark-folder-unfinished-unknown-body = Alle Bücher in „{ $name }“ und seinen Unterordnern als nicht beendet markieren? Sie öffnen sich an der letzten Leseposition.
library-mark-group-finished-body =
    { $count ->
        [one] 1 Buch in „{ $name }“ als beendet markieren? Lesepositionen bleiben erhalten.
       *[other] { $count } Bücher in „{ $name }“ als beendet markieren? Lesepositionen bleiben erhalten.
    }
library-mark-group-finished-title = Alle als beendet markieren?
library-mark-group-finished-unknown-body = Alle Bücher in „{ $name }“ als beendet markieren? Lesepositionen bleiben erhalten.
library-mark-group-unfinished-body =
    { $count ->
        [one] 1 Buch in „{ $name }“ als nicht beendet markieren? Es öffnet sich wieder an der letzten Leseposition.
       *[other] { $count } Bücher in „{ $name }“ als nicht beendet markieren? Sie öffnen sich wieder an der letzten Leseposition.
    }
library-mark-group-unfinished-title = Alle als nicht beendet markieren?
library-mark-group-unfinished-unknown-body = Alle Bücher in „{ $name }“ als nicht beendet markieren? Sie öffnen sich an der letzten Leseposition.
library-marked-dnf = Als abgebrochen markiert
library-marked-finished = Als beendet markiert
library-marked-group-finished = { $books } in „{ $name }“ als beendet markiert
library-marked-group-partial = Buchstatus konnte nicht gespeichert werden: { $error }. { $books } markiert.
library-marked-group-unfinished = { $books } in „{ $name }“ als nicht beendet markiert
library-marked-unfinished = Als nicht beendet markiert
library-marking-progress = „{ $name }“ wird markiert …
library-missing-folders-line1 =
    { $count ->
        [1] Verso findet den Bibliotheksordner { $paths } nicht. Er wurde möglicherweise umbenannt, verschoben oder gelöscht.
       *[other] Verso findet die Bibliotheksordner { $paths } nicht. Sie wurden möglicherweise umbenannt, verschoben oder gelöscht.
    }
library-missing-folders-line2 =
    { $count ->
        [1] Wähle die Ordner erneut aus oder tippe auf „Erneuern“, wenn er wieder vorhanden ist.
       *[other] Wähle die Ordner erneut aus oder tippe auf „Erneuern“, wenn sie wieder vorhanden sind.
    }
library-move-cancelled =
    { $skipped ->
        [0] { $moved } von { $total } verschoben · Rest unverändert
       *[other] { $moved } von { $total } verschoben · { $skipped } übersprungen · Rest unverändert
    }
library-move-failed-header =
    { $skipped ->
        [0] { $moved } von { $total } vor dem Abbruch verschoben.
       *[other] { $moved } von { $total } vor dem Abbruch verschoben ({ $skipped } übersprungen).
    }
library-move-incomplete-title = Verschieben unvollständig
library-move-partial-toast = Vor dem Abbruch wurden { $moved } von { $total } verschoben
library-moved-items =
    { $skipped ->
        [0] { $items } verschoben
       *[other] { $items } verschoben · { $skipped } übersprungen
    }
library-new-folder-title = Neuer Ordner
library-no-books-found-in = Keine Bücher in { $paths } gefunden.
library-no-books-short = Keine Bücher
library-open-book-removed = Buch wurde entfernt
library-open-state-unreadable = Gespeicherte Leseposition dieses Buches konnte nicht gelesen werden. Versuche es gleich erneut.
library-page-of = Seite { $page } von { $pages }
library-paste-choose-dest = Zielordner auswählen
library-paste-choose-other = Anderen Ordner auswählen
library-paste-inside-moving = Einfügen in einen gerade verschobenen Ordner nicht möglich
library-paste-or-cancel-first = Zuerst einfügen oder abbrechen
library-pin-limit = Es können höchstens { $max } Bücher angeheftet werden. Löse zuerst eines.
library-pinned = An Startseite angeheftet
library-removed-from-home = Von Startseite entfernt
library-rename-button = Umbenennen
library-rename-folder-title = Ordner umbenennen
library-row-dnf = Abgebrochen
library-save-choices-error = Sortierung und Ansicht konnten nicht gespeichert werden: { $error }
library-save-nav-error = Bibliotheksnavigation konnte nicht gespeichert werden: { $error }
library-save-status-error = Buchstatus konnte nicht gespeichert werden: { $error }
library-scanning = Wird durchsucht…
library-scope-author = Dieser Autor
library-scope-folder = Dieser Ordner
library-scope-genre = Dieses Genre
library-scope-group = Diese Gruppe
library-scope-series = Diese Buchreihe
library-search-empty-scope = Keine Bücher in diesem Bereich.
library-search-no-match = Keine passenden Bücher. Versuche einen anderen Titel, Autor oder Dateinamen.
library-search-placeholder = Titel, Autor, Reihe oder Genre
library-search-title = Suchen
library-selection-changed = Die Auswahl wurde geändert. Wähle erneut.
library-selection-count =
    { $count ->
        [one] 1 ausgewählt
       *[other] { $count } ausgewählt
    }
library-selection-moving = { $items } werden verschoben
library-selection-word = ausgewählt
library-starts-with = Beginnt mit { $start }
library-synopsis-empty = Dieses Buch hat keine Inhaltsangabe
library-synopsis-empty-sheet = Dieses Buch hat keine Inhaltsangabe.
library-synopsis-error = Inhaltsangabe konnte nicht gelesen werden: { $error }
library-synopsis-title = Inhaltsangabe
library-title = Bibliothek
library-unpinned = Von Startseite gelöst
library-updated = Bibliothek aktualisiert
library-view-label = Ansicht
library-view-list = Liste
library-view-tiles = Kacheln
