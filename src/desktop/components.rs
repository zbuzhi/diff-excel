//! Small, scale-independent controls shared across the two screens.
use super::*;
use egui::{pos2, vec2, Align2, FontId, Pos2, Rect, Response, Sense, Shape, StrokeKind, Ui};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Back,
    Next,
    Up,
    Down,
    Close,
    Check,
    Search,
    History,
    Settings,
    Keyboard,
    Swap,
    Export,
    Copy,
    Grid,
    Sheets,
    Play,
    Lock,
    Folder,
    Rows,
    Plus,
    Minus,
}

impl Icon {
    pub fn draw(self, painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
        let k = size / 24.;
        let at = |x: f32, y: f32| center + vec2(x - 12., y - 12.) * k;
        let stroke = Stroke::new((1.9 * k).max(1.15), color);
        let line = |points: &[(f32, f32)]| {
            let pts = points.iter().map(|&(x, y)| at(x, y)).collect::<Vec<_>>();
            painter.circle_filled(pts[0], stroke.width / 2., color);
            painter.circle_filled(*pts.last().unwrap(), stroke.width / 2., color);
            painter.add(Shape::line(pts, stroke));
        };
        let rect = |x, y, w, h, r: f32| {
            painter.rect_stroke(
                Rect::from_min_size(at(x, y), vec2(w, h) * k),
                r * k,
                stroke,
                StrokeKind::Middle,
            );
        };
        match self {
            Self::Back => line(&[(15.5, 5.), (8.5, 12.), (15.5, 19.)]),
            Self::Next => line(&[(8.5, 5.), (15.5, 12.), (8.5, 19.)]),
            Self::Up => line(&[(5., 15.5), (12., 8.5), (19., 15.5)]),
            Self::Down => line(&[(5., 8.5), (12., 15.5), (19., 8.5)]),
            Self::Close => {
                line(&[(6., 6.), (18., 18.)]);
                line(&[(6., 18.), (18., 6.)]);
            }
            Self::Plus => {
                line(&[(4., 12.), (20., 12.)]);
                line(&[(12., 4.), (12., 20.)]);
            }
            Self::Minus => line(&[(4., 12.), (20., 12.)]),
            Self::Check => line(&[(4., 12.), (9.5, 17.5), (20., 6.5)]),
            Self::Search => {
                painter.circle_stroke(at(10.5, 10.5), 6.9 * k, stroke);
                line(&[(16., 16.), (21., 21.)]);
            }
            Self::History => {
                painter.circle_stroke(center, 9.25 * k, stroke);
                line(&[(12., 6.5), (12., 12.), (16., 14.)]);
            }
            Self::Settings => {
                for (x, y) in [(8., 5.), (16., 12.), (10., 19.)] {
                    line(&[(2., y), (x - 2.6, y)]);
                    line(&[(x + 2.6, y), (22., y)]);
                    painter.circle_stroke(at(x, y), 2.4 * k, stroke);
                }
            }
            Self::Keyboard => {
                rect(1.5, 4.5, 21., 15., 3.);
                for x in [5.5, 9.8, 14.1, 18.4] {
                    for y in [8.5, 12.] {
                        painter.circle_filled(at(x, y), k, color);
                    }
                }
                line(&[(8., 15.6), (16., 15.6)]);
            }
            Self::Swap => {
                line(&[(3., 8.), (20., 8.), (15., 3.)]);
                line(&[(21., 16.), (4., 16.), (9., 21.)]);
            }
            Self::Export => {
                line(&[
                    (4., 11.),
                    (4., 19.),
                    (5., 20.5),
                    (19., 20.5),
                    (20., 19.),
                    (20., 11.),
                ]);
                line(&[(12., 14.), (12., 2.5)]);
                line(&[(7.5, 7.), (12., 2.5), (16.5, 7.)]);
            }
            Self::Copy => {
                rect(8., 8., 12.5, 13., 2.7);
                line(&[
                    (15., 4.8),
                    (14., 3.),
                    (5., 3.),
                    (3., 5.),
                    (3., 14.),
                    (4.7, 15.5),
                ]);
            }
            Self::Grid => {
                rect(2.5, 3.5, 19., 17., 3.);
                line(&[(3., 9.), (21., 9.)]);
                line(&[(3., 14.8), (21., 14.8)]);
                line(&[(9.5, 9.), (9.5, 20.)]);
            }
            Self::Sheets => {
                line(&[(2., 8.), (12., 3.), (22., 8.), (12., 13.), (2., 8.)]);
                line(&[(2.4, 12.4), (12., 17.2), (21.6, 12.4)]);
                line(&[(2.4, 16.8), (12., 21.6), (21.6, 16.8)]);
            }
            Self::Play => {
                painter.circle_stroke(center, 9.5 * k, stroke);
                painter.add(Shape::convex_polygon(
                    vec![at(10., 7.5), at(17., 12.), at(10., 16.5)],
                    color,
                    Stroke::NONE,
                ));
            }
            Self::Lock => {
                rect(5., 10., 14., 11., 2.7);
                line(&[
                    (8., 10.),
                    (8., 6.4),
                    (9., 4.),
                    (11., 3.),
                    (13., 3.),
                    (15., 4.),
                    (16., 6.4),
                    (16., 10.),
                ]);
                line(&[(12., 14.5), (12., 16.5)]);
            }
            Self::Folder => {
                line(&[
                    (2., 9.),
                    (2., 5.5),
                    (3.5, 4.),
                    (9., 4.),
                    (12., 7.),
                    (20., 7.),
                    (22., 8.5),
                    (22., 18.5),
                    (20.5, 20.),
                    (3.5, 20.),
                    (2., 18.5),
                    (2., 9.),
                ]);
                line(&[(2., 10.5), (22., 10.5)]);
            }
            Self::Rows => {
                rect(2., 4., 20., 16., 2.);
                painter.rect_filled(
                    Rect::from_min_size(at(2., 10.), vec2(20., 4.) * k),
                    0.,
                    color,
                );
            }
        }
    }
}

pub(super) fn button_info(ui: &Ui, r: &Response, label: &str) {
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
}

pub(super) fn focus_ring(ui: &Ui, r: &Response, radius: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect.expand(2.),
            radius + 2.,
            Stroke::new(2_f32, colors(ui).blue),
            StrokeKind::Outside,
        );
    }
}

pub(super) fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(32.), Sense::click());
    button_info(ui, &r, label);
    focus_ring(ui, &r, 8.);
    let p = colors(ui);
    if r.hovered() {
        ui.painter().rect_filled(rect, 8., p.inset);
    }
    icon.draw(
        ui.painter(),
        rect.center(),
        19.,
        if r.hovered() { p.blue } else { p.secondary },
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

pub(super) fn link(ui: &mut Ui, icon: Icon, label: &str, color: Color32) -> Response {
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), medium(13.), color);
    let (rect, r) = ui.allocate_exact_size(vec2(text.size().x + 42., 32.), Sense::click());
    button_info(ui, &r, label);
    if r.hovered() {
        ui.painter().rect_filled(rect, 8., colors(ui).inset);
    }
    focus_ring(ui, &r, 8.);
    icon.draw(ui.painter(), rect.left_center() + vec2(17., 0.), 17., color);
    ui.painter().galley(
        rect.left_center() + vec2(32., -text.size().y / 2.),
        text,
        color,
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn primary(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    shortcut: &str,
    size: Vec2,
) -> Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    button_info(ui, &r, label);
    let wide = size.y >= 40.;
    let radius = if wide { 12. } else { 9. };
    let mut fill = PRIMARY;
    if r.is_pointer_button_down_on() {
        fill = Color32::from_rgb(1, 79, 176);
    } else if r.hovered() {
        fill = Color32::from_rgb(0, 119, 240);
    }
    let painter = ui.painter();
    if wide && ui.is_enabled() {
        painter.add(
            shadow(4, 10, Color32::from_rgba_unmultiplied(0, 97, 203, 36)).as_shape(rect, radius),
        );
    }
    painter.rect_filled(rect, radius, fill);
    focus_ring(ui, &r, radius);
    let color = Color32::WHITE;
    let text = painter.layout_no_wrap(
        label.to_owned(),
        medium(if wide { 16. } else { 14. }),
        color,
    );
    let hint = painter.layout_no_wrap(
        shortcut.to_owned(),
        FontId::proportional(13.),
        Color32::from_white_alpha(215),
    );
    let mut x = rect.center().x
        - (text.size().x
            + if icon.is_some() { 24. } else { 0. }
            + if shortcut.is_empty() {
                0.
            } else {
                hint.size().x + 17.
            })
            / 2.;
    if let Some(icon) = icon {
        icon.draw(painter, pos2(x + 8., rect.center().y), 18., color);
        x += 24.;
    }
    painter.galley(
        pos2(x, rect.center().y - text.size().y / 2.),
        text.clone(),
        color,
    );
    if !shortcut.is_empty() {
        painter.galley(
            pos2(
                x + text.size().x + 17.,
                rect.center().y - hint.size().y / 2.,
            ),
            hint,
            color,
        );
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn shadow(y: i8, blur: u8, color: Color32) -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, y],
        blur,
        spread: 0,
        color,
    }
}

pub(super) fn segments(ui: &mut Ui, labels: &[&str], current: usize, width: f32) -> usize {
    let p = colors(ui);
    let (outer, _) = ui.allocate_exact_size(vec2(width, 34.), Sense::hover());
    ui.painter().rect_filled(outer, 10., p.inset);
    let track = outer.shrink(3.);
    let step = track.width() / labels.len() as f32;
    let selected = |i: f32| {
        Rect::from_min_size(
            track.left_top() + vec2(step * i, 0.),
            vec2(step, track.height()),
        )
    };
    let id = ui.id().with(("segment", labels));
    let pos = ui
        .ctx()
        .animate_value_with_time(id.with("position"), current as f32, 0.13);
    let thumb = selected(pos);
    ui.painter()
        .add(shadow(1, 4, Color32::from_black_alpha(29)).as_shape(thumb, 7.));
    ui.painter()
        .rect_filled(thumb, 7., if p.dark { p.border } else { p.paper });
    let mut value = current;
    for (i, &label) in labels.iter().enumerate() {
        let rect = selected(i as f32);
        let r = ui
            .interact(rect, id.with(i), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        r.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                ui.is_enabled(),
                current == i,
                label,
            )
        });
        let color = if current == i {
            p.text
        } else if r.hovered() {
            p.blue
        } else {
            p.secondary
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            if current == i {
                medium(13.)
            } else {
                FontId::proportional(13.)
            },
            color,
        );
        focus_ring(ui, &r, 7.);
        if r.clicked() {
            value = i;
        }
    }
    value
}

pub(super) fn rule(ui: &Ui, rect: Rect) {
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1_f32, colors(ui).line),
    );
}

pub(super) fn group(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let p = colors(ui);
    egui::Frame::new()
        .fill(p.paper)
        .stroke(Stroke::new(1_f32, p.line))
        .corner_radius(16.)
        .inner_margin(egui::Margin::symmetric(20, 0))
        .shadow(shadow(2, 5, Color32::from_black_alpha(6)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

pub(super) fn line_text(
    painter: &egui::Painter,
    rect: Rect,
    value: &str,
    font: FontId,
    color: Color32,
    align: egui::Align,
) {
    let line = if value.len() > 1024 {
        format!("{}…", value.chars().take(512).collect::<String>())
    } else {
        value.to_string()
    };
    let mut job = egui::text::LayoutJob::simple(line, font, color, rect.width());
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    let point = Align2([align, egui::Align::Center])
        .align_size_within_rect(galley.size(), rect)
        .min;
    painter.with_clip_rect(rect).galley(point, galley, color);
}

pub(super) fn table_text(ui: &mut Ui, width: f32, height: f32, text: &str, color: Color32) {
    let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), text));
    line_text(
        ui.painter(),
        rect,
        text,
        FontId::proportional(13.),
        color,
        egui::Align::Min,
    );
    r.on_hover_text(text);
}

/// File versions and dates are often in the last few characters of a name.
pub(super) fn elide_middle(ui: &Ui, name: &str, font: &FontId, width: f32) -> String {
    let natural = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font.clone(), colors(ui).text);
    if natural.size().x <= width {
        return name.to_string();
    }
    ui.fonts(|fonts| {
        let available = (width - fonts.glyph_width(font, '…') - 3.).max(0.);
        let mut spent = 0.;
        let mut left = 0;
        for (at, c) in name.char_indices() {
            let glyph = fonts.glyph_width(font, c);
            if spent + glyph > available * 0.45 {
                break;
            }
            left = at + c.len_utf8();
            spent += glyph;
        }
        let mut right = name.len();
        for (at, c) in name.char_indices().rev() {
            spent += fonts.glyph_width(font, c);
            if spent > available || at < left {
                break;
            }
            right = at;
        }
        format!("{}…{}", &name[..left], &name[right..])
    })
}

pub(super) fn pair_title(
    ui: &Ui,
    old: &std::path::Path,
    new: &std::path::Path,
    font: &FontId,
    width: f32,
) -> String {
    let name = |path: &std::path::Path, other: &std::path::Path| {
        let name = file_name(path);
        match distinguishing_folder(path, other) {
            Some(folder) => format!("{folder} / {name}"),
            None => name,
        }
    };
    let left = name(old, new);
    let right = name(new, old);
    let measure = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.into(), font.clone(), colors(ui).text)
            .size()
            .x
    };
    let arrow = "   →   ";
    let space = (width - measure(arrow) - 4.).max(0.);
    let a = (space - measure(&right))
        .max(space * 0.5)
        .min(measure(&left));
    format!(
        "{}{}{}",
        elide_middle(ui, &left, font, a),
        arrow,
        elide_middle(ui, &right, font, space - a)
    )
}

/// Keyboard and accessibility activation have no outside pointer click.
/// Dismiss the combo after a selection for all input methods.
pub(super) fn sheet_choice(
    ui: &mut Ui,
    current: &mut Option<String>,
    value: Option<String>,
    label: impl Into<egui::WidgetText>,
) -> Response {
    let r = ui.selectable_value(current, value, label);
    if r.clicked() {
        ui.memory_mut(|m| m.close_popup());
        ui.ctx().request_repaint();
    }
    r
}
