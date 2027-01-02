//! What Verso knows about each Kobo model, keyed by FBInk's device id
//! (`FBInkState.device_id`), and which models it refuses.
//!
//! Every model Verso could work on runs, with the untested-model notice until
//! an owner reports on it: a log from a half-working Verso says more than a
//! refusal. Only the single-touch models are refused (`refusal`), since
//! nothing here reads their panels. An id in neither list runs too, as on
//! Kindle.
//!
//! Sources: the ids are FBInk's `fbink.h` and `fbink_device_id.c` (submodule
//! at bab62e96); lights, page buttons, gyros, touch protocols and the
//! wait-for quirk are KOReader's `frontend/device/kobo/device.lua` and
//! `powerd.lua` (master, 2026-12-05; the sunxi models 2026-12-28, those from
//! before 2018 2026-12-30). A Tolino running Tolino firmware gets
//! its Kobo twin's id plus `TOLINO_OFFSET` (300): the Vision Color is 690,
//! the Libra Colour board it shares is 390. A twin is the same board, so it
//! shares its Kobo's profile, or its refusal.
//!
//! Nobody has reported on a model yet, so none is `tested`.

use super::input_scan::RotationMap;
use super::touch::Protocol;
use super::waveform::Column;
use super::{DeviceModel, LightRange, Orientation};

/// FBInk's `TOLINO_DEVICE_ID_OFFSET`.
const TOLINO_OFFSET: u16 = 300;

/// Whether the id is a Tolino's (Kobo ids run from 300 to 395 so far).
fn is_tolino(id: u16) -> bool {
    (300 + TOLINO_OFFSET..400 + TOLINO_OFFSET).contains(&id)
}

/// The Kobo board's id: a Tolino's minus the offset.
fn board(id: u16) -> u16 {
    if is_tolino(id) { id - TOLINO_OFFSET } else { id }
}

/// What Verso's text calls the device: "Tolino" for Tolino ids, else "Kobo".
pub fn device_name(id: u16) -> &'static str {
    if is_tolino(id) { "Tolino" } else { "Kobo" }
}

/// The display driver generation, which decides waveforms, update modes and
/// region alignment (`waveform.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// i.MX50/6SL with the first mxcfb driver (`Column::KoboV1`).
    Mk5_6,
    /// i.MX6SLL/ULL with the Mark 7 mxcfb driver: REAGL is sent PARTIAL.
    Mk7,
    /// i.MX6SLL with the Mark 9/10 driver (DU4, GCK16, GLKW16 added).
    Mk9_10,
    /// MediaTek hwtcon: regions aligned to 16 px, night mode global.
    Mtk,
    /// Allwinner B300: FBInk draws in a buffer of its own (`Column::Sunxi`).
    Sunxi,
}

/// How the frontlight's brightness is set, on a 0..=100 scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brightness {
    /// Only `ioctl(/dev/ntx_io, 241, level)` (lights without a warmth mixer).
    NtxIo,
    /// `BRIGHTNESS` in sysfs, or the same ioctl, which KOReader prefers for
    /// its lower latency.
    Sysfs,
}

/// `/sys/class/backlight/mxc_msp430.0/brightness`, the sysfs brightness on
/// every model with `Brightness::Sysfs`.
pub const BRIGHTNESS: &str = "/sys/class/backlight/mxc_msp430.0/brightness";

/// Where the warmth mixer (0..=10) is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mixer {
    Path(&'static str),
    /// The model's revisions use different controllers: the first of
    /// `MIXERS` that exists (KOReader's `automagic_sysfs`).
    Probe,
}

const AW99703: &str = "/sys/class/leds/aw99703-bl_FL1/color";
const LM3630A: &str = "/sys/class/backlight/lm3630a_led/color";
const TLC5947: &str = "/sys/class/backlight/tlc5947_bl/color";

/// `Mixer::Probe`'s candidates, in KOReader's order.
pub const MIXERS: [&str; 3] = [AW99703, LM3630A, TLC5947];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warmth {
    pub mixer: Mixer,
    /// The mixer takes `10 - warmth` (every model but the Sage).
    pub inverted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Light {
    pub brightness: Brightness,
    pub warmth: Option<Warmth>,
}

/// The range Verso's light controls use on every Kobo: KOReader's brightness
/// 0..=100 and the mixers' warmth 0..=10.
pub const RANGE: LightRange = LightRange { brightness: 100, warmth: 10 };

/// KOReader's one translation for every Kobo, valid at the canonical
/// upright rotation Verso sets at start: 0x17 portrait down, 0x18 up, 0x19
/// landscape right (a quarter turn clockwise), 0x1a landscape left.
/// Unchecked on a device: the emulator has no gyro.
pub const GYRO: RotationMap =
    [Orientation::PortraitFlipped, Orientation::Portrait, Orientation::Landscape, Orientation::LandscapeFlipped];

#[derive(Debug)]
pub struct Profile {
    /// Kobo ids; a Tolino twin's is one of these plus `TOLINO_OFFSET`.
    pub ids: &'static [u16],
    pub model: &'static str,
    /// The name of the Tolino twin, where there is one.
    pub tolino: Option<&'static str>,
    pub family: Family,
    pub tested: bool,
    pub light: Light,
    /// Page-turn keys (`KEY_F23`/`KEY_F24`, codes 193 and 194).
    pub page_buttons: bool,
    /// Gyro orientation reports (`EV_MSC MSC_RAW` on the NTX input device)
    /// and how to read them.
    pub gyro: Option<&'static RotationMap>,
    /// The touch panel's report protocol (`touch.rs`).
    pub touch: Protocol,
    /// A stylus reports on the touch panel too, and its contacts are dropped
    /// (`Decoder::drop_pen`).
    pub drop_pen: bool,
    /// `MXCFB_WAIT_FOR_UPDATE_COMPLETE` can time out for no reason: sleep
    /// instead of waiting (KOReader's `hasReliableMxcWaitFor = no`).
    pub unreliable_wait_for: bool,
}

const fn profile(ids: &'static [u16], model: &'static str, family: Family, light: Light, touch: Protocol) -> Profile {
    Profile {
        ids,
        model,
        tolino: None,
        family,
        tested: false,
        light,
        page_buttons: false,
        gyro: None,
        touch,
        drop_pen: false,
        unreliable_wait_for: false,
    }
}

/// A light with a warmth mixer that takes `10 - warmth`.
const fn mixed(mixer: Mixer) -> Light {
    Light { brightness: Brightness::Sysfs, warmth: Some(Warmth { mixer, inverted: true }) }
}

/// Page buttons and a gyro: the Forma and the Libras.
const fn with_keys_and_gyro(profile: Profile) -> Profile {
    Profile { page_buttons: true, gyro: Some(&GYRO), ..profile }
}

/// Brightness through ntx_io, no warmth.
const NTX_LIGHT: Light = Light { brightness: Brightness::NtxIo, warmth: None };

use Family::{Mk5_6, Mk7, Mk9_10, Mtk, Sunxi};
use Mixer::{Path, Probe};
use Protocol::{MtB, Phoenix, Snow};

pub const PROFILES: &[Profile] = &[
    // MediaTek, 2023 on.
    Profile {
        tolino: Some("Tolino Vision Color (2024)"),
        ..with_keys_and_gyro(profile(&[390], "Kobo Libra Colour (2024)", Mtk, mixed(Path(LM3630A)), MtB))
    },
    Profile {
        tolino: Some("Tolino Shine 5 (2024)"),
        ..profile(&[391, 395], "Kobo Clara BW (2024)", Mtk, mixed(Path(LM3630A)), Snow)
    },
    Profile {
        tolino: Some("Tolino Shine Color (2024)"),
        ..profile(&[393], "Kobo Clara Colour (2024)", Mtk, mixed(Path(LM3630A)), Snow)
    },
    Profile { gyro: Some(&GYRO), ..profile(&[389], "Kobo Elipsa 2E (2023)", Mtk, mixed(Path(AW99703)), MtB) },
    // i.MX6SLL Mark 9 and 10.
    Profile {
        unreliable_wait_for: true,
        ..with_keys_and_gyro(profile(&[388], "Kobo Libra 2 (2021)", Mk9_10, mixed(Probe), MtB))
    },
    Profile { unreliable_wait_for: true, ..profile(&[386], "Kobo Clara 2E (2022)", Mk9_10, mixed(Path(AW99703)), MtB) },
    // i.MX6SLL/ULL Mark 7, 2018 to 2020.
    Profile {
        tolino: Some("Tolino Shine 3 (2019)"),
        ..profile(&[376], "Kobo Clara HD (2018)", Mk7, mixed(Path(LM3630A)), Snow)
    },
    Profile {
        tolino: Some("Tolino Epos 2 (2019)"),
        ..with_keys_and_gyro(profile(&[377, 380], "Kobo Forma (2018)", Mk7, mixed(Path(TLC5947)), Snow))
    },
    Profile {
        tolino: Some("Tolino Vision 5 (2019)"),
        unreliable_wait_for: true,
        ..with_keys_and_gyro(profile(&[384], "Kobo Libra H2O (2019)", Mk7, mixed(Path(LM3630A)), Snow))
    },
    Profile { unreliable_wait_for: true, ..profile(&[382], "Kobo Nia (2020)", Mk7, NTX_LIGHT, Phoenix) },
    // Before 2018, multitouch only. The Aura ONE and the H2O Edition 2 mix
    // their light from separate white, red and green LEDs, which Verso doesn't
    // drive: ntx_io may do nothing there. The Touch 2.0 has no light.
    profile(&[379], "Kobo Aura Edition 2 v2 (2017)", Mk7, NTX_LIGHT, Phoenix),
    profile(&[378], "Kobo Aura H2O Edition 2 v2 (2018)", Mk7, NTX_LIGHT, Snow),
    profile(&[374], "Kobo Aura H2O Edition 2 (2017)", Mk5_6, NTX_LIGHT, Snow),
    Profile {
        tolino: Some("Tolino Vision"),
        ..profile(&[375], "Kobo Aura Edition 2 (2016)", Mk5_6, NTX_LIGHT, Phoenix)
    },
    profile(&[373, 381], "Kobo Aura ONE (2016)", Mk5_6, NTX_LIGHT, Phoenix),
    profile(&[372], "Kobo Touch 2.0 (2015)", Mk5_6, NTX_LIGHT, Phoenix),
    Profile { tolino: Some("Tolino Shine 2 HD"), ..profile(&[371], "Kobo Glo HD (2015)", Mk5_6, NTX_LIGHT, Phoenix) },
    profile(&[370], "Kobo Aura H2O (2014)", Mk5_6, NTX_LIGHT, Phoenix),
    profile(&[360], "Kobo Aura (2013)", Mk5_6, NTX_LIGHT, Phoenix),
    // Allwinner B300, 2021.
    Profile {
        tolino: Some("Tolino Epos 3 (2021)"),
        drop_pen: true,
        // Unlike every other mixer, the Sage's takes the warmth as it is.
        ..with_keys_and_gyro(profile(
            &[383],
            "Kobo Sage (2021)",
            Sunxi,
            Light { brightness: Brightness::Sysfs, warmth: Some(Warmth { mixer: Probe, inverted: false }) },
            MtB,
        ))
    },
    Profile { drop_pen: true, gyro: Some(&GYRO), ..profile(&[387], "Kobo Elipsa (2021)", Sunxi, NTX_LIGHT, MtB) },
];

/// sunxi (Allwinner B300) boards, the Sage (383) and the Elipsa (387).
/// FBInk drives their separate ION/disp2 display path.
const SUNXI: &[u16] = &[383, 387];

/// The models whose panel reports one finger without multitouch events, which
/// `touch.rs` doesn't read: Touch A/B/C (300, 310, 320), Glo (330), Mini (340)
/// and Aura HD (350). FBInk's `isKoboNonMT`.
const SINGLE_TOUCH: &[u16] = &[300, 310, 320, 330, 340, 350];

/// The Elipsa 2E, the first MediaTek Kobo, which drives its panel like the
/// i.MX ones in two ways (`column`, `eclipse_needs_32bpp`).
const ELIPSA_2E: u16 = 389;

/// The waveform rules for this id. `is_mtk` is FBInk's, which also knows
/// MediaTek models missing from the table, and `sunxi` its `is_sunxi`.
/// `Family` has no Elipsa 2E exception, so it is made here by id.
pub fn column(id: u16, is_mtk: bool, sunxi: bool) -> Column {
    if sunxi || SUNXI.contains(&board(id)) {
        Column::Sunxi
    } else if lookup(id).is_some_and(|p| p.family == Mk5_6) {
        Column::KoboV1
    } else {
        Column::Kobo { full_reagl: is_mtk && board(id) != ELIPSA_2E }
    }
}

/// Whether powering off is `poweroff -f`, which skips init: on the i.MX
/// models only, as KOReader does it.
pub fn forced_poweroff(column: Column, is_mtk: bool) -> bool {
    !is_mtk && column != Column::Sunxi
}

/// The Elipsa 2E's eclipse waveforms break below 32 bpp (FBInk's
/// `refresh_kobo_mtk`, KOReader's `framebuffer_mxcfb.lua`).
pub fn eclipse_needs_32bpp(id: u16) -> bool {
    board(id) == ELIPSA_2E
}

pub fn lookup(id: u16) -> Option<&'static Profile> {
    let board = board(id);
    PROFILES.iter().find(|p| p.ids.contains(&board))
}

/// Why Verso refuses to run on this device, for the Unsupported screen, or
/// `None` when it runs.
pub fn refusal(id: u16) -> Option<String> {
    SINGLE_TOUCH.contains(&board(id)).then(|| format!("it can't read this model's touchscreen (device id {id})."))
}

/// The model as the app sees it, named for the Tolino on Tolino ids. An id
/// missing from the table is untested, named after FBInk's guess when it has
/// one.
pub fn model(id: u16, fbink_name: &str) -> DeviceModel {
    match lookup(id) {
        Some(p) => {
            let name = if is_tolino(id) { p.tolino.unwrap_or(p.model) } else { p.model };
            DeviceModel {
                name: name.to_owned(),
                untested: !p.tested,
                key: name.to_owned(),
                light_range: RANGE,
                page_buttons: p.page_buttons,
                accelerometer: p.gyro.is_some(),
                ..DeviceModel::default()
            }
        }
        None => {
            let device = device_name(id);
            let known =
                !fbink_name.is_empty() && !fbink_name.starts_with("Unknown") && !fbink_name.starts_with("Unidentified");
            let name = if known { format!("this {device} ({fbink_name})") } else { format!("this {device} (id {id})") };
            DeviceModel { name, untested: true, key: format!("id {id}"), light_range: RANGE, ..DeviceModel::default() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolino_ids_name_a_tolino() {
        // Vision Color, Shine 5 (Shine B&W) and Shine Color, then their Kobo
        // twins: Libra Colour, Clara BW and Clara Colour.
        for id in [690, 691, 693] {
            assert_eq!(device_name(id), "Tolino", "{id}");
        }
        for id in [390, 391, 393, 377, 389] {
            assert_eq!(device_name(id), "Kobo", "{id}");
        }
    }

    #[test]
    fn ids_and_tolino_twins_find_their_model_and_no_id_is_listed_twice() {
        let name = |id| lookup(id).map(|p| p.model);
        assert_eq!(name(390), Some("Kobo Libra Colour (2024)"));
        assert_eq!(name(690), Some("Kobo Libra Colour (2024)"), "the Vision Color shares its board");
        assert_eq!(name(395), Some("Kobo Clara BW (2024)"));
        assert_eq!(name(380), Some("Kobo Forma (2018)"));
        assert_eq!(name(677), Some("Kobo Forma (2018)"), "Epos 2");
        assert_eq!((name(392), name(1390), name(0)), (None, None, None));
        let mut ids: Vec<u16> = PROFILES.iter().flat_map(|p| p.ids.iter().copied()).collect();
        ids.extend(SINGLE_TOUCH);
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "an id belongs to two models, or is both supported and refused");
    }

    #[test]
    fn only_single_touch_models_are_refused() {
        for id in SINGLE_TOUCH {
            assert!(refusal(*id).is_some_and(|r| r.contains("touchscreen")), "{id}");
        }
        for &id in PROFILES.iter().flat_map(|p| p.ids) {
            assert_eq!((refusal(id), refusal(id + TOLINO_OFFSET)), (None, None), "{id}");
        }
        assert_eq!(refusal(399), None, "an unknown id runs");
        assert_eq!(model(683, "").name, "Tolino Epos 3 (2021)");
    }

    #[test]
    fn boards_get_their_drivers_column() {
        // FBInk's flag is enough for a sunxi board the table doesn't know.
        assert_eq!([383, 683, 387].map(|id| column(id, false, false)), [Column::Sunxi; 3]);
        assert_eq!(column(399, false, true), Column::Sunxi);
        assert_eq!([360, 370, 371, 372, 373, 374, 375, 381].map(|id| column(id, false, false)), [Column::KoboV1; 8]);
        assert_eq!([378, 379, 376].map(|id| column(id, false, false)), [Column::Kobo { full_reagl: false }; 3]);
    }

    #[test]
    fn only_imx_models_power_off_with_force() {
        let forced: Vec<_> = PROFILES
            .iter()
            .filter(|p| forced_poweroff(column(p.ids[0], p.family == Mtk, p.family == Sunxi), p.family == Mtk))
            .map(|p| p.family)
            .collect();
        assert!(forced.iter().all(|f| matches!(f, Mk5_6 | Mk7 | Mk9_10)));
        assert_eq!(forced.len(), PROFILES.iter().filter(|p| matches!(p.family, Mk5_6 | Mk7 | Mk9_10)).count());
    }

    #[test]
    fn models_are_named_for_the_brand_and_untested() {
        let vision = model(690, "Tolino Vision Color");
        assert_eq!(
            (vision.name.as_str(), vision.key.as_str()),
            ("Tolino Vision Color (2024)", "Tolino Vision Color (2024)")
        );
        assert!(vision.untested && vision.page_buttons && vision.accelerometer);
        assert_eq!(vision.light_range, LightRange { brightness: 100, warmth: 10 });
        let clara = model(391, "Clara BW");
        assert_eq!(clara.name, "Kobo Clara BW (2024)");
        assert!(!clara.page_buttons && !clara.accelerometer && !clara.page_animation);
        assert_eq!(model(395, "Clara BW").name, "Kobo Clara BW (2024)", "the TPV revision");
        let unknown = model(399, "Clara 3");
        assert!(unknown.untested);
        assert_eq!((unknown.name.as_str(), unknown.key.as_str()), ("this Kobo (Clara 3)", "id 399"));
        assert_eq!(model(699, "Unknown!").name, "this Tolino (id 699)");
    }

    #[test]
    fn display_quirks_follow_koreader() {
        let models = |f: fn(&Profile) -> bool| PROFILES.iter().filter(|p| f(p)).map(|p| p.model).collect::<Vec<_>>();
        assert_eq!(
            models(|p| p.unreliable_wait_for),
            ["Kobo Libra 2 (2021)", "Kobo Clara 2E (2022)", "Kobo Libra H2O (2019)", "Kobo Nia (2020)"]
        );
        assert_eq!(
            models(|p| p.family == Mk7),
            [
                "Kobo Clara HD (2018)",
                "Kobo Forma (2018)",
                "Kobo Libra H2O (2019)",
                "Kobo Nia (2020)",
                "Kobo Aura Edition 2 v2 (2017)",
                "Kobo Aura H2O Edition 2 v2 (2018)"
            ]
        );
        // The Nia and the older ones, but not the H2O Edition 2 (snow).
        let phoenix = |id| lookup(id).unwrap().touch == Phoenix;
        assert!([382, 379, 375, 373, 381, 372, 371, 370, 360].into_iter().all(phoenix));
        assert!(![374, 378, 376, 383].into_iter().any(phoenix));
        // REAGL and its kin go FULL on MediaTek, except on the Elipsa 2E.
        let full =
            |id| column(id, lookup(id).is_some_and(|p| p.family == Mtk), false) == Column::Kobo { full_reagl: true };
        assert_eq!([390, 690, 391, 393, 389, 388, 377].map(full), [true, true, true, true, false, false, false]);
        assert!(eclipse_needs_32bpp(389) && !eclipse_needs_32bpp(390));
        // No warmth: the Nia, the Elipsa and everything from before 2018.
        let cold = |id| lookup(id).unwrap().light.warmth.is_none();
        assert!([382, 387, 379, 378, 374, 375, 373, 381, 372, 371, 370, 360].into_iter().all(cold));
        assert!(![376, 377, 383, 384, 386, 388, 389, 390, 391, 393].into_iter().any(cold));
        assert_eq!(models(|p| p.drop_pen), ["Kobo Sage (2021)", "Kobo Elipsa (2021)"]);
    }

    #[test]
    fn gyro_reports_turn_into_orientations_on_the_models_with_a_gyro() {
        use super::super::input_scan::rotation;
        use Orientation::*;
        // KOReader's gyroTranslation: 0x17 portrait down, 0x18 up, 0x19
        // landscape right (a quarter turn clockwise), 0x1a left; 0x1b and
        // 0x1c (face up, face down) keep the current orientation.
        let read = |id: u16| lookup(id).and_then(|p| p.gyro).map(|map| (0x16..=0x1c).map(|c| rotation(map, c)));
        let expected =
            [None, Some(PortraitFlipped), Some(Portrait), Some(Landscape), Some(LandscapeFlipped), None, None];
        // Libra Colour, Vision Color, Elipsa 2E, Libra 2, Forma, Epos 2, Libra
        // H2O, Sage, Elipsa.
        for id in [390, 690, 389, 388, 377, 677, 384, 383, 387] {
            assert!(read(id).is_some_and(|codes| codes.eq(expected)), "{id}");
        }
        // Clara BW, Clara Colour, Clara 2E, Clara HD, Nia: no gyro.
        for id in [391, 393, 386, 376, 382] {
            assert!(read(id).is_none(), "{id}");
        }
    }
}
