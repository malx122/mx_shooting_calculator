//! The MX Shooting Calculator look: neutral graphite with blaze orange as
//! the one accent, dark (Dark), on paper for bright daylight (Sun), or dim
//! red on black for the stand at dusk (Night). The logo and icon are SVG
//! (assets/), rendered at whatever size is needed.

use eframe::egui::{self, Color32, CornerRadius, Stroke};
use serde::{Deserialize, Serialize};

use crate::i18n::tr;

pub const GRAPHITE_950: Color32 = Color32::from_rgb(0x0D, 0x0F, 0x10);
pub const GRAPHITE_900: Color32 = Color32::from_rgb(0x12, 0x15, 0x17);
pub const GRAPHITE_800: Color32 = Color32::from_rgb(0x18, 0x1C, 0x1E);
pub const GRAPHITE_700: Color32 = Color32::from_rgb(0x22, 0x27, 0x2A);
pub const GRAPHITE_600: Color32 = Color32::from_rgb(0x2E, 0x35, 0x39);
pub const GRAPHITE_500: Color32 = Color32::from_rgb(0x3D, 0x46, 0x4B);
/// Text on graphite.
pub const CHALK: Color32 = Color32::from_rgb(0xE9, 0xEC, 0xE9);
pub const CHALK_MUTED: Color32 = Color32::from_rgb(0x9A, 0xA3, 0xA6);
/// Paper, in the app's drawings.
pub const BONE: Color32 = Color32::from_rgb(0xF1, 0xEA, 0xDB);
pub const BONE_MUTED: Color32 = Color32::from_rgb(0xB8, 0xB2, 0xA2);
pub const BLAZE: Color32 = Color32::from_rgb(0xE8, 0x70, 0x2A);
pub const BLAZE_DEEP: Color32 = Color32::from_rgb(0xB4, 0x50, 0x18);
pub const MEADOW: Color32 = Color32::from_rgb(0x7F, 0xC0, 0x8C);
pub const AMBER: Color32 = Color32::from_rgb(0xE9, 0xB9, 0x49);
pub const ALARM: Color32 = Color32::from_rgb(0xF0, 0x62, 0x4D);

/// The app's colours by what they are for. Painting code takes them from
/// [`palette`]; the brand constants above are for things that keep their
/// colour in every theme, like the 3D scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Text fields and plots: the deepest well, or the brightest paper.
    pub sunken: Color32,
    /// Headers, the tab bar, quiet panels and dial faces.
    pub chrome: Color32,
    /// Pages, windows and sheets.
    pub background: Color32,
    /// Tiles, list rows and widgets at rest.
    pub raised: Color32,
    /// Hovered and selected tiles and rows.
    pub hover: Color32,
    /// Pressed tiles and widgets.
    pub active: Color32,
    /// Hairlines, separators and borders.
    pub stroke: Color32,
    /// The outline of tiles, rows and widgets at rest: none in the dark.
    pub edge: Stroke,
    /// Scale lines and ticks in the app's drawings.
    pub line: Color32,
    /// Slider rails, and the handles on them at rest.
    pub rail: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    /// Blaze: the current choice, the marks that matter, the leading button.
    pub accent: Color32,
    /// Text and marks on an accent fill.
    pub on_accent: Color32,
    /// Selected widgets and text.
    pub selection: Color32,
    pub on_selection: Color32,
    pub link: Color32,
    pub good: Color32,
    pub warning: Color32,
    pub alarm: Color32,
    /// Behind a warning.
    pub warning_tint: Color32,
    /// Behind something closed or out of bounds, with its text.
    pub alarm_tint: Color32,
    pub alarm_on_tint: Color32,
    /// Dimension lines and their labels on drawings.
    pub measure: Color32,
}

pub const DARK: Palette = Palette {
    dark: true,
    sunken: GRAPHITE_950,
    chrome: GRAPHITE_900,
    background: GRAPHITE_800,
    raised: GRAPHITE_700,
    hover: GRAPHITE_600,
    active: GRAPHITE_500,
    stroke: GRAPHITE_600,
    edge: Stroke::NONE,
    line: GRAPHITE_500,
    rail: GRAPHITE_700,
    text: CHALK,
    text_muted: CHALK_MUTED,
    accent: BLAZE,
    on_accent: GRAPHITE_900,
    selection: BLAZE_DEEP,
    on_selection: CHALK,
    link: Color32::from_rgb(0xF2, 0x9A, 0x5C),
    good: MEADOW,
    warning: AMBER,
    alarm: ALARM,
    warning_tint: Color32::from_rgb(0x42, 0x36, 0x18),
    alarm_tint: Color32::from_rgb(0x4A, 0x20, 0x20),
    alarm_on_tint: Color32::from_rgb(0xF0, 0x8A, 0x7A),
    measure: Color32::from_rgb(0x8C, 0xC0, 0xE0),
};

const SUN_STROKE: Color32 = Color32::from_rgb(0x7D, 0x81, 0x83);

pub const SUN: Palette = Palette {
    dark: false,
    sunken: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    chrome: Color32::from_rgb(0xEC, 0xEB, 0xE6),
    background: Color32::from_rgb(0xF6, 0xF6, 0xF3),
    raised: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    hover: Color32::from_rgb(0xEC, 0xEB, 0xE6),
    active: Color32::from_rgb(0xDE, 0xDD, 0xD6),
    stroke: SUN_STROKE,
    edge: Stroke {
        width: 1.0,
        color: SUN_STROKE,
    },
    line: SUN_STROKE,
    rail: SUN_STROKE,
    text: Color32::from_rgb(0x17, 0x1A, 0x1B),
    text_muted: Color32::from_rgb(0x55, 0x5C, 0x5F),
    accent: Color32::from_rgb(0xA8, 0x46, 0x0C),
    on_accent: Color32::from_rgb(0xFF, 0xFB, 0xF5),
    selection: Color32::from_rgb(0x9C, 0x41, 0x0B),
    on_selection: Color32::from_rgb(0xFF, 0xFB, 0xF5),
    link: Color32::from_rgb(0x8C, 0x3A, 0x0A),
    good: Color32::from_rgb(0x2A, 0x6F, 0x38),
    warning: Color32::from_rgb(0x87, 0x58, 0x00),
    alarm: Color32::from_rgb(0xB3, 0x26, 0x1E),
    warning_tint: Color32::from_rgb(0xF4, 0xE6, 0xC2),
    alarm_tint: Color32::from_rgb(0xF6, 0xDA, 0xD3),
    alarm_on_tint: Color32::from_rgb(0xB3, 0x26, 0x1E),
    measure: Color32::from_rgb(0x2F, 0x6B, 0x8F),
};

const NIGHT_STROKE: Color32 = Color32::from_rgb(0x4A, 0x00, 0x00);

/// Dim red on black, to keep the eyes used to the dark. Everything painted
/// is also put through [`night_red`], so drawings and photos turn red too.
pub const NIGHT: Palette = Palette {
    dark: true,
    sunken: Color32::from_rgb(0x00, 0x00, 0x00),
    chrome: Color32::from_rgb(0x0C, 0x00, 0x00),
    background: Color32::from_rgb(0x00, 0x00, 0x00),
    raised: Color32::from_rgb(0x1C, 0x00, 0x00),
    hover: Color32::from_rgb(0x30, 0x00, 0x00),
    active: Color32::from_rgb(0x44, 0x00, 0x00),
    stroke: NIGHT_STROKE,
    edge: Stroke {
        width: 1.0,
        color: NIGHT_STROKE,
    },
    line: Color32::from_rgb(0x6A, 0x00, 0x00),
    rail: Color32::from_rgb(0x44, 0x00, 0x00),
    text: Color32::from_rgb(0xD8, 0x00, 0x00),
    text_muted: Color32::from_rgb(0x96, 0x00, 0x00),
    accent: Color32::from_rgb(0xFF, 0x00, 0x00),
    on_accent: Color32::from_rgb(0x00, 0x00, 0x00),
    selection: Color32::from_rgb(0x60, 0x00, 0x00),
    on_selection: Color32::from_rgb(0xFF, 0x00, 0x00),
    link: Color32::from_rgb(0xFF, 0x00, 0x00),
    good: Color32::from_rgb(0xD8, 0x00, 0x00),
    warning: Color32::from_rgb(0xFF, 0x00, 0x00),
    alarm: Color32::from_rgb(0xFF, 0x00, 0x00),
    warning_tint: Color32::from_rgb(0x30, 0x00, 0x00),
    alarm_tint: Color32::from_rgb(0x44, 0x00, 0x00),
    alarm_on_tint: Color32::from_rgb(0xFF, 0x00, 0x00),
    measure: Color32::from_rgb(0xB4, 0x00, 0x00),
};

/// Where the context keeps that the Night look is on.
fn night_id() -> egui::Id {
    egui::Id::unique("mxsc-night")
}

/// The Night look is on: dim red on black.
pub fn is_night(context: &egui::Context) -> bool {
    context.data(|data| data.get_temp::<bool>(night_id()).unwrap_or(false))
}

/// The palette the app is shown in now.
pub fn palette(context: &egui::Context) -> &'static Palette {
    match context.theme() {
        egui::Theme::Dark if is_night(context) => &NIGHT,
        egui::Theme::Dark => &DARK,
        egui::Theme::Light => &SUN,
    }
}

/// The look chosen in Settings, kept on this device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    Dark,
    Sun,
    /// Dark or Sun, as the device is set: the look until one is chosen.
    #[default]
    System,
    /// Dim red on black.
    Night,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 4] = [
        ThemeChoice::Sun,
        ThemeChoice::Dark,
        ThemeChoice::Night,
        ThemeChoice::System,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ThemeChoice::Dark => tr("Dark"),
            ThemeChoice::Sun => tr("Sun"),
            ThemeChoice::Night => tr("Night"),
            ThemeChoice::System => tr("Follow the system"),
        }
    }

    /// A short name, for a row of buttons.
    pub fn short_name(self) -> &'static str {
        match self {
            ThemeChoice::System => tr("Auto"),
            named => named.name(),
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            ThemeChoice::Dark => tr("Graphite, easy on the eyes in dim light"),
            ThemeChoice::Sun => tr("Light and high-contrast, for bright sunlight"),
            ThemeChoice::Night => tr("Dim red on black, to keep your night vision"),
            ThemeChoice::System => tr("Dark or Sun, as the device is set"),
        }
    }

    /// The look after this one, for a button that steps through them.
    pub fn next(self) -> ThemeChoice {
        match self {
            ThemeChoice::Sun => ThemeChoice::Dark,
            ThemeChoice::Dark => ThemeChoice::Night,
            ThemeChoice::Night | ThemeChoice::System => ThemeChoice::Sun,
        }
    }
}

/// Shows the app in `choice` from the next frame on.
pub fn choose(context: &egui::Context, choice: ThemeChoice) {
    let night = choice == ThemeChoice::Night;
    if is_night(context) != night {
        context.data_mut(|data| data.insert_temp(night_id(), night));
        context.set_visuals_of(
            egui::Theme::Dark,
            visuals(if night { &NIGHT } else { &DARK }),
        );
    }
    context.set_theme(match choice {
        ThemeChoice::Dark | ThemeChoice::Night => egui::ThemePreference::Dark,
        ThemeChoice::Sun => egui::ThemePreference::Light,
        ThemeChoice::System => egui::ThemePreference::System,
    });
}

/// A colour as the Night look shows it: its brightness in red alone.
/// What is red already (the Night palette) stays as it is; anything else
/// is a drawing, a photo or a flag, and is dimmed as well, so a white
/// target or a bright scope picture doesn't light up the stand. Colours
/// are premultiplied, so the brightest channel is still within the alpha.
pub fn night_red(colour: Color32) -> Color32 {
    // Text with no colour of its own carries a placeholder that egui swaps
    // for the text colour when it paints: leave it to do that.
    if colour == Color32::PLACEHOLDER {
        return colour;
    }
    let [r, g, b, a] = colour.to_array();
    if g == 0 && b == 0 {
        return colour;
    }
    let brightest = f32::from(r.max(g).max(b));
    let dimmed = (brightest * NIGHT_DIMMING).round() as u8;
    Color32::from_rgba_premultiplied(dimmed, 0, 0, a)
}

/// How bright the Night look leaves what isn't drawn in its palette.
const NIGHT_DIMMING: f32 = 0.6;

/// Turns everything painted so far this frame red, for the Night look: the
/// drawings, photos and flags that don't take their colours from the
/// palette. Called at the end of the frame.
pub fn redden_frame(context: &egui::Context) {
    if !is_night(context) {
        return;
    }
    let mut layers: Vec<egui::LayerId> = context.memory(|memory| memory.layer_ids().collect());
    for always in [egui::LayerId::background(), egui::LayerId::debug()] {
        if !layers.contains(&always) {
            layers.push(always);
        }
    }
    context.graphics_mut(|graphics| {
        for layer in layers {
            let Some(list) = graphics.get_mut(layer) else {
                continue;
            };
            for index in 0..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(index), |clipped| {
                    egui::epaint::shape_transform::adjust_colors(&mut clipped.shape, |colour| {
                        *colour = night_red(*colour);
                    });
                });
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub const ICON_SVG: &[u8] = include_bytes!("../assets/mxsc-icon.svg");

/// The logo's icon as the look shows it: in graphite for Dark (turned red
/// in Night with everything else), on paper for Sun. The app's own icon,
/// on the dock and the home screen, keeps its forest green.
/// The colour of line `index` where several are drawn together, as the
/// loads on Compare: the accent first, then colours that stand apart from
/// it and from each other on the look's background. They come round again
/// after six.
pub fn series(palette: &Palette, index: usize) -> Color32 {
    const ON_DARK: [Color32; 5] = [
        Color32::from_rgb(0x8C, 0xC0, 0xE0),
        Color32::from_rgb(0x7F, 0xC0, 0x8C),
        Color32::from_rgb(0xD9, 0xA6, 0xE8),
        Color32::from_rgb(0xE9, 0xC4, 0x5A),
        Color32::from_rgb(0xF0, 0x8F, 0xA0),
    ];
    const ON_LIGHT: [Color32; 5] = [
        Color32::from_rgb(0x1F, 0x6F, 0xA8),
        Color32::from_rgb(0x2E, 0x7D, 0x46),
        Color32::from_rgb(0x7A, 0x3F, 0xA0),
        Color32::from_rgb(0x8A, 0x62, 0x00),
        Color32::from_rgb(0xB0, 0x34, 0x4F),
    ];
    match index % 6 {
        0 => palette.accent,
        other if palette.dark => ON_DARK[other - 1],
        other => ON_LIGHT[other - 1],
    }
}

pub fn icon(palette: &Palette) -> egui::ImageSource<'static> {
    if palette.dark {
        egui::include_image!("../assets/mxsc-icon-dark.svg")
    } else {
        egui::include_image!("../assets/mxsc-icon-sun.svg")
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The app icon rasterised from the SVG, for the window and dock.
pub fn window_icon() -> Option<egui::IconData> {
    let image = egui_extras::image::load_svg_bytes_with_size(
        ICON_SVG,
        egui::SizeHint::Size {
            width: 256,
            height: 256,
            maintain_aspect_ratio: true,
        },
        &resvg::usvg::Options::default(),
    )
    .ok()?;
    Some(egui::IconData {
        rgba: image
            .pixels
            .iter()
            .flat_map(|pixel| pixel.to_srgba_unmultiplied())
            .collect(),
        width: image.size[0] as u32,
        height: image.size[1] as u32,
    })
}

/// Paints this ui's slider rails, and their handles at rest, so they show
/// against the page.
pub fn rails(ui: &mut egui::Ui) {
    ui.visuals_mut().widgets.inactive.bg_fill = palette(ui.ctx()).rail;
}

/// A one-pixel line in a brand colour.
pub fn hairline(color: Color32) -> Stroke {
    Stroke::new(1.0_f32, color)
}

/// The wordmark drawn for the palette's header.
pub fn wordmark(palette: &Palette) -> egui::ImageSource<'static> {
    if palette.dark {
        egui::include_image!("../assets/mxsc-wordmark.svg")
    } else {
        egui::include_image!("../assets/mxsc-wordmark-sun.svg")
    }
}

/// Installs both themes' looks, showing Dark until a choice is made.
pub fn apply(context: &egui::Context) {
    egui_extras::install_image_loaders(context);
    context.set_visuals_of(egui::Theme::Dark, visuals(&DARK));
    context.set_visuals_of(egui::Theme::Light, visuals(&SUN));
    context.data_mut(|data| data.insert_temp(night_id(), false));
    choose(context, ThemeChoice::default());
    context.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
    });
}

fn visuals(palette: &Palette) -> egui::Visuals {
    let mut visuals = if palette.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = palette.background;
    visuals.window_fill = palette.background;
    visuals.extreme_bg_color = palette.sunken;
    visuals.faint_bg_color = palette.raised;
    visuals.code_bg_color = palette.chrome;
    visuals.hyperlink_color = palette.link;
    visuals.warn_fg_color = palette.warning;
    visuals.error_fg_color = palette.alarm;
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = hairline(palette.on_selection);
    visuals.window_stroke = hairline(palette.stroke);
    if !palette.dark {
        visuals.weak_text_color = Some(palette.text_muted);
        visuals.text_cursor.stroke.color = palette.text;
    }

    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);
    let radius = CornerRadius::same(6);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = palette.background;
    widgets.noninteractive.weak_bg_fill = palette.background;
    widgets.noninteractive.bg_stroke = hairline(palette.stroke);
    widgets.noninteractive.fg_stroke = hairline(palette.text);
    for (state, fill) in [
        (&mut widgets.inactive, palette.raised),
        (&mut widgets.hovered, palette.hover),
        (&mut widgets.active, palette.active),
        (&mut widgets.open, palette.hover),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.corner_radius = radius;
        state.fg_stroke = hairline(palette.text);
    }
    widgets.inactive.bg_stroke = palette.edge;
    widgets.hovered.bg_stroke = hairline(palette.accent);
    widgets.active.bg_stroke = hairline(palette.accent);
    widgets.open.bg_stroke = hairline(if palette.dark {
        palette.active
    } else {
        palette.stroke
    });
    visuals
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Color32};

    use super::*;

    /// The WCAG 2 contrast ratio of two opaque colours, from 1 to 21.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |colour: Color32| {
            let channel = |value: u8| {
                let value = f32::from(value) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(colour.r())
                + 0.7152 * channel(colour.g())
                + 0.0722 * channel(colour.b())
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn at_least(what: &str, fg: Color32, on: &str, bg: Color32, minimum: f32) {
        let ratio = contrast(fg, bg);
        assert!(
            ratio >= minimum,
            "{what} on {on}: {ratio:.2}:1, needs {minimum}:1"
        );
    }

    #[test]
    fn contrast_is_measured_as_wcag_does() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(BONE, BONE) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn text_and_accents_stand_out_in_both_themes() {
        for (name, palette) in [("Dark", &DARK), ("Sun", &SUN)] {
            let surfaces = [
                ("background", palette.background),
                ("chrome", palette.chrome),
                ("raised", palette.raised),
            ];
            for (surface, colour) in surfaces {
                let on = format!("{name} {surface}");
                at_least("text", palette.text, &on, colour, 7.0);
                at_least("muted text", palette.text_muted, &on, colour, 4.5);
                at_least("accent", palette.accent, &on, colour, 3.0);
            }
            // Blaze text: the tab bar, the tagline, "‹ Back".
            for (surface, colour) in &surfaces[..2] {
                let on = format!("{name} {surface}");
                at_least("accent text", palette.accent, &on, *colour, 4.5);
            }
            at_least("text", palette.text, name, palette.sunken, 7.0);
            at_least(
                "text on accent",
                palette.on_accent,
                name,
                palette.accent,
                4.5,
            );
        }
    }

    #[test]
    fn sun_holds_its_text_and_signals_to_text_contrast() {
        let palette = &SUN;
        for (surface, colour) in [
            ("background", palette.background),
            ("chrome", palette.chrome),
            ("raised", palette.raised),
            ("hover", palette.hover),
            ("sunken", palette.sunken),
        ] {
            for (what, fg) in [
                ("muted text", palette.text_muted),
                ("accent", palette.accent),
                ("link", palette.link),
                ("good", palette.good),
                ("warning", palette.warning),
                ("alarm", palette.alarm),
                ("measure", palette.measure),
            ] {
                at_least(what, fg, surface, colour, 4.5);
            }
        }
        at_least(
            "selected text",
            palette.on_selection,
            "selection",
            palette.selection,
            4.5,
        );
        at_least(
            "closed",
            palette.alarm_on_tint,
            "alarm tint",
            palette.alarm_tint,
            4.5,
        );
        at_least(
            "warning",
            palette.warning,
            "warning tint",
            palette.warning_tint,
            4.5,
        );
        for (surface, colour) in [
            ("background", palette.background),
            ("chrome", palette.chrome),
            ("raised", palette.raised),
            ("hover", palette.hover),
        ] {
            at_least("outlines", palette.edge.color, surface, colour, 3.0);
            at_least("hairlines", palette.stroke, surface, colour, 3.0);
            at_least("scale lines", palette.line, surface, colour, 3.0);
            at_least("slider rails", palette.rail, surface, colour, 3.0);
        }
    }

    #[test]
    fn the_choice_picks_the_palette() {
        let context = egui::Context::default();
        apply(&context);
        assert_eq!(palette(&context), &DARK);
        choose(&context, ThemeChoice::Sun);
        assert_eq!(palette(&context), &SUN);
        assert!(!context.global_style().visuals.dark_mode);
        assert_eq!(context.global_style().visuals.panel_fill, SUN.background);
        choose(&context, ThemeChoice::Night);
        assert_eq!(palette(&context), &NIGHT);
        assert_eq!(context.global_style().visuals.panel_fill, NIGHT.background);
        choose(&context, ThemeChoice::Dark);
        assert_eq!(palette(&context), &DARK);
        assert_eq!(context.global_style().visuals.panel_fill, GRAPHITE_800);
        let stored = ThemeChoice::ALL.map(|choice| serde_json::to_string(&choice).unwrap());
        assert_eq!(stored, ["\"sun\"", "\"dark\"", "\"night\"", "\"system\""]);
    }

    #[test]
    fn the_looks_step_round_from_one_button() {
        let mut look = ThemeChoice::System;
        let mut seen = Vec::new();
        for _ in 0..3 {
            look = look.next();
            seen.push(look);
        }
        assert_eq!(
            seen,
            [ThemeChoice::Sun, ThemeChoice::Dark, ThemeChoice::Night]
        );
        assert_eq!(look.next(), ThemeChoice::Sun);
    }

    #[test]
    fn night_is_red_alone_and_still_readable() {
        let palette = &NIGHT;
        for colour in [
            palette.sunken,
            palette.chrome,
            palette.background,
            palette.raised,
            palette.hover,
            palette.active,
            palette.stroke,
            palette.line,
            palette.rail,
            palette.text,
            palette.text_muted,
            palette.accent,
            palette.on_accent,
            palette.selection,
            palette.on_selection,
            palette.link,
            palette.good,
            palette.warning,
            palette.alarm,
            palette.warning_tint,
            palette.alarm_tint,
            palette.alarm_on_tint,
            palette.measure,
        ] {
            assert_eq!(
                (colour.g(), colour.b()),
                (0, 0),
                "{colour:?} isn't red alone"
            );
            assert_eq!(night_red(colour), colour);
        }
        // Dim on purpose, but text must still be read.
        for (surface, colour) in [
            ("background", palette.background),
            ("chrome", palette.chrome),
            ("raised", palette.raised),
        ] {
            at_least("text", palette.text, surface, colour, 3.0);
            at_least("accent", palette.accent, surface, colour, 4.0);
            at_least("muted text", palette.text_muted, surface, colour, 2.0);
        }
        at_least(
            "text on accent",
            palette.on_accent,
            "accent",
            palette.accent,
            4.5,
        );
    }

    #[test]
    fn night_turns_any_colour_red() {
        assert_eq!(night_red(Color32::WHITE), Color32::from_rgb(153, 0, 0));
        assert_eq!(night_red(MEADOW), Color32::from_rgb(115, 0, 0));
        assert_eq!(night_red(Color32::TRANSPARENT), Color32::TRANSPARENT);
        assert_eq!(night_red(Color32::BLACK), Color32::BLACK);
        assert_eq!(night_red(Color32::PLACEHOLDER), Color32::PLACEHOLDER);
        let half = Color32::from_rgba_unmultiplied(0, 0, 255, 128);
        let red = night_red(half);
        assert_eq!((red.g(), red.b(), red.a()), (0, 0, half.a()));
        assert!(red.r() < half.b() && red.r() <= red.a());
    }

    /// The symbols the app writes come out on the desktop: the built-in
    /// fonts lack most of them, so eframe's system font fallback must find
    /// them. It depends on the system's fonts, so it's checked by hand:
    /// `cargo test -p mxsc symbols -- --ignored`.
    #[test]
    #[ignore = "depends on the system's fonts"]
    fn the_desktop_draws_the_symbols_the_app_uses() {
        let context = egui::Context::default();
        context.add_font_provider(std::sync::Arc::new(
            egui_system_font_provider::SystemFontProvider::new(),
        ));
        let mut output = context.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        let font = egui::FontId::proportional(14.0);
        let missing: String = context.fonts_mut(|fonts| {
            "↑↓←→✖↺↻⚠✔✓📍⌘🧭▾½−‹›·"
                .chars()
                .filter(|c| !fonts.has_glyph(&font, *c))
                .collect()
        });
        assert!(missing.is_empty(), "no glyph for {missing}");
    }
}
