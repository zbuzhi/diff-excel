mod components;
mod dialogs;
mod result_view;
mod setup_view;
mod theme;

use anyhow::Result;
use components::*;
use diff_excel::{
    alignment::RowKey,
    analysis::{self, Analysis, Cancellation, Page, Query},
    cli::Args,
    compare::{self, Kind, Options, Report},
    preferences::{self, Appearance, Preferences},
    workbook::{match_all, SheetPair, Workbook},
};
use eframe::egui::{self, Color32, FontFamily, RichText, Stroke, Vec2};
use std::{
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

use theme::*;

pub fn run(args: Args) -> Result<()> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png"))?;
    let mut gpu = eframe::egui_wgpu::WgpuSetupCreateNew::default();
    // Do not fall back to the OpenGL stack responsible for Windows issue #4.
    #[cfg(target_os = "windows")]
    {
        gpu.instance_descriptor.backends =
            eframe::wgpu::Backends::DX12 | eframe::wgpu::Backends::VULKAN;
    }
    #[cfg(target_os = "macos")]
    {
        gpu.instance_descriptor.backends = eframe::wgpu::Backends::METAL;
    }
    if args.software {
        gpu.native_adapter_selector = Some(Arc::new(|adapters, surface| {
            adapters
                .iter()
                .find(|adapter| {
                    adapter.get_info().device_type == eframe::wgpu::DeviceType::Cpu
                        && surface.is_none_or(|s| adapter.is_surface_supported(s))
                })
                .cloned()
                .ok_or_else(|| "没有可用的软件图形适配器，请改用 --headless 模式".to_owned())
        }));
    }
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1160., 810.])
            .with_min_inner_size([820., 610.]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            wgpu_setup: gpu.into(),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "Diff Excel",
        native,
        Box::new(move |cc| {
            setup(&cc.egui_ctx);
            Ok(Box::new(Desktop::new(args, cc.egui_ctx.clone())))
        }),
    )
    .map_err(|e| anyhow::anyhow!("无法创建窗口：{e}"))
}

#[derive(Clone, Debug)]
enum Dialog {
    Recent(usize),
    Preferences,
    Shortcuts,
    Pairing,
    Row {
        preview: Arc<analysis::RowPreview>,
        focus_pending: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct ListPosition {
    offset: usize,
    selected: Option<usize>,
    scroll_y: f32,
}

#[derive(Clone, Copy, Debug)]
enum PageTarget {
    First,
    Last,
    Restore(ListPosition),
}

struct Session {
    example: bool,
    old: Arc<Workbook>,
    new: Arc<Workbook>,
    analysis: Analysis,
    revision: u64,
}
enum Event {
    Loaded(usize, u64, std::result::Result<Box<Workbook>, String>),
    Progress(String),
    Analyzed(std::result::Result<Arc<Session>, String>),
    Exported(std::result::Result<Report, String>),
    Queried(u64, std::result::Result<Page, String>),
}
struct Desktop {
    old: Option<Arc<Workbook>>,
    new: Option<Arc<Workbook>>,
    pairs: Vec<(SheetPair, bool)>,
    custom_old: Option<String>,
    custom_new: Option<String>,
    key_input: setup_view::KeyInput,
    options: Options,
    preferences: Preferences,
    config: PathBuf,
    preference_due: Option<Instant>,
    session: Option<Arc<Session>>,
    report: Option<Report>,
    revision: u64,
    loading: [bool; 2],
    generations: [u64; 2],
    load_cancelled: [bool; 2],
    file_errors: [Option<String>; 2],
    pending: [Option<PathBuf>; 2],
    working: bool,
    exporting: bool,
    cancellation: Cancellation,
    query_cancel: Cancellation,
    query: Query,
    query_epoch: u64,
    query_due: Option<Instant>,
    querying: bool,
    page: Page,
    selected: Option<usize>,
    select_after_query: Option<PageTarget>,
    unfiltered: Option<ListPosition>,
    scroll_y: f32,
    scroll_to: Option<f32>,
    scroll_selected: bool,
    split: f32,
    view_results: bool,
    dialog: Option<Dialog>,
    feedback: Option<(String, Instant)>,
    operation_started: Instant,
    error: Option<String>,
    status: String,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    context: egui::Context,
}
impl Desktop {
    fn new(args: Args, context: egui::Context) -> Self {
        let config = preferences::config_path();
        let preferences = Preferences::load(&config);
        apply_appearance(&context, preferences.appearance);
        let options = Options {
            output: args
                .output
                .clone()
                .unwrap_or_else(|| preferences.output.clone()),
            keep_format: if args.no_format {
                false
            } else {
                preferences.keep_format
            },
            comments: if args.no_comments {
                false
            } else {
                preferences.comments
            },
            color: args
                .color
                .clone()
                .unwrap_or_else(|| preferences.color.clone()),
        };
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            old: None,
            new: None,
            pairs: Vec::new(),
            custom_old: None,
            custom_new: None,
            key_input: setup_view::KeyInput::new(&args),
            options,
            preferences,
            config,
            preference_due: None,
            session: None,
            report: None,
            revision: 0,
            loading: [false; 2],
            generations: [0; 2],
            load_cancelled: [false; 2],
            file_errors: [None, None],
            pending: [None, None],
            working: false,
            exporting: false,
            cancellation: Cancellation::default(),
            query_cancel: Cancellation::default(),
            query: Query::default(),
            query_epoch: 0,
            query_due: None,
            querying: false,
            page: Page::default(),
            selected: None,
            select_after_query: None,
            unfiltered: None,
            scroll_y: 0.,
            scroll_to: None,
            scroll_selected: false,
            split: 0.5,
            view_results: false,
            dialog: None,
            feedback: None,
            operation_started: Instant::now(),
            error: None,
            status: String::new(),
            tx,
            rx,
            context,
        };
        if let Some(path) = args.old {
            app.load(0, path);
        }
        if let Some(path) = args.new {
            app.load(1, path);
        }
        app
    }
    fn busy(&self) -> bool {
        self.working || self.loading.iter().any(|v| *v)
    }
    fn stale(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.revision != self.revision)
    }
    fn changed(&mut self) {
        self.revision += 1;
    }
    fn selected_pairs(&self) -> Vec<SheetPair> {
        self.pairs
            .iter()
            .filter(|(_, selected)| *selected)
            .map(|(p, _)| p.clone())
            .collect()
    }
    fn ready_reason(&self) -> Option<&str> {
        if self.busy() {
            Some("正在处理，请稍候")
        } else if self.file_errors.iter().any(Option::is_some) {
            Some("文件读取失败，请重新选择对应文件")
        } else if self.old.is_none() {
            Some("还需要选择旧版本文件")
        } else if self.new.is_none() {
            Some("还需要选择新版本文件")
        } else if !self.pairs.iter().any(|(_, selected)| *selected) {
            Some("请至少选择一组工作表")
        } else {
            match self.key_input.parse() {
                Err(_) => Some("请点选表头或填写有效的主键列"),
                Ok(Some(key))
                    if !self
                        .pairs
                        .iter()
                        .any(|(pair, selected)| *selected && key.applies_to(pair)) =>
                {
                    Some("请选择包含旧、新两侧的工作表配对，并检查主键范围")
                }
                _ => None,
            }
        }
    }
    fn load(&mut self, side: usize, path: PathBuf) {
        self.generations[side] += 1;
        let generation = self.generations[side];
        self.loading[side] = true;
        self.load_cancelled[side] = false;
        self.file_errors[side] = None;
        self.pending[side] = Some(path.clone());
        if side == 0 {
            self.old = None;
        } else {
            self.new = None;
        }
        self.pairs.clear();
        self.changed();
        self.error = None;

        let tx = self.tx.clone();
        let ctx = self.context.clone();
        std::thread::spawn(move || {
            let result = guarded(|| Workbook::load(&path).map(Box::new));
            let _ = tx.send(Event::Loaded(side, generation, result));
            ctx.request_repaint();
        });
    }
    fn reset_pairs(&mut self) {
        self.pairs = match (&self.old, &self.new) {
            (Some(a), Some(b)) => match_all(&a.sheets(), &b.sheets())
                .into_iter()
                .map(|p| (p, true))
                .collect(),
            _ => Vec::new(),
        };
        self.custom_old = self.old.as_ref().and_then(|b| b.sheets().first().cloned());
        self.custom_new = self.new.as_ref().and_then(|b| b.sheets().first().cloned());
    }
    fn remember_settings(&mut self) {
        self.preferences.output = self.options.output.clone();
        self.preferences.keep_format = self.options.keep_format;
        self.preferences.comments = self.options.comments;
        if compare::parse_color(&self.options.color).is_ok() {
            self.preferences.color = self.options.color.clone();
        }
        self.preference_due = Some(Instant::now() + Duration::from_millis(600));
        self.context
            .request_repaint_after(Duration::from_millis(600));
    }
    fn poll(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Loaded(side, generation, result) => {
                    if self.generations[side] != generation {
                        continue;
                    }
                    self.loading[side] = false;
                    if self.load_cancelled[side] {
                        self.file_errors[side] = Some("已取消读取，请重新选择文件。".into());

                        continue;
                    }
                    match result {
                        Ok(book) => {
                            self.preferences.remember(&book.path);
                            self.remember_settings();
                            if side == 0 {
                                self.old = Some(Arc::from(book));
                            } else {
                                self.new = Some(Arc::from(book));
                            }
                            self.reset_pairs();
                        }
                        Err(e) => {
                            self.file_errors[side] = Some(e);
                        }
                    }
                }
                Event::Progress(text) => self.status = text,
                Event::Analyzed(result) => {
                    self.working = false;
                    match result {
                        Ok(session) => {
                            if !session.example
                                && !session.old.empty
                                && !session.new.empty
                                && self.preferences.recent.contains(&session.old.path)
                                && self.preferences.recent.contains(&session.new.path)
                            {
                                self.preferences.last_pair =
                                    Some([session.old.path.clone(), session.new.path.clone()]);
                                self.remember_settings();
                            }
                            let show_first = self.context.screen_rect().width() >= 1020.
                                && session.analysis.summary.total > 0;
                            self.session = Some(session);
                            self.report = None;
                            self.view_results = true;
                            self.query = Query::default();
                            self.page = Page::default();
                            self.selected = None;
                            self.unfiltered = None;
                            self.select_after_query = show_first.then_some(PageTarget::First);
                            self.schedule_query(false);
                        }
                        Err(e) => self.finish_error(e),
                    }
                }
                Event::Exported(result) => {
                    self.working = false;
                    self.exporting = false;
                    match result {
                        Ok(report) => {
                            self.flash("报告已保存");
                            self.report = Some(report);
                        }
                        Err(e) => self.finish_error(e),
                    }
                }
                Event::Queried(epoch, result) => {
                    if epoch != self.query_epoch {
                        continue;
                    }
                    self.querying = false;
                    match result {
                        Ok(page) => {
                            self.page = page;
                            self.scroll_to = Some(0.);
                            self.scroll_selected = false;
                            let target = self.select_after_query.take();
                            self.selected = match target {
                                Some(PageTarget::Restore(pos)) => {
                                    self.scroll_to = Some(pos.scroll_y);
                                    pos.selected.filter(|&i| i < self.page.rows.len())
                                }
                                Some(PageTarget::Last) => {
                                    self.scroll_selected = true;
                                    self.page.rows.len().checked_sub(1)
                                }
                                Some(PageTarget::First) if !self.page.rows.is_empty() => Some(0),
                                _ => None,
                            };
                        }
                        Err(e) => {
                            if !self.query_cancel.is_cancelled() {
                                self.error = Some(e);
                                self.page = Page::default();
                                self.query.offset = 0;
                                self.selected = None;
                                self.select_after_query = None;
                            }
                        }
                    }
                }
            }
        }
        if self.query_due.is_some_and(|t| Instant::now() >= t) {
            self.run_query();
        }
        if self.preference_due.is_some_and(|t| Instant::now() >= t) {
            self.preference_due = None;
            if let Err(e) = self.preferences.save(&self.config) {
                self.error = Some(format!("偏好设置未保存：{e}"));
            }
        }
    }
    fn finish_error(&mut self, e: String) {
        if self.cancellation.is_cancelled() {
            self.flash("已取消操作");
        } else {
            self.error = Some(e);
        }
    }
    fn start(&mut self) {
        if self.ready_reason().is_some() {
            return;
        }
        let Ok(key) = self.key_input.parse() else {
            return;
        };
        let old = self.old.clone().unwrap();
        let new = self.new.clone().unwrap();
        self.compare_books(old, new, self.selected_pairs(), key, false);
    }

    fn compare_books(
        &mut self,
        old: Arc<Workbook>,
        new: Arc<Workbook>,
        pairs: Vec<SheetPair>,
        key: Option<RowKey>,
        example: bool,
    ) {
        let revision = self.revision;
        // Let a pending search finish against the previous session. It remains
        // usable if this comparison fails or is cancelled.
        self.error = None;
        self.working = true;
        self.exporting = false;
        self.dialog = None;
        self.operation_started = Instant::now();
        self.cancellation = Cancellation::default();
        let cancel = self.cancellation.clone();
        self.status = "正在比较工作簿…".into();
        let tx = self.tx.clone();
        let ctx = self.context.clone();
        std::thread::spawn(move || {
            let result = guarded(|| {
                let analysis =
                    analysis::analyze_with_key(&old, &new, &pairs, key.as_ref(), &cancel, |s| {
                        let _ = tx.send(Event::Progress(s));
                        ctx.request_repaint();
                    })?;
                Ok(Arc::new(Session {
                    example,
                    old,
                    new,
                    analysis,
                    revision,
                }))
            });
            let _ = tx.send(Event::Analyzed(result));
            ctx.request_repaint();
        });
    }
    fn export(&mut self) {
        if self.busy() {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        if let Err(e) = compare::parse_color(&self.options.color) {
            self.error = Some(e.to_string());
            return;
        }
        self.cancellation = Cancellation::default();
        let cancel = self.cancellation.clone();
        self.working = true;
        self.exporting = true;
        self.operation_started = Instant::now();
        self.error = None;
        self.status = "正在按当前导出设置生成报告…".into();
        let options = self.options.clone();
        let tx = self.tx.clone();
        let ctx = self.context.clone();
        std::thread::spawn(move || {
            let result = guarded(|| {
                compare::export(
                    &session.old,
                    &session.new,
                    &session.analysis,
                    &options,
                    &cancel,
                    |s| {
                        let _ = tx.send(Event::Progress(s));
                        ctx.request_repaint();
                    },
                )
            });
            let _ = tx.send(Event::Exported(result));
            ctx.request_repaint();
        });
    }
    fn schedule_query(&mut self, debounce: bool) {
        self.query_cancel.cancel();
        self.query_epoch += 1;
        self.querying = true;
        self.selected = None;
        self.scroll_to = None;
        let delay = Duration::from_millis(if debounce { 100 } else { 0 });
        self.query_due = Some(Instant::now() + delay);
        self.context.request_repaint_after(delay);
    }
    fn run_query(&mut self) {
        self.query_due = None;
        let Some(session) = self.session.clone() else {
            self.querying = false;
            return;
        };
        self.query_cancel = Cancellation::default();
        let cancel = self.query_cancel.clone();
        let query = self.query.clone();
        let epoch = self.query_epoch;
        let tx = self.tx.clone();
        let ctx = self.context.clone();
        std::thread::spawn(move || {
            let result = guarded(|| session.analysis.query(&query, &cancel));
            let _ = tx.send(Event::Queried(epoch, result));
            ctx.request_repaint();
        });
    }
    fn navigate(&mut self, direction: i32) {
        if self.querying || self.page.rows.is_empty() {
            return;
        }
        self.scroll_selected = true;
        if self.selected.is_none() {
            self.selected = Some(0);
            return;
        }
        let index = self.selected.unwrap_or(0) as i32 + direction;
        if index >= 0 && (index as usize) < self.page.rows.len() {
            self.selected = Some(index as usize);
        } else if index < 0 {
            self.go_to_page(self.page_number().saturating_sub(1), Some(PageTarget::Last));
        } else {
            self.go_to_page(self.page_number() + 1, Some(PageTarget::First));
        }
    }

    fn page_number(&self) -> usize {
        self.query.offset / self.query.limit + 1
    }

    fn page_count(&self) -> usize {
        self.page.total.div_ceil(self.query.limit).max(1)
    }

    fn go_to_page(&mut self, page: usize, target: Option<PageTarget>) {
        if self.querying || self.busy() {
            return;
        }
        let page = page.clamp(1, self.page_count());
        if page == self.page_number() {
            return;
        }
        self.query.offset = (page - 1) * self.query.limit;
        self.select_after_query = target.or_else(|| self.selected.map(|_| PageTarget::First));
        self.schedule_query(false);
    }
    fn flash(&mut self, text: impl Into<String>) {
        let duration = Duration::from_millis(1600);
        self.feedback = Some((text.into(), Instant::now() + duration));
        self.context.request_repaint_after(duration);
    }

    fn back(&mut self) {
        self.view_results = false;
        self.error = None;
        self.feedback = None;
        if self.session.as_ref().is_some_and(|s| s.example) {
            self.session = None;
            self.report = None;
            self.query = Query::default();
            self.unfiltered = None;
            self.page = Page::default();
            self.selected = None;
            self.select_after_query = None;
            self.query_cancel.cancel();
            self.query_epoch += 1;
            self.query_due = None;
            self.querying = false;
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        if self.busy() || self.dialog.is_some() || ctx.memory(|m| m.any_popup_open()) {
            return;
        }
        let command = |key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if command(Key::Comma) {
            self.dialog = Some(Dialog::Preferences);
        } else if command(Key::Slash) {
            self.dialog = Some(Dialog::Shortcuts);
        } else if !self.view_results {
            if command(Key::O) {
                self.pick_files();
            } else if command(Key::Enter) {
                self.start();
            }
        } else if command(Key::F) {
            let id = egui::Id::new("search");
            ctx.memory_mut(|m| m.request_focus(id));
            if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
                use egui::text::{CCursor, CCursorRange};
                state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(self.query.text.chars().count()),
                )));
                state.store(ctx, id);
            }
        } else if command(Key::E) {
            self.export();
        } else if !ctx.wants_keyboard_input() {
            let pressed = |k| ctx.input(|i| i.key_pressed(k));
            if pressed(Key::Escape) {
                if !self.query.text.is_empty() {
                    self.query.text.clear();
                    self.refresh_filter(false);
                } else {
                    self.selected = None;
                    self.select_after_query = None;
                }
                return;
            }
            if pressed(Key::ArrowDown) {
                self.navigate(1);
            }
            if pressed(Key::ArrowUp) {
                self.navigate(-1);
            }
            if pressed(Key::Space) && self.selected.is_some() && self.has_row() {
                self.show_row();
            }
            for (key, page) in [
                (Key::PageUp, self.page_number().saturating_sub(1)),
                (Key::PageDown, self.page_number() + 1),
                (Key::Home, 1),
                (Key::End, self.page_count()),
            ] {
                if pressed(key) {
                    self.go_to_page(page, None);
                }
            }
        }
    }

    fn toolbar(&mut self, ctx: &egui::Context, p: Palette) {
        let response = egui::TopBottomPanel::top("toolbar")
            .frame(
                egui::Frame::new()
                    .fill(p.paper)
                    .inner_margin(egui::Margin::symmetric(22, 0)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                ui.add_enabled_ui(!self.busy(), |ui| {
                    if self.view_results {
                        self.result_header(ui);
                        if self.view_results {
                            self.filters(ui);
                        }
                    } else {
                        self.home_header(ui);
                    }
                });
                if let Some(error) = self.error.clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(p.red, error);
                        if icon_button(ui, Icon::Close, "关闭提示").clicked() {
                            self.error = None;
                        }
                    });
                    ui.add_space(8.);
                }
            });
        let rect = response.response.rect;
        ctx.layer_painter(response.response.layer_id).hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1_f32, p.line),
        );
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        if icon_button(ui, Icon::Settings, "偏好设置与导出选项").clicked() {
            self.dialog = Some(Dialog::Preferences);
        }
        if icon_button(ui, Icon::Keyboard, "键盘快捷键").clicked() {
            self.dialog = Some(Dialog::Shortcuts);
        }
    }
    fn render(&mut self, ctx: &egui::Context) {
        self.poll();
        if self.busy() || self.querying {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        self.shortcuts(ctx);
        let p = Palette::new(ctx.theme() == egui::Theme::Dark);
        self.toolbar(ctx, p);
        let inspecting = self.selected.is_some()
            || match self.select_after_query {
                Some(PageTarget::Restore(pos)) => pos.selected.is_some(),
                target => target.is_some(),
            };
        if self.view_results && inspecting {
            let width = ctx.screen_rect().width();
            let right = egui::SidePanel::right("details")
                .resizable(true)
                .default_width(if width > 1050. { 326. } else { 280. })
                .min_width(252.)
                .max_width((width * 0.36).clamp(252., 480.))
                .frame(
                    egui::Frame::new()
                        .fill(p.paper)
                        .inner_margin(egui::Margin::symmetric(20, 14)),
                )
                .show(ctx, |ui| {
                    ui.add_enabled_ui(!self.working, |ui| self.details(ui));
                });
            let rect = right.response.rect;
            ctx.layer_painter(right.response.layer_id).vline(
                rect.left() + 0.5,
                rect.y_range(),
                Stroke::new(1_f32, p.line),
            );
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(if self.view_results { p.paper } else { p.canvas }))
            .show(ctx, |ui| {
                if self.view_results {
                    ui.add_enabled_ui(!self.working, |ui| self.results(ui));
                } else {
                    self.home(ui);
                }
            });
        self.overlays(ctx, p);
    }
}
impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render(ctx);
    }
    fn on_exit(&mut self) {
        self.cancellation.cancel();
        self.query_cancel.cancel();
        if self.preference_due.is_some() {
            let _ = self.preferences.save(&self.config);
        }
    }
}
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> std::result::Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .map_err(|_| "处理文件时发生异常，请确认 Excel 有效或尝试另存为 .xlsx。".to_owned())
        .and_then(|r| r.map_err(|e| format!("{e:#}")))
}
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
// Same-named versions may live under folders with a common suffix.
fn distinguishing_folder(path: &std::path::Path, other: &std::path::Path) -> Option<String> {
    if path == other || path.file_name() != other.file_name() {
        return None;
    }
    let (parent, second) = (path.parent()?, other.parent()?);
    let common = parent
        .components()
        .rev()
        .zip(second.components().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let start = parent.components().count().saturating_sub(common + 1);
    Some(
        parent
            .components()
            .skip(start)
            .collect::<PathBuf>()
            .display()
            .to_string(),
    )
}
fn highlight_color(value: &str) -> Color32 {
    let hex = value.strip_prefix('#').unwrap_or(value);
    let rgb = if hex.len() == 6 {
        u32::from_str_radix(hex, 16).ok()
    } else {
        None
    }
    .unwrap_or(0xFFF0BD);
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn type_label(value: &str) -> &str {
    match value {
        "s" | "str" | "inlineStr" => "文本",
        "n" => "数字",
        "b" => "布尔值",
        "e" => "错误值",
        "" => "空值",
        _ => value,
    }
}

fn friendly_file_error(error: &str) -> &str {
    if error.contains("无法读取文件") {
        "找不到或无法访问文件，请检查路径与读取权限。"
    } else if error.contains("目前支持") {
        "请选择 .xlsx 格式的文件。"
    } else if error.contains("已取消") {
        "已取消读取，请重新选择文件。"
    } else {
        "无法读取此工作簿，请确认文件有效且未加密，或在 Excel／WPS 中另存为 .xlsx。"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    fn app() -> Desktop {
        Desktop::new(Args::parse_from(["diff-excel"]), egui::Context::default())
    }
    fn book() -> Arc<Workbook> {
        Arc::new(Workbook {
            path: PathBuf::from("old.xlsx"),
            book: umya_spreadsheet::new_file(),
            empty: false,
        })
    }
    #[test]
    fn failed_replacement_clears_the_old_input_and_blocks_comparison() {
        let mut app = app();
        app.old = Some(book());
        app.new = Some(book());
        app.reset_pairs();
        app.load(0, PathBuf::from("/nonexistent/diff-excel-invalid.xlsx"));
        assert!(app.old.is_none());
        assert!(app.pairs.is_empty());
        app.tx
            .send(Event::Loaded(0, app.generations[0], Err("读取失败".into())))
            .unwrap();
        app.poll();
        assert!(!app.loading[0]);
        assert!(app.file_errors[0].is_some());
        assert!(app.ready_reason().is_some());
    }
    #[test]
    fn cancelled_read_does_not_install_the_finished_workbook() {
        let mut app = app();
        app.loading[0] = true;
        app.load_cancelled[0] = true;
        app.generations[0] = 1;
        app.tx
            .send(Event::Loaded(0, 1, Ok(Box::new((*book()).clone()))))
            .unwrap();
        app.poll();
        assert!(app.old.is_none());
        assert!(!app.loading[0]);
        assert!(app.file_errors[0].as_ref().unwrap().contains("取消"));
        assert!(app.preference_due.is_none());
    }
    #[test]
    fn obsolete_file_and_query_events_cannot_replace_current_state() {
        let mut app = app();
        app.generations[0] = 2;
        app.loading[0] = true;
        app.tx
            .send(Event::Loaded(0, 1, Ok(Box::new((*book()).clone()))))
            .unwrap();
        app.query_epoch = 3;
        app.querying = true;
        app.tx
            .send(Event::Queried(
                2,
                Ok(Page {
                    total: 99,
                    ..Default::default()
                }),
            ))
            .unwrap();
        app.poll();
        assert!(app.old.is_none());
        assert!(app.loading[0]);
        assert_eq!(app.page.total, 0);
        assert!(app.querying);
    }

    #[test]
    fn keyboard_navigation_stops_at_bounds_and_crosses_pages_in_both_directions() {
        let mut app = app();
        let old = book();
        let mut new = (*old).clone();
        for row in 1..=5 {
            new.book
                .sheet_mut(0)
                .unwrap()
                .cell_mut((1, row))
                .set_value_number(row);
        }
        let analysis = analysis::analyze(
            &old,
            &new,
            &match_all(&old.sheets(), &new.sheets()),
            &Cancellation::default(),
            |_| {},
        )
        .unwrap();
        app.query.limit = 2;
        let finish = |app: &mut Desktop| {
            app.query_due = None;
            let page = analysis
                .query(&app.query, &Cancellation::default())
                .unwrap();
            app.tx
                .send(Event::Queried(app.query_epoch, Ok(page)))
                .unwrap();
            app.poll();
        };
        finish(&mut app);
        assert_eq!(app.page_count(), 3);
        app.navigate(1);
        app.navigate(-1);
        assert_eq!(
            (app.selected, app.query.offset, app.querying),
            (Some(0), 0, false)
        );
        app.navigate(1);
        app.navigate(1);
        assert!(app.querying);
        finish(&mut app);
        assert_eq!((app.selected, app.query.offset), (Some(0), 2));
        app.navigate(-1);
        finish(&mut app);
        assert_eq!((app.selected, app.query.offset), (Some(1), 0));
        app.go_to_page(usize::MAX, Some(PageTarget::First));
        finish(&mut app);
        app.navigate(1);
        assert_eq!(
            (app.selected, app.query.offset, app.querying),
            (Some(0), 4, false)
        );
        // A search with zero hits and subsequent filter changes must leave a
        // bookmark for the exact page, row and scroll position we came from.
        app.scroll_y = 42.;
        app.query.text = "not in the workbook".into();
        app.refresh_filter(false);
        finish(&mut app);
        assert_eq!(app.page.total, 0);
        app.query.text = "A2".into();
        app.query.kind = 1;
        app.refresh_filter(true);
        finish(&mut app);
        assert_eq!(app.page.total, 1);
        assert_eq!(app.query.offset, 0);
        app.query.text.clear();
        app.query.kind = 0;
        app.refresh_filter(false);
        finish(&mut app);
        assert_eq!(
            (app.selected, app.query.offset, app.scroll_to),
            (Some(0), 4, Some(42.))
        );
        assert!(app.unfiltered.is_none());
        app.go_to_page(0, None);
        finish(&mut app);
        assert_eq!((app.selected, app.query.offset), (Some(0), 0));
    }

    #[test]
    fn failed_comparison_keeps_previous_result_and_failed_search_clears_its_page() {
        let mut app = app();
        let old = book();
        let new = book();
        app.old = Some(old.clone());
        app.new = Some(new.clone());
        app.reset_pairs();
        let analysis = analysis::analyze(
            &old,
            &new,
            &app.selected_pairs(),
            &Cancellation::default(),
            |_| {},
        )
        .unwrap();
        app.session = Some(Arc::new(Session {
            example: false,
            old,
            new,
            analysis,
            revision: app.revision,
        }));
        assert!(!app.stale());
        app.key_input =
            setup_view::KeyInput::new(&Args::parse_from(["diff-excel", "--key", "A,A"]));
        app.changed();
        assert!(app.ready_reason().is_some());
        assert!(app.stale());
        app.query.text = "上次搜索".into();
        app.page.total = 500;
        app.query.offset = 200;
        app.working = true;
        app.tx
            .send(Event::Analyzed(Err("主键重复".into())))
            .unwrap();
        app.poll();
        assert!(!app.busy());
        assert!(app.session.is_some());
        assert_eq!(app.query.text, "上次搜索");
        assert_eq!(app.page.total, 500);
        app.tx
            .send(Event::Queried(app.query_epoch, Err("索引不完整".into())))
            .unwrap();
        app.poll();
        assert_eq!((app.page.total, app.query.offset), (0, 0));
        assert_eq!(app.error.as_deref(), Some("索引不完整"));
    }
}
