//! Auto brightness in the app: a reading becomes a light request with
//! warmth unchanged and moves an open drawer's slider; readings while
//! asleep, off, or without a frontlight do nothing; after an auto change a
//! warmth drag leaves auto on and a brightness drag turns it off.

use super::*;
use crate::platform::{Frontlight, StartupLight};

fn ambient_app() -> crate::app::drawer::tests::DrawerApp {
    let mut d = drawer_app(true, true);
    d.app.set_initial_frontlight(StartupLight {
        light: Some(Frontlight { brightness: 12, warmth: Some(4) }),
        sensor: true,
    });
    d.app.set_auto_brightness(true);
    d
}

#[test]
fn a_reading_becomes_a_light_request_with_warmth_unchanged() {
    let mut d = ambient_app();
    // First reading applies at once: dim's 8 on the default 0..=24 range,
    // stepping at most 4 from 12.
    d.app.on_ambient(50);
    assert_eq!(d.app.frontlight, Some(Frontlight { brightness: 8, warmth: Some(4) }));
    assert_eq!(d.app.light_request(), Some(Frontlight { brightness: 8, warmth: Some(4) }));
    // The next reading in the same bucket holds the level.
    d.app.on_ambient(60);
    assert_eq!(d.app.light_request(), None);
}

#[test]
fn a_reading_moves_an_open_drawers_slider_and_refreshes_only_its_row() {
    let mut d = ambient_app();
    tap(&mut d.app, Point::new(300, 600));
    let row = d.app.drawer.as_ref().unwrap().layout().sliders[0];
    assert_eq!(d.app.drawer.as_ref().unwrap().light_value(), Some(12.0));
    d.app.frame();
    d.app.on_ambient(50);
    assert!(d.app.needs_redraw);
    assert_eq!(d.app.drawer.as_ref().unwrap().light_value(), Some(8.0));
    let updates = d.app.frame();
    // Damage planning expands forced areas to tile boundaries, so the row
    // comes back a little larger; the guarantee is one tight Ui area at
    // the row, nothing else.
    assert_eq!(updates.len(), 1, "{updates:?}");
    let (rect, mode) = (updates[0].rect, updates[0].mode);
    assert_eq!(mode, RefreshMode::Ui, "{updates:?}");
    assert!(rect.contains(row.center()), "the refresh covers the row: {rect:?} vs {row:?}");
    assert!(rect.y < row.bottom() && rect.bottom() > row.y, "{rect:?}");
    assert!(rect.h <= row.h * 3, "tight around the row: {rect:?} vs {row:?}");
}

#[test]
fn readings_asleep_off_or_without_a_frontlight_do_nothing() {
    // Off: the follower never runs.
    let mut d = drawer_app(true, true);
    d.app.set_initial_frontlight(StartupLight {
        light: Some(Frontlight { brightness: 12, warmth: Some(4) }),
        sensor: true,
    });
    d.app.on_ambient(50);
    assert_eq!(d.app.frontlight, Some(Frontlight { brightness: 12, warmth: Some(4) }));
    assert_eq!(d.app.light_request(), None);

    let mut d = ambient_app();
    // Asleep: a queued reading is dropped (and the writer was reset at sleep).
    d.app.on_sleep();
    d.app.on_ambient(50);
    assert_eq!(d.app.frontlight, Some(Frontlight { brightness: 12, warmth: Some(4) }));
    d.app.on_wake();
    // Waking resets the follower: the first real reading applies at once.
    d.app.on_ambient(50);
    assert_eq!(d.app.frontlight, Some(Frontlight { brightness: 8, warmth: Some(4) }));

    // No frontlight reading yet: nothing to set.
    let mut d = drawer_app(true, true);
    d.app.set_auto_brightness(true);
    d.app.on_ambient(50);
    assert_eq!(d.app.frontlight, None);
    assert_eq!(d.app.light_request(), None);
}

#[test]
fn after_an_auto_change_a_warmth_drag_leaves_auto_on_and_a_brightness_drag_turns_it_off() {
    let mut d = ambient_app();
    let store = d.store.clone();
    store.update_settings(|s| s.auto_brightness = true).unwrap();
    tap(&mut d.app, Point::new(300, 600));
    d.app.on_ambient(50);
    assert_eq!(d.app.frontlight, Some(Frontlight { brightness: 8, warmth: Some(4) }));
    assert!(d.app.auto_brightness());
    d.app.light_request();

    // Warmth drag: carries the new brightness, so auto stays on.
    let warmth_row = d.app.drawer.as_ref().unwrap().layout().sliders[1];
    let mid = Point::new(warmth_row.x + 40, warmth_row.center().y);
    d.app.on_gesture(Gesture::Down(mid));
    let after_warmth = d.app.frontlight.unwrap();
    assert_eq!(after_warmth.brightness, 8, "the slider follows auto, so warmth keeps its level");
    assert!(d.app.auto_brightness(), "warmth-only drag leaves auto on");
    assert!(store.settings().auto_brightness);
    assert_eq!(d.app.auto_brightness_request(), None);
    d.app.on_gesture(Gesture::Tap(mid));
    assert!(d.app.auto_brightness());

    // Brightness drag: turns auto off, saves it, and tells the platform.
    let light_row = d.app.drawer.as_ref().unwrap().layout().sliders[0];
    let right = Point::new(light_row.right() - d.app.theme.mm(8.0), light_row.center().y);
    d.app.on_gesture(Gesture::Down(right));
    let after_light = d.app.frontlight.unwrap();
    assert!(after_light.brightness > 8, "{after_light:?}");
    assert!(!d.app.auto_brightness(), "a brightness drag turns auto off");
    assert!(!store.settings().auto_brightness, "saved off");
    assert_eq!(d.app.auto_brightness_request(), Some(false), "the platform is told");
    d.app.on_gesture(Gesture::Tap(right));
}

#[test]
fn the_drawer_leaves_a_slider_being_dragged_alone() {
    let mut d = ambient_app();
    tap(&mut d.app, Point::new(300, 600));
    let row = d.app.drawer.as_ref().unwrap().layout().sliders[0];
    let right = Point::new(row.right() - d.app.theme.mm(8.0), row.center().y);
    d.app.on_gesture(Gesture::Down(right));
    let dragged = d.app.drawer.as_ref().unwrap().light_value();
    assert!(d.app.drawer.as_ref().unwrap().light_dragging());
    // A reading while the finger is down doesn't fight the thumb.
    d.app.on_ambient(3);
    assert_eq!(d.app.drawer.as_ref().unwrap().light_value(), dragged);
    d.app.on_gesture(Gesture::Tap(right));
}
