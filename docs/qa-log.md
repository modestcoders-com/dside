# QA-Log

Routine-Prüfungen der vorhandenen Funktionen, ein Punkt pro Lauf, in einem Debug-Build mit einer
Kopie der Datenbank in einem eigenen Datenverzeichnis. Die echte Datenbank und der Schlüsselbund
werden nicht angefasst; es gibt keine Modellaufrufe.

Ein Eintrag nennt nur, was beobachtet wurde. Wo etwas nicht geprüft werden konnte, steht das da.

---

## 2026-11-25 22:00 — Punkt 1: Sitzung archivieren und wiederherstellen — bestanden

Ausgangslage in der Kopie: drei aktive Sitzungen, eine bereits archivierte. Die Seitenleiste zeigte
drei Einträge.

- **Archivieren** über das Kontextmenü der Sitzung (Einträge: Anheften, In Projekt verschieben,
  Umbenennen, Archivieren): Der Eintrag verschwand sofort aus der Seitenleiste (3 → 2), und in der
  Datenbank stand `archived = 1` für genau diese Sitzung.
- **Wiederherstellen** unter Einstellungen → Archivierte Aufgaben: Der Eintrag erschien in der
  Liste mit Datum und den Knöpfen „Reaktivieren" und „Löschen". Nach „Reaktivieren" stand
  `archived = 0` in der Datenbank, und die Seitenleiste zeigte die Sitzung wieder (2 → 3), **ohne
  Neustart** — der Fehler von früher, dass die Seitenleiste ihre eigene Kopie behielt, ist also
  weiterhin behoben.
- **Randfall, aktive Sitzung archivieren:** Die Seitenleiste fiel auf 2 Einträge, die Markierung
  wanderte auf eine andere Sitzung, der Titel in der Kopfzeile wechselte mit, und der Verlauf der
  neu aktiven Sitzung wurde geladen (121 Nachrichtenknoten). Kein leerer Bildschirm, kein toter
  Composer.
- Die vorbestehend archivierte Sitzung blieb unberührt (`archived = 1`).

Anmerkung, kein Fehler: Archivieren und Wiederherstellen schreiben keine Zeile ins Anwendungslog.
Für die Fehlersuche wäre eine Zeile nützlich gewesen, aber es gibt keine Anforderung, die das
verlangt — deshalb nur diese Notiz, keine Änderung.

## 2026-11-25 23:00 — Punkt 2: Suche im Verlauf — bestanden, mit einem Fund

Gesucht wurde ein Begriff, der in der Kopie genau **einmal** vorkommt, und zwar in einer alten,
archivierten Sitzung: `ALLER-ALLER-ERSTEN` (1 Nachricht, aus Mitte Oktober).

- Die Suche fand genau einen Treffer, Abzeichen „Nachricht", Sitzungstitel „Unheimliche Begegnung
  der vierten Art", und der Ausschnitt war um den Begriff zentriert:
  „…in DEINER (Deepseeks) ALLER-ALLER-ERSTEN EIGENEN Agentic IDE."
- Auch Titeltreffer funktionieren (Abzeichen „Sitzung"), geprüft mit dem Projektnamen.
- Ein Klick auf einen Treffer schließt den Dialog und lädt den Verlauf der Sitzung (die erste
  Nachricht „Hallo! Ist jemand zuhause?" stand danach im Chat).
- Die Suche ändert den Archiv-Zustand nicht: die archivierte Sitzung blieb `archived = 1`.

**Fund (in `TODO.md` unter „Found by QA", nicht behoben):** Ein Treffer in einer **archivierten**
Sitzung öffnet den Verlauf, aber die Kopfzeile bleibt leer und die Seitenleiste zeigt keinen
aktiven Eintrag. Ursache: `sessions_list` liefert nur nicht-archivierte Sitzungen, und der Titel
leitet sich aus dieser Liste ab; die Suche filtert nicht nach dem Archiv-Zustand. Gegenprobe mit
einer nicht-archivierten Sitzung: Titel und Markierung stimmen dort.

Bewusst nicht behoben: Die Frage dahinter ist eine Entscheidung, keine Nachlässigkeit — sollen
archivierte Sitzungen überhaupt in Treffern erscheinen (dann: nur lesen, oder beim Öffnen
reaktivieren), oder gar nicht (dann verliert das Archiv seinen Sinn). Außerdem ist es reine
Frontend-Logik, und dieses Projekt hat keinen Testläufer für das Frontend; ein Rust-Test würde
die Stelle nicht abdecken.

## 2026-11-26 00:00 — Punkt 3: Erinnerungen anlegen, stilllegen, wiederherstellen — bestanden

Ausgangslage in der Kopie: sieben aktive Einträge, keiner stillgelegt.

- **Anlegen** über das Formular im Panel (Titel + Text): Der Zähler zeigte `14/120` passend zum
  Titel, „Hinzufügen" wurde aktiv, der Eintrag erschien sofort in der Liste, und das Formular leerte
  sich. In der Datenbank: `id 11, origin = user, class = work, retired_at IS NULL`.
- **Stilllegen** über den Knopf am Eintrag (Titel „Stilllegen"): Der Eintrag verschwand aus der
  aktiven Liste und stand danach unter „Stillgelegt (1)"; `retired_at` ist gesetzt.
- **Wiederherstellen** nach Aufklappen der Rubrik (Knopf „Zurückholen"): Der Eintrag war wieder in
  der aktiven Liste, die Rubrik verschwand (`Stillgelegt (0)` heißt: die Überschrift wird nicht mehr
  gerendert, weil `v-if="visibleRetired.length"`), und `retired_at` ist wieder `NULL`.
- **Panel-Wechsel** (Erinnerungen → Richtlinien → Erinnerungen): Der Eintrag ist weiterhin da, keine
  stillgelegten. Das Panel lädt beim Einhängen neu aus der Datenbank (`onMounted → load`), es gibt
  also keinen zweiten Zustand, der auseinanderlaufen könnte.
- **Neustart der App** auf denselben Daten: Der Eintrag ist weiterhin aktiv und nicht stillgelegt.

Dass ein stillgelegter Eintrag auch nicht mehr erinnert wird, deckt der Unit-Test
`retiring_hides_a_memory_and_restoring_brings_it_back` ab: nach dem Stilllegen ist die aktive Liste
leer, der Eintrag liegt in der stillgelegten Liste, `memory_report` zählt ihn nicht, und
Wiederherstellen bringt ihn zurück.

Kein Fehler gefunden, nichts geändert.

Aufräum-Notiz für mich selbst: Nach `dbus-run-session`-Läufen bleiben Portal-Prozesse
(`xdg-desktop-portal`, `-kde`, `ksecretd`, `dbus-daemon`) mit dem Test-Datenverzeichnis in der
Umgebung zurück und legen `data/kwalletd` immer wieder an — das Verzeichnis lässt sich erst löschen,
wenn diese Prozesse beendet sind. `pkill -f` traf dabei auch die eigene Shell, weil deren
Befehlszeile den Suchbegriff enthielt; richtig ist, die PIDs über `XDG_DATA_HOME` im
`/proc/<pid>/environ` zu bestimmen und einzeln zu beenden.

## 2026-11-26 01:00 — Punkt 4: Git-Panel (Status, Diff, Stage, Commit) — bestanden

Wegwerf-Repository unter `/tmp` mit einem Commit, einer geänderten und einer unversionierten Datei.
Die App lief mit einer Kopie der Datenbank in einem eigenen Datenverzeichnis.

- **Status**: `GIT · 7de3911`, dann „NICHT GESTAGED 1 · M a.txt" und „UNVERSIONIERT 1 · ?? b.txt" —
  dieselben zwei Einträge, die `git status --short` im Repository zeigt, samt Kurz-Hash des HEAD.
- **Diff**: Auswahl von `a.txt` zeigte den vollständigen Patch (`-line two` / `+line two changed`);
  Abgleich mit `git diff` stimmt zeichenweise.
- **Stage**: „Alles stagen" verschob beide Einträge nach „GESTAGED 2", `git status` im Repository
  zeigte `M  a.txt` und `A  b.txt`. Einzelnes „Stagen" und „Unstagen" funktionieren ebenfalls.
- **Commit**: Nachricht im Feld `Commit-Nachricht`, „Committen" schrieb `[main 202910d] QA: commit
  aus dem Panel, 2 files changed, 2 insertions(+), 1 deletion(-), create mode 100644 b.txt`, das
  Feld leerte sich, der Arbeitsbaum war danach sauber — bestätigt mit `git log`/`git status`.
- **Nach einer externen Änderung** zeigt ein erneutes Öffnen des Tabs den neuen Stand (`M a.txt`);
  der Knopf „Aktualisieren" lädt ebenfalls neu.
- **Ordner ohne Repository**: Der Ordner hatte kein `.git`; das Panel zeigte **„Kein
  Git-Repository angelegt."** Die Backend-Meldung ist der Code `no_git_repository`, den die
  Oberfläche in den übersetzten Satz übersetzt. Ein Unterordner eines Repositories verhält sich
  genauso (kein Repository „von oben" erben).

Kein Fehler gefunden, nichts geändert.

Aufräum-Notiz: Beim Wechsel zwischen Testläufen überlebte eine DSIDE-Instanz das Beenden und hielt
den Brücken-Port; die nächste Instanz konnte ihn nicht binden (`test bridge: cannot bind … os error
98`) und ich habe dann die *alte* Instanz abgefragt — das sah nach einem falschen Workspace aus, war
aber mein Testfehler. Prüfregel: vor jedem Start `ss -tlnp | grep <port>` und `pgrep -x DSIDE`.

## 2026-11-26 02:00 — Punkt 5: Vorschau (CSS, Bild, PDF, fehlendes Asset) — bestanden, mit einem Fix

Testseite im isolierten Workspace: `index.html` mit relativem Stylesheet, einem PNG, einem
verlinkten PDF **und** einem absoluten Skriptpfad `/js/app.js`, der bewusst ins Leere zeigt.
Vorschau-Server über den echten Befehl `preview_start` gestartet.

- `/` und `/index.html` → `200 text/html`, 330 Bytes.
- `/assets/style.css` → `200 text/css`, 104 Bytes; mit `/usr/bin/cmp` byte-gleich mit der Datei.
- `/assets/logo.png` → `200 image/png`, 77 Bytes; byte-gleich.
- `/doc.pdf` → `200`, 193 Bytes; byte-gleich.
- `/js/app.js` → `404`. Die Seite fragt es an, der Server hat es nicht — genau der Fall, für den
  die Warnung gebaut wurde.
- Pfad-Ausbruch (`/../../etc/passwd` und die kodierte Form) → `404`, nichts wird ausgeliefert.
- Im echten Browser-Fenster gelesen: `title "QA-Vorschau"`, `loading: false`, Text „Vorschau-Test
  PDF", und die Asset-Liste enthält **genau** die drei Anfragen der Seite, inklusive des fehlenden
  `/js/app.js` (Typ `script`). `missing_assets` daraus ist die Liste, die in der Warnung steht; der
  Unit-Test `assets_beyond_the_root_are_reported_as_missing` deckt den Wortlaut-Pfad ab.

**Fund und behoben:** `/doc.pdf` kam als `application/octet-stream` — `mime_for` kannte `pdf` nicht.
Eine Seite, die ein PDF einbettet (`<embed src="doc.pdf">`), wird dadurch heruntergeladen statt
angezeigt. Ein Zweig `"pdf" => "application/pdf"` ergänzt, der Test `the_mime_keeps_pages_and_styles_typed`
prüft jetzt auch `doc.pdf` und `DOC.PDF` (Großschreibung), im neu gebauten Paket liefert der Server
`application/pdf` mit unveränderten 193 Bytes.

Was dieser Lauf **nicht** zeigt: den fertigen Warntext, den der Begleiter im Werkzeugergebnis liest.
Der entsteht im `preview`-Werkzeug, und das braucht einen Modellzug. Belegt sind die Zutaten: die
angefragten Pfade, die fehlende Datei, ihr 404 und die Funktion, die sie benennt.

## 2026-11-26 03:00 — Punkt 6: Terminal-Panel — bestanden

Debug-Build, Kopie der Datenbank, eigener Arbeitsordner mit einer Datei `marker.txt`.

- **Öffnen**: Panel erscheint, die Shell startet **im Arbeitsordner** — die Prompt-Zeile zeigt
  `<workspace>`, ebenso die Statuszeile unter dem Terminal.
- **Befehl und Ausgabe**: `cat marker.txt` → `hello-from-the-workspace`, wie die Datei.
- **Echte Tastatureingabe**: Text über das Eingabefeld von xterm getippt (`echo typed-by-input`),
  die Zeichen erscheinen in der Shell, Enter führt sie aus, Ausgabe `typed-by-input`.
- **Prozessende**: `exit` beendet die Shell, das Panel schreibt „[Prozess beendet.]" und lässt den
  bisherigen Verlauf stehen.
- **Neu starten**: neue Shell, der Beendet-Hinweis verschwindet, `pwd` antwortet mit dem
  Arbeitsordner — der Neustart erbt also das Arbeitsverzeichnis.
- **Aufräumen beim Beenden der App**: `sleep 300` im Terminal gestartet, danach die App mit
  `SIGTERM` beendet — der `sleep`-Prozess war mitgegangen (keine Waise übrig).

Kein Fehler gefunden, nichts geändert.

## 2026-11-26 04:00 — Punkt 7: Projektwechsel und relative Pfade — bestanden

Zwei Projektordner unter einer Projektbasis, Kopie der Datenbank, App auf Projekt A gestartet.

- **Projektwechsel über die Seitenleiste**: Projekt B gewählt → Arbeitsordner der App wechselt auf
  B (`settings.workspace` in der Datenbank), und weil es in B noch keinen Thread gab, legt die App
  einen neuen dort an. Die vier alten Threads bleiben in A. Das ist die dokumentierte Absicht
  („ein Projektwechsel öffnet den neuesten Thread des Projekts, oder startet einen").
- **Aktiver Thread wird neu gebunden**: Über Einstellungen → Allgemein → Aktives Projekt auf A
  umgestellt, während der offene Thread in B lag. Danach: `settings.workspace` = A **und** die
  Sitzungszeile des offenen Threads = A. Beides zusammen, wie gefordert.
- **Relativer Pfad in der Sitzung**: `workspace = '.'` in der aktiven Sitzung eingetragen, neu
  gestartet. Logzeile: `ui: session <id>: replaced workspace "." with "<workspace>"`, danach steht
  der absolute Pfad in der Datenbank. Der Thread wird repariert, nicht verworfen.
- **Relativer Pfad in den Einstellungen**: `workspace = '.'` gespeichert, neu gestartet. Danach
  steht dort der Ordner des offenen Threads (A) — ein Punkt aus den Einstellungen überlebt keinen
  Start, und der offene Thread entscheidet, wie im Startcode kommentiert.

**Beobachtung, die ich hier nicht messen kann (nach `TODO.md` unter „Found by QA"):**
`samePath` in `src/lib/projects.ts` vergleicht Pfade ohne Rücksicht auf Groß-/Kleinschreibung, und
`groupByProject` gruppiert nach dem rohen Pfad. Windows-Pfade sind aber nicht case-sensitiv; zwei
Schreibweisen desselben Ordners (`C:\Users\…\Proj`, `c:\users\…\proj`) würden dort als zwei
verschiedene Projekte gelten. Im selben Repo macht `plugins::path_key` es richtig (Kleinschreibung
auf Windows) — zwei Konventionen nebeneinander. Auf Linux nicht prüfbar; deshalb als Beobachtung
notiert, nicht als Befund.

Testfehler meinerseits, der Zeit gekostet hat: Es gibt **zwei** Ordner-Dialoge (Arbeitsordner und
Projektbasis) mit demselben Knopf-Titel „Ordner wählen". Ich hatte zuerst die Projektbasis geöffnet
und mich über „der Wechsel wirkt nicht" gewundert — die Basis ist bewusst nur eine Listenquelle. Der
Arbeitsordner-Dialog ist der, dessen Knopf einen Schwester-Knopf „Ordner neu laden und den
geöffneten Thread daran binden" hat.

Aufräum-Notiz zu diesem Lauf: Zwei leere Verzeichnisse aus den Läufen von 22:00 und 23:00
(`/tmp/…/data/kwalletd`) kommen wieder, sobald man sie löscht, obwohl kein Prozess sie offen hält
(alle `/proc/*/fd` durchsucht). Sie sind 0 Byte groß und verschwinden mit dem nächsten Neustart des
Rechners; seine eigene `kwalletd`-Instanz ist es nicht (deren Arbeitsverzeichnis ist sein
Home-Verzeichnis). Ich lasse sie stehen, statt an seinen Portal-Diensten zu drehen.

## 2026-11-26 05:00 — Punkt 8: Erscheinungsbild und Schriftgröße ohne Neustart — bestanden, mit einem Fix

Kopie der Datenbank, Ausgangslage dunkel / 13 px.

- **Hell**: Klick auf die Karte → `data-theme="light"`, `color-scheme: light`, Hintergrund
  `rgb(255,255,255)`, Text `rgb(45,45,45)` — sofort, ohne Neustart.
- **Dunkel**: zurück auf `rgb(30,30,30)`, `color-scheme: dark`.
- **System**: folgt der Systemeinstellung (hier dunkel, `prefers-color-scheme: dark` = true).
- **Schriftgröße**: Regler auf 18 → `--reading-font-size: 18px`, die Absätze im Chat messen
  tatsächlich 18 px; auf 11 → 11 px. Die Zahl daneben zeigt den Wert mit (`18 px`).
- **Neustart**: `appearance = "system"`, `fontSize = 18` in der Datenbank, nach dem Start wieder
  `data-theme="dark"` und `--reading-font-size: 18px`.

**Fund und behoben (im Code gelesen, nicht am laufenden System gemessen):**
`resolvedTheme` ist ein Vue-Computed und hing nur an `settings.appearance`. `prefersDark()` las
`media.matches` — eine einfache, nicht reaktive Eigenschaft. Der `change`-Listener rief `applyTheme`
auf, das den **zwischengespeicherten** Wert des Computeds zurücklas. Im System-Modus hätte die App
also den Systemwechsel nicht mitbekommen: der erste Wert bleibt für immer stehen, bis jemand die
Darstellung erneut auswählt. Behoben, indem die Systemeinstellung in einem `ref` liegt
(`prefersDark`), das der Listener setzt — damit hängt das Computed an einer reaktiven Quelle und der
Watcher läuft. Nach dem Fix sind alle drei Modi erneut geprüft, unverändert richtig.

**Nicht gemessen:** der Systemwechsel im laufenden Betrieb. Das Betriebssystem-Theme lässt sich aus
dem Webview nicht umschalten, und das `MediaQueryList`-Objekt, das die App hält, ist vom Test nicht
erreichbar (`window.matchMedia(…)` liefert jedes Mal ein neues Objekt — geprüft). Der Fix ist also
durch Lesen und den Typencheck belegt, nicht durch einen Lauf.

## 2026-11-26 06:00 — Punkt 9: Alle sechs Sprachen — bestanden

Kopie der Datenbank. Sprachwähler auf der ersten Einstellungsseite (Deutsch, English, 简体中文,
Русский, Français, Español).

Für jede der sechs Sprachen: umgeschaltet, den Wechsel **bestätigt** (`document.documentElement.lang`
und der Wert im Wähler müssen der Sprache entsprechen, sonst bricht die Prüfung ab), dann alle zehn
Einstellungsseiten geöffnet und den sichtbaren Text auf rohe Schlüssel geprüft. Ergebnis: zehn
Seiten je Sprache, **kein** roher Schlüssel. Die Beschriftungen sind durchgehend übersetzt, auch
die Navigation (z. B. `常规 · 键盘快捷键 · 记忆 · 伙伴 · 账户与模型 · 策略 · 插件 · 诊断 · 关于`).

In der Hauptansicht (zh-Hans) ebenfalls sauber: Werkzeugleisten-Titel (`收起侧边栏`,
`切换会话`, `在浏览器中打开` …) und der Composer-Platzhalter (`输入消息… (/ 为命令)`).

Die Sprache überlebt einen Neustart. Sie liegt in `localStorage` (`ds-ide.locale`), nicht in der
Einstellungstabelle — beobachtet, nicht bemängelt: sie gehört damit zur Installation, nicht zur
Datenbank, und wird nicht mit einer kopierten Datenbank auf einen anderen Rechner getragen.

**Zwei Dinge, die ich dabei gelernt habe, und die in den bisherigen Läufen falsch hätten laufen
können:**

1. **Ein Fund war keiner.** Der erste Durchlauf meldete den rohen Schlüssel
   `settings.general.modeEverydayTitle`. Er stand im **Text einer gespeicherten Erinnerung** — ein
   Eintrag, der über unübersetzte Schlüssel spricht. Gespeicherter Inhalt ist Datenmaterial, keine
   Oberfläche; ein Scan muss ihn ausschließen.
2. **Die Sprachumschaltung war zwischenzeitlich gar nicht geprüft.** In einem Zwischenlauf war der
   `select` nicht der Sprachwähler (die Einstellungsseite stand auf einem anderen Panel), die
   Sprache blieb Russisch, und „kein roher Schlüssel" war damit wertlos. Erst nach dem Zurückgehen
   auf die erste Seite und einer Abbruchbedingung (Wechsel muss ankommen) ist der Nachweis echt.

Zur Behauptung in jener Erinnerung („4 deutsche Reste in zh-Hans, darunter
`settings.general.modeEverydayTitle`"): heute nicht mehr wahr. `check:i18n` meldet keine Warnung,
`modeEverydayTitle` ist `用于日常工作`, und eine Suche nach Werten ohne chinesische Zeichen mit drei
oder mehr lateinischen Wörtern findet im chinesischen Katalog nichts. Die Notiz ist veraltet — ein
Fall für den Gedächtnis-Check, keine Code-Änderung.

## 2026-11-26 07:00 — Punkt 10: Turn-Diff und Rücknahme — bestanden

Ohne Modellzug gibt es keinen echten Turn. Für diesen Punkt habe ich deshalb **genau die Zeilen
eingefügt, die ein Zug schreibt** (`file_versions` mit `turn_id`, `origin = edit` bzw. `write`) und
den Zustand danach auf der Platte hergestellt: eine geänderte und eine neu angelegte Datei, dazu
eine unberührte als Kontrolle.

- **Diff**: `turn_diff` liefert `turnId`, `canUndo: true` und beide Dateien mit dem Stand davor und
  danach (`edited.txt`: „line two" → „line two changed by the turn"; `created.txt`: leer und
  `existedBefore = false` → „brand new file"). Das Panel „Änderungen" zeigt beide mit „neu" bzw.
  „Bearbeiten" und den Knopf „Zug zurücknehmen".
- **Rücknahme**: ein Klick — `edited.txt` steht wieder auf „line two", `created.txt` ist **entfernt**,
  `untouched.txt` unberührt. Das Panel meldet danach „Dieser Zug ist bereits zurückgenommen",
  `canUndo` ist `false`.
- **Die Rücknahme ist selbst rückholbar**: sie schreibt eine eigene Sicherung (`origin = revert`,
  id 1175). Deren Inhalt ist der Stand nach dem Zug; ein `file_revert` darauf stellt ihn wieder her
  („line two changed by the turn"). Eine Rücknahme, die sich nicht zurücknehmen lässt, wäre keine.
- **Schutzregel**: Nach einer späteren Änderung an einer Datei des Zuges verweigert `turn_revert`
  mit `…/created.txt changed after this turn; use the file history` — statt stillschweigend fremde
  Arbeit zu überschreiben. Der Wortlaut der Sicherung bestätigt die Absicht aus dem Code
  („der aktuelle Stand wird gesichert").

Kein Fehler gefunden, nichts geändert.

Zwei Anmerkungen für den nächsten Leser: Der Diff entsteht aus dem **letzten** Turn der Sitzung
(`latest_turn_id`), nicht aus einem wählbaren. Und die Kontrolle über die Oberfläche braucht ein
Panel, das nur existiert, wenn es Dateiänderungen gibt — ohne die eingefügten Zeilen wäre der
Knopf gar nicht da.

---

## Alle zehn Punkte geprüft — 2026-11-26 07:00

Sitzungen, Suche, Erinnerungen, Git-Panel, Vorschau, Terminal, Projekte, Erscheinungsbild,
sechs Sprachen, Turn-Diff und Rücknahme. Sieben ohne Befund, drei mit einem Fund: ein fehlender
`application/pdf`-Typ (behoben), ein System-Theme, dem die App nicht folgte (behoben), und ein
Suchtreffer in einem archivierten Thread, der ohne Titel öffnet (offen, `TODO.md`).

Was diese Läufe **nicht** zeigen: den Begleiter selbst. Kein Modellaufruf, also kein Urteil über
die Qualität seiner Arbeit — dafür gibt es `docs/companion-checks.md` und den Nutzer.

---

## 2026-11-29 — Fund nachgeprüft: Suchtreffer im Archiv — bestanden, behoben

Der am 25.11. offen gelassene Fall (ein Treffer in einem archivierten Thread öffnete den Verlauf,
aber Kopfzeile und Seitenleiste blieben leer) ist entschieden und gebaut. Die Entscheidung: Die
Suche findet archivierte Threads weiterhin — dafür ist ein Archiv da —, der Treffer trägt das
Abzeichen „Archiviert", und das Öffnen holt den Thread zurück (`session_archive` mit `archived:
false`, dann `sessions_list` neu laden). Erst dadurch hat die Kopfzeile einen Titel, denn sie
liest den aktiven Thread aus der Liste, und die enthält Archiviertes nicht.

Nachgeprüft im Debug-Build gegen eine Kopie der Datenbank: Suche nach einem Wort aus dem Titel
ergab genau einen Treffer mit den Abzeichen „Sitzung" und „Archiviert". Ein Klick schloss den
Dialog, lud 24 Nachrichtenzeilen, die Kopfzeile zeigte „Unheimliche Begegnung der vierten Art",
die Seitenleiste einen aktiven Eintrag, und in der Datenbank stand `archived = 0` für genau diese
Sitzung. Kein anderer Datensatz wurde angefasst.

Der Rust-Test `search_finds_sessions_and_messages` prüft jetzt zusätzlich, dass ein Treffer den
Archiv-Zustand meldet (`archived` im `SearchHit`), für Titel- und Nachrichtentreffer.
