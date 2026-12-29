//! Every sheet fits every screen: one sweep over `ui::fit::SCREENS` and the
//! samples each screen module builds (see `ui/fit.rs`), and over more sizes for
//! the Reader Menu's tight pills, in Inter and in a serif interface font
//! (Literata), which is scaled to Inter's capitals.

use crate::gfx::TextRenderer;
use crate::ui::fit::{Parts, SCREENS, check};
use crate::ui::theme::Theme;
use verso_core::geom::Rect;

#[test]
fn every_sheet_fits_every_screen() {
    let mut serif = TextRenderer::new();
    let literata = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
    assert!(serif.set_ui_font(Some(("Literata", &literata))));
    let mut errors = Vec::new();
    for &loc in crate::i18n::locales() {
        for (font, text) in [("Inter", &mut TextRenderer::new()), ("Literata", &mut serif)] {
            let mut check_all = |t: &Theme, screen: Rect, samples: &[Parts]| {
                let found = samples.iter().flat_map(|parts| check(t, screen, parts));
                errors.extend(found.map(|e| format!("[{}] {font}: {e}", loc.code())));
            };
            for (w, h, dpi) in super::reader_menu::PILL_SCREENS {
                let (t, screen) = (Theme::for_dpi(dpi), Rect::new(0, 0, w, h));
                check_all(&t, screen, &super::reader_menu::fit_samples(&t, screen, text, loc));
            }
            for (w, h, dpi) in SCREENS {
                let (t, screen) = (Theme::for_dpi(dpi), Rect::new(0, 0, w, h));
                let mut samples = super::books::fit_samples(&t, screen, text, loc);
                samples.extend(super::settings::fit_samples(&t, screen, text, loc));
                samples.extend(super::prompts::fit_samples(&t, screen, text, loc));
                samples.extend(super::transfer::fit_samples(&t, screen, text, loc));
                samples.extend(super::update::fit_samples(&t, screen, text, loc));
                samples.extend(super::downloads::fit_samples(&t, screen, text, loc));
                samples.extend(super::get_dictionaries::fit_samples(&t, screen, text, loc));
                samples.extend(super::untested::fit_samples(&t, screen, text, loc));
                samples.extend(super::koreader_import::fit_samples(&t, screen, text, loc));
                samples.extend(super::setup::fit_samples(&t, screen, text, loc));
                samples.extend(super::stats::fit_samples(&t, screen, text, loc));
                samples.extend(super::footnote::fit_samples(&t, screen, loc));
                samples.extend(super::text_sheet::fit_samples(&t, screen, loc));
                samples.extend(super::page_view::fit_samples(&t, screen, loc));
                samples.extend(super::reader::fit_samples(&t, screen, text, loc));
                samples.extend(super::dictionary::fit_samples(&t, screen, loc));
                samples.extend(super::dictionaries::fit_samples(&t, screen, text, loc));
                check_all(&t, screen, &samples);
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
