# Open work

What is left, in the order I would do it. `PROGRESS.md` is the record of what happened;
this file is the list of what has not.

## The scope, decided 2026-11-25

Written down because it is the question that kept producing new work. Between 0.6.3 and 0.6.7
every release added a capability, and the one thing the product is judged by — how well the
companion does the work — was never measured.

**In:** the chat with one companion that reads and writes files, runs allowed commands, browses,
renders previews, remembers and verifies; projects with threads; settings that keep what they
promise.

**Out until further notice:** a plugin store, an MCP client, a release reviewer, several windows in
one process. Not because they are bad ideas — because an empty mechanism is not a feature, and the
time belongs to the companion.

**Then:** freeze. 0.6.7 plus the companion round, checked properly, and then the package for
DeepSeek. Seven weeks without a handover is not a schedule, it is a pattern.

## Done in the companion round (2026-11-25)

- **The tool descriptions are the half of the prompt nobody looks at.** Eighteen were a single
  sentence; each now names what the tool does, when to use it instead of its sibling, an example
  call and the limit that exists in the code. A test refuses anything under 60 characters.
- **The persona is fifty prohibitions and almost no procedure.** A new section, "How you approach a
  task", adds the order — look, say what you understood, smallest change, work the plan, verify,
  ask once, stop when done. Every tone rule is untouched on purpose.
- **There was no way to tell whether any of it helped.** `docs/companion-checks.md` holds ten
  concrete tasks with what a good and a bad answer look like, scored before and after. It is still
  unmeasured: that needs ten real conversations and the user's judgement.

## Done: the ten companion checks (2026-11-29)

Ten tasks, ten fresh threads, one model, one permission stage, in a debug build against a copy of
the database. Nine are `erfüllt`; task 7 ("make the page prettier") is `teilweise` — the change
came before the explanation, which is the one place a stricter "say what you understood first"
rule would have caught. The table and what else the runs showed are in
`docs/companion-checks.md`; there is no "before" column, because the prompt change predates the
first measurement, and a number invented for it would be worse than an empty cell.

The check that was worth the most: a project with an intentionally empty test script. The
companion refused to call it green, quoted why, and asked for a real build — then, on a real
crate, forced a recompilation and quoted compile output, test results and both exit codes.

**Decided:** ship. 0.6.10 carries the companion round, the plugin round, the checks and the
repairs below; the package for DeepSeek follows the release.

## Done: the ten technical checks (2026-11-25/26)

`docs/qa-log.md` holds the runs, one per hour, each in a debug build against a copy of the
database: archiving and restoring a thread, history search, memories, the git panel, the preview
servers's assets, the terminal, project switching, appearance and reading size, all six languages,
and the turn diff with its undo. Seven found nothing; three found something — a missing
`application/pdf` MIME type and a system theme the app did not follow were fixed, and one search
behaviour is recorded below as a decision, not a defect.

These check the machinery, not the companion. Whether it works *well* is still the open question,
and it needs a model call and a judgement — see `docs/companion-checks.md`.

## Found in daily use (2026-11-27)

- **The companion works bash-heavy — counted, and addressed in the descriptions.** In 285 `bash`
  calls of a real thread: 121 were `env -u PYTHONHOME -u PYTHONPATH python3 -c …` (a wrapper for a
  failure that no longer exists — the bundle sets neither variable), 45 shell `grep` and 42
  `sed -n '…p'` were file reading that `read`/`grep` do in one round each; only 36 `cargo` and 23
  `git` were the legitimate work. The descriptions of `bash`, `read` and `grep` now say both things.
  Unmeasured: whether it changes the model's habit. `docs/companion-checks.md` is the yardstick.
- **The round ceiling now has a checkpoint** (two budgets of 24 rounds and a final round without
  tools, see PROGRESS §142). Raising the number itself is not needed any more: the ceiling grants
  twice the work and ends with a hand-over instead of a cut.

## Found by QA, now fixed (0.6.10)

Both were decisions before they were code; both were decided and built in this round.

- **A search hit in an archived thread opens without a title.** Decided: search keeps finding
  archived threads — that is what an archive is for — and the hit says `Archiviert`. Opening it
  restores the thread (`session_archive` with `archived: false`, then reload the list), which is
  what gives the header a title and the rail an entry. Verified in the debug build; the Rust test
  now checks that a hit carries the archive state. See `docs/qa-log.md`, 29.11.
- **Two conventions for comparing paths.** Now one rule, applied in both languages: trailing
  separators go, and a path spelled the way Windows spells one (drive letter or UNC prefix) is
  compared without case. `src/lib/projects.ts` (`pathKey`/`samePath`/`groupByProject`),
  `plugins::path_key` and the plugins panel use it. The rule follows the path, not the machine, so
  it is the same in a plain `vite build` and testable on Linux — `scripts/check-projects.mjs` runs
  in `pnpm build`, and `path_keys_fold_case_only_for_a_windows_spelling` in Rust.

## Found in daily use (2026-11-30)

- **An update in place is invisible to the running process.** The AppImage on disk was replaced with
  0.6.10 while a process started three days earlier kept running the old binary from its own FUSE
  mount. Because of the single-instance lock, starting the new package only raises the old window —
  so the update needs a real quit from the tray and a fresh start, and nothing in the UI says that.
  The title-bar hint only says "a newer release exists" and opens the release page, which is the
  wrong advice for someone whose file is already updated. Small fix, not built: compare the running
  image's start time with the file's mtime and say "updated on disk — restart to finish it".
- **A zsync updater downgrades a local build.** zsync compares bytes, not versions: a local build
  whose `LDAI_UPDATE_INFORMATION` points at `latest` gets synced to the newest release — observed as
  0.6.9 → v0.6.8. Anyone building locally should not put that file in an updater, or should build
  without the update pointer. Worth a line in the packaging notes; not a code change.

## Found in daily use (2026-12-05)

- **An imported conversation rendered nothing, and `anchor` was not the cause.** The thread was in
  the database with 8 233 messages and the app opened it (the timeline component received the
  right session key) — but it projected **zero rows**. A hypothesis from a sibling instance said
  the `anchor` field was missing and a backfill migration had skipped the session. Measured and
  rejected: the renderer bundle contains **no** read of `message.anchor` (the 3 359 `.anchor` hits
  are CodeMirror selection anchors), there is no anchor backfill migration in the backend, and
  anchor coverage simply tracks "written by DeepVibe" vs "imported" — the older imported thread has
  99 % only because the app wrote its anchors during later turns.

  The real cause is one field: DeepVibe's tool part is
  `state: {status, input, output, title, metadata, time: {start, end}}`; Kilo writes
  `state: {status, input, output, title, startedAt, completedAt}`. With `startedAt`/`completedAt`
  the projection yields **0 rows for the entire session** — not just for those parts. Proven by
  bisection on a copy: 60 messages with no parts → 2 rows; with `text` only → 19; with `reasoning`
  only → 54; with `tool` only → **0**; `tool` with `time` and lowercase names → 20 532 rows;
  `tool` with capitalized names but `startedAt` → still 0. So `time` is the field that matters and
  the tool-name casing is cosmetic.

  Fixed in the live store (9 271 parts rewritten, backup
  `session-db-vor-toolfix-…sqlite`), verified by rendering the repaired copy: 20 569 rows, the
  oldest reachable (row 2 after scrolling up). The importer is a skill now
  (`~/.deepvibe/skills/import-kilo-history/`) and writes `time` from the start.

## Done in 0.6.5 (published 2026-11-15)

- **One instance.** A second start raises the existing window instead of adding a copy; seven of
  them sat in the task bar at once, each with its own tray icon on the same database.
- **A read failure is not an empty database.** Settings are read with twelve attempts (~4 s); a
  final failure shows a banner and writes nothing, instead of greeting an existing installation
  with the first-start dialog and then overwriting its values with defaults.
- **Onboarding and shutdown write immediately** (`flushSettings`, plus a flush when the window is
  hidden), and every failed `settings_set` lands in the log.
- **Boot steps are independent.** A failing keyring read no longer costs the sessions, the file
  tree and the history — each step logs `ui: init: <step> failed: …` and the rest continues.
- **A stored `.` no longer comes back.** `adoptSessionWorkspace` re-binds the session to the real
  folder instead of adopting the relative path; `activateProject` and `bindActiveThread` refuse
  relative paths. Proven by reproducing the Windows state on a copy.
- **Two start-up log lines**: `data: <path> (<os>)` and `settings: read <n> keys, firstRun=…`,
  which are what make a report from a machine I cannot see answerable.

## Wanted, needs a decision: the persona's end-of-turn rules (2026-12-01)

§154 in PROGRESS.md has the comparison. The short version: the companion reports what it did not
do because the persona tells it to ("Report faithfully: … what you skipped, what you did not
verify"), and nothing tells it to finish instead. DeepVibe's prompt has that rule and four others
we lack. This is the proposed patch — exact text, nothing applied yet.

**1. Replace the report mandate** (in "How you work")

> Report faithfully, in two sentences at most: what works, and what is verified. Anything you did
> not do is worth a sentence only when it changes what the user does next — if it was work you
> could have done, do it before you report.

**2. Add the closing rule** (end of "How you work")

> Before you end the turn, read your last paragraph. If it is a plan, a list of next steps, or a
> promise about work you have not done — "I'll…", "let me know if…" — do that work now. End when
> the task is done or when you need an answer you cannot get any other way.

**3. Add "act, don't re-derive"** (start of "How you work")

> When you have enough to act, act. Do not re-derive what the conversation already established,
> re-open a decision the user has made, or describe options you will not take.

**4. Add the parallel rule** (to "Tools")

> Independent lookups belong in one round: several `read`, `grep` or `bash` calls in one answer.
> Wait only when the next call needs the previous result.

**5. Add the deferred-feature rule** (to "How you approach a task", near "smallest change")

> A feature the user postponed stays postponed. Note it in one line and move on; do not build it,
> not even half of it.

**6. Promote the answer shape** (a short section of its own, before "Tools")

> ## How to write the answer
> Lead with the outcome: the first sentence answers what happened or what you found. Then only
> what the reader needs to trust it. No running commentary about your own process, no inventory of
> errors you already fixed, no technical detail that does not change a decision. A short answer
> that is complete beats a long one that is thorough.

**7. Condense the honesty block** from eight lines to four, keeping every operative rule
("nothing comes from nowhere", no "done" without the tool result, quote or omit numbers, correct
yourself once). The dropped lines are the rhetoric around them — "A plan is not a result" and the
sub-bullets can fold into one sentence each.

Why this needs his word: it changes how the companion talks and when it stops, and that is the
product's character, not a bug fix. The measurement is `docs/companion-checks.md` — run the ten
tasks before and after, the same model and permission stage.

## Ready, small, no design needed

- **Drag & drop for images — noted 2026-12-01, not built.** There is no `drop`/`dragover` handler
  anywhere in the frontend, so a file dragged onto the window is not attached. Small and
  self-contained — the same attach path the paste handler uses, plus a drop zone that is visible
  only while a drag is over the window. Worth doing with it: dropping a file that is *not* an image
  as its path in the composer, which is what people reach for when they drag a log file in.

  Deliberately **no cap on the number of attachments** — measured: 23 pictures in one message are
  accepted by the composer, and nothing in the code limits the count. Each becomes its own
  `image_url` part. What is *not* measured is whether a request with that many images is accepted
  by the provider; a payload limit would surface there, not here.

  **Paste was repaired on 2026-12-01** (0.6.11): a picture copied in a file manager arrives as a
  `file://` URI that WebKit only inserts as text, so `clipboardData.files` was empty and the paste
  looked like it had done nothing. The field now lifts the URI out, reads the file through
  `attachment_read` (images only) and attaches it; anything refused says why. A clipboard *bitmap*
  pasted fine before and still does (measured with `wl-copy --type image/png`, 10.8 MB) — the
  report of a failing screenshot paste could not be reproduced here, so a real Ctrl+V from
  Spectacle is still unverified.

## Done in 0.6.3 (published 2026-11-13)

- **Desktop categories.** `bundle.category = DeveloperTool` — without it both the AppImage and
  the `.deb` carried `Categories=` empty, and KDE put the app in no menu branch at all. Confirmed
  on the actual desktop: DS.IDE appears under "Entwicklung".
- **A dead `.desktop` file no longer counts as an installed editor.** The PATH branch checked
  executability, the desktop branch trusted the file; a launcher left behind by a removed
  program appeared in the picker and failed on every click.
- **The path refusal names the real problem.** An allowed program missing from PATH is refused
  when called by path — correctly — but the message used to talk about a rule that was not the
  issue. It now names the program, says it is allowed, and says whether the file exists.
- **An expired question ends the turn** (`stop_reason: no_answer`) instead of letting the model
  decide without the user.
- **The AppImage can update itself.** `LDAI_VERSION` and `LDAI_UPDATE_INFORMATION` go into the
  build (they reach linuxdeploy through the environment, so no repacking), and
  `scripts/appimage-zsync.sh` writes the `.zsync` control file next to the package; CI uploads it
  with the release. Measured on a local 0.6.2 build: `.upd_info` carries
  `gh-releases-zsync|modestcoders-com|dside|latest|DS.IDE_*_amd64.AppImage.zsync`, the embedded
  `.desktop` carries `X-AppImage-Version=0.6.2`, and the control file has `Filename`, `MTime`,
  `URL`, `SHA-1`. **Proven end to end 2026-11-15:** Shelly offered `v0.6.5` for an installed
  `v0.6.2`, performed the update, and the result appeared in the menu marked as a new installation
  under "Entwicklung".

## Done in 0.6.6 (published 2026-11-16)

- **"Sign out" says what it does.** The menu entry is called "Abmelden", but it deletes the API key;
  the confirming step now reads "API-Key löschen" and the entry carries a hint saying where to put
  the key back. Found on the first Windows run with 0.6.5 — as a joke, which was fair.

- **An update hint inside the app.** `update_check` compares the running version with the newest
  GitHub release (numerically — `0.6.10` beats `0.6.9`), the title bar shows a small green
  "Update x.y.z" chip when there is something newer, and a click opens the release page in the
  system browser. It never installs anything itself, never blocks the start, stays silent when
  the check fails, and caches its answer for six hours. Proven in a packaged build with a
  temporarily lowered version; the click itself was not triggered (it opens a browser).

- **Three findings from the IDE, all fixed.** `preview` now names the assets it could not serve
  (a bundle with absolute paths renders empty and says nothing), the size note no longer blames the
  minimum when the window simply had not taken the new size, and a screenshot's picture is attached
  *after* all tool results of its block — it used to be pushed between them, which the provider
  rejects, so the companion was told an image would follow and never saw one.

- **Six findings from daily use, all addressed.** The chat no longer shatters into word
  fragments with a "thinking" fold between each (a model that thinks in passes sends interleaved
  deltas; reasoning is now one block at the top, and stored conversations are merged on load).
  `PYTHONHOME`/`PYTHONPATH` pointing into a bundle are stripped from child processes like
  `LD_LIBRARY_PATH` — though our own AppImage never set them. `2>&1` is a file descriptor, not a
  file, so `cargo test 2>&1 | grep …` works now. `sed`, `awk`, `jq`, `test`, `cmp`, `xxd`,
  `base64`, `sha256sum`, `md5sum` joined the default allowlist — and an untouched old list migrates
  to it automatically, while a customised one is left alone. The `timeout_ms` ceiling went from ten
  to thirty minutes, and the refusal message from five lines to two. `rm` and `cp` stay out of the
  defaults on purpose: one deletes, the other overwrites; whoever needs them adds them in Policies.

## Wanted, needs a decision (not a defect)

- **Several windows in one process.** Since 0.6.5 a second start raises the existing window
  instead of adding a copy — that is settled and confirmed on Windows. What is still open is the
  other direction: *one* process that shows several windows, one per project, so the task bar
  lists a single application. That is a multi-window architecture (shared state, one tray icon,
  a window per project in the rail) and a product decision, not a defect.
## Done in 0.6.7 (published 2026-11-19)

- **Extra program folders (decision C).** The companion can be told where to look for a program
  that is allowed by name but lives outside the system path — nvm, pyenv, rustup, Homebrew, Scoop.
  One folder per line under Policies; the list is trimmed and de-duplicated as it is typed, because
  an empty `PATH` segment means "the current directory" to a shell. The allowlist still decides
  *what* may run; this only decides where a name is looked for.
- **A missing program says why.** An allowed program that cannot be found now names itself and
  points at that setting, instead of the shell's bare `command not found` — the rustup case:
  allowed, installed, invisible.
- **`app_ready`.** Set as the last statement of `setup`; the interface waits for it before touching
  the database or the keyring, which closes the Windows start-up race. The retries stay, so a bug
  in the flag cannot cost the configuration again.
- **The verifier may read.** A fixed list of read-only programs, `git` limited to its reading
  subcommands, a deny-list for flags that write (`-delete`, `-exec`, `--output`, `git branch -D` …).
  Anything unclassified does not run, and the verifier then reports that it could not check. It
  also runs in Plan mode now: reading is exactly what that mode permits.
- **Two things the packaged run caught.** The new default list named `cmp` twice — one chip per
  entry, so removing it would have removed both; now 79 entries, each once. And the list migration
  ran before the watcher existed, so it was only written at the next unrelated change; it now
  writes its result immediately, once.

## Done in the plugins round (in the working tree, 2026-11-25)

- **Plugins with code, and notes without any.** A folder in `plugins/` with a `plugin.json` is a
  plugin; an optional `entry` program speaks the same JSON-RPC over stdio the MCP client will use.
  Tools are exposed as `plugin__<id>__<tool>` — the prefix so a foreign tool is recognisable, the
  split done against known ids so an underscore in a tool name is not ambiguous. The manifest
  decides the surface: a server offering more than its manifest names is refused.
- **Per project, and immediate.** The switch in the new Settings → Plugins panel applies to the
  folder the thread runs in; off removes the tools from the next turn and leaves the files alone.
  The panel shows id, version, author, the exposed names, the path and a fingerprint of the
  program.
- **"Test" without a conversation.** A button starts the server once and lists offered vs.
  allowed vs. missing — the only way to check a plugin without spending a model call.
- **Notes reach the prompt.** `SERVER.md` of an enabled plugin is appended under a heading that
  says it came from the plugin's authors and cannot change the rules. A notes-only folder needs no
  program.
- **Same gate as `bash`.** First use in a session is confirmed, later calls are not; read mode
  offers none, and everyday mode loses them together with the shell.

132 tests, `vue-tsc`, i18n (555 keys) and `check:private` are green. A real model turn with a
plugin tool is still unproven — that needs a conversation.

## Specs written, waiting for the go-ahead

Each one is a page in `docs/specs/`. The decisions are taken; what remains is the order.

- **A store for plugins is out of scope for now, and the decision stands.** When there is a reason
  for one, the shape is: a single repository with a `marketplace.json` and a SHA-256 per entry,
  which is what ZCode does. Borrowing *their* store is not the same thing: their 58 entries are
  skill bundles (markdown plus scripts) with a manifest we do not read, some with MCP servers and
  a pre-write hook system DS.IDE does not have.

- **MCP client** — `docs/specs/mcp-client.md`. Tool names are `mcp__<server>__<tool>`: double
  underscore so a name with a single one cannot be misread, and the `mcp__` prefix so an external
  tool is distinguishable from a built-in one at a glance. Dashes and dots are normalised away —
  readable for people, fragile for the tool-name grammars models are held to. stdio only;
  configuration is a 0600 JSON file the user writes.
- **Read-only `bash` for the verifier** — `docs/specs/verifier-readonly.md`. **Built.** A fixed list of
  programs, no redirection, a deny-list of flags (`-delete`, `-exec`, `git branch -D`, `--output`
  …), workspace only. Anything unclassified does not run, and the verifier then reports that it
  could not check instead of claiming it did.
- **A reviewer before a release** — `docs/specs/release-reviewer.md`. Sees the diff, the claims and
  the evidence, never the reasoning that produced them. Three verdicts, and `UNDECIDED` blocks.
  Exit code in the release path. Our own model in a clean session, **not** a free-tier one: the
  task is judging whether evidence supports a claim, and a weak model agrees with confident prose —
  which is the failure being fixed.
- **No window before the state it needs** — `docs/specs/startup-window.md`. **Built, both parts
  that the spec asks for**: the `app_ready` flag and the frontend gate. The spec's "why not create
  the window in `setup`" still holds — it would rework four start-up paths that are known to work,
  untested on the machine that had the fault. That rework is unbuilt on purpose, not pending.

## Known limits, not planned work

- **A Windows test needs a person.** Nothing here runs Windows; the build is checked by CI only.
  When something is reported from that machine, the honest steps are a hypothesis from the code,
  a log line that can be read back, and the user's report as the measurement — not a claim that it
  is fixed.
- **Synchronous Tauri commands run on the UI thread.** `open_browser_window` blocked there and
  deadlocked on Windows (§125) — and with 0.6.4 the browser window was confirmed working on that
  machine. Other sync commands have not been audited for the same pattern; anything that waits for
  the event loop must be `async`.
- **The main window may exist before `setup` has managed `Db` and `SecretStore`.** Closed by the
  `app_ready` flag (0.6.7): the interface asks a state-free command and waits before the first
  stateful one, and the 0.6.5 retries stay as the second belt. Creating the window inside `setup`
  was the thorough alternative and is deliberately not built: `docs/specs/startup-window.md` says
  why — it reworks four start-up paths that are known to work, and there is no Windows machine
  here to test the rework on. It becomes the next step only if a new report names the same race.
- **Windows builds are unsigned.** The Windows build has run on real hardware (0.6.4: window,
  browser window, editor detection with zero editors). There is **no macOS build any more**: a DMG
  that nobody can runtime-test is a promise the project cannot keep, so the release workflow builds
  Linux and Windows only. The code stays portable; the bundle returns when there is a Mac to check
  it on.
- Sandbox-only code paths are now unreachable: `FLATPAK_ID` in `lib.rs`, `portal.rs` and
  `in_sandbox` in `capture.rs` exist for a package that is no longer built. Harmless, but dead —
  remove them when the next change touches capture or the data directory.
- The AppImage can update itself only if the `.zsync` reaches the release page next to the
  package; a download by hand is never wrong, it just does not help.
- Flathub, Snap and WinGet declined the project; homebrew accepted it. That is a positioning
  question ("how much of this was written with AI assistance, and is it stated openly"), not a
  code defect — and the answer has to be the maintainer's.

## Outside this repository

- **peer²'s CI** (`github.com/modestcoders-com/peer2`). The Flatpak job is obsolete — there will be
  no Flatpak for peer² either. The `arch` job still fails with `ERR_PNPM_LOCKFILE_CONFIG_MISMATCH`:
  the `archlinux:base-devel` container installs pnpm from the Arch repositories, which is now 12
  and ignores `pnpm.overrides` (the lockfile was written with pnpm 10). One line: pin
  `npm i -g pnpm@10` in that job, as `AGENTS.md` in both projects says. The maintainer is passing
  this on; the repository is not ours to change.
