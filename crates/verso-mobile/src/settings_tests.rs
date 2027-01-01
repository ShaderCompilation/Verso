use std::sync::Arc;

use verso_core::paths::CorePaths;

use verso_core::annotations::mark::{Color, Mark, Style};
use verso_core::document::typography::{Alignment, Paragraphs};
use verso_core::page_layout::ProgressLine;
use verso_core::stats::goal::GoalKind;

use crate::LibraryMediaFilter;
use crate::settings::{
    Animations, AppearanceMode, AppearancePalette, CollectionPreviews, FirstLaunchStep, PageNumberSource,
    ProgressScope, ReadaloudHighlight, Rotation, SavedSettings, SettingsFile, TapZone, Theme,
};

fn phone_test_paths(root: &std::path::Path) -> Arc<CorePaths> {
    let config = crate::app::AppConfig {
        default_crash_reports: false,
        build_id: "test".into(),
        files_dir: root.join("files").display().to_string(),
        cache_dir: root.join("cache").display().to_string(),
    };
    crate::app::phone_paths(&config).unwrap()
}

#[test]
fn phone_settings_round_trip_and_unknown_key_survives() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    for path in [&paths.data, &paths.cache] {
        std::fs::create_dir_all(path).unwrap();
    }
    assert_eq!(SavedSettings::load(paths.clone()).get().typography.font, "Literata");
    let path = paths.data.join("settings.json");
    std::fs::write(
        &path,
        r#"{
            "typography": {"font": "Literata", "size_pt": 13.0, "line_spacing": 140},
            "page_layout": {"margins": {"sides": 4, "top": 3, "bottom": 3}},
            "tap_zones": "mirrored",
            "theme": "sepia",
            "language": "en",
            "progress_sync": {"on": true, "send_every": 15, "username": "alice", "address": "https://example.test"},
            "future_key": {"nested": [1, 2, 3]}
        }"#,
    )
    .unwrap();
    let saved = SavedSettings::load(paths.clone());
    let loaded = saved.get();
    assert_eq!(loaded.theme, Theme::Sepia);
    assert_eq!(loaded.typography.font, "Literata");
    assert_eq!(loaded.tap_zones, TapZone::Mirrored);
    assert_eq!(loaded.language, "en");
    assert_eq!(loaded.typography.size_pt, 13.0);
    assert_eq!(loaded.page_layout.margins.sides, 4);
    assert!(loaded.progress_sync.on);
    assert_eq!(loaded.progress_sync.send_every, 15);
    assert_eq!(loaded.extra.get("future_key"), Some(&serde_json::json!({"nested": [1, 2, 3]})), "unknown key is read");

    saved
        .update(|file| {
            file.theme = Theme::Dark;
            file.language = "unknown-language".into();
            file.typography.size_pt = 15.0;
            file.progress_sync.readest.username = "me@example.test".into();
            file.translate_language = Some("de-AT".into());
            file.translate_provider = verso_core::online::translate::Provider::DeepL;
        })
        .unwrap();
    let updated = saved.get();
    assert_eq!(updated.theme, Theme::Dark);
    assert_eq!(updated.theme_dark, Theme::Sepia, "changing light paper keeps dark paper independent");
    assert_eq!(updated.language, "en", "unknown languages normalize to English");
    assert_eq!(updated.typography.size_pt, 15.0);
    assert_eq!(updated.progress_sync.readest.username, "me@example.test");
    assert_eq!(updated.extra.get("future_key"), Some(&serde_json::json!({"nested": [1, 2, 3]})));

    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["future_key"], serde_json::json!({"nested": [1, 2, 3]}));
    assert_eq!(raw["progress_sync"]["on"], true);
    assert_eq!(raw["progress_sync"]["readest"]["username"], "me@example.test");
    assert_eq!(raw["theme"], "dark");
    // The Kindle's keys and spellings.
    assert_eq!((&raw["translate_language"], &raw["translate_provider"]), (&"de".into(), &"deepl".into()));

    let reloaded = SavedSettings::load(paths).get();
    assert_eq!(reloaded, updated, "round-trip keeps every field and unknown key");
}

#[test]
fn invalid_settings_field_only_resets_that_field_and_keeps_unknown_keys() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    std::fs::write(
        &path,
        r#"{"theme":"purple","theme_dark":"black","language":"en","future_key":7,"page_layout":{"margins":{"sides":5}}}"#,
    )
    .unwrap();
    let loaded = SavedSettings::load(paths.clone()).get();
    assert_eq!(loaded.theme, Theme::Light, "unknown theme resets to default");
    assert_eq!(loaded.theme_dark, Theme::Black, "valid theme_dark survives invalid theme");
    assert_eq!(loaded.language, "en");
    assert_eq!(loaded.page_layout.margins.sides, 5);
    assert_eq!(loaded.extra.get("future_key"), Some(&serde_json::json!(7)));
    assert_eq!(loaded.app_palette, AppearancePalette::Modern);
    assert_eq!(loaded.app_mode, AppearanceMode::System);

    std::fs::write(&path, r#"{"theme":"sepia","theme_dark":"purple","language":"en"}"#).unwrap();
    let loaded = SavedSettings::load(paths.clone()).get();
    assert_eq!(loaded.theme, Theme::Sepia, "valid theme survives invalid theme_dark");
    assert_eq!(loaded.theme_dark, Theme::Dark, "unknown theme_dark resets to its default");

    std::fs::write(&path, r#"{"theme":"purple","language":"en"}"#).unwrap();
    let loaded = SavedSettings::load(paths.clone()).get();
    assert_eq!(loaded.theme, Theme::Light, "unknown theme resets to default");
    assert_eq!(loaded.theme_dark, Theme::Dark, "missing theme_dark keeps its default when theme was invalid");

    std::fs::write(
        &path,
        r#"{"theme":"nord_light","theme_dark":"future_dark","app_palette":"future_palette","language":"en","future_key":11}"#,
    )
    .unwrap();
    let saved = SavedSettings::load(paths.clone());
    let loaded = saved.get();
    assert_eq!(loaded.theme, Theme::NordLight, "a valid new theme survives unknown values");
    assert_eq!(loaded.theme_dark, Theme::Dark, "unknown theme_dark resets to its default");
    assert_eq!(loaded.app_palette, AppearancePalette::Modern, "unknown app palette resets to its default");
    assert_eq!(loaded.language, "en", "other fields stay");
    assert_eq!(loaded.extra.get("future_key"), Some(&serde_json::json!(11)), "unknown keys stay");
    saved.update(|file| file.theme_dark = Theme::TokyoNight).unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["theme"], "nord_light");
    assert_eq!(raw["theme_dark"], "tokyo_night");
    assert_eq!(raw["app_palette"], "modern", "the reset field is saved as its default");
    assert_eq!(raw["future_key"], 11);
}

#[test]
fn new_theme_and_palette_variants_round_trip_with_snake_case_names() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let saved = SavedSettings::load(paths.clone());
    for (theme, name) in [
        (Theme::NordLight, "nord_light"),
        (Theme::Nord, "nord"),
        (Theme::DraculaAlucard, "dracula_alucard"),
        (Theme::Dracula, "dracula"),
        (Theme::GithubLight, "github_light"),
        (Theme::GithubDark, "github_dark"),
        (Theme::TokyoNightLight, "tokyo_night_light"),
        (Theme::TokyoNight, "tokyo_night"),
    ] {
        saved
            .update(|file| {
                file.theme = theme;
                file.theme_dark = theme;
            })
            .unwrap();
        let raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(paths.data.join("settings.json")).unwrap()).unwrap();
        assert_eq!(raw["theme"], name);
        assert_eq!(raw["theme_dark"], name);
        let reloaded = SavedSettings::load(paths.clone()).get();
        assert_eq!(reloaded.theme, theme);
        assert_eq!(reloaded.theme_dark, theme);
    }
    for (palette, name) in [
        (AppearancePalette::Nord, "nord"),
        (AppearancePalette::Dracula, "dracula"),
        (AppearancePalette::Github, "github"),
        (AppearancePalette::TokyoNight, "tokyo_night"),
    ] {
        saved.update(|file| file.app_palette = palette).unwrap();
        let raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(paths.data.join("settings.json")).unwrap()).unwrap();
        assert_eq!(raw["app_palette"], name);
        assert_eq!(SavedSettings::load(paths.clone()).get().app_palette, palette);
    }
}

#[test]
fn removed_themes_keep_their_lightness_and_removed_app_themes_become_modern() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    for (light, dark, palette) in [
        ("solarized_light", "solarized_dark", "solarized"),
        ("gruvbox_light", "gruvbox_dark", "gruvbox"),
        ("catppuccin_latte", "catppuccin_mocha", "catppuccin"),
    ] {
        // The second file has a broken field, so it is read key by key.
        for brightness in ["40", r#""bright""#] {
            // Each mode holds the other's theme, so no default passes for it.
            let json = format!(
                r#"{{"theme":"{dark}","theme_dark":"{light}","app_palette":"{palette}","brightness":{brightness}}}"#
            );
            std::fs::write(&path, &json).unwrap();
            let loaded = SavedSettings::load(paths.clone()).get();
            assert_eq!((loaded.theme, loaded.theme_dark), (Theme::Dark, Theme::Light), "{json}");
            assert_eq!(loaded.app_palette, AppearancePalette::Modern, "{json}");
        }
    }
}

#[test]
fn legacy_reversed_tap_zones_load_as_left_handed_and_swipe_only_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    std::fs::write(&path, r#"{"language":"en","tap_zones":"reversed"}"#).unwrap();
    let saved = SavedSettings::load(paths.clone());
    assert_eq!(saved.get().tap_zones, TapZone::Mirrored, "old Reversed files load as Left-handed");
    saved.update(|file| file.tap_zones = TapZone::SwipeOnly).unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["tap_zones"], "swipe_only");
    assert_eq!(SavedSettings::load(paths).get().tap_zones, TapZone::SwipeOnly);
}

#[test]
fn old_settings_files_keep_their_values_and_gain_defaulted_appearance() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    // A file written before appearance and language choices existed.
    std::fs::write(
        &path,
        r#"{
            "typography": {"font": "Literata", "size_pt": 17.0},
            "page_layout": {"margins": {"sides": 7}},
            "theme": "sepia",
            "language": "en",
            "progress_sync": {"on": true, "username": "alice"},
            "future_key": [1, 2, 3]
        }"#,
    )
    .unwrap();
    let saved = SavedSettings::load(paths.clone());
    let loaded = saved.get();
    assert_eq!(loaded.typography.font, "Literata");
    assert_eq!(loaded.typography.size_pt, 17.0);
    assert_eq!(loaded.page_layout.margins.sides, 7);
    assert_eq!(loaded.theme, Theme::Sepia, "reading paper is kept");
    assert_eq!(loaded.theme_dark, Theme::Sepia, "existing reading paper is copied to dark mode");
    assert_eq!(loaded.language, "en", "an explicit saved language is kept");
    assert!(loaded.progress_sync.on);
    assert_eq!(loaded.progress_sync.username, "alice");
    assert_eq!(loaded.app_palette, AppearancePalette::Modern);
    assert_eq!(loaded.app_mode, AppearanceMode::System);
    assert_eq!(loaded.animations, Animations::FollowPhone, "older files follow the phone's animation setting");
    assert!(!loaded.first_launch_done, "a file from before this key leaves the choice to the library check");
    assert_eq!(loaded.first_launch_step, None, "an existing install never gets the first-launch pages");
    assert!(loaded.show_reading_stats, "older files show the Home statistics card");
    assert_eq!(loaded.collection_previews, CollectionPreviews::Mosaics);
    assert!(!loaded.stretch_covers, "older files keep covers' own shape");
    assert!(loaded.series_badges && loaded.format_badges, "older files show Library badges");
    assert!(
        loaded.bookmark_corner && loaded.page_animation,
        "older files default bookmark corner and page animation on"
    );
    assert_eq!(loaded.rotation, Rotation::FollowPhone, "older files follow the phone");
    assert!(loaded.keep_screen_on, "older files keep the screen on while reading");
    assert!(!loaded.volume_buttons, "older files leave volume keys to the system");
    assert!(!loaded.hide_notes && !loaded.skip_hidden, "older files count everything and don't skip");
    assert_eq!(loaded.extra.get("future_key"), Some(&serde_json::json!([1, 2, 3])));

    // Saving an unrelated edit doesn't rewrite the old values.
    saved.update(|file| file.theme = Theme::Dark).unwrap();
    let updated = saved.get();
    assert_eq!(updated.typography.font, "Literata");
    assert_eq!(updated.language, "en");
    assert_eq!(updated.extra.get("future_key"), Some(&serde_json::json!([1, 2, 3])));
    assert_eq!(updated.app_palette, AppearancePalette::Modern);
    assert_eq!(updated.app_mode, AppearanceMode::System);
    assert_eq!(updated.theme, Theme::Dark);
    assert_eq!(updated.theme_dark, Theme::Sepia, "changing light paper keeps dark paper independent");
}

#[test]
fn appearance_settings_round_trip_and_language_choices_normalize() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let fresh = SavedSettings::load(paths.clone()).get();
    assert_eq!(fresh.language, "phone", "new installs follow the phone by default");
    assert_eq!(fresh.app_palette, AppearancePalette::Github);
    assert_eq!(fresh.app_mode, AppearanceMode::System);
    assert_eq!(fresh.theme, Theme::Light, "reading paper is independent");
    assert_eq!(fresh.theme_dark, Theme::GithubDark, "new installs follow dark mode with the app's dark paper");
    assert_eq!(fresh.first_launch_step, Some(FirstLaunchStep::Welcome));

    let saved = SavedSettings::load(paths.clone());
    saved
        .update(|file| {
            file.app_palette = AppearancePalette::Warm;
            file.app_mode = AppearanceMode::Black;
            file.animations = Animations::Off;
            file.language = "PHONE".into();
            file.crash_reports = true;
            file.first_launch_done = true;
        })
        .unwrap();
    let updated = saved.get();
    assert_eq!(updated.app_palette, AppearancePalette::Warm);
    assert_eq!(updated.app_mode, AppearanceMode::Black);
    assert_eq!(updated.language, "phone");
    assert_eq!(updated.theme, Theme::Light);
    assert!(updated.first_launch_done);
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(paths.data.join("settings.json")).unwrap()).unwrap();
    assert_eq!(raw["app_palette"], "warm");
    assert_eq!(raw["app_mode"], "black");
    assert_eq!(raw["animations"], "off");
    assert_eq!(raw["language"], "phone");
    assert_eq!(raw["theme"], "light");
    assert_eq!(raw["theme_dark"], "github_dark");
    assert_eq!(raw["first_launch_done"], true);
    assert_eq!(raw["crash_reports"], true);
    let reloaded = SavedSettings::load(paths.clone()).get();
    assert_eq!(reloaded, updated);

    // A step this build doesn't know drops out of first launch, alone.
    let mut raw = raw;
    raw["first_launch_step"] = "tour".into();
    std::fs::write(paths.data.join("settings.json"), raw.to_string()).unwrap();
    let damaged = SavedSettings::load(paths.clone()).get();
    assert_eq!(damaged.first_launch_step, None);
    assert_eq!(damaged.app_palette, AppearancePalette::Warm);

    // Every onboarding step round-trips with its snake_case name.
    for (step, name) in [
        (FirstLaunchStep::Welcome, "welcome"),
        (FirstLaunchStep::Look, "look"),
        (FirstLaunchStep::Reading, "reading"),
        (FirstLaunchStep::Lookup, "lookup"),
        (FirstLaunchStep::Readaloud, "readaloud"),
        (FirstLaunchStep::Guide, "guide"),
    ] {
        saved.update(|file| file.first_launch_step = Some(step)).unwrap();
        let raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(paths.data.join("settings.json")).unwrap()).unwrap();
        assert_eq!(raw["first_launch_step"], name);
        assert_eq!(SavedSettings::load(paths.clone()).get().first_launch_step, Some(step));
    }
}

#[test]
fn library_preview_and_badge_settings_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let saved = SavedSettings::load(paths.clone());
    let default = saved.get();
    assert_eq!(default.collection_previews, CollectionPreviews::Mosaics);
    assert!(default.stretch_covers, "a new install fills the cover frame");
    assert!(default.series_badges && default.format_badges);
    assert!(default.bookmark_corner && default.page_animation);
    assert!(!default.large_definitions);

    saved
        .update(|file| {
            file.collection_previews = CollectionPreviews::Stacks;
            file.stretch_covers = false;
            file.series_badges = false;
            file.format_badges = false;
            file.bookmark_corner = false;
            file.page_animation = false;
            file.large_definitions = true;
        })
        .unwrap();
    let updated = saved.get();
    assert_eq!(updated.collection_previews, CollectionPreviews::Stacks);
    assert!(!updated.stretch_covers && !saved.config().get().stretch_covers, "the core's workers see it too");
    assert!(!updated.series_badges && !updated.format_badges);
    assert!(!updated.bookmark_corner && !updated.page_animation);
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(paths.data.join("settings.json")).unwrap()).unwrap();
    assert_eq!(raw["collection_previews"], "stacks");
    assert_eq!(raw["stretch_covers"], false);
    assert_eq!(raw["series_badges"], false);
    assert_eq!(raw["format_badges"], false);
    assert_eq!(raw["bookmark_corner"], false);
    assert_eq!(raw["page_animation"], false);
    assert_eq!(raw["large_definitions"], true);
    assert_eq!(SavedSettings::load(paths.clone()).get(), updated);

    // A file from before a setting was removed loses it.
    let mut old = raw.clone();
    old["definition_position"] = "above".into();
    old["readaloud_docked_bar"] = true.into();
    let path = paths.data.join("settings.json");
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    SavedSettings::load(paths).update(|file| file.large_definitions = false).unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(raw.get("definition_position").is_none() && raw.get("readaloud_docked_bar").is_none());
}

#[test]
fn screen_settings_round_trip_and_unknown_rotation_resets_only_itself() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let saved = SavedSettings::load(paths.clone());
    let fresh = saved.get();
    assert_eq!(fresh.rotation, Rotation::FollowPhone);
    assert!(fresh.keep_screen_on, "new installs keep the screen on while reading");
    assert!(fresh.volume_buttons, "new installs turn pages with the volume keys");

    saved
        .update(|file| {
            file.rotation = Rotation::Landscape;
            file.keep_screen_on = false;
            file.volume_buttons = false;
        })
        .unwrap();
    let updated = saved.get();
    assert_eq!(updated.rotation, Rotation::Landscape);
    assert!(!updated.keep_screen_on);
    assert!(!updated.volume_buttons);
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(paths.data.join("settings.json")).unwrap()).unwrap();
    assert_eq!(raw["rotation"], "landscape");
    assert_eq!(raw["keep_screen_on"], false);
    assert_eq!(raw["volume_buttons"], false);
    assert_eq!(SavedSettings::load(paths.clone()).get(), updated);

    let path = paths.data.join("settings.json");
    std::fs::write(
        &path,
        r#"{"rotation":"sideways","keep_screen_on":false,"volume_buttons":true,"future_key":"kept"}"#,
    )
    .unwrap();
    let damaged = SavedSettings::load(paths.clone());
    let loaded = damaged.get();
    assert_eq!(loaded.rotation, Rotation::FollowPhone, "unknown rotation resets to follow phone");
    assert!(!loaded.keep_screen_on, "valid keep screen on survives");
    assert!(loaded.volume_buttons, "valid volume buttons survives");
    assert_eq!(loaded.extra.get("future_key"), Some(&serde_json::json!("kept")));
    damaged.update(|file| file.rotation = Rotation::Portrait).unwrap();
    let fixed = damaged.get();
    assert_eq!(fixed.rotation, Rotation::Portrait);
    assert!(!fixed.keep_screen_on);
    assert!(fixed.volume_buttons);
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["rotation"], "portrait");
    assert_eq!(raw["future_key"], "kept");
    assert!(raw.get("rotation").is_some() && raw.get("future_key").is_some());
    assert_eq!(SavedSettings::load(paths).get(), fixed);
}

#[test]
fn hiding_home_statistics_keeps_the_goal_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    for path in [&paths.data, &paths.cache] {
        std::fs::create_dir_all(path).unwrap();
    }
    let settings_path = paths.data.join("settings.json");
    std::fs::write(
        &settings_path,
        r#"{"daily_goal_kind":"time","daily_reading_goal_mins":30,"daily_reading_goal_pages":50}"#,
    )
    .unwrap();
    let stats_dir = paths.data.join("stats");
    std::fs::create_dir_all(&stats_dir).unwrap();
    let sessions = br#"{"version":1,"sessions":[{"date":"2026-12-16","secs":1200,"pages":10}]}"#;
    std::fs::write(stats_dir.join("2026.json"), sessions).unwrap();

    let saved = SavedSettings::load(paths.clone());
    assert!(saved.get().show_reading_stats);
    saved.update(|file| file.show_reading_stats = false).unwrap();
    assert!(!saved.get().show_reading_stats);
    assert_eq!(saved.get().daily_reading_goal_mins, 30, "hiding the card keeps the goal");
    assert_eq!(std::fs::read(stats_dir.join("2026.json")).unwrap(), sessions, "history is untouched");

    saved.update(|file| file.show_reading_stats = true).unwrap();
    assert!(saved.get().show_reading_stats);
    assert_eq!(saved.get().daily_reading_goal_mins, 30);
    assert_eq!(std::fs::read(stats_dir.join("2026.json")).unwrap(), sessions);
}

#[test]
fn audio_settings_default_clamp_and_fall_back_alone() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    let numbers =
        |file: &SettingsFile| (file.playback_speed, file.auto_rewind_secs, file.skip_back_secs, file.skip_forward_secs);
    let fresh = SavedSettings::load(paths.clone()).get();
    assert_eq!(numbers(&fresh), (1.0, 15, 10, 10));
    assert!(fresh.count_listening_in_goal && fresh.readaloud_double_tap);
    assert!(!fresh.skip_silence && !fresh.volume_boost && !fresh.audio_offload && !fresh.sleep_shake_extend);
    assert!(!fresh.player_cover_color);
    assert_eq!((fresh.readaloud_highlight, fresh.readaloud_color), (ReadaloudHighlight::Tint, None));
    assert_eq!(fresh.readaloud_motion, 700);
    assert_eq!(fresh.library_media, LibraryMediaFilter::All);

    for (json, expected) in [
        (r#"{"playback_speed":9,"auto_rewind_secs":1,"skip_back_secs":0,"skip_forward_secs":900}"#, (3.0, 2, 5, 60)),
        (r#"{"playback_speed":0.1,"auto_rewind_secs":0}"#, (0.5, 0, 10, 10)),
        (r#"{"playback_speed":-1,"auto_rewind_secs":40}"#, (1.0, 15, 10, 10)),
        (r#"{"playback_speed":"fast","auto_rewind_secs":5}"#, (1.0, 5, 10, 10)),
    ] {
        std::fs::write(&path, json).unwrap();
        assert_eq!(numbers(&SavedSettings::load(paths.clone()).get()), expected, "{json}");
    }

    std::fs::write(
        &path,
        r#"{"readaloud_highlight":"glow","readaloud_color":"pink","readaloud_motion":"slow","library_media":"audiobooks","volume_boost":true,"audio_offload":true}"#,
    )
    .unwrap();
    let loaded = SavedSettings::load(paths.clone()).get();
    assert_eq!((loaded.readaloud_highlight, loaded.readaloud_color), (ReadaloudHighlight::Tint, Some(Color::Pink)));
    assert_eq!(loaded.readaloud_motion, 1000);
    assert_eq!(loaded.library_media, LibraryMediaFilter::Audiobooks);
    assert!(loaded.volume_boost && loaded.audio_offload && !loaded.extra.contains_key("library_media"));

    // Older versions saved the preset's name. Beside a broken field, each is read on its own.
    for (saved, expected) in [
        (r#""off""#, 0),
        (r#""fast""#, 300),
        (r#""normal""#, 700),
        (r#""slow""#, 1000),
        ("330", 330),
        ("5000", 1500),
        (r#""warp""#, 700),
        ("-1", 700),
    ] {
        for broken in ["", r#","theme":7"#] {
            std::fs::write(&path, format!(r#"{{"readaloud_motion":{saved},"volume_boost":true{broken}}}"#)).unwrap();
            let loaded = SavedSettings::load(paths.clone()).get();
            assert_eq!((loaded.readaloud_motion, loaded.volume_boost), (expected, true), "{saved}{broken}");
        }
    }
    SavedSettings::load(paths.clone()).update(|file| file.readaloud_motion = 330).unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().replace(' ', "").contains(r#""readaloud_motion":330"#));

    for style in [ReadaloudHighlight::Text, ReadaloudHighlight::Dim] {
        SavedSettings::load(paths.clone()).update(|file| file.readaloud_highlight = style).unwrap();
        assert_eq!(SavedSettings::load(paths.clone()).get().readaloud_highlight, style);
    }
}

#[test]
fn invalid_appearance_field_resets_only_that_field() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    std::fs::write(
        &path,
        r#"{"app_palette":"warm","app_mode":"sepia","animations":"off","theme":"sepia","language":"phone","future_key":9}"#,
    )
    .unwrap();
    let loaded = SavedSettings::load(paths).get();
    assert_eq!(loaded.app_palette, AppearancePalette::Warm);
    assert_eq!(loaded.app_mode, AppearanceMode::System, "invalid app mode resets to its default");
    assert_eq!(loaded.animations, Animations::Off, "read by itself, and not kept as an unknown key");
    assert!(!loaded.extra.contains_key("animations"));
    assert_eq!(loaded.theme, Theme::Sepia, "reading paper is untouched");
    assert_eq!(loaded.theme_dark, Theme::Sepia, "existing reading paper still migrates alongside an invalid app mode");
    assert_eq!(loaded.language, "phone");
    assert_eq!(loaded.extra.get("future_key"), Some(&serde_json::json!(9)));
}

#[test]
fn a_stale_cached_copy_does_not_turn_storyteller_sync_back_on() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let saved = SavedSettings::load(paths);
    let cached = crate::settings::PhoneSettings::from(&saved.get());
    assert!(cached.storyteller_sync);
    saved.update(|file| file.storyteller_sync = false).unwrap();
    saved.update(|file| file.apply(&cached)).unwrap();
    assert!(!saved.get().storyteller_sync);
}

#[test]
fn progress_settings_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let saved = SavedSettings::load(paths.clone());
    let fresh = saved.get();
    assert!(fresh.hide_notes, "new installs leave marked notes out");
    assert!(!fresh.skip_hidden, "new installs walk through left-out pages");
    assert!(!fresh.sync_auto, "new installs never move by themselves");
    assert!(fresh.storyteller_sync, "storyteller position sync is enabled by default");
    assert_eq!(saved.config().get().storyteller_sync, None, "core config keeps storyteller_sync off while signed out");

    // Signing in to Storyteller with a matching address activates CoreConfig::storyteller_sync with its server_id.
    saved.update(|file| file.storyteller_address = "https://st.example".into()).unwrap();
    saved.set_logins(
        Default::default(),
        crate::credentials::StorytellerLogin {
            address: "https://st.example".into(),
            server_id: "srv-1".into(),
            token: "tok".into(),
        },
    );
    assert_eq!(
        saved.config().get().storyteller_sync.as_deref(),
        Some("srv-1"),
        "core config carries the active server_id when signed in and enabled"
    );

    saved
        .update(|file| {
            file.hide_notes = false;
            file.skip_hidden = true;
            file.sync_auto = true;
            file.storyteller_sync = false;
        })
        .unwrap();
    let updated = saved.get();
    assert!(!updated.hide_notes && updated.skip_hidden);
    assert!(updated.sync_auto);
    assert!(!updated.storyteller_sync);
    assert_eq!(saved.config().get().storyteller_sync, None);
    // Re-enabling while signed out stays off.
    saved.set_logins(Default::default(), Default::default());
    saved.update(|file| file.storyteller_sync = true).unwrap();
    assert_eq!(saved.config().get().storyteller_sync, None);
    saved.update(|file| file.storyteller_sync = false).unwrap();
    let updated = saved.get();
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(paths.data.join("settings.json")).unwrap()).unwrap();
    assert_eq!(raw["hide_notes"], false);
    assert_eq!(raw["skip_hidden"], true);
    assert_eq!(raw["sync_auto"], true);
    assert_eq!(raw["storyteller_sync"], false);
    assert_eq!(SavedSettings::load(paths).get(), updated);
}

#[test]
fn fresh_phone_settings_use_the_page_layout_defaults_and_keep_kindle_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    let fresh = SavedSettings::load(paths).get();
    let layout = &fresh.page_layout;
    use verso_core::page_layout::{BarItem as CoreBarItem, Margins};
    assert!(!layout.top.on, "fresh phones hide the running title");
    assert_eq!(layout.top.slots, [None, None, None]);
    assert!(layout.bottom.on);
    assert_eq!(layout.bottom.slots, [Some(CoreBarItem::ChapterTitle), None, Some(CoreBarItem::TimeLeftChapter)]);
    assert_eq!(layout.progress, ProgressLine::Bottom);
    assert!(!layout.chapter_marks, "the line is a thin whole-book bar");
    assert!(!layout.two_pages);
    assert_eq!(layout.margins, Margins { sides: 3, top: 3, bottom: 7 });
    assert_eq!(fresh.progress_scope, ProgressScope::Book);
    assert_eq!(fresh.page_numbers, PageNumberSource::Book);
    assert!(!fresh.typography.book_margins);
    assert_eq!(fresh.page_chars, 1800);
    let raw = serde_json::to_value(&fresh).unwrap();
    assert_eq!(raw["page_chars"], 1800);

    // Kindle defaults and hot paths stay where they were.
    let kindle = verso_core::page_layout::PageLayout::default();
    assert!(!kindle.top.on);
    assert_eq!(
        kindle.top.slots,
        [Some(verso_core::page_layout::BarItem::BookTitle), None, Some(verso_core::page_layout::BarItem::Clock24)]
    );
    assert_eq!(
        kindle.bottom.slots,
        [
            Some(verso_core::page_layout::BarItem::ChapterTitle),
            Some(verso_core::page_layout::BarItem::PageTotal),
            Some(verso_core::page_layout::BarItem::Percent),
        ]
    );
    assert!(kindle.chapter_marks);
    assert_eq!(kindle.margins, verso_core::page_layout::Margins::default());
}

#[test]
fn old_phone_settings_keep_their_layout_and_new_fields_get_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    // An existing phone file: old page layout (core defaults) without the new fields.
    std::fs::write(
        &path,
        r#"{
            "page_layout": {
                "top": {"on": true, "slots": ["book_title", null, null]},
                "bottom": {"on": true, "slots": ["chapter_title", "page_total", "percent"]},
                "progress": "bottom",
                "chapter_marks": true,
                "margins": {"sides": 4, "top": 3, "bottom": 2}
            },
            "theme": "sepia"
        }"#,
    )
    .unwrap();
    let loaded = SavedSettings::load(paths.clone()).get();
    assert_eq!(loaded.theme, Theme::Sepia);
    // Nothing is migrated or rewritten on load.
    use verso_core::page_layout::{BarItem as CoreBarItem, Margins};
    assert!(loaded.page_layout.top.on);
    assert_eq!(loaded.page_layout.top.slots[0], Some(CoreBarItem::BookTitle));
    assert_eq!(loaded.page_layout.margins, Margins { sides: 4, top: 3, bottom: 2 });
    assert!(loaded.page_layout.chapter_marks);
    // New phone-only fields default.
    assert_eq!(loaded.progress_scope, ProgressScope::Book);
    assert_eq!(loaded.page_numbers, PageNumberSource::Screen);
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(raw.get("progress_scope").is_none(), "loading does not rewrite the file");
    assert!(raw.get("page_numbers").is_none());

    // They save and round-trip under snake_case names, and invalid values
    // reset only that field.
    let saved = SavedSettings::load(paths.clone());
    saved
        .update(|file| {
            file.progress_scope = ProgressScope::Chapter;
            file.page_numbers = PageNumberSource::Book;
            file.page_chars = 2400;
        })
        .unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["progress_scope"], "chapter");
    assert_eq!(raw["page_numbers"], "book");
    assert_eq!(raw["page_chars"], 2400);
    let reloaded = SavedSettings::load(paths.clone()).get();
    assert_eq!(reloaded.progress_scope, ProgressScope::Chapter);
    assert_eq!(reloaded.page_numbers, PageNumberSource::Book);
    assert_eq!(
        reloaded.page_layout.top.slots[0],
        Some(verso_core::page_layout::BarItem::BookTitle),
        "stored layout stays"
    );

    std::fs::write(
        &path,
        r#"{"progress_scope":"chapter","page_numbers":"future","page_chars":10,"theme":"sepia","future_key":9}"#,
    )
    .unwrap();
    let saved = SavedSettings::load(paths.clone());
    let partial = saved.get();
    assert_eq!(partial.progress_scope, ProgressScope::Chapter);
    assert_eq!(partial.page_numbers, PageNumberSource::Screen, "invalid page_numbers resets to default");
    assert_eq!(partial.theme, Theme::Sepia, "valid fields survive");
    assert_eq!(partial.extra.get("future_key"), Some(&serde_json::json!(9)));
    saved.update(|file| file.page_chars = 100).unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["page_chars"], 500, "page_chars clamps to its range");
}

#[test]
fn brightness_defaults_to_full_and_clamps_on_load_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    let saved = SavedSettings::load(paths.clone());
    assert_eq!(saved.get().brightness, 100, "a fresh install reads at full brightness");

    // Below the range clamps up and above it clamps down, on load.
    std::fs::write(&path, r#"{"brightness":5}"#).unwrap();
    assert_eq!(SavedSettings::load(paths.clone()).get().brightness, 25);
    std::fs::write(&path, r#"{"brightness":500}"#).unwrap();
    assert_eq!(SavedSettings::load(paths.clone()).get().brightness, 100);

    // And on save.
    let saved = SavedSettings::load(paths.clone());
    saved.update(|file| file.brightness = 10).unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["brightness"], 25);
    saved.update(|file| file.brightness = 80).unwrap();
    assert_eq!(SavedSettings::load(paths).get().brightness, 80);
}

#[test]
fn an_invalid_brightness_resets_only_that_field() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    std::fs::write(paths.data.join("settings.json"), r#"{"brightness":"bright","theme":"sepia","future_key":4}"#)
        .unwrap();
    let loaded = SavedSettings::load(paths).get();
    assert_eq!(loaded.brightness, 100, "an invalid brightness resets to its default");
    assert_eq!(loaded.theme, Theme::Sepia, "valid fields survive");
    assert_eq!(loaded.extra.get("future_key"), Some(&serde_json::json!(4)));
    assert!(!loaded.extra.contains_key("brightness"), "a known field never lands in extra");
}

#[test]
fn text_settings_limits_match_the_engine_and_the_fresh_defaults() {
    let limits = crate::settings::text_settings_limits();
    let range = |l: &crate::settings::SettingLimits| (l.min, l.max, l.step, l.default);
    assert_eq!(range(&limits.size), (12, 96, 1, 14));
    assert_eq!((limits.size.coarse_from, limits.size.coarse_step), (48, 2));
    assert_eq!(range(&limits.weight), (300, 700, 25, 400));
    assert_eq!(range(&limits.line_spacing), (90, 200, 5, 120));
    assert_eq!(range(&limits.word_spacing), (50, 200, 10, 100));
    assert_eq!(range(&limits.paragraph_spacing), (20, 200, 10, 60));
    assert_eq!(range(&limits.brightness), (25, 100, 1, 100));
    assert_eq!(limits.default_font, "Literata");
}

#[test]
fn highlight_mark_defaults_round_trips_and_an_invalid_value_resets_only_it() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let saved = SavedSettings::load(paths.clone());
    assert_eq!(saved.get().highlight, Mark { style: Style::Highlight, color: Color::Yellow });

    saved
        .update(|file| {
            file.highlight = Mark { style: Style::Strikethrough, color: Color::Pink };
        })
        .unwrap();
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(paths.data.join("settings.json")).unwrap()).unwrap();
    assert_eq!(raw["highlight"]["style"], "strikethrough");
    assert_eq!(raw["highlight"]["color"], "pink");
    let reloaded = SavedSettings::load(paths.clone()).get();
    assert_eq!(reloaded.highlight, Mark { style: Style::Strikethrough, color: Color::Pink });

    // An invalid highlight resets only that field; the rest of the file stays.
    saved.update(|file| file.brightness = 60).unwrap();
    let path = paths.data.join("settings.json");
    let mut value: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["highlight"]["style"] = serde_json::json!("future_style");
    std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let loaded = SavedSettings::load(paths).get();
    assert_eq!(loaded.highlight, Mark::default(), "an invalid highlight resets only itself");
    assert_eq!(loaded.brightness, 60);
}

#[test]
fn a_reading_reset_restores_the_fresh_defaults_and_undo_keeps_later_changes() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let saved = SavedSettings::load(paths.clone());
    saved
        .update(|file| {
            file.typography.font = "Noto Serif".into();
            file.typography.size_pt = 17.0;
            file.typography.weight = 550;
            file.typography.contrast = 9;
            file.typography.line_spacing = 160;
            file.typography.word_spacing = 120;
            file.typography.paragraphs = Paragraphs::Spaced;
            file.typography.spaced_indent = true;
            file.typography.paragraph_spacing = 90;
            file.typography.alignment = Alignment::Left;
            file.typography.hyphenate = false;
            file.typography.book_styles = false;
            file.typography.book_margins = true;
            file.page_layout.margins.sides = 12;
            file.page_layout.chapter_marks = true;
            file.theme = Theme::Sepia;
            file.theme_dark = Theme::Black;
            file.brightness = 40;
            file.tap_zones = TapZone::Halves;
            file.bookmark_corner = false;
            file.page_animation = false;
            file.rotation = Rotation::Landscape;
            file.keep_screen_on = false;
            file.volume_buttons = false;
            file.hide_notes = false;
            file.skip_hidden = true;
            file.progress_scope = ProgressScope::Chapter;
            file.page_numbers = PageNumberSource::Screen;
            file.highlight = Mark { style: Style::Underline, color: Color::Blue };
            // Not covered by a reading reset.
            file.app_palette = AppearancePalette::Warm;
            file.app_mode = AppearanceMode::Dark;
            file.animations = Animations::Off;
            file.language = "en".into();
            file.show_reading_stats = false;
            file.collection_previews = CollectionPreviews::Stacks;
            file.series_badges = false;
            file.format_badges = false;
            file.page_chars = 2_400;
            file.crash_reports = true;
            file.first_launch_done = true;
            file.daily_goal_kind = GoalKind::Time;
            file.daily_reading_goal_mins = 30;
        })
        .unwrap();
    let before = saved.get();
    // A book's own choices live in books/<id>.json and stay untouched.
    let book_dir = paths.data.join("books");
    std::fs::create_dir_all(&book_dir).unwrap();
    let state = book_dir.join("book-1.json");
    let bytes = br#"{"position":"/p42","reading_direction":"rtl","hidden_sections":[]}"#;
    std::fs::write(&state, bytes).unwrap();

    let saves = saved.saves();
    let reset = saved.reset_reading().unwrap();
    assert_eq!(saved.saves(), saves + 1, "the reset is one atomic save");
    let after = saved.get();
    let fresh = SettingsFile::new_install(false);
    let mut expected = fresh.typography.clone();
    expected.contrast = before.typography.contrast;
    assert_eq!(after.typography, expected, "text settings are the fresh install's, contrast kept");
    assert_eq!(after.page_layout, fresh.page_layout, "page layout too");
    assert_eq!((after.theme, after.theme_dark), (fresh.theme, fresh.theme_dark), "both reading papers");
    assert_eq!(after.brightness, fresh.brightness);
    assert_eq!(after.tap_zones, fresh.tap_zones);
    assert_eq!(after.bookmark_corner, fresh.bookmark_corner);
    assert_eq!(after.page_animation, fresh.page_animation);
    assert_eq!(after.rotation, fresh.rotation);
    assert_eq!(after.keep_screen_on, fresh.keep_screen_on);
    assert_eq!(after.volume_buttons, fresh.volume_buttons);
    assert_eq!(after.hide_notes, fresh.hide_notes);
    assert_eq!(after.skip_hidden, fresh.skip_hidden);
    assert_eq!(after.progress_scope, fresh.progress_scope);
    assert_eq!(after.page_numbers, fresh.page_numbers);
    assert_eq!(after.highlight, fresh.highlight, "the highlight palette default too");
    // Everything a reset doesn't cover keeps its value.
    assert_eq!(after.app_palette, AppearancePalette::Warm);
    assert_eq!(after.app_mode, AppearanceMode::Dark);
    assert_eq!(after.animations, Animations::Off);
    assert_eq!(after.language, before.language);
    assert!(!after.show_reading_stats);
    assert_eq!(after.collection_previews, CollectionPreviews::Stacks);
    assert!(!after.series_badges && !after.format_badges);
    assert_eq!(after.page_chars, 2_400);
    assert!(after.first_launch_done);
    assert!(after.crash_reports);
    assert_eq!(after.daily_goal_kind, GoalKind::Time);
    assert_eq!(after.daily_reading_goal_mins, 30);
    assert_eq!(std::fs::read(&state).unwrap(), bytes, "the book's own state is untouched");

    // A later change to a covered field stays when Undo runs; the rest goes
    // back.
    saved.update(|file| file.typography.weight = 500).unwrap();
    assert!(saved.undo_reading(&reset).unwrap(), "Undo restores what was left");
    let undone = saved.get();
    assert_eq!(undone.typography.weight, 500, "a later change is kept");
    assert_eq!(undone.typography.size_pt, before.typography.size_pt);
    assert_eq!(undone.typography.font, before.typography.font);
    assert_eq!(undone.typography.contrast, before.typography.contrast, "contrast is not covered");
    assert_eq!(undone.typography.line_spacing, before.typography.line_spacing);
    assert_eq!(undone.page_layout, before.page_layout);
    assert_eq!((undone.theme, undone.theme_dark), (before.theme, before.theme_dark));
    assert_eq!(undone.brightness, before.brightness);
    assert_eq!(undone.page_numbers, before.page_numbers);
    assert_eq!((undone.volume_buttons, undone.hide_notes), (before.volume_buttons, before.hide_notes));
    assert_eq!(undone.progress_scope, before.progress_scope);
    assert_eq!(undone.highlight, before.highlight);
    assert!(!saved.undo_reading(&reset).unwrap(), "undoing twice does nothing");
    assert_eq!(std::fs::read(&state).unwrap(), bytes);

    // A newer reset makes an older record do nothing.
    let first = saved.reset_reading().unwrap();
    saved.update(|file| file.brightness = 60).unwrap();
    let second = saved.reset_reading().unwrap();
    assert!(!saved.undo_reading(&first).unwrap(), "the older reset is stale");
    assert!(saved.undo_reading(&second).unwrap());
    assert_eq!(saved.get().brightness, 60);

    // Paragraph style and the progress bar are one control over two fields
    // each: a later choice there isn't mixed with the old one.
    let layout = |file: &mut SettingsFile, indent, progress, marks| {
        file.typography.paragraphs = Paragraphs::Spaced;
        file.typography.spaced_indent = indent;
        file.page_layout.progress = progress;
        file.page_layout.chapter_marks = marks;
    };
    saved.update(|file| layout(file, !fresh.typography.spaced_indent, ProgressLine::Off, false)).unwrap();
    let reset = saved.reset_reading().unwrap();
    saved.update(|file| layout(file, fresh.typography.spaced_indent, fresh.page_layout.progress, true)).unwrap();
    assert!(saved.undo_reading(&reset).unwrap());
    let undone = saved.get();
    let kept = (undone.typography.paragraphs, undone.typography.spaced_indent);
    assert_eq!(kept, (Paragraphs::Spaced, fresh.typography.spaced_indent));
    assert_eq!((undone.page_layout.progress, undone.page_layout.chapter_marks), (fresh.page_layout.progress, true));
}

/// An update never moves the pages of a book someone is reading: whatever a
/// saved file lacks or mangles reads as before. Only no file is a new install.
#[test]
fn a_saved_file_reads_missing_and_invalid_keys_as_the_older_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    let bad = paths.data.join("settings.json.bad");
    let pages = || {
        let s = SavedSettings::load(paths.clone()).get();
        assert!(s.typography.book_line_spacing && !s.page_layout.text_to_footer);
        (
            s.typography.font,
            s.typography.size_pt,
            s.typography.book_margins,
            s.page_numbers,
            s.hide_notes,
            s.volume_buttons,
            s.page_layout.margins,
        )
    };
    let margins = |sides, top, bottom| verso_core::page_layout::Margins { sides, top, bottom };
    let new = ("Literata".to_owned(), 7.0, false, PageNumberSource::Book, true, true, margins(3, 3, 7));
    let old = ("Lora".to_owned(), 10.0, true, PageNumberSource::Screen, false, false, margins(7, 7, 7));
    // A typography object without a font reads as the core's, as before.
    let core_font = ("Literata".to_owned(), 10.0, true, PageNumberSource::Screen, false, false, margins(7, 7, 7));
    assert_eq!(pages(), new, "no file");
    // Saved at once, so a first book record doesn't make the next start old.
    assert!(path.exists());
    let books = paths.data.join("books");
    std::fs::create_dir_all(&books).unwrap();
    std::fs::write(books.join("a.json"), "{}").unwrap();
    assert_eq!(pages(), new, "a new install's first book");

    std::fs::remove_file(&path).unwrap();
    assert_eq!(pages(), old, "book records but no file, as after a restored backup");
    std::fs::remove_dir_all(&books).unwrap();
    let _ = std::fs::remove_file(&path);

    for file in [
        // Read whole.
        "{}",
        r#"{"typography":{}}"#,
        r#"{"typography":{"font":"Literata"}}"#,
        r#"{"future_key":1}"#,
        // Read field by field.
        r#"{"brightness":"bright"}"#,
        r#"{"typography":null,"page_layout":null}"#,
        r#"{"typography":5,"page_layout":"wide"}"#,
        r#"{"typography":{"book_margins":"no"}}"#,
        r#"{"page_layout":{"margins":{"sides":"narrow"}}}"#,
        r#"{"page_numbers":"roman","hide_notes":1,"volume_buttons":null}"#,
        // Not an object, so set aside.
        "",
        "{oops",
        "[]",
        "null",
    ] {
        let _ = std::fs::remove_file(&bad);
        std::fs::write(&path, file).unwrap();
        let core = [r#"{"typography":{}}"#, r#"{"typography":{"font":"Literata"}}"#].contains(&file);
        assert_eq!(pages(), if core { core_font.clone() } else { old.clone() }, "{file}");
    }
    // Set aside and never rewritten: the next start is still no new install.
    assert!(bad.exists() && !path.exists());
    assert_eq!(pages(), old, "set aside");

    std::fs::remove_file(&bad).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert_eq!(pages(), old, "can't be read");
    std::fs::remove_dir(&path).unwrap();
    let config = SavedSettings::load(paths.clone()).config();
    std::fs::write(&path, "{oops").unwrap();
    let store = verso_core::store::test_paths(paths.data.clone());
    verso_core::store::Store::new(Arc::new(store), config, None).freeze();
    assert_eq!(pages(), old, "invalid in a frozen folder");
    assert!(path.exists() && !bad.exists());

    // A reset on an old file that lacks keys gives what a new install has.
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    std::fs::create_dir_all(&paths.data).unwrap();
    let path = paths.data.join("settings.json");
    std::fs::write(&path, "{}").unwrap();
    let saved = SavedSettings::load(paths.clone());
    saved.reset_reading().unwrap();
    let s = saved.get();
    let t = s.typography;
    let reset =
        (t.font, t.size_pt, t.book_margins, s.page_numbers, s.hide_notes, s.volume_buttons, s.page_layout.margins);
    assert_eq!(reset, new);

    // Page layout keys a file lacks read as the core's, as before.
    std::fs::write(&path, r#"{"page_layout":{"two_pages":true}}"#).unwrap();
    let layout = SavedSettings::load(paths.clone()).get().page_layout;
    assert_eq!(layout.margins, verso_core::page_layout::Margins::default());

    // The presets older files hold stay, and the whole range down to 0 is kept.
    for (saved, read) in [(0, 0), (4, 4), (7, 7), (10, 10), (99, 20)] {
        let file = format!(r#"{{"page_layout":{{"margins":{{"sides":{saved},"top":{saved},"bottom":{saved}}}}}}}"#);
        std::fs::write(&path, file).unwrap();
        assert_eq!(SavedSettings::load(paths.clone()).get().page_layout.margins, margins(read, read, read));
    }
}

/// The UI keeps what it reads and saves it back whole: an unreadable file
/// must be an error, not the defaults.
#[test]
fn an_unreadable_file_is_an_error_and_a_later_edit_keeps_its_values() {
    let dir = tempfile::tempdir().unwrap();
    let config = crate::app::AppConfig {
        default_crash_reports: false,
        build_id: "test".into(),
        files_dir: dir.path().join("files").display().to_string(),
        cache_dir: dir.path().join("cache").display().to_string(),
    };
    let path = phone_test_paths(dir.path()).data.join("settings.json");
    std::fs::create_dir_all(&path).unwrap();
    let app = crate::app::App::new(config, crate::library::tests::TestWaker::new()).unwrap();
    assert!(app.settings().is_err());

    std::fs::remove_dir(&path).unwrap();
    std::fs::write(&path, r#"{"brightness":40,"theme":"sepia"}"#).unwrap();
    let mut settings = app.settings().unwrap();
    settings.first_launch_done = true;
    let saved = app.update_settings(settings).unwrap();
    assert_eq!((saved.brightness, saved.theme), (40, Theme::Sepia));
}

#[test]
fn only_a_new_install_uses_the_builds_crash_reporting_default_even_on_retry() {
    let dir = tempfile::tempdir().unwrap();
    let paths = phone_test_paths(dir.path());
    let path = paths.data.join("settings.json");
    std::fs::create_dir_all(&path).unwrap();
    let saved = SavedSettings::load_with_defaults(paths.clone(), true);
    assert!(saved.read().is_err());
    std::fs::remove_dir(&path).unwrap();
    saved.retry_unread();
    assert!(SavedSettings::load(paths.clone()).get().crash_reports);
    assert!(!SettingsFile::new_install(false).crash_reports);
    for (json, expected) in
        [(r#"{}"#, false), (r#"{"crash_reports":42}"#, false), (r#"{"crash_reports":true,"brightness":"bad"}"#, true)]
    {
        std::fs::write(&path, json).unwrap();
        let loaded = SavedSettings::load_with_defaults(paths.clone(), true).get();
        assert_eq!(loaded.crash_reports, expected);
        assert!(!loaded.extra.contains_key("crash_reports"));
    }
}
