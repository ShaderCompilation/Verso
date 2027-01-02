# Agent guide for Verso

Verso is a fast, modern e-reader for jailbroken Kindles, written in Rust:
crengine for books, FBInk for the e-ink screen, and a desktop simulator for
development. It is in public beta.

## What to read

- **Always:** this file, the code you're changing, and its `//!` module comment.
- **Split modules:** a big `foo.rs` keeps its types and has children in `foo/`,
  with tests in `foo/tests.rs` plus `foo/tests/*.rs`. Pick a file with
  `rg -n '^//!' <dir>` instead of opening the parent whole.
- **For design work:** [docs/architecture.md](docs/architecture.md). For device
  facts: [docs/kindle-notes.md](docs/kindle-notes.md). For what the user sees:
  [docs/user-guide.md](docs/user-guide.md).
- **The plan the task names**, if any. Read other plans, `notes/archive/` or
  `notes/research/` only when asked.
- **Big docs by section.** `docs/architecture.md` and `docs/user-guide.md` are
  long: list their headings with `rg -n '^#' <file>` and read only the section
  you need.

`notes/` is the maintainer's private, gitignored notes folder (plans, research,
archive, roadmap, skills). It may not exist in your checkout. It is its own git
repository: commit changes to it with `git -C notes …`, never in this one, and
don't link paths inside it from public files.

## Where things live

| Path | What |
|---|---|
| `crates/verso` | The Kindle/Kobo/desktop app (`desktop`, `kindle` or `kobo` feature): `app.rs`, `screens/`, `ui/`, `gfx/` (text and icons), `document/prelayout`, `library/sleep`, `library/discovery`, `reader/`, `platform/`, `calibre/`, `transfer/`, `update/`, and `app_store/` (settings, device and the `Store` that wraps the core one) |
| `crates/verso-core` | Shared core every Verso app builds on: document engine and thread, library, annotations, dictionary, sync, OPDS, online lookup, stats, KOReader import, reader rules, network/clock/page-layout/gfx helpers, and the core `Store` (data folder and services); never names an app, platform or screen |
| `crates/crengine-sys` | Builds and binds crengine; `CRENGINE_FIXES` in `build.rs` patches a copy |
| `crates/fbink-sys`, `crates/hunspell-sys` | FBInk bindings; Hunspell with a safe stemming wrapper |
| `crates/verso-update` | Release manifests, signatures, the `verso-release` packaging tool |
| `crates/verso-dict` | The dictionary index format, prebuilt index adoption, and the pack builder (`vdict-build`) |
| `crates/verso-mobile` | The Android app's Rust side: UniFFI objects and flat records, phone settings and secrets, library and reader orchestration over the core |
| `mobile/` | The Android app. `shared`: UI, view models and `core/` interfaces in `commonMain`, their adapters over the generated bindings in `androidMain`, tests in `commonTest` (with the fakes) and `androidHostTest`. `androidApp`: application, activity, device tests |
| `crates/verso/locales` | Interface text: `en.ftl` and translations (Fluent); `TRANSLATING.md` at the top for translators. The phone's own text is `crates/verso-mobile/locales/en.ftl` |
| `crates/verso-wordforms`, `crates/verso-mdns` | Word-form packs (`vwf-build`); the mDNS responder |
| `third_party/` | Git submodules. Never edit; fix at build time instead |
| `dist/` | Launcher (`verso.sh`), KUAL entry, release components, `dictionaries/packs.toml` (the dictionary packs) |
| `scripts/` | Deploy, package, Kindle tools, `perf/`, simulator captures (`capture-*.py` on the shared `sim.py`) |
| `crates/verso/tests/fixtures` | Original EPUB fixtures for tests and captures |

## Commands

| Command | What it does |
|---|---|
| `cargo sim` | Desktop simulator (`-- --screenshot out.png --tap x,y …` renders headless, `--device clara-bw` and others play a Kobo; see `main.rs`) |
| `cargo test` / `cargo test -p verso <filter>` | Full suite (seconds) / targeted tests |
| `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | Lint and format checks |
| `mobile/gradlew -p mobile …` | Kotlin host tests and compiles; the tasks CI runs are in CONTRIBUTING.md §2. They regenerate the UniFFI bindings |
| `cargo kindle-build` | Release build for the Kindle (armv7, cargo-zigbuild) |
| `cargo kobo-build` | Release build for the Kobo (in progress; output in `target/…/kobo/`) |
| `scripts/android-dev.sh build\|install\|run\|capture` | Android app on a device or emulator: Gradle debug build (Rust via cargo-ndk + UniFFI bindings), install, run and screenshot; `build` and `install` take `--optimized` for a build to measure speed with. `--check-app` on any of them uses a second app with its own data |
| `scripts/android-deploy.sh` | Build the optimized (release code, debug-signed) Android app for the phone's ABI with the quick `mobile-dev` native profile, install it and launch it; `--full` builds the native code as a release does, for measuring speed. `--release-key` signs it with the release key, to install over a published Verso (the user runs it: the key has a password) |
| `scripts/package-android.sh` | Builds and signs the two release APKs, 64-bit and `-armv7` for 32-bit devices (the user runs it: the key in `~/.android-keys/` has a password), and keeps their symbols in `~/.local/share/verso/android-symbols/`. The app's version is `crates/verso-mobile/Cargo.toml`'s, apart from the e-readers'. Publish only APKs it made: without the symbols, their crash reports can't be read |
| `scripts/release-android.sh` | The user runs it on `master`: publishes both APKs as the Android app's own GitHub release, `android-v<version>`, with `mobile/release-notes/<version>.md`. Never marked "latest": the e-readers' updates follow that one |
| `scripts/symbolicate-android.sh <report-dir> <symbols-dir>` | Names functions, files and lines in an Android crash report. Release and optimized builds file the symbols in `mobile/androidApp/build/outputs/symbols/` |
| `scripts/check-core-android.sh` | Builds the native libraries and `verso-core` for Android, and links the native archives whole into one shared library (needs the NDK) |
| `scripts/check-core-edges.sh` | Fails when `verso-core` uses an app module or a Kindle message ID, or a normal build enables `test-support` |
| `scripts/deploy.sh [--no-run]` | Build, install on the Kindle, run through the launcher, stream the log |
| `scripts/kindle-awake.sh on\|off\|status` | Keep the Kindle from sleeping during device work |
| `scripts/kindle-screenshot.sh [out]` | PNG of the Kindle's screen (read-only) |
| `scripts/test-launcher.sh` | Launcher update and rollback tests with fake Kindle commands |
| `scripts/test-symbolicate-android.sh` | `symbolicate-android.sh` with stand-in tools and hostile reports |
| `scripts/test-package.sh`, `scripts/test-release.sh` | Package from existing Kindle and Kobo builds (licenses, ELF guard); `release.sh`'s pre-release guard and the release asset names |
| `scripts/package.sh [--kobo]` / `scripts/sign-release.sh` / `scripts/release-ereader.sh` | Build an e-reader release / sign it (Kobo's too if packaged; the user signs: the key has a password) / tag, wait for CI, sign and publish it |

## Rules that break things

- **Threads.** The main UI thread never blocks on the engine, disk scans or the
  network. Only `verso-book` calls crengine, and stale replies are dropped by
  generation. Only `verso-dictionary` owns dictionary files and Hunspell. Call
  `prelayout.before_open` before opening a book. Workers hold the core store's
  `worker_clone`, which has no services (no self-cycles). Table:
  architecture.md §3.
- **Position writes.** A page enters `verso-position` only from
  `Reader::after_present()`, after it reached the screen. Every write an open
  reader makes about its book (position, status, language, seen) goes through
  that one FIFO. Edits from elsewhere (`Store::edit_books_since`) read and
  change the saved record under the book lock, never a cached state, and update
  Home after unlocking.
  `books/<id>.json` is authoritative; `home.json` and `opened.json` are derived.
  Close, sleep, relayout and quit send `Flush`. Details: architecture.md §5.
- **Durable writes** go through `store::atomic_bytes`. Annotation records are
  immutable: write a new record and swap the manifest.
- **Damage and refresh.** Screens redraw the whole scene; `FrameDiff` finds what
  changed. Widgets *hint* a mode for their area and screens *force* refreshes;
  don't present from a screen. `Fast` is black and white only and leaves debt
  that gets a `Ui` pass on lift; `Full` flashes, so use it only where
  architecture.md §4 says. Keep refreshed areas tight: a change that grows them
  costs time on e-ink.
- **Fonts.** Every font in the configured folders must register, or every cached
  `.cr3` is invalidated.
- **The launcher owns the Kindle UI.** Rust never signals Amazon's processes.
- **Phone bridge.** Rust objects are used only on the bridge thread, which never
  blocks. A change the user waits for returns its own outcome, also when the
  worker dies: a core worker keeps only its latest reply, so queue such requests.
  Kinds of answers and recovery: architecture.md §7. Recipes for a shared rule, a
  phone setting and a fake: CONTRIBUTING.md §3.
- **Interface text** lives in `crates/verso/locales/*.ftl`, and the phone's in
  `crates/verso-mobile/locales/`. Change only
  `en.ftl` with the code: other languages may lag and show English, so never
  block on them or machine-translate new text into them. Two exceptions: a
  translation PR's review pass before merge fills its missing messages and
  fixes it, and a translation that fails a check (a removed ID, text that no
  longer fits) gets that message fixed. A message whose
  meaning changes gets a new ID; typo and punctuation fixes edit in place. A
  removed message is deleted from every locale file.

## On the Kindle

It's someone's own reading device (`ssh kindle`). Follow the `verify` skill
(`notes/skills/verify/`) for readiness, wake/app-closing and verification steps;
these safety invariants always hold:

- Write only inside `/mnt/us/verso`, `/mnt/us/extensions/verso` and `/tmp`, plus
  `/mnt/us/documents/Verso.sh` (the library launcher). Writing `/dev/fb0` and
  sending touches to `/dev/input/event1` while Verso has grabbed it are fine.
- Never run `mntroot`, `dd`, a factory reset or a firmware update, and never
  touch `/var/local`, `/etc` or the jailbreak files.
- Never kill or pause Amazon's UI by hand; only Verso's launcher pauses and
  resumes it. Stopping a running Verso or KOReader cleanly (`SIGTERM`) is fine.
- Keep the user's books, settings and reading state; experiment in isolated
  state under `/mnt/us/verso/<name>-check`. When done, leave the Kindle UI
  running, awake mode off, and the latest build installed
  (`scripts/deploy.sh --no-run`).

## On the phone

It's the maintainer's own phone, and `app.versoreader` on it is their real
library. Use an emulator for whatever doesn't need the phone. The `verify` skill
has the steps; these safety invariants always hold:

- Check and test with the second app: `scripts/android-dev.sh … --check-app`
  (`app.versoreader.check`). Only `scripts/android-deploy.sh` touches the real
  app: it installs over it and keeps its data. Never clear or uninstall the
  real app, or open, import or change books in it. If a check needs the real
  library, ask the user first or leave it to them.
- Device tests uninstall the app they tested, with its data. On the phone, run
  `connectedDebugAndroidTest` only with `-Pverso.checkApp=true`.
- Set `ANDROID_SERIAL` for every command, Gradle's too: without it, device tests
  run on everything attached.
- In shared storage, write only in a folder of your own under
  `/sdcard/Download/`, and never touch the user's linked book folders.
- Save each phone setting before changing it and put that value back, also
  after a failed run. When done, remove the check app and your files.

## What goes where

| Knowledge | Goes in |
|---|---|
| How the parts fit: crates, layers, threads, data flow, file formats, cross-module rules | `docs/architecture.md` (about 600 lines) |
| How one module works inside | Its `//!` doc comment |
| Why code looks odd and must not be "fixed" | A comment at that code |
| What the user sees and does | `docs/user-guide.md`, and `docs/android-guide.md` for the Android app (no line budget; see below) |
| Device facts | `docs/kindle-notes.md` (about 400 lines) |
| Measurements, timings, verification results | The commit message; `notes/` if worth keeping |
| History, rejected options, planning debate | `notes/` only |

For the agent docs (`architecture.md`, `kindle-notes.md`), test each line:
would an agent make a mistake without it, and can't it find this out from the
code in a minute? Otherwise leave it out. A change that would push one past its
budget first cuts or merges something.

The user guide is for readers, not agents, so it has no line budget. It covers
what users see and do, how to do it, defaults, and the limits they'll run into.
It leaves out internals, history, notes about one release, and lists the screen
already shows. Write full, plain sentences, one idea per sentence. To make
room, cut a whole fact that doesn't earn its place; never shorten a sentence
until it's hard to read. Test: would someone new to Verso understand it on the
first read?

When a plan is done, update the public docs for what the feature added or
changed, and move the plan to `notes/archive/` (listed in its `README.md`).

## Tests

- **One test per rule**, at the lowest level that shows it. Before writing one,
  ask what regression it catches that no other test does. Extend an existing
  table or scenario rather than adding a near-copy.
- Targeted tests while working; the full suite, `cargo clippy --all-targets -- -D warnings`
  and `cargo fmt --check` once before committing, plus `cargo kindle-build` when
  changing Kindle-only code. For `crates/verso-mobile` or `mobile/`, also the
  Gradle tasks in CONTRIBUTING.md §2; for `verso-core`, `scripts/check-core-edges.sh`.
- Captures (the simulator, or `scripts/android-dev.sh capture` on an emulator for
  the phone app) only for new or changed UI, in one orientation unless the
  layouts differ. Device checks only for what needs the device: touch, refresh,
  device integration, performance on paths with a target.
- Extend the shared helpers (`scripts/sim.py`, `scripts/perf/redraw.py`) instead
  of writing new scripts from scratch.

## Commits

- **One commit per finished plan phase**, with its status markers updated in the
  plan (and committed in `notes/`). Split a genuinely large phase into a few
  self-contained commits, not a stream of small ones. Don't wait to be asked.
- **Bug fixes** get their own commit right after fixing and validating, unless
  something requested is undone or needs the user's decision: then report.
- Keep unrelated workspace changes out of a commit.
- **Issues.** When the work fixes a GitHub issue, end the message with
  `Fixes #N`; use `Refs #N` if it only partly addresses it or the issue stays
  open for more work. If you don't know the issue number, ask. Never comment
  on, label or close issues yourself.
- **Docs-only changes need no builds, tests or linters.** For code, validate once
  before committing and reuse passing results while the code is unchanged; a
  test run counts as a build.
- Messages: a one-line summary, then a few lines on what and why, and any
  measurements.
- Never push, force-push, rewrite history or change a `third_party/` submodule
  pointer without asking.

## Worktrees

- Run a plan's phases, and anything on the Kindle or in the emulator, one after
  another in this checkout: each phase builds on the commit before it, and
  there is one device.
- Use a worktree only for independent work that ends in its own commit and
  doesn't edit the files that work running beside it edits. Its first build
  takes about a minute and 3 GB.
- Create one with `scripts/worktree-create.sh <name>` (it prints the path)
  and remove it with `scripts/worktree-remove.sh <name or path>`, not with
  `git worktree` directly. The script links `notes/`, `testbooks/` and the
  skills to the main checkout's and fills `third_party/` from it without the
  network. `notes/` there is the shared one; commit to it with `git -C notes`
  as usual. Removal refuses a worktree with uncommitted changes.

## Worker agents

Worker agents (OpenCode, Command Code) run through the user-level `delegate`
skill; in this repository:

- Read-only OpenCode workers use the `verso-readonly` agent
  (`--agent verso-readonly`), kept in `~/.config/opencode/agents/` with a
  copy in `notes/skills/bug-hunt/opencode-agents/`.
- A worker that needs its own checkout gets a worktree from
  `scripts/worktree-create.sh` (see Worktrees), never `git worktree add`.

## Working with the user

- **Questions get answers; instructions get action.** "How would we…", "what do
  you think…", "can we…": research and answer, then wait. "Implement Phase 5",
  "fix this", pasted text with "implement this": do it, no second go-ahead.
- **Work from the plan the task names** and keep its status markers (✅ 🔄 ⬜)
  current. Make routine decisions yourself. For significant ones (a new library,
  an engine, an approach) explain the tradeoffs with a recommendation first, and
  record a short "Decision / Why" note in the plan.
- **Ask for help** when you need the user to do something, and say why.
- **Write-ups go to `notes/`.** When asked for a document, write-up or
  findings, write markdown in `notes/` (e.g. `notes/research/<topic>.md`), not
  a hosted document.
- **Push back** plainly on features that are very hard, unconventional or likely
  to hurt performance.
- **Check outside facts that carry an answer.** When an answer or pushback rests
  on what KOReader, Amazon's reader, the hardware or a library does, check it
  first: `third_party/` headers and source, `docs/kindle-notes.md`, then the
  web. If you can't, say it's unchecked and don't let the recommendation hinge
  on it.
- **Beta compatibility:** refactor internal code cleanly without shims,
  but keep existing users' books, settings, reading state and annotations
  working across updates (migrate or fall back cleanly when changing persisted
  formats).
