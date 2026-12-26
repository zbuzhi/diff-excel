//! Presentation of sheet names, positions, values and visible table columns.
//! This layer has no ownership of the workbooks, the query or the selection.
use super::*;
use diff_excel::compare::Difference;

/// Show the sheet only when it disambiguates rows. A single-key sheet gets
/// the actual column heading (e.g. 订单编号) instead of repeating "A=".
#[derive(Clone, Copy)]
pub(super) struct SheetScope<'a> {
    multi: bool,
    keyed: bool,
    single_key: bool,
    pub(super) key_name: &'a str,
}
impl<'a> SheetScope<'a> {
    pub(super) fn new(analysis: &'a Analysis, filter: Option<&str>) -> Self {
        let multi = analysis.pairs.len() > 1 && filter.is_none();
        let sheet = if multi {
            None
        } else if let Some(name) = filter {
            analysis
                .pairs
                .iter()
                .position(|pair| pair.label() == name)
                .map(|i| &analysis.sheets[i])
        } else {
            analysis.sheets.first()
        };
        Self {
            multi,
            keyed: sheet.map_or(analysis.key.is_some(), |s| s.rows.is_some()),
            single_key: analysis
                .key
                .as_ref()
                .and_then(RowKey::single_column)
                .is_some(),
            key_name: sheet.and_then(|s| s.key_name.as_deref()).unwrap_or("主键"),
        }
    }
    pub(super) fn key(self, label: &str) -> &str {
        if self.single_key {
            label.split_once('=').map_or(label, |(_, s)| s)
        } else {
            label
        }
    }
}

pub(super) struct Columns {
    kind: f32,
    identity: f32,
    field: f32,
    old: f32,
    new: f32,
    right: f32,
}
impl Columns {
    pub(super) fn header(ui: &mut Ui, scope: SheetScope<'_>, split: &mut f32) -> Self {
        let p = colors(ui);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 37.), Sense::hover());
        ui.painter().rect_filled(rect, 0., p.canvas);
        rule(ui, rect);
        let margin = if w < 620. { 12. } else { 22. };
        let kind = rect.left() + margin;
        let identity = kind + if w < 600. { 61. } else { 76. };
        let field = identity
            + if scope.multi || scope.keyed {
                (w * 0.184).clamp(88., 245.)
            } else {
                0.
            };
        let old = field
            + if scope.keyed {
                (w * 0.19).clamp(96., 227.)
            } else {
                (w * 0.13).clamp(72., 180.)
            };
        let right = rect.right() - 9.;
        let space = (right - old).max(50.);
        let x = old + space * *split - 8.;
        let grip = Rect::from_center_size(pos2(x, rect.center().y), vec2(16., rect.height()));
        let r = ui
            .interact(grip, ui.id().with("value_split"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text("拖动调整列宽，双击平分");
        if r.dragged() {
            *split = (*split + r.drag_delta().x / space).clamp(0.23, 0.77);
        }
        if r.double_clicked() {
            *split = 0.5;
        }
        let new = old + space * *split;
        let stroke = if r.hovered() || r.dragged() {
            Stroke::new(2_f32, p.blue)
        } else {
            Stroke::new(1_f32, p.border)
        };
        ui.painter()
            .vline(new - 8., grip.shrink(10.).y_range(), stroke);
        let id_label = match (scope.multi, scope.keyed) {
            (true, true) => "工作表 / 主键",
            (true, false) => "工作表",
            _ => scope.key_name,
        };
        let location = if scope.keyed {
            "字段 / 位置"
        } else {
            "位置"
        };
        for (from, to, text) in [
            (kind, identity, "类型"),
            (identity, field, id_label),
            (field, old, location),
            (old, new, "旧内容"),
            (new, right, "新内容"),
        ] {
            if from < to {
                line_text(
                    ui.painter(),
                    cell(rect, from, to),
                    text,
                    medium(12.5),
                    p.secondary,
                    Align::Min,
                );
            }
        }
        Self {
            kind,
            identity,
            field,
            old,
            new,
            right,
        }
    }

    pub(super) fn paint(&self, ui: &Ui, rect: Rect, diff: &Difference, scope: SheetScope<'_>) {
        let p = colors(ui);
        let paint = ui.painter();
        let ink = p.kind(&diff.kind);
        let tag = Rect::from_center_size(pos2(self.kind + 21., rect.center().y), vec2(43., 23.));
        paint.rect_filled(tag, 6., p.wash(ink));
        let (label, whole) = match diff.kind {
            Kind::SheetAdded => ("新增", true),
            Kind::SheetRemoved => ("删除", true),
            _ => (diff.kind.label(), false),
        };
        paint.text(
            tag.center(),
            Align2::CENTER_CENTER,
            label,
            medium(12.5),
            ink,
        );
        let two_lines = |area: Rect, top: &str, bottom: &str| {
            let (first, second) = area.split_top_bottom_at_y(area.center().y + 1.);
            line_text(
                paint,
                first.translate(vec2(0., 3.)),
                top,
                medium(13.5),
                p.text,
                Align::Min,
            );
            line_text(
                paint,
                second.translate(vec2(0., -3.)),
                bottom,
                FontId::proportional(12.),
                p.muted,
                Align::Min,
            );
        };
        let a = diff.alignment.as_ref();
        let sheet = short_sheet(&diff.sheet);
        if self.field > self.identity {
            let id = cell(rect, self.identity, self.field);
            let key = a.map(|a| scope.key(&a.key));
            if let Some(key) = key.filter(|_| scope.multi) {
                two_lines(id, key, sheet);
            } else {
                let value = key.unwrap_or(if scope.multi { sheet } else { "—" });
                line_text(
                    paint,
                    id,
                    value,
                    FontId::proportional(13.5),
                    p.secondary,
                    Align::Min,
                );
            }
        }
        let field = cell(rect, self.field, self.old);
        let location = diff.location();
        if let Some(name) = a.map(|a| a.column.as_str()).filter(|s| !s.is_empty()) {
            two_lines(field, name, &location);
        } else {
            line_text(
                paint,
                field,
                if whole { "工作表" } else { &location },
                medium(13.5),
                p.text,
                Align::Min,
            );
        }
        for (from, to, value, other, color) in [
            (self.old, self.new, &diff.old, &diff.new, p.red),
            (self.new, self.right, &diff.new, &diff.old, p.green),
        ] {
            let area = cell(rect, from, to);
            if value.is_empty() {
                line_text(
                    paint,
                    area,
                    "—",
                    FontId::proportional(13.),
                    p.muted,
                    Align::Min,
                );
            } else if diff.old_type == "n" && diff.new_type == "n" && value.parse::<f64>().is_ok() {
                line_text(paint, area, value, medium(14.), p.text, Align::Min);
            } else {
                let job = value_job(value, other, p, color, ValueLayout::Cell(area.width()));
                let galley = paint.layout_job(job);
                let pos = area.left_center() - vec2(0., galley.size().y / 2.);
                paint.with_clip_rect(area).galley(pos, galley, p.text);
            }
        }
    }
}

fn cell(rect: Rect, from: f32, to: f32) -> Rect {
    Rect::from_min_max(
        pos2(from, rect.top()),
        pos2((to - 14.).max(from), rect.bottom()),
    )
}

#[derive(Clone, Copy)]
pub(super) enum ValueLayout {
    Cell(f32),
    Excerpt,
    Full,
}

/// Bound the amount of text sent to the layout engine. Keep the original
/// string intact when selecting the full view or copying the cell.
pub(super) fn value_job(
    value: &str,
    other: &str,
    p: Palette,
    ink: Color32,
    layout: ValueLayout,
) -> egui::text::LayoutJob {
    let (before, changed, after) = analysis::changed_parts(value, other);
    let highlight =
        !matches!(layout, ValueLayout::Cell(_)) || !before.is_empty() || !after.is_empty();
    let mut job = egui::text::LayoutJob::default();
    let mut budget = usize::MAX;
    let mut prefix = before;
    if let ValueLayout::Cell(width) = layout {
        // Preserve a few characters of context at the edit, even if the
        // common prefix is much longer than the available column width.
        if value != other && before.len() > 3 && text_width_hint(before, width) > width * 0.72 {
            let mut space = (width * 0.5 - 14.).max(0.);
            let start = before
                .char_indices()
                .rev()
                .take_while(|(_, c)| {
                    space -= if c.is_ascii() { 8. } else { 14. };
                    space >= 0.
                })
                .last()
                .map_or(before.len(), |(i, _)| i);
            prefix = &before[start..];
            job.append(
                "…",
                0.,
                egui::TextFormat {
                    font_id: FontId::proportional(14.),
                    color: p.muted,
                    ..Default::default()
                },
            );
        }
        job.break_on_newline = false;
        job.wrap.max_rows = 1;
        job.wrap.max_width = width;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        budget = 1024;
    } else if matches!(layout, ValueLayout::Excerpt) {
        if value != other {
            if let Some((index, _)) = before.char_indices().rev().nth(17) {
                prefix = &before[index..];
                job.append(
                    "…",
                    0.,
                    egui::TextFormat {
                        font_id: FontId::proportional(16.),
                        color: p.muted,
                        ..Default::default()
                    },
                );
            }
        }
        // Both the old and new edit stay visible even for long, multiline notes.
        let text = &value[before.len() - prefix.len()..];
        budget = text.char_indices().nth(52).map_or(text.len(), |(i, _)| i);
        job.break_on_newline = false;
    }
    let font = FontId::proportional(if matches!(layout, ValueLayout::Cell(_)) {
        14.
    } else {
        16.
    });
    for (part, accent) in [(prefix, false), (changed, highlight), (after, false)] {
        if part.is_empty() {
            continue;
        }
        let mut end = part.len().min(budget);
        while !part.is_char_boundary(end) {
            end -= 1;
        }
        let format = egui::TextFormat {
            font_id: font.clone(),
            color: if accent { ink } else { p.text },
            background: if accent {
                p.wash(ink)
            } else {
                Color32::TRANSPARENT
            },
            ..Default::default()
        };
        job.append(&part[..end], 0., format.clone());
        if end < part.len() {
            job.append("…", 0., format);
            break;
        }
        budget -= end;
    }
    job
}
fn text_width_hint(text: &str, limit: f32) -> f32 {
    text.chars()
        .take((limit / 8.) as usize + 1)
        .map(|c| if c.is_ascii() { 8. } else { 14. })
        .sum()
}

pub(super) fn short_sheet(label: &str) -> &str {
    match label.split_once(" → ") {
        Some((old, new)) if old == new => old,
        _ => label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_cell_preview_reveals_the_edit_without_truncating_the_inspector() {
        let palette = Palette::new(false);
        let prefix = "一段没有改变的内容。".repeat(1000);
        let old = format!("{prefix}上海仓");
        let new = format!("{prefix}苏州仓");
        let preview = value_job(&old, &new, palette, palette.red, ValueLayout::Cell(120.));
        assert!(preview.text.starts_with('…'));
        assert!(preview.text.ends_with("上海仓"));
        assert!(preview.text.len() < 80);
        let excerpt = value_job(&old, &new, palette, palette.red, ValueLayout::Excerpt);
        assert!(excerpt.text.starts_with('…') && excerpt.text.ends_with("上海仓"));
        assert!(excerpt.text.chars().count() <= 53);
        let full = value_job(&old, &new, palette, palette.red, ValueLayout::Full);
        assert_eq!(full.text, old);
        let marked = full
            .sections
            .iter()
            .find(|s| s.format.color == palette.red)
            .unwrap();
        assert_eq!(&full.text[marked.byte_range.clone()], "上海");
        let wide = value_job(
            &"简".repeat(800),
            "测试",
            palette,
            palette.green,
            ValueLayout::Cell(250.),
        );
        assert!(wide.text.len() <= 1027);
    }
}
