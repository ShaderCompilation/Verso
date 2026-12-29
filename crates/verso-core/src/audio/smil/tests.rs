//! A two-chapter EPUB also used in the single-threaded engine checks.
use super::*;
use std::fs::File;

const OPF: &str = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Spoken</dc:title></metadata>
<manifest><item id="invalid"/><item id="a" href="one.xhtml" media-type="application/xhtml+xml" media-overlay="m"/>
<item id="b" href="two.xhtml" media-type="application/xhtml+xml" media-overlay="m"/>
<item id="m" href="narration.smil" media-type="application/smil+xml"/>
<item id="audio" href="caf%C3%A9.mp3" media-type="audio/mpeg"/></manifest>
<spine><itemref idref="invalid"/><itemref idref="missing"/><itemref idref="a"/><itemref idref="missing"/><itemref idref="b"/></spine></package>"#;
const SMIL: &str = r#"<smil xmlns="http://www.w3.org/ns/SMIL"><head><metadata><title>One &amp; Two</title></metadata></head>
<body><seq><par><text src="one.xhtml#s1"/><audio src="caf%C3%A9.mp3" clipBegin="500ms" clipEnd="12.5s"/></par>
<par><text src="two.xhtml#%731"/><audio src="café.mp3" clipBegin="00:12.5" clipEnd="0:00:15.1"/></par>
<par><text src="two.xhtml"/><audio src="café.mp3" clipBegin="15.1" clipEnd="1min"/></par></seq></body></smil>"#;

pub(crate) fn fixture(path: &Path) -> SmilTimeline {
    // Repeated IDs in a malformed chapter must still produce one shape per target.
    // The other IDs have no clip.
    let chapter = |text: &str| {
        format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Chapter</title></head>
        <body><p id="intro">Introduction.</p><p id="s1"><span id="s1">{}<i id="note">Noted.</i></span></p>
        <p id="end">The end.</p></body></html>"#,
            text.repeat(100)
        )
    };
    epub::tests::fixture(
        path,
        OPF,
        &[
            ("OPS/one.xhtml", chapter("First sentence. ").as_bytes()),
            ("OPS/two.xhtml", chapter("Second sentence. ").as_bytes()),
            ("OPS/narration.smil", SMIL.as_bytes()),
            ("OPS/café.mp3", b"audio"),
        ],
    )
    .unwrap();
    let file = File::open(path).unwrap();
    let size = file.metadata().unwrap().len();
    compile(file, size, &AtomicBool::new(false)).unwrap().index()
}

/// The `fixture` at `path`, whose first sentence has a second clip.
pub(crate) fn with_second_clip(path: &Path) -> SmilTimeline {
    let mut timeline = fixture(path);
    timeline.cues.push(timeline.cues[0].clone());
    timeline.by_id.clear();
    timeline.index()
}

#[test]
fn spine_order_fragmentless_clips_and_shared_zip_track() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.epub");
    let timeline = fixture(&path);
    assert_eq!(timeline.tracks.len(), 1);
    let track = &timeline.tracks[0];
    assert!(track.deflated && track.offset > 0 && track.size == 5);
    assert_eq!((track.path.as_str(), track.duration_ms), ("OPS/café.mp3", 60000));
    assert_eq!(timeline.indices(0, "s1"), [0]);
    assert_eq!(timeline.indices(1, "s1"), [1]);
    assert_eq!(timeline.indices(1, ""), [2]);
    assert_eq!(
        timeline.cues.iter().map(|c| (c.begin_ms, c.end_ms.unwrap())).collect::<Vec<_>>(),
        [(500, 12500), (12500, 15100), (15100, 60000)]
    );
    assert!(compile(File::open(&path).unwrap(), track.offset, &AtomicBool::new(false)).is_err());
}

#[test]
fn streaming_accepts_large_overlays_and_declared_encodings() {
    let mut builder = Builder::default();
    builder.chapters.insert("café.xhtml".into(), 0);
    let par = r#"<par><text src="café.xhtml#s"/><audio src="a.mp3"/></par>"#;
    let xml = format!(r#"<?xml version="1.0" encoding="windows-1252"?><smil><body>{}</body></smil>"#, par.repeat(7000));
    let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(&xml);
    builder.parse("m.smil", &bytes).unwrap();
    assert_eq!(builder.timeline.cues.len(), 7000);
    let xml = format!(r#"<?xml version="1.0" encoding="UTF-16"?><smil><body>{par}</body></smil>"#);
    let utf16: Vec<_> = [255, 254].into_iter().chain(xml.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    builder.parse("m.smil", &utf16).unwrap();
}

#[test]
fn malformed_external_and_oversized_overlays_fail() {
    let mut builder = Builder::default();
    builder.chapters.insert("one.xhtml".into(), 0);
    builder.chapters.insert("two.xhtml".into(), 1);
    for bad in [
        SMIL.replace("</seq>", ""),
        SMIL.replace("<seq>", "<seq><![CDATA[unexpected text]]>"),
        format!(r#"<?xml version="1.0"?><?xml version="1.0"?>{SMIL}"#),
        SMIL.replace("</body>", "</body><body/>"),
        SMIL.replace("12.5s", "1:70"),
        SMIL.replace(r#"clipBegin="500ms" clipEnd="12.5s""#, r#"clipBegin="12.5s" clipEnd="500ms""#),
        SMIL.replace(
            r#"clipBegin="500ms" clipEnd="12.5s"/>"#,
            r#"clipBegin="500ms" clipEnd="500ms"/><audio src="caf%C3%A9.mp3" clipBegin="500ms" clipEnd="12.5s"/>"#,
        ),
        SMIL.replace("caf%C3%A9.mp3", "https://example.org/a"),
        SMIL.replace("one.xhtml", "//example.org/a"),
        SMIL.replace("<seq>", &"<seq>".repeat(33)).replace("</seq>", &"</seq>".repeat(33)),
        format!(r#"<!DOCTYPE smil [<!ENTITY x SYSTEM "file:///etc/passwd">]>{SMIL}"#),
    ] {
        assert!(builder.parse("m.smil", bad.as_bytes()).is_err(), "{bad}");
    }
    // Zero-length clips (e.g. Storyteller's dropped sentences) are skipped as text-only,
    // while an overlay with only zero-length clips still fails as unplayable.
    let mut dropped = Builder::default();
    dropped.chapters.insert("one.xhtml".into(), 0);
    dropped.chapters.insert("two.xhtml".into(), 1);
    let with_zero = SMIL.replace(r#"clipBegin="500ms" clipEnd="12.5s""#, r#"clipBegin="500ms" clipEnd="500ms""#);
    dropped.parse("m.smil", with_zero.as_bytes()).unwrap();
    assert_eq!(dropped.timeline.cues.len(), 2);
    assert!(dropped.timeline.cues.iter().all(|c| valid_clip(c.begin_ms, c.end_ms)));
    let dir = tempfile::tempdir().unwrap();
    let empty_path = dir.path().join("empty.epub");
    let only_zero = r#"<smil xmlns="http://www.w3.org/ns/SMIL"><body><par><text src="one.xhtml#s1"/><audio src="caf%C3%A9.mp3" clipBegin="500ms" clipEnd="500ms"/></par></body></smil>"#;
    epub::tests::fixture(&empty_path, OPF, &[("OPS/narration.smil", only_zero.as_bytes()), ("OPS/café.mp3", b"audio")])
        .unwrap();
    assert!(compile(File::open(empty_path).unwrap(), u64::MAX, &AtomicBool::new(false)).is_err());
    let path = dir.path().join("big.epub");
    epub::tests::fixture(&path, OPF, &[("OPS/narration.smil", &vec![b' '; MAX_FILE as usize + 1])]).unwrap();
    let error = compile(File::open(path).unwrap(), u64::MAX, &AtomicBool::new(false)).unwrap_err();
    assert!(error.to_string().contains("exceeds"));
}

#[test]
fn cache_requires_matching_stamp_and_evicts_least_recently_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.epub");
    let timeline = fixture(&path);
    let stamp = source::stamp(&path).unwrap();
    let a = cache::Cache::new(dir.path(), "a");
    let b = cache::Cache::new(dir.path(), "b");
    a.write(&stamp, &timeline).unwrap();
    b.write(&stamp, &timeline).unwrap();
    assert!(a.read(&Stamp::default()).is_none());
    let folder = dir.path().join("smil");
    let mut size = 0;
    for entry in std::fs::read_dir(&folder).unwrap() {
        let file = File::options().write(true).open(entry.unwrap().path()).unwrap();
        size = file.metadata().unwrap().len();
        file.set_modified(std::time::UNIX_EPOCH).unwrap();
    }
    assert_eq!(a.read(&stamp).unwrap().cues.len(), 3);
    cache::trim(&folder, size).unwrap();
    assert!(a.read(&stamp).is_some() && b.read(&stamp).is_none());
}

#[test]
fn invalid_cached_ranges_and_clip_times_are_recompiled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.epub");
    let original = fixture(&path);
    let stamp = source::stamp(&path).unwrap();
    let book = Book { path, id: "a".into(), ..crate::library::selection_tests::book(1) };
    let cache = cache::Cache::new(dir.path(), &book.id);
    let mut damaged = fixture(&dir.path().join("b.epub"));
    for i in 0..5 {
        match i {
            0 => damaged.tracks[0].offset = u64::MAX,
            1 => damaged.tracks[0].compressed_size = stamp.size,
            2 => damaged.tracks[0].deflated = false,
            3 => damaged.cues[0].begin_ms = 12_500,
            _ => damaged.tracks[0].duration_ms = 1,
        }
        cache.write(&stamp, &damaged).unwrap();
        damaged = SmilTimeline::load(dir.path(), &book, &AtomicBool::new(false)).unwrap();
        assert_eq!(serde_json::to_value(&damaged).unwrap(), serde_json::to_value(&original).unwrap());
    }
}

#[test]
fn the_tracks_alone_are_a_full_loads_whatever_the_cache_holds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.epub");
    let original = fixture(&path);
    let stamp = source::stamp(&path).unwrap();
    let book = Book { path, id: "a".into(), ..crate::library::selection_tests::book(1) };
    let cache = cache::Cache::new(dir.path(), &book.id);
    let file = dir.path().join("smil").join(format!("{}.v1", crate::annotations::digest(book.id.as_bytes())));
    cache.write(&stamp, &original).unwrap();
    let whole = std::fs::read(&file).unwrap();
    let line = whole.iter().position(|&b| b == b'\n').unwrap() + 1;
    let mut outside = fixture(&dir.path().join("b.epub"));
    outside.tracks[0].offset = u64::MAX;
    cache.write(&stamp, &outside).unwrap();
    let outside = std::fs::read(&file).unwrap();
    let tracks = |tracks: &[ZipTrack]| serde_json::to_value(tracks).unwrap();
    let load = || load_tracks(dir.path(), &book, &AtomicBool::new(false)).unwrap();
    // None, whole, cut inside and after the first line, another version, and a range past the file.
    for bytes in
        [None, Some(&whole[..]), Some(&whole[..line / 2]), Some(&whole[..line]), Some(b"[1]\n"), Some(&outside)]
    {
        let _ = std::fs::remove_file(&file);
        if let Some(bytes) = bytes {
            std::fs::write(&file, bytes).unwrap();
        }
        assert_eq!(tracks(&load()), tracks(&original.tracks));
    }
    // The first line alone answers: the cues after it aren't read.
    std::fs::write(&file, &whole[..line]).unwrap();
    load();
    assert_eq!(std::fs::read(&file).unwrap(), whole[..line]);
}
