# Architecture

How Verso's crates, layers, threads, rendering pipeline and storage fit
together. Module-internal details live in each module's `//!` doc comments;
Kindle hardware and firmware specifics live in [kindle-notes.md](kindle-notes.md).

---

## 1. Workspace crates

| Crate | Role |
| --- | --- |
| `crates/verso` | Main e-reader binary (`desktop`, `kindle` or `kobo` feature; compile error unless exactly one is enabled). |
| `crates/verso-core` | What every Verso app shares: engine and book thread, library, `Store`, annotations, dictionary, sync, lookup, stats and the reader's rules. Audio, readalouds and Storyteller sit behind the `audio` Cargo feature (enabled by `verso-mobile`, kept off in `verso` so Kindle/Kobo builds add no audio deps). It never names an app, platform or screen (`scripts/check-core-edges.sh`), so an app hands it folders (`CorePaths`), settings (`CoreConfig`) and services (`Host`, `Network`). |
| `crates/verso-mobile` | The phone's Rust side: UniFFI objects, flat records and enums, phone settings and secrets, and library and reader orchestration over the core (§7). |
| `crates/verso-mdns` | Minimal RFC 6762 IPv4 mDNS responder (`verso-mdns` binary + helper lib, `libc`-only). Separate binary because BusyBox `pidof`/`killall` match by executable name and would confuse a second `verso` process with the main app. Keeps its own crate version so app releases don't churn `tools`. |
| `crates/verso-titlebar` | `std`-only X11 client the launcher runs below firmware 5.12.4 to shrink the framework's title bar to 1 px and back (kindle-notes.md §4). Own binary and crate version like `verso-mdns`. |
| `crates/verso-update` | Release manifests (`latest.json`), Ed25519 minisign verification (`keys/main.pub`, `keys/backup.pub`), component SHA-256 hashing, `installed.json`, staging plans, launcher exit codes/rollback types and the `verso-release` packaging CLI. |
| `crates/verso-dict` | The StarDict disk index (hashed `fold` keys), `.ifo` metadata, and prebuilt indexes from dictionary packs: `build_prebuilt` writes one with `INDEX_FORMAT` in the signature slot, `adopt` stamps the device's fingerprint and renames it into the cache. Bump `INDEX_FORMAT` when the layout or `fold` changes. |
| `crates/verso-wordforms` | Memory-mapped `.vwf` (`memmap2` + `fst`) form→lemma packs for dictionary base-form lookup, shared Unicode folding (case, Cyrillic stress/ё, Arabic/Hebrew marks, ي/ك) and the `vwf-build` OpenCorpora builder. |
| `crates/fbink-sys` | Builds `third_party/FBInk` from source via `cc` for the platform its `kindle` or `kobo` feature names (Kobo adds i2c-tools' `smbus.c`), with one pre-generated ARM bindings file for both. `FBINK_FIXES` in `build.rs` adds Kindles the submodule doesn't know to a copy of its model table. |
| `crates/crengine-sys` | Builds KOReader's crengine fork, its C/C++ dependencies (`third_party/`: FreeType, HarfBuzz, FriBidi, libunibreak, zlib, libpng, libjpeg-turbo, utf8proc, xxHash) and vendored extended LunaSVG purely via `cc` behind a small C shim (`shim/verso_cre.cpp`). Patches a copy of crengine at build time (`CRENGINE_FIXES` in `build.rs`) so `third_party/` stays unmodified. |
| `crates/mupdf-sys` | Builds MuPDF (`third_party/mupdf`) with `cc` at `-Os` (its drawing code at `-O2` on 64-bit targets) behind `shim/verso_mupdf.c` for PDFs and CBZ/CBT comics (with `libwebp`'s decoder for WebP pages, a custom `fz_image` in the shim). `MUPDF_FIXES` in `build.rs` patches copies of a few MuPDF files in `OUT_DIR` (like `CRENGINE_FIXES`), each asserting it still applies; never edit `third_party/`. |
| `crates/hunspell-sys` | Builds `third_party/hunspell` via `cc` behind an exception-catching C++ shim for user-installed `.aff`/`.dic` stemming. |

---

## 2. Layers and main event loop

In `crates/verso`, screens (`screens/`) sit on the app (`app.rs`), then the UI
toolkit (`ui/`: theme, gestures, widgets, `FrameDiff`), then graphics (`gfx/`)
and the workers of §3, then the `Platform` trait with its Kindle, Kobo, desktop
and headless backends. Everything is paged: nothing scrolls. The phone is §7.

Only `platform/` knows which device it runs on. Everything above uses physical
units (`mm`/`pt` converted via `Theme::for_dpi`) and `Platform`. Device folders
come from `platform::storage::paths()`; modules in `verso-core` get a
`CorePaths` (folders, storage sync, free space) instead, through `Store::paths()`,
read settings only as `Store::config()` (a `CoreConfig`, pushed on every
settings load and save), and reach Wi-Fi through
`verso_core::network::Network` (`wifi::Keeper` implements it; no holds in
manual mode). The device's name in
text comes from `platform::device_name()` ("Kindle", "Kobo" or "Tolino", set
when the platform opens; the Wi-Fi page writes `{{DEVICE}}`); don't hardcode
`/mnt/us`, "Kindle" or add `cfg(feature = "kindle")` above `platform/`.

Settings pages are data (`screens/settings/`): sections of rows built from the
stored settings and the page's state, which search also indexes, so a new
setting is one row rather than drawing and touch code. `SettingsPage` builds
them again only after a save or a call into the page (a touch on a row, a
key, a worker's news, a tick), not on every draw.

### Event loop (`crates/verso/src/main.rs`)

1. `--prelayout` enters `document::prelayout::run_child()` before any UI or logging.
2. Each turn applies pending light changes, draws with `app.frame()` and, when
   it returns rectangles, calls `platform.present` and then `app.after_present()`.
3. Work that can wait goes after the first presented frame: `worker.start()`
   (book fonts), crash cleanups, the started marker of an update trial (5 s
   later), the update check.
4. `app.on_quit()` may refuse to exit when a durable save fails.
5. A new orientation, `ui_font` or language drops the old screen stack and
   rebuilds it from `RelayoutState`; `Screen::take_reader` carries the open book
   through a font or language change without laying it out again.
6. Up to `MAX_BATCH` ready events are handled before the next frame, so drags
   coalesce into one redraw.

Background threads wake the blocking event wait through a cloneable
`verso_core::device::Waker` (`eventfd` polled alongside evdev on Kindle; `EventLoopProxy`
on desktop; condvar in headless mode).

Screens return a `screens::Action` instead of changing `App`. `App` draws the
app-wide overlays above them; their order is in `app.rs`.

---

## 3. Threads and child processes

| Worker | Owner | Responsibility |
| --- | --- | --- |
| **Main UI thread** | Process | Owns `Platform`, `App`, `Canvas`, `FrameDiff`, `Screen` stack and `GestureDetector`. Never blocks on engine, disk scan or network I/O. |
| `verso-book` | `document::thread::Worker` (`Rc`) | **Sole owner of `CreEngine` / `CreDocument` and the open `PdfDocument` (whose MuPDF context and capped resource store live and die with it).** Registers fonts on `Command::Start`, opens books, lays out typography, renders pages + neighbor prefetch into a bounded `PixelPool` (≤4 buffers within the device's page budget), resolves TOC, links, selection, incremental search (60 ms slices) and annotations (a relayout keeps checked ones painted and only re-locates them), and calls `malloc_trim(0)` on book close. |
| `verso --prelayout` | `document::prelayout::Runner` (child process) | Runs at idle (`nice 19`, `IOPRIO_CLASS_IDLE`, `PR_SET_PDEATHSIG(SIGKILL)`) to pre-populate crengine's `.cr3` cache for up to 8 likely-next books (skipping slow books and keeping MRU index 0 pinned). Killed before any interactive book open, followed by `verso_cre_cache_reload()`. Never writes Verso JSON data. `verso-book` starts it only after reading `home.json`, the library index and `books/` to check that some book needs layout. |
| `verso-library` | Shared via `Weak` in `Store` | Incremental EPUB, FB2, TXT, PDF, comic and Markdown scanning (a `.txt` is a book only by the text-file rule in `library/format.rs`, applied here, in discovery, folder counts and `apply_home`; a change to it rescans; the scan and folder counts skip discovery's app folders at the storage root; Kobo builds also scan the store's `.kobo/kepub` folder (`CorePaths::store_books`) as extensionless EPUBs, hiding DRM-protected books and keeping store books read-only; each core `Store` registers the folder for `BookFormat`, so a process that opens store books, like the `--prelayout` child, must hold one), metadata/cover extraction (FB2 and TXT stream, never calling crengine) (short-lived MuPDF contexts for PDFs/comics, dropped before returning; upload checks and language detection do the same), tile thumbnails, `library.json`/`home.json`/`opened.json` rebuilds, folder hierarchy and Browse by’s metadata groups (`library/groups.rs`, in each snapshot; the screen builds only Status, from reading states), sleep pictures and book sleep covers (prepared once each, so sleep only decodes a small cached PNG), Home/Library warm-up, recursive delete counts and folder/selection deletes (including reading-state removal). Ordinary work pauses while reading or during Wi-Fi transfer; a one-shot sleep cover still runs for an opening book. |
| `verso-thumb` | `screens::books::Thumbnails` | Decodes cached cover PNGs (bounded cache: 6 MiB `Gray8`, 18 MiB `Color32`) and prefetches visible/nearby library pages and Home covers. |
| `verso-dictionary` | `Store::dictionary_service` (`OnceLock`, lazy) | **Sole owner** of StarDict indexes/definitions, `dictionaries.json` writes, `.vwf` mmaps, Hunspell handles (`malloc_trim(0)` on release), swapping/removing downloaded packs, and deleting native dictionaries. |
| `verso-dict-download` | `dictionary::downloads` (`Store::dictionary_downloads`) | Fetches the signed `dictionaries/catalog.json`, downloads/resumes pack archives, checks SHA-256, unpacks to `.staging/<id>`, and hands off to `verso-dictionary` to swap in. |
| `catalogue-fetch` / `catalogue-test` | Open catalogue / Settings | Up to three fetch threads parse feeds and search descriptions or scale covers. Each mailbox drops stale replies. Settings tests the connection on a separate thread. |
| `verso-opds-download` | `Store::catalog_downloads` (lazy) | Owns `catalog-downloads.json`. Streams one job at a time through `library::intake`. The library worker applies completed downloads even while reading. |
| `verso-annotations` | Per open `Reader` | Checks KOReader `.sdr` mtime before hashing, computes the book fingerprint (`library::fingerprint`, the one way to make or check one), loads/commits immutable annotation records + manifest, KOReader highlight import and Markdown export. |
| `verso-position` | Per open `Reader`, or phone `AudioSession` | Single ordered FIFO writing `books/<id>.json` (`Presented`, `Status`, `Language`, `Seen`, `SyncSeen`), `reading-speed.json`, reading statistics (`stats/`) and syncing `home.json`/`opened.json`. |
| `verso-sync` | `Store::sync()` (`OnceLock`, lazy, stripped from worker clones) | **Sole owner of `sync-state.json` and every progress-sync request** (kosync over ureq; plain HTTP only for an `http://` sync address). The UI only sends jobs (`Pull`, `Push`, `Flush`, `SyncNow`, `Check`) and takes replies; it never waits. The reader learns which of its handed pages really went from `Service::take_sent`, and ending a session right after *Sync now* queues none the server has. Pushes queue in `pending`; every send GETs first and drops the push when another device has a newer record the reader hasn't answered, except one no further on than the page sent on a server that only moves forward (CrossPoint Sync, Readest; not for `from_backfill` positions). Where `Host::newest_wins` (the phone), the position read last wins instead when the server's times can tell, `CheckBooks` asks about the books being read, and new records wait in `offers()` until `Settled` (`service/newest.rs`; on the e-readers `Settled` only drops the pending page the reader left for a record); there, pages read while sync is off wait in `pending`, waits count the time asleep, and `Reconnected` ends only a network error's wait. What the open book does with a record (move, card or pill) is `verso-mobile`'s `reader/sync.rs`. Network errors back off (1, 5, 15 min or `Retry-After`), and a 401 stops automatic sync until the login changes. Whether a request may go out, and whether to hold Wi-Fi for it, is the `Reach` hook's call from the trigger and the `WifiRule` setting (`service::reach`): in Automatic Wi-Fi mode open, wake and close hold Wi-Fi when the battery is at the rule's level or charging, and *Sync now* always holds; everything else needs a connection already. A login's first online *Sync now* reads `library.json` and `books/<id>.json` once (`Hooks::opened_books`) to queue every opened book it hasn't sent, and, when that login is back after another one, those whose place changed since; a `PUT` 404/422 (from Readest also 400) drops only that book, and a 409 (Komga holds it twice) or a 413 skips it but keeps it pending. Readest's sign-in with a code and sign-out are jobs here too (`service/sign_in.rs`): they run with sync Off and with no login, poll between other jobs while holding Wi-Fi, end at sleep, and the Server page reads their step from `Shared`. Its key is kept apart from the other servers' login and never goes to them. It also sends highlights to a clippings API (CrossPoint Sync's, Readest's; upload only, `service/clippings.rs`): the reader marks a book due with `Job::Annotated` (no network), and the books go after the positions in a job, limited per job outside *Sync now*, only once the server has the book's position. Sleep's send races Wi-Fi going off, so highlights made just before sleep often wait for the wake. Rules: `sync/service.rs`. |
| `verso-navigation` | `Books` | Coalescing async writer for `library-navigation.json` and the library sort choice (`library_sort` in `settings.json`, serialized with other settings writers through `Store::update_settings`), queued after the frame presents, so FUSE fsyncs never stall UI turns. |
| `verso-wifi` / `verso-wifi-bt` | `wifi::Keeper` (one, in the app's `Store`) | **Sole owner of Wi-Fi switches.** Features take a `Hold` (workers may block in `wait_connected`); screens only read `Status`. `-bt` brings Bluetooth back after an off. In Automatic mode it also notes the launch state for `verso.sh` to restore. Rules: `platform/wifi/keeper.rs`. |
| `verso-net` | `App` (`DrawerWorker`, `Arc`, lazy; shared by the Top Drawer and Settings → Wi-Fi & transfer) | Reads Wi-Fi, Bluetooth and SSH state and runs SSH start/stop off the UI thread. Each Bluetooth switch gets a one-shot `verso-bluetooth` thread, as it can take tens of seconds. |
| `transfer` / `web-*` | `transfer::Session` | Active only while Wi-Fi transfer is open: HTTP server (≤12 connection threads, ≤6 per client address), firewall port 80, `verso-mdns`, 10-minute idle stop, 60 s sleep-timeout refresh. |
| `verso-calibre` | `calibre::Connection` (the Calibre screen) | **Sole owner of `calibre.json` and the calibre socket** while the screen is open: UDP discovery (inbound UDP 8134 opened only for the search, marker `/tmp/verso-calibre-firewall`), then one TCP connection answering calibre's Smart Device App requests (`calibre/session.rs`). Books arrive through `library::intake` and deletes through `files::delete_book`, like Wi-Fi transfer's. Holds Wi-Fi while connected and keeps the device awake on calibre's requests and book bytes, not its keep-alive `NOOP`s; the UI only reads `Status`. |
| `update-check` / `update-wake` / `update-download` / `update-files` | `update::Updates` | One-shot HTTPS manifest check (`ureq` + `rustls`; with Automatic Wi-Fi off, a check due after a wake waits up to 2 min for Wi-Fi), archive download, hash/signature check and staging; module installs and removals; `update-files` scans the drive for update files (§5). |
| `online-lookup` | `online::Service` | Wikipedia and translation (Google `gtx` or optional DeepL Free/Pro API) requests: at most 3 short-lived threads, each checking Wi-Fi (in Automatic mode, holding it and waiting) before opening a socket; blocking calls can't be aborted, so each tab's `online::Worker` drops obsolete replies by request ID. |
| `lipc-wait-event` ×2 | `Kindle::power` / `Kindle::_hal` (children of threads `verso-power` / `verso-hal`) | Stream `com.lab126.powerd` events and `com.lab126.hal` USB events (`PR_SET_PDEATHSIG(SIGTERM)`). The powerd one exiting emits `Event::Quit` so Verso returns cleanly via the launcher; the hal one exiting falls back to powerd for cables. |
| `verso-remotes` / `verso-remote-port` | `platform::kindle` | Page-turner remotes: opens the ones that appear in `/dev/input` (inotify) and hands them to the UI thread; answers page turns on 127.0.0.1:8323. |
| `verso-motion` | `Kindle::motion_watcher` | Only while auto-rotate is on and the Kindle is awake: reads the orientation interrupt (`bma_interrupt`, `bma4xy_feature` on the Scribe 2, the sensor itself, `kx132-accel`, on the 2022 Scribe; never grabbed) and the sensor's sysfs x y z (`value` or `acc_value`), and sends turns that held for 1 s through a channel and the waker. |
| `verso-ambient` | `Kindle` (`platform/ambient.rs`) | Only while auto brightness is on, the startup probe found a light sensor and the Kindle is awake: powerd sets the light (`flAuto`, written by `verso-light`), and this reads its `flIntensity` every 5 s (every second while the Top Drawer is open), with `alsLux` for the log, and sends it through a channel and the waker. Never written back. Unjoined on stop (a stop flag, no join): a read in flight finishes on its own. |
| `verso-light` | `Kindle::light_writer` (lazy) | Coalescing frontlight writer (`platform/kindle_light.rs`): keeps only the newest pending level and runs `lipc-set-prop` off the UI thread. While auto brightness is on it writes only the warmth, and a brightness the user drags to. |
| `verso-report-send` | `ReportSheet` | Takes a Wi-Fi hold in Automatic mode, reads bounded report and credential files, redacts, compresses and uploads. Closing the sheet or sleeping cancels preparation. A request already in flight can finish. |
| One-shot helpers | Various | `verso-input-init` (touch and buttons open during the first frame), `verso-postpone` (idle sleep, while a remote is used), `verso-frontlight` (startup read), `verso-wake-light` (the `light:` log lines in the 2 s after a wake), `verso-sleep` (the Sleep tile's `lipc`), `verso-language` (`whatlang`), `verso-koreader` (bulk import), `verso-report` (`report.sh`), `verso-stats` (Stats screen history read), `verso-update-save` (Later or Skip's `state.json` write), `verso-storage` (About's `statvfs`, which is FUSE), `started` (5 s trial marker), `ssh-restart`, `verso-screenshot` (encodes and writes a copy of the canvas `App::frame` took; one at a time). |

### Live text preview (`screens/reader/replies.rs`, `document/thread.rs`)

- While the Text sheet or Font list is open, each change sends `Command::Layout { preview: true }`, and crengine lays out only the section at the anchor where the book allows it (`Reply::Preview`).
- A preview never moves `Reader::anchor`, saves a position, prefetches neighbours or updates the page count. It refreshes with `Ui`, not `Full`.
- Closing the sheet, or sleeping with it open, sends `preview: false` at once for one full layout; the preview stays on screen until it lands, and a page turn waits for it.
- crengine must never save a partial layout to `.cr3`: `getToc()` is off limits in partial mode, because it marks the cache stale.

---

## 4. Drawing, damage tracking and e-ink refresh

### Dual-mode canvas and rotation

- `Canvas` (`gfx/canvas.rs`) selects `Gray8` (1 byte/px) or `Color32`
  (4 bytes/px, when `has_color_panel && bpp == 32`) once at startup, branching
  per draw call rather than per pixel. Monochrome Kindles keep 1 byte/px
  buffers, 8-bit crengine rendering and grayscale cover caches.
- **Pictures are dithered** on `Gray8` to the panel's 16 grays (ordered 8×8,
  `crates/verso-core/src/gfx/dither.rs`; panel grays stay exact): crengine's `setDitherImages`,
  gray PDF parts of pages with images, and the canvas `*_picture` blits.
  Draw new picture paths through those; something drawn every frame (library
  covers) is dithered once into its cache and copied with
  `blit_dithered_gray_picture`.
- Kindle panels cannot rotate in hardware (`canRotate = 0`), so Verso turns
  frames as it copies them (`Orientation`, which also maps rects and touches).
  Sleep covers stay portrait, upright as the device is held.
- **Dark mode:** screens draw light-polarity pixels; `Writer` flips them on the
  copy into `/dev/fb0` (and simulators), while covers, behind-cover strips,
  sleep covers, viewer images and crengine book images/colored text pre-flip so pictures stay
  normal and colored text keeps its hue with inverted luma. Live switching defers
  `canvas.dark` and `App::frame()` up to 500 ms while `Reader` re-renders, then
  commits with one `Full` refresh. `DarkRefresh` (`dark_full_updates`,
  `dark_pictures`) applies live in `plan_refresh`.
- **Dark rendering:** `Display` picks `DarkRendering` from the panel; it is not
  a setting. 8-bit mono MTK with eclipse waveforms uses driver night mode
  (`GRAYSCALE_8BIT_INVERTED`), color MTK and i.MX with them use `Eclipse`
  (software flip), panels without them `Light`. Under driver night Verso owns
  the grayscale flag (`GrayscaleFlag`): night while dark, day while light, even
  if Amazon's dark mode was on. It puts the value found back at exit; while the two differ, `/tmp/verso-fb-grayscale` holds it so
  `verso.sh` restores it after a crash. A Kindle found turned at launch (set to
  its profile's `upright`) notes its found rotation in `/tmp/verso-fb-rotate` the same way. Dark frames never get eclipse waveforms
  until night mode is engaged: if the switch fails, they use `Light` (one
  `warn` line), with no retry until Verso wants a different flag value.

### Frame comparison and refresh planning (`ui/damage.rs`, `app.rs`)

Screens redraw the full logical scene into `Canvas`; `FrameDiff` compares it
against the previous frame in **16×16 tiles**:

- **Hints & ordering:** changed tiles take the strongest overlapping widget
  hint (default `Ui`), merge into rectangles, drop rects subsumed by stronger
  forced updates, and sort **non-flashing before `Clean` and `Full`** so
  non-blocking flashes never stall same-frame chrome updates. On i.MX Kobos
  `Display` sends a frame's `Ui` rects as one refresh (`waveform::merge_ui`).
- **`Fast` is binarized** where it changed (`FrameDiff::binarize_fast`; why is in
  `ui/damage.rs`). A gray-only mark (a `LINE` slider track) vanishes under
  `Fast`, so widgets draw it black while pressed.
- **Solid dark fills use `INK_FILL`, never `INK`**, or text ghosts through them on
  i.MX. Text, icons and outlines stay `INK`.
- **`fast_debt`:** every `Fast` rect is remembered and given a `Ui` pass once
  the finger lifts; the lift also forces that redraw.

### Waveforms and flash cadence

| `RefreshMode` | Purpose | Light mono | Light color | Dark mono (eclipse) | Dark color (eclipse) | Flashes? |
| --- | --- | --- | --- | --- | --- | --- |
| `Fast` | Press feedback, slider drags, selection | `WFM_DU` | `WFM_DU` | `WFM_DUNM` (MTK) / `WFM_DU` (i.MX) | `WFM_DUNM` / `WFM_DU` | No |
| `Ui` | Menus, chrome, `fast_debt` cleanup, wake strip | `WFM_GL16` (MTK) / `WFM_GC16` (i.MX) | `WFM_GL16` | `WFM_GLKW16` | `WFM_GLKW16` | No |
| `Page` | Reading page turns | `WFM_REAGL` | `WFM_GLRC16` | `WFM_GLKW16` | `WFM_GLRCK16` | No (i.MX light `REAGL` is a full update that doesn't flash) |
| `Clean` | Pictures only: image pages and covers (Tiles grid paging, Home/Library, sort and view, scans, moves, selection results; List uses `Ui`) | `WFM_GC16` | `WFM_GCC16` | `WFM_GCK16` | `WFM_GCCK16` | Light; dark per `dark_pictures` |
| `Full` | Light chapter starts, periodic flash, wake, first frame, sleep cover, dark mode switches, layout changes, drawer Refresh, drawer close (its area only) | `WFM_GC16` | `WFM_GCC16` | `WFM_GCK16` | `WFM_GCCK16` | Yes |

Eclipse modes gate on `has_eclipse_wfm` and the rendering (`Light` uses the
light columns). A dark `Clean` is partial by default (`Changed`), flashing with
`Full`, and planned as `Page` with `NoFlash`; `dark_full_updates` makes
`WFM_GLKW16` flash. `FlashFence` gates on `Clean` and `Full`. Only `Full` is the whole-screen clean: `refresh_all(Full)`
drops queued refreshes and fast debt.

- **Periodic cadence (`reader/mod.rs`):** flashes every `page_flash` turns
  (default `0` = never). Pages with images request `Clean` and TOC chapter
  starts `Full`; both reset the counter. In dark mode
  (`EventCx::dark`) `dark_page_flash` replaces `page_flash` when set, chapter
  starts flash only with `dark_chapter_flash`. Rapid turns (`< 400 ms` apart)
  defer periodic flashes up to `2 × page_flash` turns.
- **Screen cadence (`App::pace_screen_flash`):** outside the reader, every
  `screen_flash`th screen change or unflashed list page becomes a `Full`. A
  screen with pages must report them through `Screen::take_page_change`.

---

## 5. Persistence and file formats

All user data lives under `/mnt/us/verso/data/` on Kindle (`$XDG_DATA_HOME/verso-sim`
or `VERSO_DATA` on desktop). Every durable write goes through
`store::atomic_bytes` (write `<path>.tmp`, `sync_all`, `rename`, sync parent dir
tolerating `EINVAL`/`ENOSYS` on FAT/FUSE; each folder's existence and dir-sync
support are checked once per run).

```
<data>/
  settings.json                Global Settings (field-by-field fallback on parse error)
  catalogs.json                OPDS servers and logins (v1). Store::update_catalogs serializes edits. Passwords are stored in plain text. The catalogue API returns only has_password.
  catalog-downloads.json       [catalogue id, entry id, book id] triples, oldest first. Keep the newest 2,000 and prune removed catalogues. The queue is session-only.
  library.json                 LibraryIndex (v1): book paths, ids, stamps, metadata, covers
  home.json, opened.json       Derived Home summary (v8, ≤64 KiB) and folder-preview ranks (≤256 KiB)
  home-synopsis.json           The Continue reading card's synopsis excerpt (book id, file stamp, plain text, ≤8 KiB), written by its read thread; a mismatch means read again
  book-links.json              Ebook and audiobook pairs of `audio` builds (v1, by book id, ≤2 MiB): links and pairs the user refused (`library/links.rs`). A missing book keeps its link; `Store::remove_books` drops it
  library-navigation.json      Saved Library view (Browse by), folder or group, and pages
  reading-speed.json           Global seed reading speed (chars/sec)
  books/<id>.json              Authoritative BookState (XPointer or `pdf:<page>[.<part>]`, page, progress, finished, status_at, rereading, did_not_finish, language, reading_speed, reading_info, pdf_view, koreader_seen, sync_seen, wikipedia_language, stats, audio)
                               hide_notes inherits Settings when unset. hidden_sections stores {position, level}. progress counts main text only. raw_progress records whole-book progress for reopening when it differs. In a readaloud, listening moves last_opened: compare or send a text position with `text_at()`, and ask for any place with `has_place()` (`store/audio.rs`).
  sync-clippings.json          Highlights sent to the server (written by `verso-sync` only, scoped to the account without the password key): books `due`, per book the ids and digests `sent`, ids `removed` (never reused), `backfilled`, `unsupported`. Losing it resends every highlight, which the server takes twice harmlessly
  calibre.json                 Written by `verso-calibre` only: calibre's device info and, by calibre `lpath`, each book's file (with its size and modified time) and calibre metadata (without its bulk: thumbnail, custom columns, description); pruned of missing or replaced files, and seeded once per change from calibre's USB/MTP `metadata.calibre`
  sync-state.json              Progress sync (rebuildable, written by `verso-sync` only): this device's id, cached book keys by library stamp and matching (kosync partial MD5, or a file name MD5 that holds while its file exists), pending positions with the book details (title, authors, language, file name) captured at queue time; scoped to `login`, matching included (cleared on change): pushed timestamps and the `places` they were for (both kept for the last 3 other logins), the position last `sent` to Readest (its records don't say who wrote them) and, whatever the login, `last_sent` to any server (a Readest record at or just behind it is our own, saved again), `refused` (records that stopped a send, which *Sync now* reports until they are dealt with; on the phone every unanswered one, also for opening offline), `from_backfill` (which pending positions the backfill queued), `clock` (the server's minus ours, phone only), `backfilled`, `returned` (the login was used before, so the backfill also compares `places`). A book's `pushed`/`refused` also clear when its key changes under the same matching; a `sync_seen` covers only records read under its matching and key
  stats/YYYY.json              Reading sessions of one local year: the source of truth
  stats/books.json, stats/summary.json  Finished-book names/dates (kept after deletion); derived today/week time, so Home never parses a year
                               (stats files newer than the build are ignored and never rewritten)
  covers/<k2>/<key>[-s|-WxH].png, home-covers/  Cover thumbnails sharded by the key's first 2 hex digits (FAT32 limit; sizes in covers/sizes.json), 288×432 except the square ones of `audio` builds (`covers::square`, so read a book's size from `covers::size`); the Continue cover, at most two sizes
  annotations/book-<id>.json, annotations/<rec-id>.json  Atomic per-book manifest (v1, record ids + import tombstones + the book's name, kept after deletion) and immutable highlight/bookmark records (never edited in place); exports/ holds exported Markdown highlights
  dictionaries/                Native StarDict folders
  hunspell/                    User-installed Hunspell .aff/.dic pairs
  dictionary-cache/, dictionaries.json  Rebuildable StarDict search indexes; sets, ordering, enabled/disabled flags
  dictionary-folders.json      Extra StarDict folders (Kindle default: KOReader's dict dir)
```

App-level files sit beside `data/` in `/mnt/us/verso/`: `installed.json`,
`cache/` (crengine `.cr3` cache capped at 256 MiB and a quarter of free space, `fonts.list`, `prepared.json`),
`running` (the launcher's session marker), `update/` (`state.json`, `staged/`,
`previous/`, `trial`, `rollback.json`, `seen-version`, `journal-*`), `reports/`, `ssh/`, `bin/`,
`tools/`, `fonts/`, `wordforms/` and `dictionaries/` (installed dictionary packs,
`installed.json`, cached `catalog.json`, `.download/`, `.staging/`). The user's
pictures are in `sleep/`; prepared copies and the last shown are in
`cache/sleep/` (`library/sleep.rs`). `covers/` below it keeps four book covers
(`library/covers.rs`), prepared at launch/open/fit changes; sleep loads PNGs only.

### Updates and modules (`verso-update`, `update/`)

- **Hosting:** `.github/workflows/updates-mirror.yml` copies each published
  GitHub Release to a public R2 bucket, `updates.verso-reader.app`: the
  Kindle's files at its root and the Kobo's under `kobo/`, archives first and
  manifests last, so a manifest never names a missing file. Manifests,
  catalogs and the KPM repository `kpm.json` are `no-cache`, archives immutable.
  Every build keeps the address it shipped with, so it can't move. The host isn't trusted (the manifest is signed), and the app has no
  GitHub fallback. `release.sh` publishes only plain versions as latest;
  pre-releases (`--prerelease`) never reach the mirror or devices.
- **Kobo:** its components are in `dist/kobo/components.json`, its manifest is
  `kobo/latest.json` with its archives beside it, and its install root is
  `.adds`, so `verso/` components land in `.adds/verso`. Starting files
  (`stage::ENTRY_COMPONENTS`) include the NickelMenu and KFMon entries. Its
  archives are `kobo-<id>-<version>.tar.gz` so both platforms share one
  GitHub Release, where its manifest is `kobo-latest.json`
  (`scripts/release-assets.sh` maps the two layouts).
- **Components** are listed in `dist/components.json`. A **module** is one with
  `required: false` (data or helper files, never app features): updated only
  once installed. A release changing only absent modules is not an update.
  `licenses` (`verso/licenses/`) is required, so OTA installs carry the
  third-party texts.
- **Installing a module** online needs a device up to date with the newest
  manifest, the only release whose archives exist (`check::installable_module`).
  Hints elsewhere (font list, Dictionaries, lookup) read only `state.json` and
  offer only what `Updates::offers` returns.
- **Module changes go through the launcher** like updates (a staged plan, trial
  start, rollback), because fonts register at engine start and word-form packs
  are memory-mapped. The release version stays: a plan whose `from` equals its
  `version` hides Go back, and rolling it back skips no version.
- **Font modules** install to `verso/fonts/<pack>/` (the only font subfolders
  scanned). They change crengine's font hash, so each book lays out again;
  the hash is part of the pre-layout key, so idle pre-layout redoes them.
- **Updating from files:** release zips embed the signed manifest and
  `.minisig` under `files::RELEASE_DIR` (`verso-release embed-signature`;
  `verify` requires it). Offers from files live in memory only: nothing from a
  file is written to `state.json`, and its jobs never use Wi-Fi. The files used
  are deleted only once `installed.json` carries their hashes (`update/files.rs`).

### Dictionary catalog and installer (`verso-update`, `dictionary/downloads.rs`, `verso-dict`)

- **Catalog & key:** `dictionaries/catalog.json` sits on the same R2 bucket,
  signed by `keys/catalog.pub` (`CATALOG_KEYS`, trusted comment
  `verso-dictionaries <date>`). Release keys never verify the catalog and
  `catalog.pub` never verifies app releases, so a leaked catalog key can't ship
  code.
- **Installer:** `verso-dict-download` downloads, checks and unpacks to
  `.staging/<id>`; only `verso-dictionary` swaps the folder in and adopts its
  index (`dictionary/downloads.rs`).

### Lookup: context window, longest match and compounds (`dictionary/worker.rs`)

- A long-press on a word sends the text around it too (`verso_cre.h` has the
  limits); a dragged selection sends none. Each dictionary tries, in order, an
  all-Han window's split word, the longest phrase over or after the tap, then
  the tapped word: exact, then base forms. Japanese also deinflects each span
  ending in Hiragana, those starting at the tap first; the window's eight
  clusters bound what it can reach.
- Each match records its range and query, and the reader refits the highlight
  (`SelectionQuery::Geometry`) whenever the dictionary shown changes it.
- Compound parts are a second pass, after every dictionary has missed the word
  and its base forms, and only for the languages in `forms/compound.rs`.

### Release notes

The manifest's `details` holds the full notes (`dist/release-notes/<VERSION>.txt`).
Its short `notes` stay for builds up to beta.10, which refuse a manifest with
longer ones, so `verso-release pack` derives them (`legacy_notes`). When What's
new shows: `update/whats_new.rs`.

### Position-writer ordering rule (`store/position.rs`)

1. **Presented-only:** a page enters `verso-position` only from
   `Reader::after_present()` after `platform.present` returns; speculative or
   prefetched pages never enter the FIFO.
2. **Single FIFO:** `Presented`, `Audio` (a place really played, with `AudioSpeed` and `ReadaloudMode`), `Status` (finished/unfinished/rereading/resumed),
   `Language`, `Seen` (KOReader), `Seed`, `HideNotes`, `HiddenSections` and `ReadingMark` all serialize through `verso-position`
   so background metadata never clobbers a newer reading position. `Stats`
   uses the same FIFO but is best effort: sent with `Flush`, or on a turn or
   pause 10 minutes after the last, and a failure never blocks close. Consecutive
   `Presented` or `Audio` saves coalesce to the newest without crossing each
   other, barriers or status changes. On the phone a readaloud's reader and
   player share one `Writer` until both close. Their claims queue separately
   in `verso-mobile/src/turns.rs` so replacement sessions wait for prior saves,
   and its `Notice`s tell each of the other's status changes and sound: time
   heard is listening, never reading too.
3. **Authoritative vs derived:** `books/<id>.json` is authoritative; `home.json`
   and `opened.json` are derived caches serialized under `SUMMARY_WRITE` and
   updated only on fresh open, status change and `Flush`. Adds reselect Home
   from the old summary plus the added books (`Store::add_to_home`), so any
   change that can make a book Home doesn't show a winner must reselect.
4. **Barriers:** close, sleep, relayout and quit send `Flush`, which retries any
   failed save and acknowledges only after durable disk commit.
5. **External cache coherence:** `StoreBackend` tags its cached `BookState` with
   `Store::book_saves` so routine page turns skip FUSE re-reads yet pick up
   external writes (`edit_books_since`, `set_finished`, bulk import, etc.). Every
   writer of a book record holds `Store::lock_books` and bumps the counter before
   releasing it, so a page-turn write can't overwrite an external save. A menu
   edit reads the record under that lock too, so it can't undo a page turn.

### Freezing writes for live-data restart

When developer-mode Wi-Fi transfer edits live files under `data/` (`stats/`
included), `Store` sets `live_data_edited`. Choosing **Restart** calls `Store::freeze()`, registering
the data root so `atomic_bytes` and `remove_book` become no-ops during teardown
and Verso exits with `EXIT_RESTART` (87) for the launcher to relaunch cleanly.

---

## 6. Cross-module rules

- **crengine is single-threaded and generational:** only `verso-book` calls
  `crengine-sys`. Every reply carries a monotonic `generation` (preserved across
  orientation rebuilds via `RelayoutState::book_generation`) and request ID so
  stale replies are always dropped.
- **Screens vs crengine pages:** the `verso_cre` interface counts screens.
  With two pages in landscape a screen is two crengine pages (the shim's
  `screen_range` spans both), so every page number, range and search slice
  crossing the FFI is a screen; the Rust side never sees the internal page.
  Only `PageLayout::effective_two_pages` decides whether two pages show.
- **Complete font registration:** every font in the configured font directories
  must register (via `fonts.list` or file open) so crengine's `font_list_hash`
  stays stable across runs; omitting a font invalidates every cached `.cr3`.
- **Prelayout coordination:** always call `prelayout.before_open(&engine)` (kill
  child + `verso_cre_cache_reload()` once a run started its engine) before opening a book.
- **One interface language:** screens take `Store::l10n()` when built and
  never re-sync it; `DrawCx` and `EventCx` carry `App`'s same handle. A
  change (`Action::Language`) is applied only in `App::prepare_rebuild`,
  which rebuilds every screen, as for the interface font. Decimals reach
  Fluent as text from `format::decimal` (Fluent prints a dot).
- **Two stores, no self-cycles:** `app_store::Store` (settings, device) derefs to
  the core `store::Store`; core modules name only that, workers its `worker_clone`.
- **Sort keys are built once** per index or sort change (`library::sort::Keys`;
  Recently read also when the opened order changes), so comparisons never fold
  text or parse numbers.
- **Immutable annotations:** editing a note or a highlight's style writes a
  new `<rec-id>.json` and atomically swaps `book-<id>.json`; never mutate an
  existing record file in place. A commit re-serializes every loaded record and
  compares it with its file byte for byte, so a new record field must be left
  out at its default (like `kind`, `style`, `color`), and a build that
  doesn't know a field can't save in a book whose records carry it. A
  reader's `verso-annotations` holds its book (`annotations::owners`) and is
  its only writer; other edits (phone Notes) run inside `Owners::edit`, which
  refuses a held book, or go to the open reader.
- **Launcher owns Kindle UI processes:** Rust never signals `awesome`,
  `JunoStatusBarDriver`, `pillow` or `volumd` directly, and Amazon's UI stays
  paused through sleep: Verso always draws its own sleep screen.
- **One HTTPS stack:** updates, lookup, sync and catalogues use `net.rs`
  (`ureq`, bundled `webpki-roots`, bounded replies). `get_answer` and
  `put_json` (kosync's login headers) never follow redirects: ureq strips
  only `Authorization` on a cross-host redirect. Looked-up text comes from
  someone's book: it never goes into the log, and replies are never stored.
  Optional DeepL API keys are sent only in `Authorization: DeepL-Auth-Key`,
  never echoed by Wi-Fi transfer GETs, and redacted from problem reports.
- **Never edit `third_party/`:** patch library code at build time instead.

---

## 7. The phone app

| Where | What it owns |
| --- | --- |
| `crates/verso-core` | The rule itself and its durable write, once for every app. |
| `crates/verso-mobile` | What the phone does with it: UniFFI objects with flat records, requests and `drain()` events, phone settings. Core types never cross the bridge. |
| `mobile/shared` `commonMain` | UI, view models and the interfaces they call (`core/`). It never sees a generated type. |
| `mobile/shared` `androidMain` | Those interfaces over the generated bindings, and Android's services (files, Keystore, network). |
| `mobile/androidApp` | The application, activity and manifest. `VersoApplication` holds the one `AndroidVersoCore`, never an activity. |

The phone shares facts and durable transitions with the e-ink apps, not a
reader session: `verso` and `verso-mobile` each have their own, because
presentation, sleep, scrolling and gestures differ.

- **One bridge thread.** Feature objects are used only on `BridgeDispatcher`'s
  thread, except to hand over a linked folder's listing (`LinkReplies`). Rust
  threads only call `Waker::wake` with the subsystems that have something, and
  one drain is queued there for just those. A worker that several read from wakes
  them all, and whoever changes what a drain only finds by looking wakes for it
  (`bridge.rs`); a missed wake leaves a screen waiting. Never block the thread:
  it also turns pages. Its queue has no bound, because it carries deletions,
  cancellations and close.
- **A snapshot** is a `StateFlow` with the latest state.
- **A page's pixels** are handed over once (`reader/pages.rs`). Null from `pixels()`
  is no failure: a page still wanted is drawn again and comes with a higher
  revision, or `PageFailed` follows. So keep a bitmap that may be needed again.
- **A replaceable query** goes through `Slots`: the newest per key wins and the
  older caller gets null, as does one that was refused.
- **An accepted operation** goes through `Operations` (or `LinkReplies`): one
  outcome per request, null only when it was refused and changed nothing. Once
  sent, a caller that leaves cancels nothing. The outcome must not travel only by
  a flow that a late collector can miss.
- **A core worker's mailbox keeps only its latest reply**, so requests that each
  need an outcome wait their turn in `verso-mobile` (`send_next` in
  `dictionary.rs`).
- **Loss.** A panic or a dead worker (`WorkerGone`) ends most objects. `BridgeObject`
  then runs the adapter's `onLost`, which must settle every waiting caller, and
  makes another on a later use. Request ids start from 1 again except for
  dictionary and report requests. The library object stays and restarts its
  threads instead. A lost operation may still have been saved. Closing settles
  waiters too. Kindle and Kobo builds abort on a panic.
- **Listening.** The app has one player. `SessionAudioPlayer` (common Kotlin)
  holds the playback rules and `AudioBackend` (Media3) only makes sound. The
  book's `AudioSession` saves a place only for audio that really played or a
  jump reached. A readaloud's reader and player may be open together and share
  one position writer (`turns.rs`): never give a session a second one.
- **Storyteller and sync servers** at home need Android 17's local network
  permission. Ask only from a request the user made (`AndroidLocalNetwork`);
  background sync never prompts. A Storyteller token is used only with the
  address it was issued for.
- **Linked books** in chosen Android folders have no real filesystem path: core
  code opens books through `library::source`, never direct file paths.
- **Sample downloads** (`samples.rs`, `Subsystem::Samples`) start only when a
  screen asks, and accept only the pinned HTTPS origin, without redirects.
- **Settings** are the phone's own `settings.json`. Secrets are kept out of it, as
  it is backed up (`credentials.rs`).
- **Reports** (`Subsystem::Reports`, `reports/`): crashes and feedback go to
  Verso's server. The wire format, redactor and uploader are
  `verso_core::report`, shared so that other apps can use them; the server
  (`Verso-site`) validates the same format, so change both. Kotlin captures,
  and advances past a crash only once Rust says it is saved. Nothing reads or
  sends diagnostics until secrets and linked folders are known, as redaction
  needs them. A new log line that names a book, folder or login needs a rule in
  `report/redact.rs`. Builds keep their symbols for
  `scripts/symbolicate-android.sh`.
