//! How Beside looks: Windows' own fonts and icons, in ink on paper or paper on ink.

use crate::motion;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontTweak, Id, Layout, RichText, Stroke, TextStyle, Ui,
};
use std::cell::Cell;
use std::sync::Arc;

/// Ink on paper, or the other way round in the dark. Only problems get a colour of their own.
#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub hovered: Color32,
    /// Text and the fluid shapes.
    pub ink: Color32,
    /// What is written on ink.
    pub on_ink: Color32,
    pub muted: Color32,
    pub problem: Color32,
}

const DARK: Palette = Palette {
    background: Color32::from_rgb(0, 0, 0),
    panel: Color32::from_rgb(10, 10, 10),
    raised: Color32::from_rgb(23, 23, 22),
    hovered: Color32::from_rgb(40, 40, 38),
    ink: Color32::from_rgb(228, 226, 221),
    on_ink: Color32::from_rgb(10, 10, 10),
    muted: Color32::from_rgb(148, 146, 141),
    problem: Color32::from_rgb(255, 138, 122),
};

const LIGHT: Palette = Palette {
    background: Color32::from_rgb(239, 237, 230),
    panel: Color32::from_rgb(246, 245, 240),
    raised: Color32::from_rgb(228, 225, 216),
    hovered: Color32::from_rgb(212, 208, 197),
    ink: Color32::from_rgb(10, 10, 10),
    on_ink: Color32::from_rgb(246, 245, 240),
    muted: Color32::from_rgb(94, 91, 84),
    problem: Color32::from_rgb(168, 42, 26),
};

impl Palette {
    /// Something between the two, for the moment when light turns into dark.
    fn blend(&self, other: &Self, part: f32) -> Self {
        let mix = |from: Color32, to: Color32| from.lerp_to_gamma(to, part);
        Self {
            background: mix(self.background, other.background),
            panel: mix(self.panel, other.panel),
            raised: mix(self.raised, other.raised),
            hovered: mix(self.hovered, other.hovered),
            ink: mix(self.ink, other.ink),
            on_ink: mix(self.on_ink, other.on_ink),
            muted: mix(self.muted, other.muted),
            problem: mix(self.problem, other.problem),
        }
    }
}

thread_local! {
    static SHOWN: Cell<Palette> = const { Cell::new(DARK) };
}

/// Only for the thread that draws.
pub fn colors() -> Palette {
    SHOWN.get()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Appearance {
    LikeWindows,
    Light,
    Dark,
}

pub fn choose(context: &egui::Context, appearance: Appearance) {
    context.set_theme(match appearance {
        Appearance::LikeWindows => egui::ThemePreference::System,
        Appearance::Light => egui::ThemePreference::Light,
        Appearance::Dark => egui::ThemePreference::Dark,
    });
}

/// Call before drawing, because Windows can change between light and dark at any time.
pub fn update(context: &egui::Context) {
    let theme = context.theme();
    let light = motion::fade(context, Id::new("light"), theme == egui::Theme::Light);
    let palette = DARK.blend(&LIGHT, light);
    if palette != SHOWN.replace(palette) {
        context.style_mut_of(theme, |style| restyle(style, &palette));
    }
}

const ROUNDING: CornerRadius = CornerRadius::same(16);
const BOLD: &str = "bold";

/// Characters of Windows' icon font.
pub mod glyph {
    pub const APPS: &str = "\u{E71D}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const LOCK: &str = "\u{E72E}";
    pub const SEARCH: &str = "\u{E721}";
    pub const BACK: &str = "\u{E72B}";
    pub const HOME: &str = "\u{E80F}";
    pub const CLOSE: &str = "\u{E711}";
    pub const SMALLER: &str = "\u{E738}";
    pub const LARGER: &str = "\u{E710}";
    pub const LAPTOP: &str = "\u{E7F8}";
    pub const CONNECT: &str = "\u{E71B}";
    pub const PHONE: &str = "\u{E8EA}";
    pub const SEND: &str = "\u{E724}";
    pub const UPLOAD: &str = "\u{E898}";
    pub const DOWNLOAD: &str = "\u{E896}";
    pub const SOUND: &str = "\u{E767}";
    pub const NO_SOUND: &str = "\u{E74F}";
    pub const PAUSE: &str = "\u{E769}";
    pub const PLAY: &str = "\u{E768}";
    pub const CALL: &str = "\u{E717}";
    pub const BELL: &str = "\u{EA8F}";
}

pub fn apply(context: &egui::Context) {
    context.set_fonts(fonts());
    context.style_mut_of(egui::Theme::Dark, |style| restyle(style, &DARK));
    context.style_mut_of(egui::Theme::Light, |style| restyle(style, &LIGHT));
}

fn restyle(style: &mut egui::Style, palette: &Palette) {
    style.animation_time = 0.18;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(14.0, 6.0);
    for (text_style, size) in [(TextStyle::Body, 14.0), (TextStyle::Button, 14.0), (TextStyle::Small, 12.0)] {
        style.text_styles.insert(text_style, egui::FontId::proportional(size));
    }
    let visuals = &mut style.visuals;
    visuals.panel_fill = palette.panel;
    visuals.window_fill = palette.panel;
    visuals.window_stroke = Stroke::new(1.0_f32, palette.hovered);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(12);
    visuals.extreme_bg_color = palette.raised;
    visuals.selection.bg_fill = palette.muted.gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.ink);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.fg_stroke.color = palette.ink;
    widgets.noninteractive.bg_stroke.color = palette.raised;
    let (still, touched) = (palette.raised, palette.hovered);
    for (state, fill) in [(&mut widgets.inactive, still), (&mut widgets.hovered, touched), (&mut widgets.active, touched), (&mut widgets.open, touched)] {
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke.color = palette.ink;
        state.corner_radius = ROUNDING;
        state.expansion = 0.0;
    }
}

pub fn title(text: &str) -> RichText {
    RichText::new(text).size(20.0).family(FontFamily::Name(BOLD.into()))
}

pub fn strong(text: &str) -> RichText {
    RichText::new(text).family(FontFamily::Name(BOLD.into()))
}

/// How far down a page its message starts, as a part of its height.
const MESSAGE_TOP: f32 = 0.32;

/// The middle of a button under a message on this page.
pub fn below_message(page: egui::Rect) -> egui::Pos2 {
    egui::pos2(page.center().x, page.top() + page.height() * MESSAGE_TOP + 150.0)
}

/// Fills an empty page.
pub fn message(ui: &mut Ui, glyph: &str, heading: &str, detail: &str) {
    motion::appear(ui, Id::new(("message", heading)), egui::vec2(0.0, 12.0), |ui| {
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.add_space(ui.available_height() * MESSAGE_TOP);
            ui.label(RichText::new(glyph).size(40.0).color(colors().muted));
            ui.add_space(12.0);
            ui.label(title(heading));
            ui.label(RichText::new(detail).color(colors().muted));
        });
    });
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let text = load(&mut fonts, "text", &["SegUIVar.ttf", "segoeui.ttf"], FontTweak::default());
    let bold = load(&mut fonts, "semibold", &["seguisb.ttf", "segoeuib.ttf"], FontTweak::default());
    let icons = load(&mut fonts, "icons", &["SegoeIcons.ttf", "segmdl2.ttf"], FontTweak { y_offset_factor: 0.12, ..Default::default() });
    let fallbacks = fonts.families[&FontFamily::Proportional].clone();
    let family = |first: Option<String>| first.into_iter().chain(icons.clone()).chain(fallbacks.clone()).collect::<Vec<_>>();
    let (text, bold) = (family(text), family(bold));
    fonts.families.insert(FontFamily::Proportional, text);
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    fonts
}

/// Loads the first font that this version of Windows has.
fn load(fonts: &mut FontDefinitions, name: &str, files: &[&str], tweak: FontTweak) -> Option<String> {
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let font = files.iter().find_map(|file| std::fs::read(format!("{windows}\\Fonts\\{file}")).ok())?;
    fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(font).tweak(tweak)));
    Some(name.into())
}
