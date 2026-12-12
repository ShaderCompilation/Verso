# Translating Verso

Thank you for helping translate Verso. This guide explains how to add a new
language or update an existing one. You don't need to know Rust or change any
code: a translation is one text file.

## Where the text lives

Verso's interface text lives in [`crates/verso/locales/`](crates/verso/locales),
one file per language, in the [Fluent](https://projectfluent.org/) format.
`en.ftl` is English and `ru.ftl` is Russian. English is the source: every
other file translates the messages in `en.ftl`.

Each line such as `action-save = Save` is one message. The part before the `=`
is the message ID, which Verso uses to find the text. The part after it is the
text you translate. Lines starting with `#` are comments. Some explain where a
message appears or what it means; you don't need to translate them. Messages
whose ID starts with `web-` are the Wi-Fi transfer web page, which opens in a
browser rather than on the Kindle.

## Adding a language

1. Copy `en.ftl` to `<code>.ftl` in the same folder. `<code>` is the
   language's code, such as `de.ftl` for German or `pt-BR.ftl` for Brazilian
   Portuguese. Verso picks up the new file when it is built.
2. Set `locale-name` to the language's name in that language, such as
   `Deutsch`. This is the name shown in the language setting.
3. Set `decimal-separator` to the character between the whole and the
   fractional part of a number. It is `,` in German, so 6.1 MB shows as
   6,1 MB.
4. Translate the text after each `=`. Keep the message IDs exactly as they
   are. Keep every variable, such as `{ $title }`, exactly as it is too. You
   can move a variable to wherever it fits in your sentence.
5. For text that depends on a number, use Fluent's plural selectors with the
   categories your language needs (`one`, `few`, `many`, `other`, …). Keep
   the `*` in front of the default category:

   ```
   browse-count-books =
       { $count ->
           [one] { $count } Buch
          *[other] { $count } Bücher
       }
   ```

   The [Fluent syntax guide](https://projectfluent.org/fluent/guide/) explains
   selectors and the rest of the format.

You don't have to translate everything at once. Any message missing from your
file shows in English, so a partial translation is fine to send.

## Updating a translation

English text changes as Verso grows, so translations fall behind over time.
When updating a file, compare it with the current `en.ftl`:

- **New messages** are in `en.ftl` but not in your file. Add and translate them.
- **Changed messages** get a new ID when their meaning changes. The old ID
  disappears from `en.ftl`, and the new one shows up as a new message.
- **Removed messages** are gone from `en.ftl`. Delete them from your file too,
  because the checks below fail on IDs that English no longer has.

## Checking your translation

The checks below need the source code and a Rust toolchain. If you'd rather
not set that up, you can skip this section. The same checks run automatically
when you open a pull request, and they show what needs fixing.

To set up, install Rust from [rustup.rs](https://rustup.rs), then get the code:

```sh
git clone https://github.com/ShaderCompilation/Verso.git
cd Verso
git submodule update --init --depth 1
git -C third_party/FBInk submodule update --init --depth 1 font8x8 i2c-tools
git -C third_party/mupdf submodule update --init --depth 1 thirdparty/jbig2dec thirdparty/openjpeg
```

The first build takes a few minutes. After that, these commands are quick:

- `cargo test -p verso i18n` checks that your file parses and has a
  `locale-name`. It also checks that it uses only message IDs and variables
  that English has.
- `cargo test -p verso missing_translations -- --ignored --nocapture` lists
  the messages your file still lacks.
- `cargo test` runs everything, including the fit checks. They lay out every
  screen (the Welcome screen, settings rows, buttons, prompts) in every
  language and on every supported Kindle screen size. If a translation is too
  long to fit, the check names it. Shorten that text, but don't abbreviate it
  so much that readers can't recognize it.

## Seeing it on screen

Translations are built into the app, so copying an `.ftl` file onto a Kindle
does nothing. To see yours, run the desktop simulator with `cargo sim`. Then
choose your language in **Settings → Display → Interface → Language**. The
change applies at once.

## Sending it

Open a pull request on [GitHub](https://github.com/ShaderCompilation/Verso)
with your `.ftl` file. If you're not sure about a phrase, say so in the pull
request.
