//! One set of semantic colours for both the native controls and custom drawing.
use super::*;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub canvas: Color32,
    pub paper: Color32,
    pub inset: Color32,
    pub line: Color32,
    pub border: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub muted: Color32,
    pub blue: Color32,
    pub green: Color32,
    pub red: Color32,
    pub selected: Color32,
    pub hover: Color32,
    pub dark: bool,
}

pub(super) const PRIMARY: Color32 = Color32::from_rgb(0, 104, 222);

impl Palette {
    pub fn new(dark: bool) -> Self {
        let color = |light: u32, night: u32| {
            let v = if dark { night } else { light };
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        };
        Self {
            canvas: color(0xf5f6f9, 0x16171a),
            paper: color(0xffffff, 0x222327),
            inset: color(0xf0f1f5, 0x303136),
            line: color(0xe6e8ee, 0x37383e),
            border: color(0xd8dbe2, 0x474950),
            text: color(0x191c22, 0xf1f2f5),
            secondary: color(0x535965, 0xc0c4ce),
            muted: color(0x656c79, 0xa1a6b3),
            blue: color(0x0665d5, 0x71b4ff),
            green: color(0x087c55, 0x5dd6a7),
            red: color(0xc53648, 0xff8089),
            selected: color(0xeaf3ff, 0x19395c),
            hover: color(0xf3f6fb, 0x2c3039),
            dark,
        }
    }

    pub fn wash(self, color: Color32) -> Color32 {
        self.paper
            .lerp_to_gamma(color, if self.dark { 0.16 } else { 0.095 })
    }

    pub fn kind(self, kind: &Kind) -> Color32 {
        match kind {
            Kind::Added | Kind::SheetAdded => self.green,
            Kind::Removed | Kind::SheetRemoved => self.red,
            Kind::Modified => self.blue,
        }
    }
}

pub(super) fn colors(ui: &egui::Ui) -> Palette {
    Palette::new(ui.visuals().dark_mode)
}
pub(super) fn medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("medium".into()))
}
pub(super) fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(medium(size))
}

pub(super) fn apply_appearance(ctx: &egui::Context, appearance: Appearance) {
    ctx.set_theme(match appearance {
        Appearance::System => egui::ThemePreference::System,
        Appearance::Light => egui::ThemePreference::Light,
        Appearance::Dark => egui::ThemePreference::Dark,
    });
}

pub(super) fn setup(ctx: &egui::Context) {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let p = Palette::new(theme == egui::Theme::Dark);
        ctx.style_mut_of(theme, |s| {
            let v = &mut s.visuals;
            v.panel_fill = p.canvas;
            v.window_fill = p.paper;
            v.window_corner_radius = 14.into();
            v.window_stroke = Stroke::new(1_f32, p.line);
            v.override_text_color = Some(p.text);
            v.selection.bg_fill = p.selected;
            v.selection.stroke = Stroke::new(1_f32, p.blue);
            v.extreme_bg_color = p.inset;
            v.faint_bg_color = p.hover;
            v.hyperlink_color = p.blue;
            v.warn_fg_color = p.red;
            v.error_fg_color = p.red;
            v.widgets.noninteractive.bg_fill = p.paper;
            v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, p.line);
            v.widgets.noninteractive.fg_stroke = Stroke::new(1_f32, p.secondary);
            for (state, fill, stroke) in [
                (&mut v.widgets.inactive, p.inset, Color32::TRANSPARENT),
                (&mut v.widgets.hovered, p.border, Color32::TRANSPARENT),
                (&mut v.widgets.active, p.selected, p.blue),
                (&mut v.widgets.open, p.selected, Color32::TRANSPARENT),
            ] {
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.bg_stroke = Stroke::new(1_f32, stroke);
                state.fg_stroke = Stroke::new(1.5_f32, p.secondary);
                state.corner_radius = 8.into();
                state.expansion = 0.;
            }
            s.spacing.item_spacing = Vec2::new(8., 8.);
            s.spacing.button_padding = Vec2::new(12., 6.);
            s.spacing.interact_size.y = 30.;
            s.spacing.combo_height = 260.;
            s.spacing.scroll = egui::style::ScrollStyle {
                bar_width: 6.,
                bar_inner_margin: 4.,
                bar_outer_margin: 2.,
                handle_min_length: 36.,
                foreground_color: false,
                ..egui::style::ScrollStyle::floating()
            };
            s.text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(14.));
            s.text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(13.));
            s.text_styles.insert(egui::TextStyle::Heading, medium(22.));
            s.animation_time = 0.14;
        });
    }
    ctx.set_fonts(native_fonts());
}

fn native_fonts() -> egui::FontDefinitions {
    // A TTC can contain both faces in one large file. Borrow its bytes for the
    // lifetime of the app so changing text weight doesn't duplicate that file.
    static REGULAR: OnceLock<Vec<u8>> = OnceLock::new();
    static MEDIUM: OnceLock<Vec<u8>> = OnceLock::new();
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut fonts = egui::FontDefinitions::default();
    let bold = FontFamily::Name("medium".into());
    let normal = FontFamily::Proportional;
    let fallback = fonts.families[&normal].clone();
    fonts.families.insert(bold.clone(), fallback);
    for family in [
        "PingFang SC",
        "Microsoft YaHei",
        "Noto Sans CJK SC",
        "WenQuanYi Zen Hei",
        "Arial Unicode MS",
        "Segoe UI",
    ] {
        let face = |weight| {
            db.query(&fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                weight,
                ..Default::default()
            })
        };
        let Some(id) = face(fontdb::Weight::NORMAL) else {
            continue;
        };
        let Some(regular) = db.with_face_data(id, |bytes, index| {
            let mut font = egui::FontData::from_static(REGULAR.get_or_init(|| bytes.to_vec()));
            font.index = index;
            font
        }) else {
            continue;
        };
        let semibold = face(fontdb::Weight::SEMIBOLD)
            .and_then(|id| {
                db.with_face_data(id, |bytes, index| {
                    let bytes = match REGULAR.get() {
                        Some(loaded) if loaded.as_slice() == bytes => loaded,
                        _ => MEDIUM.get_or_init(|| bytes.to_vec()),
                    };
                    let mut font = egui::FontData::from_static(bytes);
                    font.index = index;
                    font
                })
            })
            .unwrap_or_else(|| regular.clone());
        fonts.font_data.insert("native".into(), regular.into());
        fonts
            .font_data
            .insert("native-medium".into(), semibold.into());
        fonts
            .families
            .get_mut(&normal)
            .unwrap()
            .insert(0, "native".into());
        fonts
            .families
            .get_mut(&bold)
            .unwrap()
            .insert(0, "native-medium".into());
        fonts
            .families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .push("native".into());
        break;
    }
    fonts
}
