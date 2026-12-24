//! Font discovery without opening a book.

use std::sync::Arc;
use std::time::{Duration, Instant};

use verso_mobile::{App, AppConfig, Waker};

struct NoopWaker;

impl Waker for NoopWaker {
    fn wake(&self) {}
}

#[test]
fn available_fonts_loads_the_configured_fonts_before_any_book_opens() {
    let dir = tempfile::tempdir().unwrap();
    let files = dir.path().join("files");
    let config =
        AppConfig { files_dir: files.display().to_string(), cache_dir: dir.path().join("cache").display().to_string() };
    let app = App::new(config, Arc::new(NoopWaker)).unwrap();
    // Android extracts the bundled CSS and fonts before opening the host; do
    // the same here for the two faces this test expects.
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fonts = files.join("verso/fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    std::fs::copy(repo.join("assets/fonts/Literata-Regular.ttf"), fonts.join("Literata-Regular.ttf")).unwrap();
    std::fs::copy(
        repo.join("mobile/androidApp/src/main/assets/engine/fonts/Lora-Regular.ttf"),
        fonts.join("Lora-Regular.ttf"),
    )
    .unwrap();
    // A font the user dropped into the app's own fonts folder.
    let user_fonts = files.join("fonts");
    std::fs::create_dir_all(&user_fonts).unwrap();
    std::fs::copy(repo.join("assets/fonts/Inter-Regular.ttf"), user_fonts.join("Inter-Regular.ttf")).unwrap();
    std::fs::create_dir_all(files.join("verso/cre/hyph")).unwrap();

    let deadline = Instant::now() + Duration::from_secs(20);
    let listed = loop {
        let listed = app.available_fonts(None).unwrap();
        if !listed.is_empty() {
            break listed;
        }
        assert!(Instant::now() < deadline, "fonts did not register before timeout");
        std::thread::sleep(Duration::from_millis(5));
    };
    let names: Vec<_> = listed.iter().map(|font| font.name.as_str()).collect();
    assert!(names.contains(&"Lora"), "{listed:?}");
    assert!(names.contains(&"Literata"), "{listed:?}");
    assert!(names.contains(&"Inter"), "user's own font: {listed:?}");
    let user = listed.iter().find(|font| font.name == "Inter").unwrap();
    assert_eq!(
        user.file.as_deref(),
        Some(user_fonts.join("Inter-Regular.ttf").to_string_lossy().as_ref()),
        "user font file: {listed:?}"
    );
    assert_eq!(user.index, 0);
    assert!(names.windows(2).all(|pair| pair[0] <= pair[1]), "sorted: {listed:?}");
    // A Chinese book keeps the user's own and bundled fonts too.
    let zh: Vec<_> = app.available_fonts(Some("zh".into())).unwrap().into_iter().map(|font| font.name).collect();
    assert!(zh.iter().any(|name| name == "Lora"), "{zh:?}");
    assert!(zh.iter().any(|name| name == "Literata"), "{zh:?}");
    assert!(zh.iter().any(|name| name == "Inter"), "{zh:?}");
}
