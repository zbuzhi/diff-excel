mod table;
use super::*;
use diff_excel::compare::Difference;
use egui::{pos2, vec2, Align, Align2, FontId, Layout, Rect, Sense, Ui};
use table::{short_sheet, value_job, Columns, SheetScope, ValueLayout};

impl Desktop {
    pub(super) fn result_header(&mut self, ui: &mut Ui) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let p = colors(ui);
        ui.horizontal(|ui| {
            ui.set_height(68.);
            let back = if session.example {
                "退出示例"
            } else {
                "返回文件设置"
            };
            if icon_button(ui, Icon::Back, back).clicked() {
                self.back();
                return;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let action = if self.stale() {
                    "导出上次结果"
                } else if self.filtered() {
                    "导出完整报告"
                } else if self.report.is_some() {
                    "重新导出"
                } else {
                    "导出报告"
                };
                let width = if action.chars().count() > 4 {
                    140.
                } else {
                    112.
                };
                if primary(ui, action, Some(Icon::Export), "", vec2(width, 36.))
                    .on_hover_text("导出 Excel 和日志，包含全部差异。筛选仅影响预览。")
                    .clicked()
                {
                    self.export();
                }
                ui.add_space(5.);
                self.tools(ui);
                if let Some(report) = &self.report {
                    if icon_button(ui, Icon::Folder, "打开报告所在文件夹").clicked() {
                        if let Some(folder) = report.excel.parent() {
                            if let Err(e) = open::that(folder) {
                                self.error = Some(e.to_string());
                            }
                        }
                    }
                    if link(ui, Icon::Grid, "打开报告", p.blue)
                        .on_hover_text(report.excel.display().to_string())
                        .clicked()
                    {
                        if let Err(e) = open::that(&report.excel) {
                            self.error = Some(format!("无法打开报告：{e}"));
                        }
                    }
                }
                let description = if self.stale() {
                    "上次结果   ·   文件或设置已更改，返回后可重新对比".to_owned()
                } else {
                    session_description(&session)
                };
                let (mut rect, r) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::hover());
                let text = format!(
                    "{}   →   {}\n{description}",
                    session.old.path.display(),
                    session.new.path.display()
                );
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &text));
                r.on_hover_text(text);
                let top = rect.center().y;
                if session.example {
                    let tag = Rect::from_min_size(pos2(rect.left(), top - 22.), vec2(40., 21.));
                    ui.painter().rect_filled(tag, 6., p.selected);
                    ui.painter().text(
                        tag.center(),
                        Align2::CENTER_CENTER,
                        "示例",
                        medium(12.),
                        p.blue,
                    );
                    rect.min.x += 49.;
                }
                let mut heading = rect;
                heading.max.y = top + 3.;
                let files = pair_title(
                    ui,
                    &session.old.path,
                    &session.new.path,
                    &medium(16.),
                    heading.width(),
                );
                line_text(
                    ui.painter(),
                    heading,
                    &files,
                    medium(16.),
                    p.text,
                    Align::Min,
                );
                rect.min.y = top + 3.;
                if session.example {
                    rect.min.x -= 49.;
                }
                line_text(
                    ui.painter(),
                    rect,
                    &description,
                    FontId::proportional(12.5),
                    if self.stale() { p.red } else { p.secondary },
                    Align::Min,
                );
            });
        });
    }

    fn filtered(&self) -> bool {
        self.query.kind != 0 || self.query.sheet.is_some() || !self.query.text.is_empty()
    }

    pub(super) fn refresh_filter(&mut self, debounce: bool) {
        // One bookmark for the whole filtering session. Typing another letter,
        // changing a tab or finding no matches must not overwrite it.
        if self.filtered() {
            let origin = self.unfiltered.get_or_insert(ListPosition {
                offset: self.query.offset,
                selected: self.selected,
                scroll_y: self.scroll_y,
            });
            self.query.offset = 0;
            let inspect = self.selected.is_some()
                || self.select_after_query.is_some()
                || (self.page.total == 0 && origin.selected.is_some());
            self.select_after_query = inspect.then_some(PageTarget::First);
        } else if let Some(pos) = self.unfiltered.take() {
            self.query.offset = pos.offset;
            self.select_after_query = Some(PageTarget::Restore(pos));
        }
        self.schedule_query(debounce);
    }

    pub(super) fn filters(&mut self, ui: &mut Ui) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let analysis = &session.analysis;
        let counts = if self.query.sheet.is_none() && self.query.text.is_empty() {
            analysis.summary.clone()
        } else {
            self.page.counts.clone()
        };
        let before = self.query.clone();
        let mut open_first = false;
        ui.horizontal(|ui| {
            ui.set_height(52.);
            let p = colors(ui);
            let multi = analysis.pairs.len() > 1;
            let compact = ui.available_width() < 880.;
            ui.spacing_mut().item_spacing.x = if compact { 3. } else { 9. };
            let max_width = ((ui.available_width() - if multi { 341. } else { 226. }) / 4.
                - ui.spacing().item_spacing.x)
                .max(65.);
            for (i, (label, count, ink)) in [
                ("全部", counts.total, p.blue),
                ("新增", counts.added, p.green),
                ("删除", counts.removed, p.red),
                ("修改", counts.modified, p.blue),
            ]
            .into_iter()
            .enumerate()
            {
                if filter_tab(ui, label, count, ink, i == self.query.kind, max_width) {
                    self.query.kind = i;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let reset = self.query.kind != 0 || self.query.sheet.is_some();
                let reserve = if multi { 153. } else { 0. } + if reset { 44. } else { 0. };
                let width = (ui.available_width() - reserve).clamp(128., 272.);
                open_first = search_field(ui, &mut self.query.text, width);
                if multi {
                    let title = self
                        .query
                        .sheet
                        .as_deref()
                        .map(short_sheet)
                        .unwrap_or("全部工作表")
                        .to_string();
                    let filter = egui::ComboBox::from_id_salt("sheet_filter")
                        .width(140.)
                        .truncate()
                        .selected_text(elide_middle(ui, &title, &FontId::proportional(13.), 95.))
                        .show_ui(ui, |ui| {
                            sheet_choice(ui, &mut self.query.sheet, None, "全部工作表");
                            for (pair, stats) in analysis.pairs.iter().zip(&analysis.sheets) {
                                let label = pair.label();
                                let choice = format!(
                                    "{}   ·   {}",
                                    short_sheet(&label),
                                    stats.changes.total
                                );
                                sheet_choice(ui, &mut self.query.sheet, Some(label), choice)
                                    .on_hover_text(format!(
                                        "新增 {}    删除 {}    修改 {}",
                                        stats.changes.added,
                                        stats.changes.removed,
                                        stats.changes.modified
                                    ));
                            }
                        });
                    ui.ctx().accesskit_node_builder(filter.response.id, |n| {
                        n.set_label(format!("工作表筛选  {title}"))
                    });
                    filter.response.on_hover_text(title);
                }
                if reset && icon_button(ui, Icon::Close, "清除全部筛选").clicked() {
                    self.query = Query::default();
                }
            });
        });
        if before != self.query {
            self.refresh_filter(before.text != self.query.text && !self.query.text.is_empty());
        }
        if open_first {
            if self.querying {
                self.select_after_query = Some(PageTarget::First);
                if self.query_due.is_some() {
                    self.run_query();
                }
            } else if !self.page.rows.is_empty() {
                self.selected = Some(0);
                self.scroll_selected = true;
            }
        }
    }

    pub(super) fn results(&mut self, ui: &mut Ui) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let p = colors(ui);
        ui.spacing_mut().item_spacing.y = 0.;
        if !self.querying && self.page.rows.is_empty() {
            self.empty_results(ui, session.analysis.summary.total);
            return;
        }
        let scope = SheetScope::new(&session.analysis, self.query.sheet.as_deref());
        let columns = Columns::header(ui, scope, &mut self.split);
        let height = (ui.available_height() - 43.).max(64.);
        // At the top of a page the last visible row should be fully readable.
        let row_height = height / (height / 50.).round().max(1.);
        let mut scroll = egui::ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, false])
            .id_salt("difference_table");
        if let Some(top) = self.scroll_to.take() {
            self.scroll_y = top;
            scroll = scroll.vertical_scroll_offset(top);
        }
        // A row outside the virtual window cannot scroll itself into view.
        if std::mem::take(&mut self.scroll_selected) {
            if let Some(i) = self.selected {
                let pos = i as f32 * row_height;
                let top = self.scroll_y.clamp(pos + row_height - height, pos);
                scroll = scroll.vertical_scroll_offset(top);
            }
        }
        let output = scroll.show_rows(ui, row_height, self.page.rows.len(), |ui, range| {
            if self.querying {
                ui.disable();
            }
            for i in range {
                let diff = &self.page.rows[i];
                let (rect, r) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::click());
                let selected = self.selected == Some(i);
                r.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::Button,
                        ui.is_enabled(),
                        selected,
                        format!(
                            "{}  {}  {}  {}  {}  {} → {}",
                            diff.kind.label(),
                            short_sheet(&diff.sheet),
                            diff.alignment.as_ref().map_or("", |a| &a.key),
                            diff.alignment.as_ref().map_or("", |a| &a.column),
                            diff.location(),
                            diff.old,
                            diff.new
                        ),
                    )
                });
                if selected || r.hovered() {
                    ui.painter()
                        .rect_filled(rect, 0., if selected { p.selected } else { p.hover });
                }
                if selected {
                    ui.painter().rect_filled(
                        Rect::from_min_size(rect.min, vec2(3., rect.height())),
                        0.,
                        p.blue,
                    );
                }
                columns.paint(ui, rect, diff, scope);
                focus_ring(ui, &r, 0.);
                rule(ui, rect);
                let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                if r.clicked() {
                    self.selected = Some(i);
                }
                if r.double_clicked() && self.has_row() {
                    self.show_row();
                }
            }
        });
        self.scroll_y = output.state.offset.y;
        self.footer(ui);
    }

    fn empty_results(&mut self, ui: &mut Ui, total: usize) {
        let p = colors(ui);
        ui.vertical_centered(|ui| {
            ui.add_space(((ui.available_height() - 155.) * 0.42).max(8.));
            let (rect, _) = ui.allocate_exact_size(vec2(58., 58.), Sense::hover());
            let (icon, ink, heading, hint) = if self.error.is_some() {
                (
                    Icon::Close,
                    p.red,
                    "无法显示结果",
                    "请检查上方的错误提示。".to_owned(),
                )
            } else if total == 0 {
                (
                    Icon::Check,
                    p.green,
                    "没有发现差异",
                    "所选工作表的内容一致。".to_owned(),
                )
            } else {
                (
                    Icon::Search,
                    p.blue,
                    "没有匹配的差异",
                    format!("本次有 {total} 处差异，试试其他关键词或筛选条件。"),
                )
            };
            ui.painter().circle_filled(rect.center(), 29., p.wash(ink));
            icon.draw(ui.painter(), rect.center(), 29., ink);
            ui.add_space(16.);
            ui.label(title(heading, 20.));
            ui.add_space(6.);
            ui.label(RichText::new(hint).color(p.secondary));
            ui.add_space(16.);
            if self.filtered() {
                if ui.button("清除筛选").clicked() {
                    self.query = Query::default();
                    self.refresh_filter(false);
                }
            } else if ui.button("返回文件设置").clicked() {
                self.back();
            }
        });
    }

    fn footer(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let (current, pages) = (self.page_number(), self.page_count());
        let line = ui.cursor().top();
        ui.painter()
            .hline(ui.max_rect().x_range(), line, Stroke::new(1_f32, p.line));
        ui.horizontal(|ui| {
            ui.set_height(42.);
            ui.add_space(20.);
            if self.querying {
                ui.add(egui::Spinner::new().size(15.).color(p.blue));
                ui.label(RichText::new("正在查找…").color(p.secondary).size(12.));
            } else {
                let text = if pages > 1 {
                    format!(
                        "{}–{}   /   共 {} 处差异",
                        self.query.offset + 1,
                        self.query.offset + self.page.rows.len(),
                        self.page.total
                    )
                } else {
                    format!("共 {} 处差异", self.page.total)
                };
                ui.label(RichText::new(text).color(p.secondary).size(12.5));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(15.);
                if pages == 1 {
                    if ui.available_width() > 200. {
                        let hint = if self.has_row() {
                            "↑ ↓  切换差异      空格  整行对照"
                        } else {
                            "↑ ↓  切换差异"
                        };
                        ui.label(RichText::new(hint).size(12.).color(p.muted));
                    }
                    return;
                }
                if ui
                    .add_enabled_ui(!self.querying && current < pages, |ui| {
                        icon_button(ui, Icon::Next, "下一页")
                    })
                    .inner
                    .clicked()
                {
                    self.go_to_page(current + 1, None);
                }
                ui.label(RichText::new(format!("/  {pages}")).color(p.muted));
                let mut page = current;
                if ui
                    .add_enabled(
                        !self.querying,
                        egui::DragValue::new(&mut page)
                            .range(1..=pages)
                            .speed(0.2)
                            .update_while_editing(false),
                    )
                    .on_hover_text("点击输入页码，按 Enter 跳转")
                    .changed()
                {
                    self.go_to_page(page, None);
                }
                if ui
                    .add_enabled_ui(!self.querying && current > 1, |ui| {
                        icon_button(ui, Icon::Back, "上一页")
                    })
                    .inner
                    .clicked()
                {
                    self.go_to_page(current - 1, None);
                }
            });
        });
    }

    pub(super) fn details(&mut self, ui: &mut Ui) {
        let p = colors(ui);
        let Some(index) = self.selected else {
            if self.querying {
                ui.centered_and_justified(|ui| {
                    ui.spinner();
                });
            }
            return;
        };
        let item = self.query.offset + index + 1;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            ui.label(title("差异详情", 16.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Close, "关闭详情").clicked() {
                    self.selected = None;
                }
                if ui
                    .add_enabled_ui(item < self.page.total, |ui| {
                        icon_button(ui, Icon::Down, "下一处差异")
                    })
                    .inner
                    .clicked()
                {
                    self.navigate(1);
                }
                if ui
                    .add_enabled_ui(item > 1, |ui| icon_button(ui, Icon::Up, "上一处差异"))
                    .inner
                    .clicked()
                {
                    self.navigate(-1);
                }
            });
        });
        let Some(index) = self.selected else { return };
        let item = self.query.offset + index + 1;
        let Some(diff) = self.page.rows.get(index).cloned() else {
            return;
        };
        let Some(session) = self.session.clone() else {
            return;
        };
        let scope = SheetScope::new(&session.analysis, Some(&diff.sheet));
        let compact = ui.available_height() < 530.;
        if compact {
            ui.spacing_mut().item_spacing.y = 4.;
        } else {
            ui.add_space(6.);
        }
        ui.separator();
        if !compact {
            ui.add_space(6.);
        }
        let has_row = self.has_row();
        let height = (ui.available_height()
            - if has_row {
                44. + 2. * ui.spacing().item_spacing.y
            } else {
                0.
            })
        .max(64.);
        egui::ScrollArea::vertical()
            .min_scrolled_height(height)
            .max_height(height)
            .auto_shrink([false, false])
            .id_salt(("detail", self.query_epoch, item))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let ink = p.kind(&diff.kind);
                    let label = if diff.reason == "内容变化" || diff.reason == diff.kind.label()
                    {
                        diff.kind.label()
                    } else {
                        &diff.reason
                    };
                    ui.label(title(label, 13.).color(ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{item}  /  {}", self.page.total))
                                .size(12.5)
                                .color(p.muted),
                        );
                    });
                });
                let field = diff
                    .alignment
                    .as_ref()
                    .map(|a| a.column.as_str())
                    .filter(|s| !s.is_empty());
                let loc = diff.location();
                let heading = field.unwrap_or_else(|| {
                    if !has_row {
                        if diff.new.is_empty() {
                            &diff.old
                        } else {
                            &diff.new
                        }
                    } else if loc.is_empty() {
                        short_sheet(&diff.sheet)
                    } else {
                        &loc
                    }
                });
                ui.add(
                    egui::Label::new(title(heading, 22.))
                        .wrap()
                        .selectable(true),
                );
                let sheet = short_sheet(&diff.sheet);
                let caption = if field.is_some() {
                    format!("{sheet}   ·   {loc}")
                } else {
                    sheet.to_owned()
                };
                if caption != heading {
                    ui.add(
                        egui::Label::new(RichText::new(caption).size(13.).color(p.secondary))
                            .wrap()
                            .selectable(true),
                    );
                }
                if let Some(a) = &diff.alignment {
                    ui.add_space(3.);
                    ui.horizontal(|ui| {
                        let key = scope.key(&a.key);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, Icon::Search, "搜索这个主键").clicked() {
                                self.query.kind = 0;
                                self.query.text = key.to_owned();
                                self.query.sheet =
                                    (session.analysis.pairs.len() > 1).then(|| diff.sheet.clone());
                                self.refresh_filter(false);
                            }
                            if compact
                                && key.chars().count() <= 12
                                && scope.key_name.chars().count() <= 6
                            {
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(scope.key_name).size(12.).color(p.muted),
                                    );
                                    ui.add(
                                        egui::Label::new(title(key, 14.))
                                            .selectable(true)
                                            .truncate(),
                                    );
                                });
                                return;
                            }
                            ui.allocate_ui_with_layout(
                                ui.available_size_before_wrap(),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(scope.key_name).size(12.).color(p.muted),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(title(key, 14.)).selectable(true).wrap(),
                                    );
                                },
                            );
                        });
                    });
                }
                ui.add_space(if compact { 4. } else { 11. });
                self.value_blocks(ui, &diff, compact);
                if diff.old_type == "n" && diff.new_type == "n" {
                    if let Some(change) = numeric_change(&diff.old, &diff.new) {
                        ui.label(title(format!("数值变化   {change}"), 14.).color(p.blue))
                            .on_hover_text("新值减去旧值。旧值为正时显示变化百分比。");
                        ui.add_space(3.);
                    }
                }
                if diff
                    .alignment
                    .as_ref()
                    .is_some_and(|a| a.new_cell.is_none())
                {
                    ui.label(
                        RichText::new("整行已删除，导出时会保存在单独的工作表中。")
                            .color(p.secondary)
                            .size(12.),
                    );
                }
            });
        if has_row {
            ui.separator();
            ui.horizontal(|ui| {
                if link(ui, Icon::Rows, "整行对照", p.blue).clicked() {
                    self.show_row();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("空格").size(12.).color(p.muted));
                });
            });
        }
    }
    fn value_blocks(&mut self, ui: &mut Ui, diff: &Difference, compact: bool) {
        let p = colors(ui);
        for (label, value, other, kind, ink, icon) in [
            (
                "旧内容",
                &diff.old,
                &diff.new,
                &diff.old_type,
                p.red,
                Icon::Minus,
            ),
            (
                "新内容",
                &diff.new,
                &diff.old,
                &diff.new_type,
                p.green,
                Icon::Plus,
            ),
        ] {
            let long = value.chars().nth(72).is_some() || value.lines().nth(4).is_some();
            let id = ui.make_persistent_id(("expand", self.query_epoch, self.selected, label));
            let mut expanded = long && ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default());
            egui::Frame::new()
                .fill(p.canvas)
                .corner_radius(12.)
                .inner_margin(egui::Margin::symmetric(14, if compact { 5 } else { 10 }))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.;
                        let (rect, _) = ui.allocate_exact_size(vec2(16., 16.), Sense::hover());
                        ui.painter().circle_filled(rect.center(), 8., p.wash(ink));
                        icon.draw(ui.painter(), rect.center(), 14., ink);
                        ui.label(title(label, 13.).color(p.secondary));
                        if diff.reason == "类型变化" {
                            ui.label(RichText::new(type_label(kind)).size(12.).color(p.muted));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !value.is_empty()
                                && icon_button(ui, Icon::Copy, &format!("复制{label}")).clicked()
                            {
                                ui.ctx().copy_text(value.to_owned());
                                self.flash(format!("{label}已复制"));
                            }
                            if long {
                                let action = if expanded { "收起" } else { "展开全文" };
                                if ui
                                    .link(RichText::new(action).size(12.).color(p.blue))
                                    .clicked()
                                {
                                    expanded = !expanded;
                                    ui.data_mut(|d| d.insert_temp(id, expanded));
                                }
                            }
                        });
                    });
                    if value.is_empty() {
                        ui.label(RichText::new("（空）").color(p.muted));
                    } else if kind == "n" && value.parse::<f64>().is_ok() {
                        ui.add(egui::Label::new(title(value, 21.)).wrap().selectable(true));
                    } else {
                        ui.add(
                            egui::Label::new(value_job(
                                value,
                                other,
                                p,
                                ink,
                                if long && !expanded {
                                    ValueLayout::Excerpt
                                } else {
                                    ValueLayout::Full
                                },
                            ))
                            .wrap()
                            .selectable(true),
                        );
                    }
                    ui.add_space(if compact { 2. } else { 7. });
                });
            ui.add_space(3.);
        }
    }
}

fn session_description(session: &Session) -> String {
    let a = &session.analysis;
    let sheets = if a.pairs.len() == 1 {
        short_sheet(&a.pairs[0].label()).to_owned()
    } else {
        format!("{} 组工作表", a.pairs.len())
    };
    let Some(key) = &a.key else {
        let time = match a.elapsed.as_millis() {
            0 => "不到 1 毫秒".to_owned(),
            n @ 1..=999 => format!("{n} 毫秒"),
            _ => format!("{:.2} 秒", a.elapsed.as_secs_f64()),
        };
        return format!("{sheets}   ·   按坐标对比   ·   用时 {time}");
    };
    let mut total = diff_excel::alignment::RowSummary::default();
    for row in a.sheets.iter().filter_map(|s| s.rows.as_ref()) {
        total.matched += row.matched;
        total.moved += row.moved;
        total.added += row.added;
        total.removed += row.removed;
    }
    let target = if a.pairs.len() > 1 {
        key.sheet().map(|s| format!("{s} ")).unwrap_or_default()
    } else {
        String::new()
    };
    format!("{sheets}   ·   {target}主键 {}   ·   匹配 {} 行，其中 {} 行移位   ·   新增 {} 行，删除 {} 行",key.columns(),total.matched,total.moved,total.added,total.removed)
}

fn filter_tab(
    ui: &mut Ui,
    label: &str,
    count: usize,
    ink: Color32,
    selected: bool,
    max_width: f32,
) -> bool {
    let p = colors(ui);
    let count = count.to_string();
    let badge = ui.painter().layout_no_wrap(count.clone(), medium(12.), ink);
    let width = (badge.size().x + 15.).max(25.);
    let (rect, r) = ui.allocate_exact_size(vec2((width + 58.).min(max_width), 52.), Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Button,
            ui.is_enabled(),
            selected,
            format!("{label} {count}"),
        )
    });
    let paint = ui.painter();
    if r.hovered() && !selected {
        paint.rect_filled(rect.shrink2(vec2(0., 8.)), 8., p.hover);
    }
    if selected {
        let line = Rect::from_min_max(
            rect.left_bottom() + vec2(5., -3.),
            rect.right_bottom() - vec2(5., 0.),
        );
        paint.rect_filled(line, 2., ink);
    }
    let x = rect.left() + 9.;
    let y = rect.center().y - 1.;
    paint.text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        label,
        medium(14.),
        if selected { ink } else { p.secondary },
    );
    let chip = Rect::from_min_size(
        pos2(x + 35., y - 10.),
        vec2((rect.width() - 50.).min(width), 20.),
    );
    paint.rect_filled(chip, 7., p.wash(ink));
    line_text(paint, chip, &count, medium(12.), ink, Align::Center);
    focus_ring(ui, &r, 6.);
    r.on_hover_text(format!("{label} {count} 处差异"))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn search_field(ui: &mut Ui, text: &mut String, width: f32) -> bool {
    let p = colors(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.), Sense::hover());
    let id = egui::Id::new("search");
    let focused = ui.memory(|m| m.has_focus(id));
    ui.painter().rect_filled(rect, 9., p.inset);
    if focused {
        ui.painter().rect_stroke(
            rect,
            9.,
            Stroke::new(1.5_f32, p.blue),
            egui::StrokeKind::Inside,
        );
    }
    Icon::Search.draw(
        ui.painter(),
        rect.left_center() + vec2(17., 0.),
        18.,
        p.muted,
    );
    let hint = if width >= 230. {
        "搜索位置、内容或主键"
    } else {
        "搜索差异"
    };
    let r = ui.put(
        rect,
        egui::TextEdit::singleline(text)
            .frame(false)
            .id(id)
            .desired_width(width - 62.)
            .margin(egui::Margin {
                left: 32,
                right: 30,
                top: 7,
                bottom: 7,
            })
            .hint_text(RichText::new(hint).color(p.muted)),
    );
    ui.ctx()
        .accesskit_node_builder(r.id, |node| node.set_label("搜索差异"));
    if !text.is_empty() {
        let close = Rect::from_center_size(rect.right_center() - vec2(16., 0.), Vec2::splat(27.));
        let clear = ui.interact(close, id.with("clear"), Sense::click());
        button_info(ui, &clear, "清除搜索");
        focus_ring(ui, &clear, 8.);
        ui.painter().circle_filled(
            close.center(),
            7.,
            if clear.hovered() {
                p.secondary
            } else {
                p.muted
            },
        );
        Icon::Close.draw(ui.painter(), close.center(), 13., p.paper);
        if clear
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            text.clear();
            r.request_focus();
        }
    } else if !focused && width >= 170. {
        let shortcut = if cfg!(target_os = "macos") {
            "⌘F"
        } else {
            "Ctrl F"
        };
        ui.painter().text(
            rect.right_center() - vec2(10., 0.),
            Align2::RIGHT_CENTER,
            shortcut,
            FontId::proportional(12.),
            p.muted,
        );
    }
    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

// Display only. Keep exact comparison semantics, and never interpret a
// formula, number-like text, or a missing value as a numeric operand.
fn numeric_change(old: &str, new: &str) -> Option<String> {
    let old = old.parse::<f64>().ok()?;
    let delta = new.parse::<f64>().ok()? - old;
    if !delta.is_finite() || delta == 0. {
        return None;
    }
    let signed = |n: f64, decimals: usize| {
        if (0.000001..1e12).contains(&n.abs()) {
            format!("{n:+.decimals$}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        } else {
            format!("{n:+.5e}")
        }
    };
    let mut text = signed(delta, 6);
    if old > 0. {
        let percent = delta / old * 100.;
        if percent.is_finite() && percent != 0. {
            text.push_str(&format!(
                "  ({}%)",
                signed(percent, if percent.abs() < 0.01 { 6 } else { 2 })
            ));
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::numeric_change;

    #[test]
    fn number_changes_skip_formulas_and_undefined_percentages() {
        assert_eq!(
            numeric_change("1500", "1800").as_deref(),
            Some("+300  (+20%)")
        );
        assert_eq!(
            numeric_change("0.3", "0.15").as_deref(),
            Some("-0.15  (-50%)")
        );
        assert_eq!(numeric_change("0", "1").as_deref(), Some("+1"));
        assert_eq!(
            numeric_change("29", "12.5").as_deref(),
            Some("-16.5  (-56.9%)")
        );
        assert_eq!(numeric_change("-3", "-4").as_deref(), Some("-1"));
        assert!(numeric_change("0", "1e-8").unwrap().contains("e-8"));
        for old in ["", "1", "NaN", "=A1 [缓存值：2]"] {
            assert!(numeric_change(old, "1").is_none());
        }
    }
}
