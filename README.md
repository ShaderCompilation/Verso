# Verso

A fast, modern e-reader for Kindle and Kobo, written in Rust. It reads EPUB,
FB2, PDF, CBZ/CBT comics, Markdown and plain text.

**Website:** [verso-reader.app](https://verso-reader.app)

Verso is an alternative to [KOReader](https://koreader.rocks/) for people who
want good typography, fast page turns and simple controls instead of endless
settings. On a Kindle it launches straight from your library like a book (no
KUAL required), pausing Amazon's UI while you read and restoring it cleanly on
exit. On a Kobo it starts from NickelMenu or KFMon, and Kobo's own interface comes
back when you exit.

<table>
  <tr>
    <td><img src="docs/images/home.png" alt="Verso Home screen with the current book and recent books" /></td>
    <td><img src="docs/images/library.png" alt="Verso library with folder and book covers" /></td>
    <td><img src="docs/images/highlights.png" alt="Verso reader page with yellow highlights" /></td>
  </tr>
  <tr>
    <td align="center">Home &amp; continue reading</td>
    <td align="center">Folders &amp; covers</td>
    <td align="center">Highlights in color</td>
  </tr>
  <tr>
    <td><img src="docs/images/reader.png" alt="Verso reader page with a progress bar" /></td>
    <td><img src="docs/images/dictionary.png" alt="Verso offline dictionary lookup" /></td>
    <td><img src="docs/images/wikipedia.png" alt="Verso Wikipedia article on the lookup card" /></td>
  </tr>
  <tr>
    <td align="center">EPUB typography &amp; footer</td>
    <td align="center">Offline StarDict lookup</td>
    <td align="center">Wikipedia &amp; Translate</td>
  </tr>
</table>

## What Verso is — and isn't

**Verso focuses on reading books well:**

- **Formats:** DRM-free EPUB (2 and 3), FB2 (also zipped), PDF (with automatic
  margin crop and Page · Width · Columns views), CBZ/CBT comics, Markdown and
  plain text.
- **Fast, clean reading:** crengine EPUB layout with bundled Literata, the
  Kindle's built-in fonts, your own fonts (`/mnt/us/fonts` on a Kindle,
  `fonts` on a Kobo drive), live typography previews,
  customisable top and bottom bars, footnotes, full-text book search,
  highlights, notes, bookmarks and Markdown export.
- **Your library, your way:** Home screen with continue reading and recent books, a
  folder browser that uses your existing directory hierarchy, folder cover
  previews, search with an on-screen keyboard, finished-book tracking and
  one-way KOReader progress and highlight import.
- **Offline dictionaries:** StarDict lookup with sets, language routing,
  built-in English and Japanese word forms, Russian ones to download, and optional Hunspell dictionaries
  for other languages. Reuses KOReader's dictionary folder automatically.
- **Wikipedia and Translate:** tabs on the same lookup card, over your Wi-Fi,
  only when you ask.
- **Built-in Wi-Fi transfer:** a local web app on `http://verso.local` to add
  books, upload dictionaries, export highlights and manage files from a phone
  or computer, with a 4-digit pairing code and QR code.
- **E-ink native and light:** no animations by default (an optional page-turn
  animation on newer Kindles), targeted dirty-rect refreshes,
  low memory (~25–45 MB resident) and crash-safe launcher recovery.

**What Verso intentionally leaves out:**

- **Not a general system shell.** No plugin ecosystem, terminal, RSS reader or
  cloud sync service. If you want every format and every tweak, KOReader is
  excellent and lives peacefully next to Verso on the same device.

## Supported devices

**Kindle:** Verso requires a **jailbroken Kindle**. On firmware **5.16.3 and
later** launch it with the **Universal Hotfix** (directly from the library, no
KUAL needed),
**KPM** (recommended on 5.19.4+) or **KUAL**. Older models need their last
firmware with the **Universal Hotfix** or **KUAL**: **5.16.2.1.1** on the
Paperwhite 3, Basic 2, Oasis 1 and Oasis 2, **5.13.6** on the Voyage, and
**5.12.2.2** on the Paperwhite 2 and Basic (2014). The up-to-date
supported-devices list is at [verso-reader.app/install#devices](https://verso-reader.app/install#devices).

| Status | Models |
| --- | --- |
| **Tested** | Kindle Paperwhite 6 (12th gen, 2024), Kindle Colorsoft (2024), Kindle Scribe (2022), Kindle Scribe 2 (2024), Kindle Voyage (2014) |
| **Reported working (beta)** | Paperwhite 2 (2013), Paperwhite 3 (2015), Paperwhite 4 (2018), Paperwhite 5 (2021), Paperwhite 7 (2026), Basic 5 (2024), Oasis 2 (2017), Oasis 3 (2019) |
| **Untested (device profiles included)** | Colorsoft 2 (2026), Basic 3 (2019), Basic 4 (2022), Scribe 3 and Scribe Colorsoft (2025), Basic 2 (2016), Oasis (2016), Basic (2014) |
| **Not supported** | Kindle Touch (2011), Paperwhite (2012) and older |

**Reported working** models passed beta testers' everyday checks but aren't
fully verified yet. On any model not marked Tested, Verso shows a one-time
notice at launch. If you try it on another Kindle, **Settings → Help → Create
problem report** (or **KUAL → Verso → Create problem report**) writes a
redacted hardware and log report to `verso/reports/` that helps mark your
model tested.

**Kobo:** no jailbreak is needed. Verso starts on every Kobo with a
multitouch screen, on firmware **4.x**, **5.x** or the **6.0 beta**. Install
[NickelMenu](https://pgaskin.net/NickelMenu/) (recommended) or
[KFMon](https://github.com/NiLuJe/kfmon) first, to start it from. Kobo support
is still experimental: owners have reported the **Libra Colour** and
**Clara BW** working, and the other models have no report from a real device
yet.

| Status | Models |
| --- | --- |
| **Reported working** | Kobo Libra Colour, Kobo Clara BW |
| **Untested (device profiles included)** | Clara HD, Clara 2E, Clara Colour, Forma, Libra H2O, Libra 2, Nia, Elipsa 2E; Tolino Shine 5, Shine Color, Vision Color |
| **Untested, most likely to have problems** | Kobo Sage, Kobo Elipsa, Tolino Epos 3; Aura, Aura H2O, Aura H2O Edition 2, Aura Edition 2, Aura ONE, Glo HD, Touch 2.0 ([known limits](docs/user-guide.md#kobo-and-tolino-models-nobody-has-tested-yet)) |
| **Not supported** | Kobo Touch, Mini, Glo, Aura HD (single-touch screens) |

## Install and update

**On a jailbroken Kindle:**

1. Download `verso-<version>.zip` from [verso-reader.app/install](https://verso-reader.app/install)
   or [GitHub Releases](https://github.com/ShaderCompilation/Verso/releases).
2. Connect the Kindle by USB and unpack the zip into the root of its storage so
   it adds `verso/`, `extensions/verso/` and `documents/Verso.sh`.
3. Safely eject the Kindle and tap **Verso** in your Kindle library.

**On a Kobo:**

1. Download `verso-<version>-kobo.zip` from
   [verso-reader.app/install](https://verso-reader.app/install) or
   [GitHub Releases](https://github.com/ShaderCompilation/Verso/releases).
2. Connect the Kobo by USB and unzip the file into the top folder of the Kobo
   drive, so `.adds/verso/` sits next to `.kobo/`.
3. Eject the Kobo, then tap **NickelMenu → Verso**, or open **Verso.png** in
   the library (KFMon).

**On Android** (8.0 or later):

1. Download `verso-<version>.apk` from
   [GitHub Releases](https://github.com/ShaderCompilation/Verso/releases) and
   open it. The Android app has its own releases, named **Verso for Android**.
   If your device is 32-bit, as many older e-readers are, take
   `verso-<version>-armv7.apk` instead. Android asks you to allow installs from your browser or files app.
2. To update, install the newer APK over the old one, or add
   `https://github.com/ShaderCompilation/Verso` to
   [Obtainium](https://github.com/ImranR98/Obtainium), which can do it for you.

See the [Android guide](docs/android-guide.md) for the rest.

**Optional Kindle alternatives:**

- **KPM** (helpful on firmware 5.19.4+ if `.sh` items don't show up in the
  library, or if you prefer a package manager): the search bar drops commands
  containing `.` or `:`, so add the repository from kTerm. On Wi-Fi, type
  `;kpm install kterm` and then `;kpm launch kterm` in the search bar. In
  kTerm, run `/var/local/kmc/bin/kpm add-repo https://updates.verso-reader.app/kpm.json`
  and then `/var/local/kmc/bin/kpm install verso` (the same over SSH). Launch
  with `;kpm launch verso`. Without Wi-Fi, copy the release's `.kpkg` to the
  top folder of the Kindle drive over USB (next to `documents/`, with its name
  unchanged) and install it from kTerm or SSH, for example
  `/var/local/kmc/bin/kpm install file:///mnt/us/verso-0.7.2.kpkg`.
- **KUAL:** if you already use KUAL, you can also start Verso from
  **KUAL → Verso → Start Verso** (included in the same zip).

Once installed on a Kindle or Kobo, Verso checks for signed updates over HTTPS (every 6 hours when Wi-Fi is
connected, or manually from **Settings → Updates & downloads → Check for
updates**). Updates verify minisign signatures and SHA-256 hashes, switch files
atomically through the launcher and roll back automatically if a new version
fails to start. You can also revert manually from **Settings → Updates &
downloads → Go back**. Optional font packs and Russian word forms install from
**Settings → Updates & downloads → Downloads**.

To uninstall on a Kindle, delete `verso/`, `extensions/verso/`,
`documents/Verso.sh` and `documents/Verso.sh.sdr` (or run `;kpm uninstall
verso`); on a Kobo, delete `.adds/verso/`, `.adds/nm/verso`,
`.adds/kfmon/config/verso.ini` and `Verso.png`. Verso never modifies system
files or books.

## Build from source

Verso includes a desktop simulator (`cargo sim`) so you can run and test most
changes without a device, and cross-compiles for ARM Kindles and Kobos via Zig:

```sh
git submodule update --init --depth 1
git -C third_party/FBInk submodule update --init --depth 1 font8x8 i2c-tools
git -C third_party/mupdf submodule update --init --depth 1 thirdparty/jbig2dec thirdparty/openjpeg

cargo sim           # build and run the desktop simulator
cargo test          # run the test suite
cargo kindle-build  # static release build for Kindles (needs zig + cargo-zigbuild)
cargo kobo-build    # static release build for Kobos (same tools)
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full toolchain setup, simulator
device presets and verification rules.

## Documentation

- [User guide](docs/user-guide.md) — installation, reading, library,
  dictionaries, Wi-Fi transfer, KOReader import, updates and problem reports.
  Also online at [verso-reader.app/guide](https://verso-reader.app/guide).
- [Android user guide](docs/android-guide.md) — installing, adding books,
  reading, dictionaries, audiobooks, readalouds, sync and feedback on Android.
- [Architecture](docs/architecture.md) — crates, layers, threads, rendering,
  file formats and cross-module invariants.
- [Kindle notes](docs/kindle-notes.md) — hardware, FBInk, evdev input,
  launcher coexistence, `powerd`/`lipc`, battery/USB and networking facts.
- [Contributing](CONTRIBUTING.md) — setup, commands, checks and commit style.
- [Translating](TRANSLATING.md) — adding or updating an interface language.

## Status

Verso is in public beta, after a closed beta on the Kindles above. It is used
daily on a Kindle Paperwhite 6 (2024); other models move to Tested as reports
come in. Known limitations are listed in the
[user guide](docs/user-guide.md#12-known-limitations), and the
[roadmap](https://verso-reader.app/roadmap) shows what's planned. File issues
with a redacted problem report (`verso/reports/`, or `.adds/verso/reports/` on
a Kobo) when something misbehaves on your device.

## Community

Join the community on [r/VersoReader](https://www.reddit.com/r/VersoReader/) or
the [Verso Discord](https://discord.gg/muh4xTJc).

## Support Verso

Verso is free and open source. If you enjoy it, you can support its
development through
[GitHub Sponsors](https://github.com/sponsors/ShaderCompilation) (you'll need a free
GitHub account). Bug reports and [translations](TRANSLATING.md) help just as
much.

## License

Verso is licensed under the **GNU Affero General Public License v3.0 or later**
(`AGPL-3.0-or-later`). See [LICENSE](LICENSE).

Third-party libraries, fonts, icons and word-form datasets keep their own
licenses; see [NOTICE.md](NOTICE.md).
