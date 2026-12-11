//! StarDict file names and `.ifo` metadata, shared by the index, the app
//! and the pack builder.
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// A dictionary's `.ifo` fields that reading it needs.
#[derive(Debug)]
pub struct Info {
    pub name: String,
    pub count: u32,
    pub syn_count: u32,
    pub index_size: u64,
    pub wide: bool,
    pub types: String,
}
fn bounded_text(source: impl std::io::Read, limit: usize) -> Result<String> {
    use std::io::Read;
    let mut data = Vec::new();
    source.take(limit as u64 + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= limit, "File is too large");
    Ok(String::from_utf8(data)?)
}
/// The basename shared by a dictionary's files: its `.ifo` or `.ifo.gz`
/// metadata path without those suffixes. `None` for any other file.
pub fn basename(path: &Path) -> Option<PathBuf> {
    let plain = path.with_extension("");
    match path.extension()?.to_str()? {
        "ifo" => Some(plain),
        "gz" if plain.extension().is_some_and(|e| e == "ifo") => Some(plain.with_extension("")),
        _ => None,
    }
}
/// A companion file: the basename plus `.{ext}`. Unlike `with_extension`, this
/// keeps dots inside the basename and works for two-part suffixes.
pub fn sibling(base: &Path, ext: &str) -> PathBuf {
    let mut path = base.as_os_str().to_owned();
    path.push(".");
    path.push(ext);
    path.into()
}
pub fn is_gzip(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "gz")
}
impl Info {
    /// Reads `.ifo` or `.ifo.gz`; the decompressed text is bounded to 64 KiB.
    pub fn read(path: &Path) -> Result<Self> {
        let base = basename(path).context("Not a StarDict .ifo or .ifo.gz file")?;
        let text = if is_gzip(path) {
            bounded_text(flate2::read::GzDecoder::new(fs::File::open(path)?), 65536)
                .context("Corrupt, truncated or oversized .ifo.gz")?
        } else {
            bounded_text(fs::File::open(path)?, 65536)?
        };
        let mut lines = text.lines();
        ensure!(lines.next() == Some("StarDict's dict ifo file"), "Invalid StarDict header");
        let fields: BTreeMap<_, _> = lines.filter_map(|l| l.split_once('=')).collect();
        let get = |key| fields.get(key).copied().with_context(|| format!("Missing {key}"));
        let version = get("version")?;
        ensure!(matches!(version, "2.4.2" | "3.0.0"), "Unsupported StarDict version");
        let bits = fields.get("idxoffsetbits").copied().unwrap_or("32");
        ensure!(bits == "32" || bits == "64" && version == "3.0.0", "Invalid index offset width");
        let name = get("bookname")?.to_owned();
        ensure!(!name.is_empty(), "Missing dictionary name");
        let types = fields.get("sametypesequence").copied().unwrap_or("").to_owned();
        ensure!(types.bytes().all(|b| b.is_ascii_alphabetic()), "Invalid field types");
        let syn_count = if synonyms(&base).is_some() {
            get("synwordcount")?.parse()?
        } else {
            let count = fields.get("synwordcount").copied().unwrap_or("0").parse()?;
            ensure!(count == 0, "Missing synonym file");
            count
        };
        Ok(Self {
            name,
            count: get("wordcount")?.parse()?,
            syn_count,
            index_size: get("idxfilesize")?.parse()?,
            wide: bits == "64",
            types,
        })
    }
}
/// The synonym file, `.syn` or else `.syn.dz` (KOReader dictionary folders
/// copied over USB keep it compressed), and whether it is compressed. It is
/// optional, so `None` when neither exists.
pub fn synonyms(base: &Path) -> Option<(PathBuf, bool)> {
    companion(base, "syn", "syn.dz").ok()
}
pub fn companion(base: &Path, plain: &str, compressed: &str) -> Result<(PathBuf, bool)> {
    let file = sibling(base, plain);
    if file.is_file() {
        return Ok((file, false));
    }
    let file = sibling(base, compressed);
    ensure!(file.is_file(), "Missing .{plain} or .{compressed} file");
    Ok((file, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    /// Mutants of a valid `.ifo` are refused with `Err`, never a panic, and
    /// the same bytes gzipped as `.ifo.gz` parse identically. Each variant
    /// breaks one rule: the header, the version, the offset width, a missing
    /// required field, a bad count, or a field type outside ASCII letters.
    #[tear_pbt::test]
    fn ifo_mutants_are_refused_not_panic() {
        use tear_pbt::prelude::*;

        let mutant = r#gen::constant_from([
            "bad-header",
            "bad-version",
            "wide-242",
            "bad-bits",
            "no-wordcount",
            "no-bookname",
            "no-idxsize",
            "empty-bookname",
            "bad-wordcount",
            "bad-synwordcount",
            "syn-nofile",
            "types-digit",
            "duplicate-version",
            "empty",
            "oversized-gz",
        ]);
        let version = r#gen::constant_from(["2.4.2", "3.0.0"]);
        let case = r#gen::tuple((mutant, version, r#gen::bool(), r#gen::u32_range(0..=3u32)));

        property(case, |cx, (mutant, version, has_syn_file, wordcount)| {
            cx.collect(mutant);
            let dir = tempfile::tempdir().unwrap();
            let base = dir.path().join("dict");
            let mut text = String::from("StarDict's dict ifo file\n");
            text += &format!("version={version}\n");
            if mutant != "no-bookname" {
                text += "bookname=Test\n";
            }
            if mutant != "no-wordcount" {
                text += &format!("wordcount={wordcount}\n");
            }
            if has_syn_file {
                text += "synwordcount=2\n";
            }
            if mutant != "no-idxsize" {
                text += "idxfilesize=100\n";
            }
            match mutant {
                "bad-bits" => text += "idxoffsetbits=16\n",
                "wide-242" => text += "idxoffsetbits=64\n",
                _ => {}
            }
            if mutant == "types-digit" {
                text += "sametypesequence=m1\n";
            }
            match mutant {
                "bad-header" => text = text.replacen("StarDict's dict ifo file", "StarDict dict ifo", 1),
                "bad-version" => text = text.replacen(&format!("version={version}"), "version=x", 1),
                "empty-bookname" => text = text.replacen("bookname=Test", "bookname=", 1),
                "bad-wordcount" => text = text.replacen(&format!("wordcount={wordcount}"), "wordcount=x", 1),
                "bad-synwordcount" => text += "synwordcount=x\n",
                "syn-nofile" => text += "synwordcount=2\n",
                "duplicate-version" => text += "version=9.9.9\n",
                "empty" => text.clear(),
                _ => {}
            }
            let path = sibling(&base, "ifo");
            if mutant == "oversized-gz" {
                // Valid text, but the decompressed size passes the 64 KiB cap.
                let big = format!("{text}{}", "x".repeat(70_000));
                let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(big.as_bytes()).unwrap();
                std::fs::write(sibling(&base, "ifo.gz"), encoder.finish().unwrap()).unwrap();
                prop_assert!(Info::read(&sibling(&base, "ifo.gz")).is_err(), "oversized .ifo.gz refused");
                return;
            }
            std::fs::write(&path, &text).unwrap();
            if has_syn_file && mutant != "syn-nofile" {
                std::fs::write(sibling(&base, "syn"), [0u8; 5]).unwrap();
            }
            let result = Info::read(&path);
            // 64-bit offsets are legal under 3.0.0 only; `duplicate-version`
            // appends `version=9.9.9`, which the BTreeMap keeps (last key
            // wins), so it is refused as well.
            let expect_ok = mutant == "wide-242" && version == "3.0.0";
            prop_assert_eq!(result.is_ok(), expect_ok, "mutant {mutant} (version {version}) acceptance");
            if let Ok(info) = &result {
                prop_assert!(info.wide, "64-bit offsets under 3.0.0 are wide");
            }
            // Arbitrary bytes are refused too (no valid header among them).
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(text.as_bytes()).unwrap();
            std::fs::write(sibling(&base, "ifo.gz"), encoder.finish().unwrap()).unwrap();
            let gz = Info::read(&sibling(&base, "ifo.gz"));
            prop_assert_eq!(gz.is_ok(), result.is_ok(), "plain and .ifo.gz agree");
            if let (Ok(plain), Ok(zipped)) = (result, gz) {
                prop_assert_eq!(
                    (plain.name, plain.count, plain.syn_count, plain.index_size, plain.wide, plain.types),
                    (zipped.name, zipped.count, zipped.syn_count, zipped.index_size, zipped.wide, zipped.types),
                    "identical Info"
                );
            }
        })
        .check();
    }

    /// Arbitrary bytes (as `.ifo` and as `.ifo.gz`) are `Err`, never a panic.
    #[tear_pbt::test]
    fn ifo_arbitrary_bytes_never_panics() {
        use tear_pbt::prelude::*;

        let case = r#gen::tuple((r#gen::bytes_len(0..=512usize), r#gen::usize_range(0..=512usize)));

        property(case, |_cx, (fuzz, cut)| {
            let dir = tempfile::tempdir().unwrap();
            let base = dir.path().join("dict");
            std::fs::write(sibling(&base, "ifo"), &fuzz).unwrap();
            let _ = Info::read(&sibling(&base, "ifo"));
            let at = cut % (fuzz.len() + 1);
            std::fs::write(sibling(&base, "ifo"), &fuzz[..at]).unwrap();
            let _ = Info::read(&sibling(&base, "ifo"));
            // A truncated valid gzip member is corrupt, not a panic.
            let valid = b"StarDict's dict ifo file\nversion=3.0.0\nbookname=T\nwordcount=1\nidxfilesize=9\n";
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(valid).unwrap();
            let gz = encoder.finish().unwrap();
            let cut = cut % gz.len(); // strictly inside: never the whole member
            std::fs::write(sibling(&base, "ifo.gz"), &gz[..cut]).unwrap();
            prop_assert!(Info::read(&sibling(&base, "ifo.gz")).is_err(), "truncated .ifo.gz refused");
        })
        .check();
    }
}
