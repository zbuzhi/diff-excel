use super::*;
use egui::{vec2, Align, Align2, FontId, Rect, Sense, StrokeKind, Ui};

impl Desktop {
    pub(super) fn overlays(&mut self, ctx: &egui::Context, p: Palette) {
        if self.working {
            if self.operation_started.elapsed() >= Duration::from_millis(160) {
                modal("processing", p).show(ctx, |ui| {
                    ui.set_width(380.);
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.);
                        ui.add(egui::Spinner::new().size(34.).color(p.blue));
                        ui.add_space(10.);
                        ui.label(title(
                            if self.exporting {
                                "正在导出报告"
                            } else {
                                "正在对比文件"
                            },
                            20.,
                        ));
                        let cancelling = self.cancellation.is_cancelled();
                        let status = if cancelling {
                            "正在取消，当前步骤完成后会自动清理。"
                        } else {
                            &self.status
                        };
                        ui.label(RichText::new(status).color(p.secondary).size(13.));
                        ui.add_space(12.);
                        if ui
                            .add_enabled(!cancelling, egui::Button::new("取消操作"))
                            .clicked()
                        {
                            self.cancellation.cancel();
                        }
                    });
                });
            }
            return;
        }
        if let Some(dialog) = self.dialog.clone() {
            let (heading, width): (&str, f32) = match dialog {
                Dialog::Recent(_) => ("最近使用", 486.),
                Dialog::Pairing => ("工作表配对", 590.),
                Dialog::Preferences => ("偏好设置", 478.),
                Dialog::Shortcuts => ("键盘快捷键", 390.),
                Dialog::Row { .. } => ("整行对照", 760.),
            };
            let mut close = false;
            let response = modal(heading, p).show(ctx, |ui| {
                ui.set_width(width.min(ctx.screen_rect().width() - 84.));
                ui.horizontal(|ui| {
                    ui.label(title(heading, 20.));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        close |= icon_button(ui, Icon::Close, "关闭窗口").clicked();
                    });
                });
                ui.add_space(5.);
                match &dialog {
                    Dialog::Recent(side) => close |= self.recent(ui, *side),
                    Dialog::Pairing => self.pairing(ui),
                    Dialog::Shortcuts => shortcuts(ui),
                    Dialog::Preferences => self.settings(ui),
                    Dialog::Row { preview, .. } => self.row_dialog(ui, preview),
                }
                if matches!(dialog, Dialog::Preferences | Dialog::Pairing) {
                    ui.add_space(8.);
                    ui.separator();
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let valid = matches!(dialog, Dialog::Pairing)
                            || compare::parse_color(&self.options.color).is_ok();
                        if ui
                            .add_enabled_ui(valid, |ui| {
                                primary(ui, "完成", None, "", vec2(84., 34.))
                            })
                            .inner
                            .clicked()
                        {
                            close = true;
                        }
                    });
                }
            });
            if close || response.should_close() {
                if matches!(dialog, Dialog::Preferences)
                    && compare::parse_color(&self.options.color).is_err()
                {
                    self.options.color = self.preferences.color.clone();
                }
                self.dialog = None;
            }
        }
        if let Some((message, until)) = &self.feedback {
            if *until <= Instant::now() {
                self.feedback = None;
            } else {
                egui::Area::new("feedback".into())
                    .anchor(Align2::CENTER_BOTTOM, [0., -27.])
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .corner_radius(16.)
                            .fill(p.text)
                            .inner_margin(egui::Margin::symmetric(17, 8))
                            .show(ui, |ui| {
                                ui.label(title(message, 13.).color(p.paper));
                            });
                    });
            }
        }
    }

    fn recent(&mut self, ui: &mut Ui, side: usize) -> bool {
        let p = colors(ui);
        if self.preferences.recent.is_empty() && self.preferences.last_pair.is_none() {
            ui.vertical_centered(|ui| {
                ui.add_space(24.);
                ui.label(title("还没有最近文件", 16.));
                ui.label(RichText::new("打开过的工作簿会显示在这里。").color(p.muted));
                ui.add_space(32.);
            });
            return false;
        }
        if let Some(pair) = &self.preferences.last_pair {
            let names = pair_title(
                ui,
                &pair[0],
                &pair[1],
                &FontId::proportional(12.),
                ui.available_width() - 82.,
            );
            if recent_item(ui, Icon::History, "重新载入上次的两份文件", &names).clicked()
            {
                self.open_files(pair.to_vec(), None);
                return true;
            }
            ui.separator();
        }
        let mut target = side;
        ui.horizontal(|ui| {
            ui.label(RichText::new("将文件用作").color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                target = segments(ui, &["旧版本", "新版本"], side, 172.);
            });
        });
        if target != side {
            self.dialog = Some(Dialog::Recent(target));
        }
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt("recent")
            .max_height((ui.ctx().screen_rect().height() - 320.).clamp(110., 352.))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for path in &self.preferences.recent {
                    let name = file_name(path);
                    let folder = path.parent().unwrap_or(path).display().to_string();
                    if recent_item(ui, Icon::Grid, &name, &folder)
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        chosen = Some(path.clone());
                    }
                }
            });
        ui.separator();
        if ui
            .add(egui::Button::new(RichText::new("清空最近记录").color(p.red)).frame(false))
            .on_hover_text("只清除记录，原文件不会被删除")
            .clicked()
        {
            self.preferences.clear_history();
            self.remember_settings();
            self.flash("已清空最近记录");
            return true;
        }
        if let Some(path) = chosen {
            self.load(target, path);
            return true;
        }
        false
    }

    fn settings(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let previous = self.options.clone();
        let before = self.preferences.appearance;
        ui.horizontal(|ui| {
            ui.label(title("外观", 14.));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let themes = [Appearance::System, Appearance::Light, Appearance::Dark];
                let current = themes.iter().position(|&t| t == before).unwrap_or_default();
                let new = segments(ui, &["跟随系统", "浅色", "深色"], current, 258.);
                self.preferences.appearance = themes[new];
                if current != new {
                    apply_appearance(ui.ctx(), themes[new]);
                }
            });
        });
        ui.add_space(3.);
        ui.separator();
        ui.label(title("导出报告", 16.));
        ui.label(
            RichText::new("每次导出都会新建文件夹，保存全部差异和日志。")
                .color(p.muted)
                .size(13.),
        );
        ui.horizontal(|ui| {
            ui.label("保存到");
            let path = self.options.output.display().to_string();
            table_text(
                ui,
                (ui.available_width() - 90.).max(45.),
                32.,
                &path,
                p.secondary,
            );
            if ui.button("更改…").clicked() {
                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                    self.options.output = path;
                }
            }
        });
        toggle(ui, "保留新文件格式", &mut self.options.keep_format);
        toggle(ui, "用批注显示旧内容", &mut self.options.comments);
        ui.horizontal_wrapped(|ui| {
            ui.label("高亮颜色");
            ui.add_space(8.);
            for (name, hex) in [
                ("暖黄", "#FFF0BD"),
                ("浅绿", "#D6F0DF"),
                ("浅红", "#FBDDDD"),
                ("浅蓝", "#DCEBFF"),
            ] {
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                button_info(ui, &r, name);
                let chosen = self.options.color.eq_ignore_ascii_case(hex);
                let ink = if chosen {
                    p.blue
                } else if r.hovered() {
                    p.muted
                } else {
                    p.border
                };
                ui.painter()
                    .circle_filled(rect.center(), 11., highlight_color(hex));
                ui.painter().circle_stroke(
                    rect.center(),
                    if chosen { 14. } else { 11. },
                    Stroke::new(if chosen { 2_f32 } else { 1_f32 }, ink),
                );
                if chosen {
                    Icon::Check.draw(ui.painter(), rect.center(), 15., Color32::from_gray(48));
                }
                if r.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(name)
                    .clicked()
                {
                    self.options.color = hex.into();
                }
            }
            ui.add_space(4.);
            let [r, g, b, _] = highlight_color(&self.options.color).to_array();
            let mut rgb = [r, g, b];
            if ui
                .color_edit_button_srgb(&mut rgb)
                .on_hover_text("自定义颜色")
                .changed()
            {
                self.options.color = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
            }
            let color = ui.add(
                egui::TextEdit::singleline(&mut self.options.color)
                    .desired_width(86.)
                    .margin(egui::Margin::symmetric(10, 6))
                    .hint_text("#RRGGBB"),
            );
            ui.ctx()
                .accesskit_node_builder(color.id, |node| node.set_label("高亮颜色的十六进制值"));
        });
        if compare::parse_color(&self.options.color).is_err() {
            ui.colored_label(p.red, "请输入六位十六进制颜色，例如 #FFF0BD");
        }
        if before != self.preferences.appearance || previous != self.options {
            self.remember_settings();
        }
    }

    pub(super) fn has_row(&self) -> bool {
        self.selected
            .and_then(|i| self.page.rows.get(i))
            .is_some_and(|d| !matches!(d.kind, Kind::SheetAdded | Kind::SheetRemoved))
    }
    pub(super) fn show_row(&mut self) {
        let Some(diff) = self.selected.and_then(|i| self.page.rows.get(i)) else {
            return;
        };
        let Some(session) = &self.session else { return };
        match session
            .analysis
            .row_preview(&session.old, &session.new, diff)
        {
            Ok(row) => {
                self.dialog = Some(Dialog::Row {
                    preview: Arc::new(row),
                    focus_pending: true,
                })
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn row_dialog(&mut self, ui: &mut Ui, row: &analysis::RowPreview) {
        let p = colors(ui);
        let heading = |side: &str, number: Option<u32>| {
            number.map_or_else(
                || format!("{side} · 无此行"),
                |n| format!("{side} · 第 {n} 行"),
            )
        };
        let data_width = (ui.available_width() - 28. - 3. * ui.spacing().item_spacing.x).max(240.);
        let widths = [data_width * 0.23, data_width * 0.385, data_width * 0.385];
        let (left, right) = (
            heading("旧版本", row.old_row),
            heading("新版本", row.new_row),
        );
        ui.horizontal(|ui| {
            ui.add_space(8.);
            for (t, w) in ["列 / 字段", &left, &right].into_iter().zip(widths) {
                table_text(ui, w, 26., t, p.muted);
            }
        });
        ui.separator();
        let focus = row
            .fields
            .iter()
            .position(|f| f.column == row.focus)
            .unwrap_or_default();
        let capacity = ((ui.ctx().screen_rect().height() - 210.) / 40.)
            .clamp(3., 12.)
            .floor() as usize;
        let height = 40. * row.fields.len().min(capacity) as f32;
        let mut scroll = egui::ScrollArea::vertical()
            .min_scrolled_height(height)
            .max_height(height)
            .id_salt(("row", row.old_row, row.new_row, row.focus));
        if let Some(Dialog::Row { focus_pending, .. }) = &mut self.dialog {
            if std::mem::take(focus_pending) {
                scroll =
                    scroll.vertical_scroll_offset(focus.saturating_sub(capacity / 2) as f32 * 40.);
            }
        }
        ui.spacing_mut().item_spacing.y = 0.;
        scroll.show_rows(ui, 40., row.fields.len(), |ui, range| {
            for i in range {
                let f = &row.fields[i];
                let col = umya_spreadsheet::helper::coordinate::string_from_column_index(f.column);
                let label = if f.name.is_empty() {
                    col
                } else {
                    format!("{col}   {}", f.name)
                };
                let fill = if row.focus == f.column {
                    p.selected
                } else {
                    p.paper
                };
                egui::Frame::new()
                    .fill(fill)
                    .corner_radius(7.)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(8.);
                            table_text(
                                ui,
                                widths[0],
                                40.,
                                &label,
                                if row.focus == f.column {
                                    p.blue
                                } else {
                                    p.secondary
                                },
                            );
                            for (value, width, ink) in
                                [(&f.old, widths[1], p.red), (&f.new, widths[2], p.green)]
                            {
                                let text = if value.is_empty() { "—" } else { value };
                                let color = if value.is_empty() {
                                    p.muted
                                } else if f.kind.is_some() {
                                    ink
                                } else {
                                    p.text
                                };
                                table_text(ui, width, 40., text, color);
                            }
                        });
                    });
            }
        });
    }
    fn pairing(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        ui.label(
            RichText::new("勾选要对比的工作表。名称不同时，在下方重新指定配对。")
                .size(12.)
                .color(p.muted),
        );
        ui.horizontal(|ui| {
            if ui.button("恢复自动配对").clicked() {
                self.reset_pairs();
                self.changed();
            }
            for (label, value) in [("全选", true), ("全不选", false)] {
                if ui.add(egui::Button::new(label).frame(false)).clicked() {
                    for (_, s) in &mut self.pairs {
                        *s = value;
                    }
                    self.changed();
                }
            }
        });
        let mut changed = false;
        let mut remove = None;
        egui::ScrollArea::vertical()
            .id_salt("pair_list")
            .max_height(200.)
            .show(ui, |ui| {
                for (index, (pair, selected)) in self.pairs.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        let check = ui.checkbox(selected, "");
                        ui.ctx().accesskit_node_builder(check.id, |node| {
                            node.set_label(format!("对比 {}", pair.label()))
                        });
                        changed |= check.changed();
                        let width = ((ui.available_width() - 150.) / 2.).max(80.);
                        table_text(
                            ui,
                            width,
                            34.,
                            pair.old.as_deref().unwrap_or("（无）"),
                            p.text,
                        );
                        ui.label("→");
                        table_text(
                            ui,
                            width,
                            34.,
                            pair.new.as_deref().unwrap_or("（无）"),
                            p.text,
                        );
                        ui.label(
                            RichText::new(if pair.old.is_none() {
                                "新增"
                            } else if pair.new.is_none() {
                                "删除"
                            } else {
                                "已配对"
                            })
                            .color(p.muted),
                        );
                        if icon_button(ui, Icon::Close, "移除此配对").clicked() {
                            remove = Some(index);
                        }
                    });
                }
            });
        if let Some(index) = remove {
            self.pairs.remove(index);
            changed = true;
        }
        if changed {
            self.changed();
        }
        if let (Some(old), Some(new)) = (&self.old, &self.new) {
            let old_names = old.sheets();
            let new_names = new.sheets();
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                sheet_combo(ui, "旧版本工作表", &mut self.custom_old, &old_names);
                ui.label("→");
                sheet_combo(ui, "新版本工作表", &mut self.custom_new, &new_names);
                if ui
                    .button("应用配对")
                    .on_hover_text("替换下拉框所选工作表的原有配对")
                    .clicked()
                {
                    if self.custom_old.is_none() && self.custom_new.is_none() {
                        self.flash("请至少选择一侧工作表");
                    } else {
                        let pair = SheetPair {
                            old: self.custom_old.clone(),
                            new: self.custom_new.clone(),
                        };
                        self.pairs.retain(|(p, _)| {
                            !(pair.old.is_some() && p.old == pair.old
                                || pair.new.is_some() && p.new == pair.new)
                        });
                        self.pairs.push((pair, true));
                        self.changed();
                    }
                }
            });
        }
    }
}
fn sheet_combo(ui: &mut egui::Ui, id: &str, selected: &mut Option<String>, names: &[String]) {
    let current = selected.as_deref().unwrap_or("（无工作表）").to_string();
    let label = elide_middle(ui, &current, &FontId::proportional(13.), 155.);
    let r = egui::ComboBox::from_id_salt(id)
        .selected_text(label)
        .width(205.)
        .truncate()
        .show_ui(ui, |ui| {
            sheet_choice(ui, selected, None, "（无工作表）");
            for name in names {
                sheet_choice(ui, selected, Some(name.clone()), name);
            }
        })
        .response;
    ui.ctx()
        .accesskit_node_builder(r.id, |n| n.set_label(format!("{id}   {current}")));
    r.on_hover_text(format!("{id}   {current}"));
}

fn modal(name: &str, p: Palette) -> egui::Modal {
    egui::Modal::new(egui::Id::new(name))
        .backdrop_color(Color32::from_black_alpha(if p.dark { 125 } else { 60 }))
        .frame(
            egui::Frame::new()
                .fill(p.paper)
                .stroke(Stroke::new(1_f32, p.line))
                .shadow(shadow(12, 44, Color32::from_black_alpha(60)))
                .inner_margin(22.)
                .corner_radius(19.),
        )
}

fn recent_item(ui: &mut Ui, icon: Icon, name: &str, hint: &str) -> egui::Response {
    let p = colors(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 55.), Sense::click());
    button_info(ui, &r, name);
    focus_ring(ui, &r, 9.);
    let painter = ui.painter();
    if r.hovered() {
        painter.rect_filled(rect, 9., p.hover);
    }
    let color = if matches!(icon, Icon::History) {
        p.blue
    } else {
        p.green
    };
    let center = rect.left_center() + vec2(24., 0.);
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::splat(32.)),
        8.,
        p.wash(color),
    );
    icon.draw(painter, center, 20., color);
    let text = Rect::from_min_size(rect.min + vec2(51., 6.), vec2(rect.width() - 82., 22.));
    let name = elide_middle(ui, name, &medium(14.), text.width());
    line_text(painter, text, &name, medium(14.), p.text, Align::Min);
    line_text(
        painter,
        text.translate(vec2(0., 20.)),
        hint,
        FontId::proportional(12.),
        p.muted,
        Align::Min,
    );
    Icon::Next.draw(painter, rect.right_center() - vec2(13., 0.), 15., p.muted);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn toggle(ui: &mut Ui, label: &str, on: &mut bool) {
    let p = colors(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label)
    });
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time(r.id, *on, 0.12);
    let rail = Rect::from_center_size(rect.right_center() - vec2(20., 0.), vec2(40., 24.));
    let paint = ui.painter();
    paint.text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.),
        p.text,
    );
    paint.rect_filled(rail, 12., p.border.lerp_to_gamma(PRIMARY, t));
    let thumb = rail.left_center() + vec2(12. + 16. * t, 0.);
    paint.circle_filled(thumb + vec2(0., 1.), 10., Color32::from_black_alpha(24));
    paint.circle_filled(thumb, 10., Color32::WHITE);
    if r.has_focus() {
        paint.rect_stroke(
            rail.expand(2.),
            14.,
            Stroke::new(2_f32, p.blue),
            StrokeKind::Outside,
        );
    }
}

fn shortcuts(ui: &mut Ui) {
    let p = colors(ui);
    let is_mac = cfg!(target_os = "macos");
    for (name, mac, pc) in [
        ("选择文件", "⌘ O", "Ctrl O"),
        ("开始对比", "⌘ Return", "Ctrl Enter"),
        ("搜索差异", "⌘ F", "Ctrl F"),
        ("查看首条搜索结果", "Return", "Enter"),
        ("上一条 / 下一条", "↑  ↓", "↑  ↓"),
        ("翻页", "Page Up / Page Down", "Page Up / Page Down"),
        ("首页 / 末页", "Home / End", "Home / End"),
        ("整行对照", "空格", "空格"),
        ("导出完整报告", "⌘ E", "Ctrl E"),
        ("偏好设置", "⌘ ,", "Ctrl ,"),
        ("键盘快捷键", "⌘ /", "Ctrl /"),
        ("关闭弹窗、退出搜索或关闭详情", "Esc", "Esc"),
    ] {
        ui.horizontal(|ui| {
            ui.label(name);
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                egui::Frame::new()
                    .corner_radius(6.)
                    .fill(p.inset)
                    .inner_margin(egui::Margin::symmetric(9, 3))
                    .show(ui, |ui| {
                        ui.label(title(if is_mac { mac } else { pc }, 12.).color(p.secondary));
                    });
            });
        });
    }
}
