use super::*;
use egui::{pos2, vec2, Align, Align2, FontId, Pos2, Rect, Sense, StrokeKind, Ui};
use std::{io::Cursor, path::Path};

const SIDES: [&str; 2] = ["旧版本", "新版本"];

impl Desktop {
    pub(super) fn home_header(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        ui.horizontal(|ui| {
            ui.set_height(56.);
            let (logo, _) = ui.allocate_exact_size(vec2(32., 32.), Sense::hover());
            let center = logo.center();
            ui.painter().rect_filled(
                Rect::from_center_size(center - vec2(4., 4.), Vec2::splat(21.)),
                5.,
                Color32::from_rgb(32, 186, 142),
            );
            let front = Rect::from_center_size(center + vec2(4., 4.), Vec2::splat(22.));
            ui.painter().rect_filled(front.expand(1.5), 7., p.paper);
            ui.painter().rect_filled(front, 5.5, PRIMARY);
            Icon::Grid.draw(ui.painter(), front.center(), 16., Color32::WHITE);
            ui.label(title("Diff Excel", 18.));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                self.tools(ui);
                ui.add(egui::Separator::default().vertical().shrink(18.));
                if link(ui, Icon::History, "最近使用", p.secondary).clicked() {
                    self.dialog = Some(Dialog::Recent(self.free_side().unwrap_or(0)));
                }
            });
        });
    }

    fn free_side(&self) -> Option<usize> {
        if self.old.is_none() {
            Some(0)
        } else if self.new.is_none() {
            Some(1)
        } else {
            None
        }
    }

    pub(super) fn pick_files(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter("Excel", &["xlsx"]);
        if self.old.is_some() != self.new.is_some() {
            if let Some(path) = dialog.pick_file() {
                self.load(self.free_side().unwrap(), path);
            }
        } else if let Some(paths) = dialog.set_title("选择旧版和新版文件").pick_files() {
            self.open_files(paths, None);
        }
    }

    pub(super) fn open_files(&mut self, paths: Vec<PathBuf>, target: Option<usize>) {
        match paths.len() {
            0 => {}
            1 => {
                if let Some(side) = target.or_else(|| self.free_side()) {
                    self.load(side, paths.into_iter().next().unwrap());
                } else {
                    self.error = Some("请将文件拖到要替换的旧版本或新版本上。".into());
                }
            }
            2 => {
                for (side, path) in paths.into_iter().enumerate() {
                    self.load(side, path);
                }
            }
            _ => {
                self.error = Some("一次可以对比两份文件，请只选择旧版和新版。".into());
            }
        }
    }

    fn swap_files(&mut self) {
        std::mem::swap(&mut self.old, &mut self.new);
        self.pending.swap(0, 1);
        self.file_errors.swap(0, 1);
        self.changed();
        self.reset_pairs();
    }

    fn remove_file(&mut self, side: usize) {
        if side == 0 {
            self.old = None;
        } else {
            self.new = None;
        }
        self.pending[side] = None;
        self.file_errors[side] = None;
        self.error = None;
        self.changed();
        self.reset_pairs();
    }

    fn demo(&mut self) {
        match example_books() {
            Ok((old, new, key)) => {
                let pairs = match_all(&old.sheets(), &new.sheets());
                self.compare_books(Arc::new(old), Arc::new(new), pairs, Some(key), true);
            }
            Err(e) => self.error = Some(format!("无法加载示例：{e}")),
        }
    }

    pub(super) fn home(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let h = ui.available_height();
        let both = self.old.is_some() && self.new.is_some();
        let extra = if self.key_input.enabled { 116. } else { 0. } + if both { 60. } else { 0. };
        let compact = h - extra < 558.;
        let dense = both && h - extra < 450.;
        let card_height = if dense {
            106.
        } else if compact {
            148.
        } else {
            192.
        };
        let content = if dense {
            319.
        } else if compact {
            443.
        } else {
            524.
        } + extra;
        let leading = ((h - content) * 0.46).max(14.);
        let width = (ui.available_width() - 64.).clamp(440., 790.);
        egui::ScrollArea::vertical()
            .id_salt("setup")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                ui.add_space(leading);
                ui.vertical_centered(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.),
                        egui::Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.vertical_centered(|ui| {
                                ui.label(title("对比 Excel 文件", if compact { 25. } else { 31. }));
                                if dense {
                                    return;
                                }
                                ui.add_space(6.);
                                let hint = if self
                                    .old
                                    .as_ref()
                                    .zip(self.new.as_ref())
                                    .is_some_and(|(a, b)| a.path == b.path)
                                {
                                    "两边选择了同一个文件。点击任一版本可更换。"
                                } else if both {
                                    "确认版本顺序和对比方式，原文件将保持不变。"
                                } else if self.old.is_some() {
                                    "选择新版本，或将它拖到右侧。"
                                } else if self.new.is_some() {
                                    "选择旧版本，或将它拖到左侧。"
                                } else {
                                    "同时拖入两份 .xlsx 文件，也可以分别选择。"
                                };
                                ui.label(RichText::new(hint).size(14.).color(p.secondary));
                            });
                            ui.add_space(if compact { 14. } else { 29. });
                            self.files(ui, card_height);
                            ui.add_space(if compact { 13. } else { 18. });
                            ui.add_enabled_ui(!self.busy(), |ui| {
                                self.options_group(ui);
                            });
                            ui.add_space(if compact { 18. } else { 26. });
                            ui.vertical_centered(|ui| self.home_action(ui));
                            if h < content + leading + 20. {
                                return;
                            }
                            ui.add_space(if compact { 6. } else { 12. });
                            ui.vertical_centered(|ui| {
                                let (rect, r) =
                                    ui.allocate_exact_size(vec2(218., 28.), Sense::hover());
                                let message = "文件仅在本机处理";
                                let text = ui.painter().layout_no_wrap(
                                    message.into(),
                                    FontId::proportional(12.),
                                    p.muted,
                                );
                                let start = rect.center() - vec2((text.size().x + 20.) / 2., 0.);
                                Icon::Lock.draw(ui.painter(), start + vec2(7., 0.), 14., p.muted);
                                ui.painter().galley(
                                    start + vec2(20., -text.size().y / 2.),
                                    text,
                                    p.muted,
                                );
                                r.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Label,
                                        true,
                                        message,
                                    )
                                });
                            });
                            ui.add_space(14.);
                        },
                    );
                });
            });
    }

    fn home_action(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        if self.loading.iter().any(|v| *v) {
            ui.spinner();
            ui.add_space(6.);
            let cancelling = self.load_cancelled.iter().any(|v| *v);
            if ui
                .add_enabled(
                    !cancelling,
                    egui::Button::new(if cancelling {
                        "正在取消读取…"
                    } else {
                        "取消读取"
                    }),
                )
                .clicked()
            {
                self.load_cancelled = self.loading;
            }
            return;
        }
        let both = self.free_side().is_none();
        let (label, shortcut) = match (self.old.is_some(), self.new.is_some()) {
            (true, true) => (
                "开始对比",
                if cfg!(target_os = "macos") {
                    "⌘↩"
                } else {
                    "Ctrl Enter"
                },
            ),
            (has_old, has_new) => (
                if has_old {
                    "选择新版本"
                } else if has_new {
                    "选择旧版本"
                } else {
                    "选择两份文件"
                },
                if cfg!(target_os = "macos") {
                    "⌘O"
                } else {
                    "Ctrl O"
                },
            ),
        };
        let ready = !both || self.ready_reason().is_none();
        let start = ui
            .add_enabled_ui(ready && !self.working, |ui| {
                primary(ui, label, None, shortcut, vec2(224., 46.))
            })
            .inner;
        if start.clicked() {
            if both {
                self.start();
            } else {
                self.pick_files();
            }
        }
        ui.add_space(8.);
        if !ready {
            ui.label(
                RichText::new(self.ready_reason().unwrap_or_default())
                    .size(12.)
                    .color(p.secondary),
            );
        }
        if self.session.is_some() {
            if link(
                ui,
                Icon::History,
                if self.stale() {
                    "查看更改前的结果"
                } else {
                    "查看上次结果"
                },
                p.blue,
            )
            .clicked()
            {
                self.view_results = true;
            }
        } else if self.old.is_none() && self.new.is_none() && !self.working {
            if link(ui, Icon::Play, "试用示例", p.blue)
                .on_hover_text("用内置的采购清单体验主键对齐和导出")
                .clicked()
            {
                self.demo();
            }
        } else if self
            .old
            .as_ref()
            .zip(self.new.as_ref())
            .is_some_and(|(a, b)| a.path == b.path)
        {
            ui.label(
                RichText::new("两侧选择了同一份文件")
                    .color(p.secondary)
                    .size(12.),
            );
        }
    }

    fn files(&mut self, ui: &mut Ui, height: f32) {
        let p = colors(ui);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let gap = 22.;
        let w = (area.width() - gap) / 2.;
        let point = ui.input(|i| i.pointer.latest_pos());
        let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
        let both = ui.input(|i| i.raw.hovered_files.len() == 2);
        let mut target = None;
        let mut pick = None;
        let mut remove = None;
        let enabled = !self.busy() && self.dialog.is_none();
        let has_files = self.old.is_some() || self.new.is_some();
        let dense = height < 120.;
        let swap_rect = Rect::from_center_size(area.center(), Vec2::splat(41.));
        for (side, book) in [&self.old, &self.new].into_iter().enumerate() {
            let rect = Rect::from_min_size(
                area.min + vec2((w + gap) * side as f32, 0.),
                vec2(w, height),
            );
            let over = point.is_some_and(|pt| rect.contains(pt));
            if over {
                target = Some(side);
            }
            let accent = if side == 0 { p.blue } else { p.green };
            let error = self.file_errors[side].as_deref();
            let label = if let Some(book) = book {
                format!("更换{}，{}", SIDES[side], file_name(&book.path))
            } else {
                format!("选择{}", SIDES[side])
            };
            let r = ui.interact(
                rect,
                ui.id().with(("file", side)),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            button_info(ui, &r, &label);
            let close =
                Rect::from_center_size(rect.right_top() + vec2(-25., 24.), Vec2::splat(29.));
            let dismissible = book.is_some() || error.is_some();
            let on_close = dismissible && point.is_some_and(|pt| close.contains(pt));
            let on_swap = has_files && point.is_some_and(|pt| swap_rect.contains(pt));
            let active = enabled
                && !on_close
                && !on_swap
                && (r.hovered() || r.has_focus() || (hovering && (over || both)));
            let t = ui
                .ctx()
                .animate_bool_with_time(r.id.with("hover"), active, 0.13);
            let painter = ui.painter();
            let stroke = if error.is_some() {
                p.red
            } else {
                p.line.lerp_to_gamma(accent, t)
            };
            painter.add(
                shadow(
                    4,
                    14,
                    Color32::from_black_alpha(if p.dark { 18 } else { 9 }),
                )
                .as_shape(rect, 19.),
            );
            painter.rect(
                rect,
                19.,
                p.paper.lerp_to_gamma(accent, t * 0.045),
                Stroke::new(1. + t * 0.5, stroke),
                StrokeKind::Inside,
            );
            if enabled && !on_close && !on_swap {
                if r.clicked() {
                    pick = Some(side);
                }
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
            let center = rect.center();
            let size = if dense {
                48.
            } else if height > 170. {
                76.
            } else {
                58.
            };
            let art = if dense {
                rect.left_center() + vec2(43., 7. - t * 3.)
            } else {
                center - vec2(0., height * 0.14 + t * 3.)
            };
            let name_rect = if dense {
                Rect::from_min_size(pos2(rect.left() + 83., center.y - 14.), vec2(w - 120., 26.))
            } else {
                Rect::from_center_size(center + vec2(0., height * 0.175), vec2(w - 56., 26.))
            };
            let align = if dense { Align::Min } else { Align::Center };
            let note_rect = name_rect.translate(vec2(0., 25.));
            if self.loading[side] {
                let spinner = Rect::from_center_size(art, Vec2::splat(28.));
                ui.put(spinner, egui::Spinner::new().color(accent));
                let path = self.pending[side]
                    .as_deref()
                    .map(file_name)
                    .unwrap_or_default();
                line_text(
                    ui.painter(),
                    name_rect,
                    &path,
                    medium(16.),
                    p.text,
                    Align::Center,
                );
                line_text(
                    ui.painter(),
                    note_rect,
                    "正在读取…",
                    FontId::proportional(13.),
                    p.muted,
                    Align::Center,
                );
            } else {
                let (name, note) = if let Some(error) = error {
                    painter.circle_filled(art, 24., p.wash(p.red));
                    Icon::Close.draw(painter, art, 23., p.red);
                    let hint = friendly_file_error(error);
                    r.on_hover_text(error);
                    (format!("重新选择{}", SIDES[side]), hint.to_owned())
                } else {
                    document_art(painter, art, size, side, book.is_some(), p);
                    if let Some(book) = book {
                        r.on_hover_text(format!(
                            "{}\n点击更换{}",
                            book.path.display(),
                            SIDES[side]
                        ));
                        (
                            file_name(&book.path),
                            file_note(
                                book,
                                if side == 0 {
                                    self.new.as_deref()
                                } else {
                                    self.old.as_deref()
                                },
                            ),
                        )
                    } else {
                        (
                            format!("选择{}", SIDES[side]),
                            if hovering && active {
                                "松开以载入文件".into()
                            } else {
                                "点击选择或拖入文件".into()
                            },
                        )
                    }
                };
                let font = medium(if dense { 15. } else { 17. });
                let name = elide_middle(ui, &name, &font, name_rect.width());
                line_text(painter, name_rect, &name, font, p.text, align);
                line_text(
                    painter,
                    note_rect,
                    &note,
                    FontId::proportional(13.),
                    if error.is_some() { p.red } else { p.muted },
                    align,
                );
                if dismissible {
                    painter.text(
                        rect.min + vec2(if dense { 83. } else { 18. }, 15.),
                        Align2::LEFT_TOP,
                        SIDES[side],
                        medium(12.),
                        p.secondary,
                    );
                    if enabled {
                        let close_response = ui
                            .interact(close, ui.id().with(("remove", side)), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let label = format!("移除{}", SIDES[side]);
                        button_info(ui, &close_response, &label);
                        painter.circle_filled(
                            close.center(),
                            11.,
                            if close_response.hovered() {
                                p.border
                            } else {
                                p.inset
                            },
                        );
                        Icon::Close.draw(painter, close.center(), 15., p.secondary);
                        if close_response.on_hover_text(label).clicked() {
                            remove = Some(side);
                        }
                    }
                }
            }
        }
        if has_files && enabled {
            let r = ui
                .interact(swap_rect, ui.id().with("swap"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            button_info(ui, &r, "交换旧、新版本");
            ui.painter()
                .add(shadow(2, 8, Color32::from_black_alpha(19)).as_shape(swap_rect, 21.));
            ui.painter().circle(
                swap_rect.center(),
                20.5,
                p.paper,
                Stroke::new(1_f32, if r.hovered() { p.blue } else { p.line }),
            );
            Icon::Swap.draw(
                ui.painter(),
                area.center(),
                20.,
                if r.hovered() { p.blue } else { p.secondary },
            );
            focus_ring(ui, &r, 21.);
            if r.on_hover_text("交换旧、新版本").clicked() {
                self.swap_files();
            }
        }
        if let Some(side) = remove {
            self.remove_file(side);
        } else if let Some(side) = pick {
            if let Some(path) = rfd::FileDialog::new()
                .set_title(format!("选择{}", SIDES[side]))
                .add_filter("Excel", &["xlsx"])
                .pick_file()
            {
                self.load(side, path);
            }
        } else if enabled {
            let dropped = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .take(3)
                    .collect()
            });
            self.open_files(dropped, target);
        }
    }
}

fn file_note(book: &Workbook, other: Option<&Workbook>) -> String {
    if let Some(other) = other.filter(|b| b.path.file_name() == book.path.file_name()) {
        if other.path == book.path {
            return "两边是同一个文件".into();
        }
        if let Some(folder) = distinguishing_folder(&book.path, &other.path) {
            return format!("来自 {folder}");
        }
    }
    if book.empty {
        return "空版本".into();
    }
    if let [sheet] = book.book.sheet_collection() {
        return format!("1 张工作表   ·   {}", sheet.name());
    }
    format!("{} 张工作表", book.book.sheet_count())
}

// The paper silhouette and the grid scale with the system's display density.
fn document_art(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    side: usize,
    loaded: bool,
    p: Palette,
) {
    let scale = size / 80.;
    let point = |x: f32, y: f32| center + vec2(x - 38., y - 40.) * scale;
    let area = |x, y, w, h| Rect::from_min_size(point(x, y), vec2(w, h) * scale);
    let ink = if side == 0 {
        Color32::from_rgb(26, 120, 242)
    } else {
        Color32::from_rgb(13, 163, 117)
    };
    let paper = Color32::WHITE.lerp_to_gamma(ink, 0.07);
    let line = Color32::WHITE.lerp_to_gamma(ink, 0.4);
    let shape = |coords: &[(f32, f32)], fill, stroke| {
        painter.add(egui::Shape::convex_polygon(
            coords.iter().map(|&(x, y)| point(x, y)).collect(),
            fill,
            stroke,
        ));
    };
    painter.add(
        shadow(
            3,
            8,
            Color32::from_black_alpha(if p.dark { 60 } else { 26 }),
        )
        .as_shape(area(8., 10., 53., 65.), 9.),
    );
    shape(
        &[
            (16., 2.),
            (43., 2.),
            (61., 20.),
            (61., 67.),
            (60., 71.),
            (57., 74.),
            (53., 75.),
            (16., 75.),
            (12., 74.),
            (9., 71.),
            (8., 67.),
            (8., 10.),
            (9., 6.),
            (12., 3.),
        ],
        paper,
        Stroke::new(1_f32, line),
    );
    shape(
        &[(43., 2.), (61., 20.), (49., 20.), (45., 18.), (43., 14.)],
        line,
        Stroke::NONE,
    );
    for (y, w) in [(16., 17.), (24., 24.), (32., 13.)] {
        painter.rect_filled(area(17., y, w, 3.), 2., line);
    }
    let tile = area(23., 35., 52., 41.);
    painter.add(shadow(3, 7, Color32::from_rgba_unmultiplied(0, 45, 95, 48)).as_shape(tile, 8.));
    painter.rect_filled(tile, 8., ink);
    let light = ink.lerp_to_gamma(Color32::WHITE, 0.12);
    painter.rect_filled(
        area(23., 35., 52., 15.),
        egui::CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        light,
    );
    for row in 0..3 {
        for col in 0..3 {
            let color = Color32::from_white_alpha(if col == 0 || row == 0 { 245 } else { 170 });
            let cell = area(30. + col as f32 * 13.5, 42. + row as f32 * 9.5, 11., 7.);
            painter.rect_filled(cell, 1.4, color);
        }
    }
    if loaded {
        let check = point(66., 69.);
        painter.circle(check, 11. * scale, ink, Stroke::new(2_f32, p.paper));
        Icon::Check.draw(painter, check, 15. * scale, Color32::WHITE);
    }
}

fn example_books() -> Result<(Workbook, Workbook, RowKey)> {
    let read = |name: &str, data: &[u8]| -> Result<Workbook> {
        let book = umya_spreadsheet::reader::xlsx::read_reader(Cursor::new(data), true)?;
        Ok(Workbook {
            path: Path::new(name).to_path_buf(),
            book,
            empty: false,
        })
    };
    Ok((
        read(
            "采购清单-初稿.xlsx",
            include_bytes!("../../assets/example/before.xlsx"),
        )?,
        read(
            "采购清单-修订.xlsx",
            include_bytes!("../../assets/example/after.xlsx"),
        )?,
        RowKey::parse("A", 1, None)?,
    ))
}

impl Desktop {
    fn options_group(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let before = self.key_input.clone();
        group(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(73.);
                let (icon, _) = ui.allocate_exact_size(Vec2::splat(26.), Sense::hover());
                Icon::Grid.draw(ui.painter(), icon.center(), 22., p.blue);
                ui.add_space(2.);
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 234.).max(125.));
                    ui.add_space(15.);
                    ui.label(title("对比方式", 15.));
                    ui.add_space(3.);
                    let hint = if self.key_input.enabled {
                        "用唯一编号匹配同一行，适合插行或重新排序"
                    } else {
                        "按单元格位置比较内容、类型和公式"
                    };
                    ui.add(
                        egui::Label::new(RichText::new(hint).size(12.).color(p.muted)).truncate(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    self.key_input.enabled = segments(
                        ui,
                        &["按坐标", "按主键对齐"],
                        self.key_input.enabled as usize,
                        215.,
                    ) == 1;
                });
            });
            if self.key_input.enabled {
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 9.;
                    self.key_controls(ui);
                    ui.add_space(7.);
                });
            }
            if self.old.is_some() && self.new.is_some() {
                let (row, r) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 59.), Sense::click());
                let selected = self.pairs.iter().filter(|(_, active)| *active).count();
                let unmatched = self
                    .pairs
                    .iter()
                    .filter(|(pair, active)| *active && (pair.old.is_none() || pair.new.is_none()))
                    .count();
                let status = if unmatched > 0 {
                    format!("已选 {selected} 组，{unmatched} 组仅在一侧")
                } else if selected == 0 {
                    "请选择工作表".into()
                } else if selected == self.pairs.len() {
                    format!("全部 {selected} 组")
                } else {
                    format!("已选 {selected} / {} 组", self.pairs.len())
                };
                button_info(ui, &r, &format!("工作表配对，{status}"));
                let paint = ui.painter();
                paint.hline(row.x_range(), row.top(), Stroke::new(1_f32, p.line));
                let left = row.left_center();
                Icon::Sheets.draw(paint, left + vec2(13., 0.), 22., p.blue);
                paint.text(
                    left + vec2(36., 0.),
                    Align2::LEFT_CENTER,
                    "工作表配对",
                    medium(15.),
                    p.text,
                );
                let color = if unmatched > 0 || selected == 0 {
                    p.red
                } else if r.hovered() {
                    p.blue
                } else {
                    p.secondary
                };
                paint.text(
                    row.right_center() - vec2(24., 0.),
                    Align2::RIGHT_CENTER,
                    status,
                    FontId::proportional(14.),
                    color,
                );
                Icon::Next.draw(paint, row.right_center() - vec2(7., 0.), 16., color);
                focus_ring(ui, &r, 9.);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("同名工作表自动配对，点击可调整范围和配对")
                    .clicked()
                {
                    self.dialog = Some(Dialog::Pairing);
                }
            }
        });
        if before != self.key_input {
            self.changed();
        }
    }

    fn key_controls(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let input = &mut self.key_input;
        let names = self
            .pairs
            .iter()
            .filter(|(pair, selected)| *selected && pair.old.is_some())
            .filter_map(|(pair, _)| pair.new.as_deref())
            .collect::<Vec<_>>();
        let sample = input
            .sheet
            .as_deref()
            .or_else(|| names.first().copied())
            .and_then(|name| self.new.as_ref()?.book.sheet_by_name(name).ok());
        if let Some(sheet) = sample {
            input.select_columns(ui, sheet);
        }
        ui.horizontal_wrapped(|ui| {
            let columns = ui.label(RichText::new("主键列").size(13.).color(p.secondary));
            ui.add(
                egui::TextEdit::singleline(&mut input.columns)
                    .hint_text("A 或 A,C")
                    .desired_width(102.)
                    .margin(egui::Margin::symmetric(10, 6)),
            )
            .labelled_by(columns.id)
            .on_hover_text("支持多个列字母，用逗号分隔。两份表的列顺序应一致。");
            ui.add_space(9.);
            let headers = ui.label(RichText::new("表头行数").size(13.).color(p.secondary));
            ui.add(
                egui::DragValue::new(&mut input.headers)
                    .range(0..=1_048_575)
                    .speed(0.1),
            )
            .labelled_by(headers.id)
            .on_hover_text("表头仍按坐标比较。无表头填 0。");
            if names.len() > 1 || input.sheet.is_some() {
                ui.add_space(9.);
                let sheet = ui.label(RichText::new("应用于").size(13.).color(p.secondary));
                egui::ComboBox::from_id_salt("key_sheet")
                    .width(145.)
                    .truncate()
                    .selected_text(elide_middle(
                        ui,
                        input.sheet.as_deref().unwrap_or("全部已配对的表"),
                        &FontId::proportional(13.),
                        100.,
                    ))
                    .show_ui(ui, |ui| {
                        sheet_choice(ui, &mut input.sheet, None, "全部已配对的表");
                        for &name in &names {
                            sheet_choice(ui, &mut input.sheet, Some(name.into()), name);
                        }
                    })
                    .response
                    .labelled_by(sheet.id)
                    .on_hover_text("按新工作表名称选择。其余工作表按坐标比较。");
            }
        });
        let (hint, color) = match input.parse() {
            Err(e) if !input.columns.is_empty() => (e.to_string(), p.red),
            _ if input.sheet.is_none() && names.len() > 1 => (
                format!(
                    "表头来自「{}」。如果各表的编号列不同，请指定一张表。",
                    names[0]
                ),
                p.muted,
            ),
            _ => (
                "点选表头或填写列字母。每行编号应完整且唯一，可组合多列。".to_string(),
                p.muted,
            ),
        };
        ui.label(RichText::new(hint).size(12.).color(color));
    }
}
#[derive(PartialEq, Eq, Clone)]
pub(super) struct KeyInput {
    enabled: bool,
    columns: String,
    headers: u32,
    sheet: Option<String>,
}

impl KeyInput {
    pub(super) fn new(args: &Args) -> Self {
        Self {
            enabled: args.key.is_some(),
            columns: args.key.clone().unwrap_or_default(),
            headers: args.header_rows.unwrap_or(1),
            sheet: args.key_sheet.clone(),
        }
    }

    pub(super) fn parse(&self) -> Result<Option<RowKey>> {
        self.enabled
            .then(|| RowKey::parse(&self.columns, self.headers, self.sheet.clone()))
            .transpose()
    }

    fn select_columns(&mut self, ui: &mut egui::Ui, sample: &umya_spreadsheet::Worksheet) {
        let p = colors(ui);
        let mut header = sample.collection_by_row(self.headers.max(1));
        header.retain(|c| !c.raw_value().is_empty());
        let mut selected: Vec<_> = self
            .columns
            .split([',', '，'])
            .map(|c| c.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        if header.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.spacing_mut().button_padding.x = 9.;
            ui.label(
                RichText::new(if self.headers == 0 {
                    "首行示例"
                } else {
                    "点选表头"
                })
                .color(p.secondary)
                .size(12.),
            );
            let mut column_button =
                |ui: &mut egui::Ui, cell: &umya_spreadsheet::Cell, reserve: Option<f32>| {
                    let col = umya_spreadsheet::helper::coordinate::string_from_column_index(
                        cell.coordinate().col_num(),
                    );
                    let name = cell.value();
                    let short = name
                        .chars()
                        .take(if reserve.is_some() { 8 } else { 20 })
                        .map(|c| if c.is_control() { ' ' } else { c })
                        .collect::<String>();
                    let suffix = if name.len() > short.len() { "…" } else { "" };
                    let label = format!("{col}  {short}{suffix}");
                    if let Some(remaining) = reserve {
                        let text_width = ui
                            .painter()
                            .layout_no_wrap(label.clone(), FontId::proportional(12.), p.text)
                            .size()
                            .x;
                        if text_width + ui.spacing().button_padding.x * 2. + remaining
                            > ui.available_width()
                        {
                            return false;
                        }
                    }
                    let checked = selected.contains(&col);
                    if ui
                        .add(
                            egui::Button::new(RichText::new(label).size(12.).color(if checked {
                                Color32::WHITE
                            } else {
                                p.secondary
                            }))
                            .fill(if checked { PRIMARY } else { p.inset })
                            .stroke(Stroke::NONE),
                        )
                        .on_hover_text(format!(
                            "{} · {} 列 · {}\n点击选中或取消，可组合多列",
                            sample.name(),
                            col,
                            name
                        ))
                        .clicked()
                    {
                        if checked {
                            selected.retain(|s| s != &col);
                        } else {
                            selected.push(col);
                        }
                        self.columns = selected.join(",");
                    }
                    true
                };
            let mut visible = 0;
            for cell in &header {
                let reserve = if visible + 1 == header.len() { 0. } else { 92. };
                if !column_button(ui, cell, Some(reserve)) {
                    break;
                }
                visible += 1;
            }
            if visible < header.len() {
                ui.menu_button("更多列…", |ui| {
                    ui.set_width(315.);
                    egui::ScrollArea::vertical().max_height(260.).show_rows(
                        ui,
                        30.,
                        header.len() - visible,
                        |ui, range| {
                            for index in range {
                                column_button(ui, header[visible + index], None);
                            }
                        },
                    );
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn empty_app() -> Desktop {
        Desktop::new(Args::parse_from(["diff-excel"]), egui::Context::default())
    }

    #[test]
    fn core_actions_stay_in_the_window_at_both_supported_layout_sizes() {
        let mut app = empty_app();
        let ctx = app.context.clone();
        setup(&ctx);
        ctx.enable_accesskit();
        let check = |app: &mut Desktop, labels: &[&str]| {
            for (w, h) in [(820., 610.), (1160., 810.)] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                    ..Default::default()
                };
                // Panels settle after their first sizing pass.
                let _ = ctx.run(input.clone(), |ctx| app.render(ctx));
                let frame = ctx.run(input, |ctx| app.render(ctx));
                let tree = frame.platform_output.accesskit_update.unwrap();
                for &label in labels {
                    let bounds = tree
                        .nodes
                        .iter()
                        .find(|(_, n)| n.label() == Some(label))
                        .and_then(|(_, n)| n.bounds())
                        .unwrap_or_else(|| panic!("missing action {label}"));
                    assert!(
                        bounds.x0 >= 0.
                            && bounds.y0 >= 0.
                            && bounds.x1 <= w as f64
                            && bounds.y1 <= h as f64,
                        "{label} outside {w}x{h}: {bounds:?}"
                    );
                }
            }
        };
        check(&mut app, &["选择两份文件", "试用示例", "最近使用"]);
        let (old, new, key) = example_books().unwrap();
        app.old = Some(Arc::new(old));
        app.new = Some(Arc::new(new));
        app.reset_pairs();
        app.key_input.enabled = true;
        app.key_input.columns = key.columns();
        check(&mut app, &["开始对比", "A  订单编号", "交换旧、新版本"]);
        let old = app.old.clone().unwrap();
        let new = app.new.clone().unwrap();
        let analysis = analysis::analyze_with_key(
            &old,
            &new,
            &app.selected_pairs(),
            Some(&key),
            &Cancellation::default(),
            |_| {},
        )
        .unwrap();
        app.page = analysis
            .query(&app.query, &Cancellation::default())
            .unwrap();
        app.session = Some(Arc::new(Session {
            example: false,
            old,
            new,
            analysis,
            revision: app.revision,
        }));
        app.view_results = true;
        app.selected = Some(1);
        check(
            &mut app,
            &[
                "导出报告",
                "整行对照",
                "复制旧内容",
                "复制新内容",
                "搜索差异",
                "关闭详情",
            ],
        );
    }

    #[test]
    fn demo_loads_locally_and_leaves_real_input_and_history_untouched() {
        let mut app = empty_app();
        let recent = app.preferences.recent.clone();
        let previous = app.preferences.last_pair.clone();
        let until = Instant::now() + Duration::from_secs(10);
        app.demo();
        while app.working || app.querying {
            assert!(Instant::now() < until, "demo did not finish");
            app.poll();
            std::thread::yield_now();
        }
        assert!(app.error.is_none(), "{:?}", app.error);
        let counts = &app.page.counts;
        assert_eq!(
            (counts.total, counts.added, counts.removed, counts.modified),
            (26, 8, 7, 11)
        );
        let item = &app.page.rows[1];
        assert_eq!(item.location(), "D2 → D3");
        assert_eq!((&*item.old, &*item.new), ("1500", "1800"));
        app.selected = Some(1);
        app.show_row();
        let Some(Dialog::Row { preview, .. }) = app.dialog.take() else {
            panic!("missing row")
        };
        assert_eq!(
            (preview.old_row, preview.new_row, preview.focus),
            (Some(2), Some(3), 4)
        );
        assert_eq!(preview.fields.len(), 7);
        app.query.text = "PO-1024".into();
        app.select_after_query = Some(PageTarget::First);
        app.schedule_query(true);
        app.back();
        assert!(app.session.is_none() && app.old.is_none() && app.new.is_none());
        assert!(!app.view_results && !app.querying && app.select_after_query.is_none());
        assert!(app.query_cancel.is_cancelled());
        assert_eq!(app.query, Query::default());
        assert_eq!(app.preferences.recent, recent);
        assert_eq!(app.preferences.last_pair, previous);
        assert!(app.preference_due.is_none());
    }

    #[test]
    fn ambiguous_replacements_preserve_loaded_versions_and_explain_the_next_action() {
        let (mut old, mut new, _) = example_books().unwrap();
        old.path = "before/export/items.xlsx".into();
        new.path = "after/export/items.xlsx".into();
        assert!(file_note(&old, Some(&new)).contains("before"));
        assert!(file_note(&new, Some(&old)).contains("after"));
        let mut app = empty_app();
        app.old = Some(Arc::new(old));
        app.new = Some(Arc::new(new));
        app.open_files(
            vec!["a.xlsx".into(), "b.xlsx".into(), "c.xlsx".into()],
            None,
        );
        assert!(app.error.take().is_some());
        app.open_files(vec!["c.xlsx".into()], None);
        assert!(app.error.take().is_some());
        assert!(!app.busy());
        app.swap_files();
        assert!(app.old.as_ref().unwrap().path.starts_with("after"));
        assert!(app.new.as_ref().unwrap().path.starts_with("before"));
        app.remove_file(0);
        assert_eq!(app.free_side(), Some(0));
        assert!(app.pairs.is_empty());
    }
}
