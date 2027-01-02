//! How a book's text is set: the reading settings every app saves and the
//! engine lays text out with. Stored by name in each app's settings file, so
//! the serialized names and defaults stay as they are.

/// How the engine shapes text: a trade between layout speed and typography.
/// Layout time for a 1220-page book on the Kindle: full 2.9 s, light 2.5 s,
/// FreeType 0.94 s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextShaping {
    /// HarfBuzz with ligatures and complex scripts.
    Full,
    /// HarfBuzz kerning without ligatures; same line breaks as full.
    #[default]
    Light,
    /// FreeType kerning only: fastest, plainest.
    #[serde(rename = "freetype")]
    FreeType,
}
impl TextShaping {
    pub const ALL: [TextShaping; 3] = [TextShaping::Full, TextShaping::Light, TextShaping::FreeType];
}

/// How the engine hints glyphs to the pixel grid. Hinting never moves text
/// (crengine hints up and down only and measures widths from the outlines), so
/// a change only redraws and isn't part of the pre-layout key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontHinting {
    /// FreeType's autohinter.
    #[default]
    Automatic,
    /// The instructions in the font file, where it has them.
    FontsOwn,
}

/// Effective shaping for a book: promotes `Light` to `Full` when the book's
/// language (or title when untagged) uses a script that needs contextual
/// shaping (joining, reordering, stacking: Arabic, Hebrew, Indic, Thai and
/// their kin), leaving explicit `Full` and `FreeType` choices unchanged.
/// Scripts that `Light` sets well (Latin, CJK, Hangul, Armenian, Ethiopic…)
/// stay `Light`, so their cached layouts stay valid and they lay out faster.
pub fn effective_shaping(setting: TextShaping, language: &str, title: &str) -> TextShaping {
    use unicode_script::{Script, UnicodeScript};
    if setting != TextShaping::Light {
        return setting;
    }
    let needs_full = |s: Script| {
        matches!(
            s,
            Script::Arabic
                | Script::Hebrew
                | Script::Syriac
                | Script::Thaana
                | Script::Nko
                | Script::Mongolian
                | Script::Devanagari
                | Script::Bengali
                | Script::Gurmukhi
                | Script::Gujarati
                | Script::Oriya
                | Script::Tamil
                | Script::Telugu
                | Script::Kannada
                | Script::Malayalam
                | Script::Sinhala
                | Script::Thai
                | Script::Lao
                | Script::Khmer
                | Script::Myanmar
                | Script::Tibetan
        )
    };
    if let Some(script) = crate::gfx::script_for_language(language) {
        if needs_full(script) { TextShaping::Full } else { TextShaping::Light }
    } else if title.chars().any(|c| needs_full(c.script())) {
        TextShaping::Full
    } else {
        TextShaping::Light
    }
}

/// `Typography::font` for the book's own fonts. A saved value, never
/// translated: the font rows show `font-publisher` in its place.
pub const PUBLISHER_FONT: &str = "Publisher font";

/// The text settings a book is laid out with.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Typography {
    pub font: String,
    pub size_pt: f32,
    /// CSS weight of regular text (400); bold text moves with it.
    pub weight: i32,
    /// Steps of glyph gamma from none (0); higher is darker. Only redraws.
    pub contrast: i32,
    /// Line height, percent of the font's or of the book's own (see
    /// `book_line_spacing`).
    pub line_spacing: i32,
    /// Width of spaces, percent of the font's.
    pub word_spacing: i32,
    pub paragraphs: Paragraphs,
    /// With `Paragraphs::Spaced`, keep a first-line indent too ("Both"). A
    /// field of its own, not a `Paragraphs` value: an older version after a
    /// rollback ignores it, but an unknown value would reset all of
    /// `typography`.
    pub spaced_indent: bool,
    /// With `Paragraphs::Spaced`, the gap after a paragraph in percent of an
    /// em. A field of its own for the same reason as `spaced_indent`.
    pub paragraph_spacing: i32,
    pub alignment: Alignment,
    pub hyphenate: bool,
    /// The book's own CSS (sizes, indents, colours); off uses only Verso's.
    pub book_styles: bool,
    /// The book's own page margins (on `body`); off leaves only Verso's.
    pub book_margins: bool,
    /// The book's own line heights, which `line_spacing` then scales; off
    /// scales only the font's, so every book is spaced alike.
    pub book_line_spacing: bool,
    /// The old Narrow/Normal/Wide preset, read once to migrate settings into
    /// `PageLayout` and never written again.
    #[serde(rename = "margins", skip_serializing)]
    pub legacy_margins: Option<usize>,
    /// Line spacing before beta.11: 0, 1 or 2 for 100, 120 or 140 percent.
    /// Read once into `line_spacing` and never written again.
    #[serde(rename = "spacing", skip_serializing)]
    pub legacy_spacing: Option<usize>,
    /// Justification before beta.12; false (left) becomes `Alignment::Left`.
    /// Read once into `alignment` and never written again.
    #[serde(rename = "justify", skip_serializing)]
    pub legacy_justify: Option<bool>,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            font: "Literata".into(),
            size_pt: 10.0,
            weight: 400,
            contrast: 0,
            line_spacing: 120,
            word_spacing: 100,
            paragraphs: Paragraphs::Book,
            spaced_indent: false,
            paragraph_spacing: 60,
            alignment: Alignment::Book,
            hyphenate: true,
            book_styles: true,
            book_margins: true,
            book_line_spacing: true,
            legacy_margins: None,
            legacy_spacing: None,
            legacy_justify: None,
        }
    }
}

/// How paragraphs are set apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paragraphs {
    /// As the book's CSS says.
    #[default]
    Book,
    /// A first-line indent and no gap.
    Indented,
    /// A gap, and no indent unless `Typography::spaced_indent`.
    Spaced,
}

/// Text alignment for body copy; overrides preserve `center` and `right`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    /// As the book's CSS says (justified by default via `epub.css` or `fb2.css`).
    #[default]
    Book,
    /// Ragged right (replaces `justify`, keeps `center` and `right`).
    Left,
    /// Justified (replaces `left`/`start` on `p, li`, keeps `center` and `right`).
    Justify,
}
impl Alignment {
    pub const ALL: [Alignment; 3] = [Alignment::Book, Alignment::Left, Alignment::Justify];
}

/// A setting's range and step.
#[derive(Clone, Copy, Debug)]
pub struct Steps {
    pub min: i32,
    pub max: i32,
    pub step: i32,
    /// From this value up, steps of `coarse_step` instead.
    pub coarse_from: i32,
    pub coarse_step: i32,
}
impl Steps {
    pub const fn new(min: i32, max: i32, step: i32) -> Self {
        Self { min, max, step, coarse_from: max, coarse_step: step }
    }
    /// Steps of `step` from `from` up.
    pub const fn coarse(self, from: i32, step: i32) -> Self {
        Self { coarse_from: from, coarse_step: step, ..self }
    }
    pub fn clamp(self, v: i32) -> i32 {
        v.clamp(self.min, self.max)
    }
    /// One step up (`more`) or down, within the range.
    pub fn next(self, v: i32, more: bool) -> i32 {
        let coarse = if more { v >= self.coarse_from } else { v > self.coarse_from };
        let step = if coarse { self.coarse_step } else { self.step };
        self.clamp(v + if more { step } else { -step })
    }
}

impl Typography {
    /// Half points (12..96 = 6..48 pt): 0.5 pt steps below 24 pt, then 1 pt
    /// steps for large print. Convert with `size_pt * 2` at the edges.
    pub const SIZE_HALF_PT: Steps = Steps::new(12, 96, 1).coarse(48, 2);
    pub const WEIGHT: Steps = Steps::new(300, 700, 25);
    /// Gamma 0.8 to 8.0 (crengine's table index 10 to 49). Past +16 a step jumps 6.
    pub const CONTRAST: Steps = Steps::new(-5, 34, 1).coarse(16, 6);
    pub const LINE_SPACING: Steps = Steps::new(90, 200, 5);
    pub const WORD_SPACING: Steps = Steps::new(50, 200, 10);
    pub const PARAGRAPH_SPACING: Steps = Steps::new(20, 200, 10);

    pub fn normalize(&mut self) {
        if let Some(spacing) = self.legacy_spacing.take() {
            self.line_spacing = [100, 120, 140][spacing.min(2)];
        }
        if self.legacy_justify.take() == Some(false) {
            self.alignment = Alignment::Left;
        }
        self.size_pt = self.clamped_size();
        self.weight = Self::WEIGHT.clamp(self.weight);
        self.contrast = Self::CONTRAST.clamp(self.contrast);
        self.line_spacing = Self::LINE_SPACING.clamp(self.line_spacing);
        self.word_spacing = Self::WORD_SPACING.clamp(self.word_spacing);
        self.paragraph_spacing = Self::PARAGRAPH_SPACING.clamp(self.paragraph_spacing);
    }
    /// The automatic size, in whole points, of text read beside the book:
    /// nine tenths of the book's, so the default 10 pt gives the interface's
    /// 9 pt, and at most 14 pt, so a small card still holds a few lines.
    pub fn companion_pt(&self) -> i32 {
        ((self.clamped_size() * 0.9).round() as i32).clamp(9, 14)
    }
    /// The engine's font size in pixels.
    pub fn font_px(&self, dpi: f32) -> i32 {
        (self.clamped_size() * dpi / 72.0).round() as i32
    }
    fn clamped_size(&self) -> f32 {
        let (min, max) = (Self::SIZE_HALF_PT.min as f32 / 2.0, Self::SIZE_HALF_PT.max as f32 / 2.0);
        if self.size_pt.is_finite() { self.size_pt.clamp(min, max) } else { 10.0 }
    }
}
