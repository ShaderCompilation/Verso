# Contributing to Verso

Thanks for your interest in Verso. This guide covers what makes a good pull
request, setting up, where code belongs, the simulator, the Kindle and Android
builds, and our tests and commit conventions.

Before making architectural changes, read [docs/architecture.md](docs/architecture.md)
and [docs/kindle-notes.md](docs/kindle-notes.md). For user-facing behaviour, see
[docs/user-guide.md](docs/user-guide.md).

---

## Pull requests

Good pull requests are easy to review: they say why the change is needed, show
it working, and say how it was tested. The pull request template asks for
exactly that, so please fill it in.

- **Discuss big changes first.** For a new screen, setting, gesture or saved
  file format, open an issue before you start, so we can agree on the approach
  before you spend time on it. Small fixes can go straight to a pull request.
- **Keep it to one feature or fix.** Smaller pull requests get reviewed sooner.
- **Show it.** A short video or a few screenshots help a lot for anything you
  can see or touch. The simulator's `P` key saves a screenshot.
- **Test it yourself.** Anything involving touch, screen refresh or the Kindle
  system (sleep, Wi-Fi, USB, the launcher) needs a test on a real Kindle. For
  other changes the simulator is enough. Either way, say what you tried. If you
  don't have the right device, say so and someone else can test it. For the
  Android app, an emulator is enough for most changes.
- **Keep existing users working.** Books, settings, reading state and
  annotations must survive an update. If you change a saved format, migrate it
  or fall back cleanly when the old data doesn't parse.
- **Maintainers may add commits.** Leave "Allow edits by maintainers" on. Small
  fixes and polish are sometimes quicker to add on top than to ask for another
  round.

A pull request that skips the template, wasn't tested, or that its author can't
explain may be closed without a full review.

### Using AI

AI tools are welcome. The repo includes [AGENTS.md](AGENTS.md), which most
coding agents read on their own, and it keeps them to the project's rules.

You are still the author. Understand every change, run it yourself, and be
ready to answer review questions in your own words. Write the pull request
description yourself: a few specific sentences beat a long generated summary.
The template asks how much AI you used. That doesn't count against you. It just
tells the reviewer where to look more closely.

### Translations

New interface text goes in `crates/verso/locales/en.ftl` for the e-reader app
and in `crates/verso-mobile/locales/en.ftl` for the Android app. The two apps
share no messages. You are welcome to add or update other languages you speak;
please don't machine-translate them.
See [TRANSLATING.md](TRANSLATING.md).

---

## 1. Setup

The desktop simulator needs only a recent Rust toolchain (`edition = "2024"`)
and git submodules. Cross-compiling for the Kindle additionally uses **Zig**
(as the ARM C/C++ compiler and linker) and `cargo-zigbuild`:

```sh
# Fetch submodules (FBInk, crengine + deps, MuPDF, libwebp, Hunspell, Dropbear,
# OpenSSH). Not --recursive: of the nested ones, only these four are used.
git submodule update --init --depth 1
git -C third_party/FBInk submodule update --init --depth 1 font8x8 i2c-tools
git -C third_party/mupdf submodule update --init --depth 1 thirdparty/jbig2dec thirdparty/openjpeg

# Kindle cross-compile prerequisites (only needed for ARM builds)
rustup target add armv7-unknown-linux-musleabihf
cargo install cargo-zigbuild
cargo install bindgen-cli   # only if regenerating FBInk bindings
```

Install Zig (e.g. from [ziglang.org](https://ziglang.org/download/) or your
package manager) and make sure `zig` is on `PATH`.

For the Android app, pinned versions live in [mobile/toolchain.env](mobile/toolchain.env)
(JDK 25, Android NDK `29.0.14206865`, `cargo-ndk` `4.1.2`). The Android SDK
levels are in the two `build.gradle.kts` files under `mobile/`, and Kotlin,
Compose and the Android Gradle plugin are in
[mobile/gradle/libs.versions.toml](mobile/gradle/libs.versions.toml). Kotlin
host tests and compiles need JDK 25, the Android SDK (`ANDROID_HOME`) and the
desktop setup above, because Gradle runs `cargo` to generate the Kotlin bindings.
Building the APK or running `scripts/check-core-android.sh` also needs the NDK,
`cargo-ndk` and the Android Rust targets (`armv7` is for the 32-bit APK, which
local builds leave out by default):

```sh
# Android native build prerequisites (pinned in mobile/toolchain.env)
rustup target add aarch64-linux-android x86_64-linux-android armv7-linux-androideabi
cargo install --locked cargo-ndk --version 4.1.2
sdkmanager 'ndk;29.0.14206865'
```

On Windows, the crates the apps share build with MSVC. Files are checked out with
the line endings they have in Git, so set your editor to LF; if an older checkout
shows every file as changed, clone again. Some tests make symbolic links, which
Windows allows only in developer mode or as an administrator.

---

## 2. Common commands

| Command | What it does |
| --- | --- |
| `cargo sim` | Build and run the desktop simulator (defaults to Paperwhite 6). |
| `scripts/sim.sh` | The same, with flags for the model, colour preview and start screen (`--help`). |
| `cargo test` | Run workspace unit and integration tests. |
| `cargo test -p verso <filter>` | Run targeted tests while iterating. |
| `cargo kindle-build` | Static release build for Kindles (`verso`, `verso-mdns`, `verso-titlebar`). |
| `cargo clippy --all-targets -- -D warnings` | Lint the desktop build. |
| `cargo-zigbuild clippy -p verso --no-default-features --features verso/kindle --target armv7-unknown-linux-musleabihf -- -D warnings` | Lint the Kindle code (`verso/kobo` for Kobo). It needs the ARM target: FBInk's bindings are empty on others. |
| `scripts/android-dev.sh run` / `capture [out]` | Start the installed Android app, or take a screenshot of it (`--help` lists scenarios, languages and window sizes). |
| `cargo fmt --check` | Check formatting against `rustfmt.toml`. |
| `scripts/check-core-edges.sh` | Check that `verso-core` has no edges back into an app and `test-support` stays dev-only. |
| `mobile/gradlew -p mobile :shared:testAndroidHostTest :androidApp:compileDebugKotlin :androidApp:compileReleaseKotlin :androidApp:compileDebugAndroidTestKotlin :androidApp:testDebugUnitTest` | Regenerate UniFFI bindings, run shared Kotlin host tests and app unit tests, and compile app and device-test Kotlin without an NDK build. |
| `scripts/android-dev.sh build` | Build the Android debug APK (compiles `verso-mobile` with `cargo-ndk`). |
| `scripts/test-launcher.sh` | Power-loss and rollback test suite for `verso.sh` using fake Kindle commands. |
| `scripts/build-wordforms.sh` | Build `target/wordforms/ru.vwf` from OpenCorpora and run its quality check. The Android build runs it and bundles the pack. |
| `scripts/build-ssh.sh` | Build static ARM `dropbear` and `sftp-server` for the Kindle. |
| `scripts/deploy.sh [--no-run]` | Build, stage, copy to a Kindle reachable as `ssh kindle` and run via `verso.sh`. |
| `scripts/gen-fbink-bindings.sh` | Regenerate `crates/fbink-sys/src/bindings.rs` after updating FBInk. |

Aliases (`sim`, `kindle-build`, `kobo-build`) live in `.cargo/config.toml`.

### Using the simulator

The simulator keeps its state in `$XDG_DATA_HOME/verso-sim` (by default
`~/.local/share/verso-sim`). Older ones used `verso`, which now belongs to the
desktop app: if yours has data there, the simulator prints the command that
moves it.

Copy any test EPUBs into the gitignored `testbooks/` folder (or pass
`VERSO_BOOKS=/path/to/books`).

- **Window controls:** left mouse acts as touch; `Q`/`Esc` quits; `S` simulates
  sleep/wake; `V` toggles refresh-mode tinting (red `Fast`, blue `Ui`, green
  `Page`, orange `Full`); `P` saves a screenshot to `screenshots/`; `PgUp`/
  `PgDn` trigger hardware page-turn buttons; `C` toggles the Kaleido 3 color
  preview on color presets.
- **Device presets:** `--device basic-167|basic-300|pw5|pw6|oasis3|colorsoft|scribe`
  for a Kindle, `clara-bw|clara-colour|libra-colour|libra-2|forma|elipsa-2e|nia`
  for a Kobo (or `VERSO_SIM_DEVICE`). A Kobo preset also has the Kobo's text,
  update channel and Files tab rules. `scripts/sim.sh` wraps this: `--help` lists its
  flags, `-l` the models, and `-k`/`-g`/`-s` pick the Kaleido preview, start
  screen and window scale.
- **Headless screenshots:** `--screenshot out.png` renders at device size
  without opening a window and accepts scripted `--screen`, `--tap`,
  `--long-press`, `--hold-drag`, `--press`, `--swipe`, `--key`, `--text` and
  `--edit` steps (see the top of `crates/verso/src/main.rs`).
- **Useful env vars:** `VERSO_DATA` (state folder), `VERSO_FONT_DIRS`
  (`:`-separated), `VERSO_WORDFORMS`, `VERSO_SIM_BATTERY` (`82` or `82+`),
  `VERSO_SIM_SCALE`, `VERSO_SIM_KALEIDO=1`, `VERSO_STORE_BOOKS` (a folder that
  plays the Kobo's `.kobo/kepub`), `VERSO_SIM_FILES` (the storage the Wi-Fi
  transfer page's Files tab shows), `VERSO_UPDATE_URL`,
  `VERSO_UPDATE_KEY` (simulator-only minisign `.pub`), `VERSO_LAUNCHER_PROTOCOL=2`.

### Testing on a Kindle

If you have a jailbroken Kindle with SSH access (either Verso's developer SSH
toggle or KOReader's SSH server on port 2222), configure a `Host kindle` entry
in `~/.ssh/config` (using `verso.local` or the Kindle's IP) and run
`scripts/deploy.sh`. Make sure the Kindle is awake and KOReader is closed
before launching Verso.

To collect a read-only hardware inventory from an untested Kindle without
installing Verso:

```sh
ssh kindle sh -s < scripts/collect-diagnostics.sh > kindle-diagnostics.txt
```

---

## 3. Where code belongs

| Code | What goes there |
| --- | --- |
| `crates/verso-core` | Rules, file formats and workers that every app shares. It never names an app, a platform or a screen. |
| `crates/verso` | The e-reader app for Kindle, Kobo and the desktop simulator: screens, widgets, e-ink refresh and device access. |
| `crates/verso-mobile` | The phone's Rust side: what the phone does with the core, and the UniFFI objects and flat records that Kotlin sees. |
| `mobile/shared/src/commonMain` | The phone's screens and view models, and the interfaces they call (`core/`). It uses no Android or generated types. |
| `mobile/shared/src/androidMain` | Android's side of those interfaces: adapters over the generated bindings, and files, Keystore and network access. |
| `mobile/shared/src/commonTest` | Tests of view models and settings pages, on the fakes in `test/`. |
| `mobile/shared/src/androidHostTest` | Tests of the adapters and the bridge, on your computer, with stand-ins for the Rust objects. |
| `mobile/androidApp` | The application, its activity and manifest, and the debug scenarios. Tests that need a device are in `src/androidTest`. |

**Give each rule one owner.** When both apps must agree on something, such as
when a book counts as finished, the rule and its test go in `verso-core`, and
each app only calls it. How it looks, and how gestures, sleep and scrolling
work, belongs to each app. A phone feature needs no Kindle version, and the
other way round. `scripts/check-core-edges.sh` fails when the core uses an
app's modules or messages.

### How the apps differ

- **Panics.** The Kindle and Kobo builds stop on a panic. On the phone a panic
  becomes an error, and the feature it happened in starts again.
- **Network.** The e-reader app can turn Wi-Fi on for a task. The phone leaves
  that to Android.
- **Files.** The phone can read books in place from folders the user chose, so a
  book's path may not be a real file. Core code opens books through
  `library::source`.
- **Settings.** Each app has its own settings and defaults. The core sees only
  `CoreConfig`.

### Changing a shared rule

This follows the rule that says when a book is finished.

1. Find the rule in `verso-core`. `rg -n '^//!' crates/verso-core/src/reader`
   lists what each file owns; this one is `reader/status.rs`.
2. Change it there, with its test in the same file, and run
   `cargo test -p verso-core status`.
3. Find who uses it: `rg ReadStatus crates`. Both readers do, in
   `crates/verso/src/screens/reader` and `crates/verso-mobile/src/reader`.
4. Run both readers' tests: `cargo test -p verso reader` and
   `cargo test -p verso-mobile reader`. They check when each app applies the
   rule. Change them only when that changes, and don't repeat the rule's cases.
5. If Kotlin sees something new, change the record or event in `verso-mobile`,
   then the adapter, the interface and the fake (see below). A change inside the
   rule needs none of that.
6. Run `scripts/check-core-edges.sh` and the full checks in section 5.

### Adding a phone setting

The quickest guide is an existing switch. This finds every place that knows the
bookmark corner setting: `rg -i 'bookmark[_-]?corner' crates/verso-mobile mobile`.

1. **Rust** (`crates/verso-mobile/src/settings.rs`). Add the field to
   `PhoneSettings`, which Kotlin sees, and `SettingsFile`, which is saved, and
   copy it both ways between them. Give it a default in `Default`, which is also
   what existing users get. Set it in `new_install` only if new users should
   start differently. Add its key to `KNOWN_KEYS` and to the match in
   `read_settings` that recovers a damaged file: the compiler doesn't notice when
   these are missing.
2. **Reset.** If *Reset reading settings* should cover it, add it to
   `ReadingSettings`, its `of` and `restore`, and `apply_reading_defaults`.
3. **Kotlin model.** Add it to `PhoneSettings` in `core/Settings.kt`, and to
   `ReadingSettings` there if a reset covers it. Then add it to the conversions
   in `SettingsMappings.kt`, in both directions, and to `AndroidSettingsTest`,
   which checks that every setting survives them.
4. **Fake.** If a reset covers it, add it to the reset and Undo in
   `FakeSettings.kt`. If new users start with something other than the Kotlin
   default, set it in that file's defaults too.
5. **Screen.** Add an id to `SettingIds`, a row in `SettingsPages.kt` and, for a
   switch, a case in `SettingsViewModel.onToggle`. Search finds the row by
   itself.
6. **Use.** Make the setting act: Kotlin code reads it from the view model's
   settings, and the Rust reader reads it from `SettingsFile`. If shared core code needs it,
   pass it on in `core_config`.
7. **Text.** Add the name, any hint and the search words (`settings-words-…`) to
   `crates/verso-mobile/locales/en.ftl`. A Rust test fails when Kotlin names a
   message that isn't there.
8. **Tests.** Extend the existing ones: `settings_tests.rs` for saving, defaults
   and reset, and `SettingsPagesTest`, `SettingsSearchTest` (it lists every row)
   and `SettingsViewModelTest` for the screen. Then run
   `cargo test -p verso-mobile` and the Gradle command in section 2.

A password or key never goes in the settings, because they are backed up. It
goes through `crates/verso-mobile/src/credentials.rs`, which Kotlin reaches as
`core.credentials`.

### Working on the Kotlin bridge

Each feature has an interface in `commonMain`'s `core/` (`Library`,
`BookActions`, `Notes`, `Stats`, `Dictionaries`, `Settings`, `Credentials`,
`ProgressSync`, `OnlineLookups`, `Reports`), an `Android…` adapter in `androidMain` and a
`Fake…` in `commonTest`. Conversions between Rust and Kotlin types are in a
`…Mappings.kt` file, or in the adapter when there are few. View models see only
the interface.

- **Threads.** Adapters use Rust objects only on the bridge thread
  (`BridgeDispatcher`). Never block it: slow work goes to a Rust worker that
  answers through `drain`.
- **Answers.** Decide what a call is before you write it. State that is always
  readable is a `StateFlow`. A query where only the newest matters uses `Slots`.
  A change that the user waits for uses `Operations` and returns its own outcome,
  also when the Rust worker dies. The rules are in
  [docs/architecture.md](docs/architecture.md#7-the-phone-app).
- **Example.** `AndroidDictionaries.kt` uses `BridgeObject` and `Operations` and
  handles `WorkerGone` in one short file. `AndroidDictionariesTest` drives it
  with a stand-in Rust object.
- **Bindings.** They are generated, never committed. Every Gradle Kotlin compile
  regenerates them when `crates/verso-mobile` changed. To do only that, run
  `mobile/gradlew -p mobile :shared:generateUniffiBindings`. The result is in
  `mobile/shared/build/generated/uniffi`. Names that clash in Kotlin are renamed
  in `crates/verso-mobile/uniffi.toml`.
- **Fakes.** When an interface gains a call, make its fake record the call and
  answer with success. To test a failure, add a property that replaces the answer,
  as `FakeDictionaries.editFailure` does.

---

## 4. Code and documentation guidelines

- **Never edit files inside `third_party/`.** Submodules stay unmodified; fix
  library bugs at build time on a copy, as `CRENGINE_FIXES` in
  `crates/crengine-sys/build.rs` does.
- **Respect cross-module invariants.** In particular: only `verso-book` touches
  crengine, and only presented pages enter `verso-position`. See [docs/architecture.md](docs/architecture.md#6-cross-module-rules).
- **Keep public docs small and accurate:**
  - Cross-module design and invariants → `docs/architecture.md` (~600 lines).
  - Module internals → that module's `//!` doc comment.
  - Non-obvious "don't change this" reasons → a comment right at the code.
  - User-visible behaviour → `docs/user-guide.md` (no length limit; write
    for readers, in plain full sentences).
  - Kindle hardware/firmware facts → `docs/kindle-notes.md` (~400 lines).
  - Don't grow `architecture.md` or `kindle-notes.md` past its budget
    without trimming or merging older detail.
- **Licenses:** Verso is `AGPL-3.0-or-later` ([LICENSE](LICENSE)). Any new
  vendored code, font, icon or dataset must be license-compatible and recorded
  in [NOTICE.md](NOTICE.md).

---

## 5. Verification policy

Keep verification focused and fast:

- **One test per rule**, at the lowest level that demonstrates it. Before
  adding a test, check what regression it catches that no existing test covers;
  prefer extending an existing table or scenario over duplicating setup.
- **Targeted tests while working** (`cargo test -p verso <module>`), then the
  full suite (`cargo test`), `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` once before
  committing. Documentation-only changes need no builds or code checks.
- **Simulator captures** only for new or changed UI, in one orientation unless
  portrait and landscape layouts differ. The `scripts/capture-*.py` scripts
  share `scripts/sim.py` (isolated state, one simulator run, tap positions);
  extend the closest one.
- **On-device checks** only for what actually needs hardware: touch feel, e-ink
  refresh/ghosting, Kindle integration (`powerd`, USB, launcher) and
  performance on paths with a latency or memory target. Measure only when
  touching a performance-sensitive path.
- **What to run for each client:**

  | You changed | Run |
  | --- | --- |
  | `crates/verso-core` | `cargo test`, which covers both apps' Rust, and `scripts/check-core-edges.sh`. Try the simulator if the e-reader app shows the change, and the Android app if the phone does. |
  | `crates/verso` | `cargo test -p verso` and the simulator. Use a Kindle for the on-device checks above. |
  | `crates/verso-mobile` | `cargo test -p verso-mobile` and the Gradle command in section 2, which compiles Kotlin against the new bindings. |
  | `mobile/` | The Gradle command in section 2, and the app on an emulator or a phone for anything you can see. |
  | Dependencies, native code or the Gradle setup | Also `scripts/android-dev.sh build`, and `cargo kindle-build` if the Kindle uses it. |

  Tests in `mobile/androidApp/src/androidTest` need an emulator or a phone:
  `mobile/gradlew -p mobile :androidApp:connectedDebugAndroidTest`. CI only
  compiles them, so run the ones your change touches. Gradle uninstalls the app
  when they finish, and its books and settings go with it. On a phone where you
  read with Verso, add `-Pverso.checkApp=true`, which tests a second app, and set
  `ANDROID_SERIAL` to choose the device. Some of these tests sample animated
  frames, so they need animations on: an emulator may boot with the animation
  scales at 0, which fails tests that pass with them on. Set
  `window_animation_scale`, `transition_animation_scale` and
  `animator_duration_scale` to 1.0 (`adb shell settings put global <name> 1.0`)
  and read them back before running them.

- **What CI checks.** Every pull request that changes more than docs runs the
  format check, `check-core-edges.sh`, Clippy, `cargo test`, the Gradle command in
  section 2, the launcher tests and the release script guard. It also runs
  Clippy and the tests of the shared crates on macOS and Windows. It builds the
  Android APK only when the phone's Rust or native code, or a build file, changed.
  The Kindle and Kobo builds run after a merge, so build for the Kindle yourself
  when you change its code.

- **Keep tooling compact:** extend existing shared scripts rather than adding
  large one-off scripts.

---

## 6. Commit style

- Keep each commit a self-contained logical unit (one completed feature phase,
  one bug fix or one standalone docs update). Keep unrelated changes out.
- Write a short, clear imperative one-line summary, followed by a brief body
  explaining what changed and why (plus key measurements when relevant).
- Never rewrite shared history or bump `third_party/` submodule pointers
  unintentionally.
