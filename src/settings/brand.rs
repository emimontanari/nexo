//! The brand colour of an organization (S6 and S11 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T6): colour only, no logo.
//!
//! The tokens of `style/tailwind.css` are declared with `@theme static`, so
//! every utility reads `var(--color-brand-…)` and the colour can be
//! replaced at run time. A company with a colour gets, on the root of both
//! shells, an inline `style` that redefines the four brand tokens the kit
//! uses ([`brand_style`]); the server renders it with the shell, so there
//! is no flash on load and nothing depends on WebAssembly. A company
//! without one renders exactly as before: no attribute at all.
//!
//! The four tokens are derived from the chosen colour the way the default
//! scale relates to its base, `blue-600` (`design/system.md`, "Colors —
//! brand"): mixing in OKLab — the space `color-mix(in oklab, …)` uses —
//! keeps the hue and moves the lightness in a straight line, and the
//! amounts below reproduce the lightness of the default scale from
//! `blue-600` (54.6 %):
//!
//! - `brand-600` (primary action, active underline, focus ring): the
//!   colour itself;
//! - `brand-700` (primary hover, text on `brand-50`): 89 % of the colour
//!   with black, 54.6 % × 0.89 = 48.6 % (`blue-700` is 48.8 %);
//! - `brand-50` (active pill, chip, tab): 6 % of the colour over white,
//!   100 % − 6 % × 45.4 % = 97.3 % (`blue-50` is 97 %);
//! - `brand-100` (pill hover, initials avatar): 15 % over white, 93.2 %
//!   (`blue-100` is 93.2 %).
//!
//! `--color-sidebar-collab-active` is `var(--color-brand-50)` resolved on
//! `:root`, so it is redefined too. `--color-on-brand` stays white: a
//! colour is only accepted when white text on it reaches 4.5:1
//! ([`contrast_with_white`]).

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The default brand colour, Nexo blue: `blue-600` of the tokens in sRGB.
/// A company that chooses it stores no colour.
pub const DEFAULT_BRAND: &str = "#155DFC";

/// The least contrast white text needs on the brand colour (WCAG AA).
pub const MIN_CONTRAST: f64 = 4.5;

/// One of the recommended colours of the design: its key, its name and
/// its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swatch {
    pub key: &'static str,
    pub name: &'static str,
    pub hex: &'static str,
}

/// The recommended colours, in the design's order: the 600 or 700 shade
/// of the palette the status tokens already use, each 5:1 or more with
/// white text. The first one is the default.
pub const SWATCHES: [Swatch; 6] = [
    Swatch {
        key: "azul",
        name: "Azul",
        hex: DEFAULT_BRAND,
    },
    Swatch {
        key: "celeste",
        name: "Celeste",
        hex: "#0069A8",
    },
    Swatch {
        key: "turquesa",
        name: "Turquesa",
        hex: "#00786F",
    },
    Swatch {
        key: "verde",
        name: "Verde",
        hex: "#007A55",
    },
    Swatch {
        key: "ambar",
        name: "Ámbar",
        hex: "#BB4D00",
    },
    Swatch {
        key: "pizarra",
        name: "Pizarra",
        hex: "#0F172B",
    },
];

/// The swatch of `hex`, if it is one of [`SWATCHES`].
pub fn swatch_of(hex: &str) -> Option<Swatch> {
    SWATCHES
        .into_iter()
        .find(|swatch| swatch.hex.eq_ignore_ascii_case(hex))
}

/// The channels of a `#RRGGBB` colour (either case, surrounding blanks
/// ignored); `None` for anything else.
pub fn parse_hex(raw: &str) -> Option<[u8; 3]> {
    let digits = raw.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// `rgb` as upper-case `#RRGGBB`.
pub fn to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// An sRGB channel (0–255) in linear light.
fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A linear channel back to sRGB (0–255), clamped to the gamut.
fn encoded(channel: f64) -> u8 {
    let c = channel.clamp(0.0, 1.0);
    let c = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The contrast of white text on `rgb` (WCAG 2: relative luminances, from
/// 1:1 to 21:1).
pub fn contrast_with_white(rgb: [u8; 3]) -> f64 {
    let [r, g, b] = rgb.map(linear);
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    1.05 / (luminance + 0.05)
}

/// `rgb` in OKLab (L, a, b).
fn oklab(rgb: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = rgb.map(linear);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}

/// An OKLab colour back to sRGB.
fn srgb(lab: [f64; 3]) -> [u8; 3] {
    let [lightness, a, b] = lab;
    let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    [
        encoded(4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s),
        encoded(-1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s),
        encoded(-0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s),
    ]
}

/// `share` of `rgb` mixed with `other` (an OKLab colour), in OKLab.
fn mix(rgb: [u8; 3], share: f64, other: [f64; 3]) -> [u8; 3] {
    let base = oklab(rgb);
    srgb([0, 1, 2].map(|i| base[i] * share + other[i] * (1.0 - share)))
}

/// The brand tokens derived from one colour (see the module).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shades {
    pub c50: String,
    pub c100: String,
    pub c600: String,
    pub c700: String,
}

/// The four brand tokens of the colour `hex`, or `None` when it is not a
/// `#RRGGBB` colour.
pub fn shades(hex: &str) -> Option<Shades> {
    const WHITE: [f64; 3] = [1.0, 0.0, 0.0];
    const BLACK: [f64; 3] = [0.0, 0.0, 0.0];
    let rgb = parse_hex(hex)?;
    Some(Shades {
        c50: to_hex(mix(rgb, 0.06, WHITE)),
        c100: to_hex(mix(rgb, 0.15, WHITE)),
        c600: to_hex(rgb),
        c700: to_hex(mix(rgb, 0.89, BLACK)),
    })
}

/// The inline `style` that gives an element and everything inside it the
/// brand `color`: `None` (no attribute, the default tokens) without a
/// colour or with one that is not `#RRGGBB`. (Leptos closes the rendered
/// attribute with a `;`.)
pub fn brand_style(color: Option<&str>) -> Option<String> {
    let shades = shades(color?)?;
    Some(format!(
        "--color-brand-50:{c50};--color-brand-100:{c100};--color-brand-600:{c600};\
         --color-brand-700:{c700};--color-sidebar-collab-active:{c50}",
        c50 = shades.c50,
        c100 = shades.c100,
        c600 = shades.c600,
        c700 = shades.c700,
    ))
}

/// What both shells show of the organization: its name and its colour.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgBrand {
    pub name: String,
    /// `None`: the default Nexo blue.
    pub brand_color: Option<String>,
}

/// The organization as the shell on screen shows it. The shell provides it
/// (from the answer its session call brings, `crate::shell::session`), and
/// the settings page updates it once a save succeeds, so the top bar and
/// the colour follow at once.
#[derive(Clone, Copy, Debug)]
pub struct ShellBrand {
    name: RwSignal<String>,
    color: RwSignal<Option<String>>,
}

impl ShellBrand {
    /// Provides `brand` to everything below.
    pub fn provide(brand: OrgBrand) -> Self {
        let shell = Self {
            name: RwSignal::new(brand.name),
            color: RwSignal::new(brand.brand_color),
        };
        provide_context(shell);
        shell
    }

    /// The brand of the shell on screen, if there is one.
    pub fn current() -> Option<Self> {
        use_context::<Self>()
    }

    /// The organization's name (blank when unknown).
    pub fn name(self) -> Signal<String> {
        self.name.into()
    }

    /// The inline `style` of the shell's root ([`brand_style`]).
    pub fn style(self) -> Option<String> {
        self.color.with(|color| brand_style(color.as_deref()))
    }

    /// Shows `name` and `color` from now on (after a save).
    pub fn show(self, name: String, color: Option<String>) {
        self.name.set(name);
        self.color.set(color);
    }
}
