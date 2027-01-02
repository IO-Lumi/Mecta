//! Mecta — subscription profiles and the connection switch, drawn as an
//! Apple-style Liquid Glass desktop app with [`rust_glass`].
//!
//! The window holds a floating glass sidebar with two tabs: Home manages the
//! subscriptions and turns the connection on and off, Settings shapes the
//! appearance. Everything is stored in `config.json`.

mod about;
mod appearance;
mod background;
mod blocks;
mod config;
mod customize;
mod diagnostics;
mod feedback;
mod hello_paths;
mod home;
mod i18n;
mod jobs;
mod latency;
mod links;
mod motion;
mod onboarding;
mod pro;
mod processes;
mod runtime;
mod scene;
mod settings;
mod shell;
mod state;
mod subscription;
mod support;
mod surprises;
mod terminal;
mod tray;
mod updates;
mod wallpaper;
mod widgets;

use crate::feedback::Notify;
use jobs::PhotoSource;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rust_glass::WindowIcon;
use rust_glass::geometry::smoothstep;
use rust_glass::input::Key;
use rust_glass::prelude::*;

use crate::appearance::apply;
use crate::background::{BackgroundInk, LoadedPhoto, background_luminance, ink};
use crate::i18n::tr;
use crate::runtime::Controller;
use crate::state::{
    BackgroundMode, ConnectionMode, DnsMode, Engine, Experience, NavLayout, Persisted, Profile,
    Subscription, TileSize, derive_name,
};
use crate::widgets::glass_alert;

/// Draft content of the add/edit sheet.
#[derive(Clone, Debug, Default)]
pub struct Editor {
    /// Subscription being edited, `None` while adding a new one.
    pub target: Option<u64>,
    /// Draft name.
    pub name: String,
    /// Draft link or configuration text.
    pub url: String,
    /// Shows the validation hint after an empty link was submitted.
    pub show_error: bool,
    pub reveal: bool,
}

/// The whole application state.
pub struct Mecta {
    pub(crate) state: Persisted,
    developer: Option<Box<diagnostics::Developer>>,
    secrets: surprises::EasterEggEngine,
    /// The selected dock tab: 0 Home, 1 Settings, 2 Support.
    pub(crate) tab: usize,
    /// Last frame's tab, for choosing the slide direction on a spring switch.
    last_tab: usize,
    /// Spring that gives scrolling a soft elastic follow-through.
    scroll_spring: Spring,
    /// Current scroll spring value, applied to the page on the next frame.
    scroll_pulse: f32,
    /// Previous scroll offset of the active page.
    last_scroll: f32,
    pub(crate) editor: Editor,
    pub(crate) sheet_open: bool,
    pub(crate) delete_open: bool,
    pub(crate) delete_id: Option<u64>,
    profile_delete: Option<u64>,
    pub(crate) reset_open: bool,
    /// Server picker sheet on Home.
    pub(crate) server_sheet_open: bool,
    /// Subscription block that is waiting for a new grid size, if any.
    pub(crate) resize_id: Option<u64>,
    /// Engine process supervisor.
    pub(crate) runner: Controller,
    pub(crate) fetching: HashMap<u64, jobs::Request>,
    downloads: Option<jobs::Downloads>,
    writer: jobs::Writer,
    waker: Option<rust_glass::Waker>,
    photos: jobs::Photos,
    power_photo: customize::PowerPhoto,
    appearance_draft: String,
    picker: home::Picker,
    home_picker: home::Picker,
    customize_open: bool,
    timings: latency::Timings,
    hello_cache: onboarding::HelloCache,
    dns_draft: Option<String>,
    system_dark: Option<bool>,
    pub(crate) horizon: Option<ImageId>,
    aurora: Option<ImageId>,
    art_rx: Option<std::sync::mpsc::Receiver<(usize, about::Pixels)>>,
    art_requested: u8,
    startup: Option<std::sync::mpsc::Receiver<Result<Persisted, String>>>,
    load_error: Option<String>,
    icon: Option<WindowIcon>,
    pub(crate) launch_at: Option<f64>,
    pub(crate) running_since: Option<f64>,
    /// Last download error per subscription. Old servers are kept.
    pub(crate) fetch_errors: HashMap<u64, String>,
    /// Downloads servers of empty subscriptions once after startup.
    first_frame: bool,
    /// Decoded background photo uploaded to the GPU, if any.
    pub(crate) photo: Option<LoadedPhoto>,
    /// Shared icon texture and local installation details.
    pub(crate) brand: about::BrandAssets,
    /// Photo path the upload state belongs to, including failed attempts.
    photo_loaded_path: Option<PathBuf>,
    /// Why the chosen photo could not be shown, if it failed.
    pub(crate) photo_error: Option<String>,
    /// Onboarding step: 0 greeting, 1 profile, 2 Pro options.
    pub(crate) onboarding_step: u8,
    /// Animated hand-off between onboarding steps, if one is running.
    pub(crate) onboarding_transition: Option<onboarding::Transition>,
    /// Roll back unconfirmed Pro choices when returning to the profile step.
    pub(crate) onboarding_original: Option<state::ConnectionPrefs>,
    /// Context time when the greeting loop last started from "hello".
    pub(crate) onboarding_hello_at: f64,
    /// Start of the soft veil that fades out while the app appears.
    pub(crate) onboarding_veil_at: Option<f64>,
    /// Draft name of the first profile on the onboarding screen.
    pub(crate) onboarding_name: String,
    /// Editable text of the local proxy port in Pro settings.
    pub(crate) port_draft: String,
    /// Draft executable name or path in split tunneling settings.
    pub(crate) split_draft: String,
    /// Validation message for the split tunneling app field.
    pub(crate) split_error: Option<String>,
    /// Running executables offered by the split tunneling search field.
    running_processes: Vec<processes::RunningProcess>,
    /// Context time when the process snapshot was last refreshed.
    running_processes_at: Option<f64>,
    /// Profile switcher sheet.
    pub(crate) profile_sheet_open: bool,
    /// Draft name for a new profile in the switcher sheet.
    pub(crate) new_profile_name: String,
    /// Messages for failed settings such as an invalid port or DNS.
    pub(crate) port_error: Option<String>,
    pub(crate) dns_error: Option<String>,
    /// Draft link on the Simple home card.
    pub(crate) quick_link: String,
    /// Shows the validation hint on the Simple home card.
    pub(crate) quick_error: bool,
    /// Selected category in Settings: Оформление, Фон, Профиль, Соединение,
    /// О приложении, Сброс.
    pub(crate) settings_section: usize,
    /// Local toggle row for switching between Simple and Pro in Settings.
    pub(crate) pro_mode_toggle: bool,
    /// Editable name of the active profile in Settings.
    pub(crate) profile_name_draft: String,
    /// Requests from Settings handled after the UI pass.
    pub(crate) profile_switch_request: Option<u64>,
    pub(crate) profile_add_request: bool,
    /// System tray icon on Linux and Windows, if it could be created.
    tray: Option<tray::Tray>,
    /// Hash of the last tray state to avoid rebuilding menus every frame.
    tray_signature: Option<u64>,
    tray_lists: Vec<std::sync::Weak<Vec<state::Server>>>,
    /// Whether the window is currently shown.
    window_visible: bool,
    /// The tray Quit item asked the app to exit.
    quitting: bool,
    /// Spring for the navigation layout: 1 is the dock, 0 is a sidebar.
    pub(crate) nav_dock: Spring,
    /// Spring for the sidebar side: 0 is left, 1 is right.
    pub(crate) nav_right: Spring,
    nav_dock_target: f32,
    nav_right_target: f32,
}

impl Mecta {
    #[cfg(test)]
    fn new() -> Self {
        Self::with_state(Persisted::load())
    }

    fn load_async(&mut self) {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.startup = Some(rx);
        self.load_error = None;
        std::thread::spawn(move || {
            let _ = tx.send(Persisted::load_checked());
        });
    }

    fn startup_ready(&mut self, ctx: &mut Context) -> bool {
        if let Some(rx) = &self.startup {
            match rx.try_recv() {
                Ok(Ok(state)) => {
                    self.startup = None;
                    self.state = state;
                    self.tab = self.state.prefs.home.start_tab;
                    self.last_tab = self.tab;
                    self.settings_section = self.state.prefs.home.start_section;
                    self.port_draft = self.state.connection.port.to_string();
                    self.pro_mode_toggle = self.state.experience.is_pro();
                    self.profile_name_draft = self
                        .state
                        .active_profile()
                        .map(|p| p.name.clone())
                        .unwrap_or_default();
                    self.onboarding_hello_at = ctx.motion.time;
                    // A stored dock or right sidebar must not fly in from
                    // the default left sidebar during asynchronous launch.
                    self.nav_dock_target =
                        f32::from(self.state.prefs.nav_layout == NavLayout::Dock);
                    self.nav_right_target = f32::from(self.state.prefs.home.sidebar_right);
                    self.nav_dock.set(self.nav_dock_target);
                    self.nav_right.set(self.nav_right_target);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    background::draw(ctx, &self.state.prefs, None);
                    feedback::drops(ctx, ctx.screen.center(), 48.0, 0.0, true);
                    ctx.request_repaint_after(Duration::from_millis(50));
                    return false;
                }
                result => {
                    self.startup = None;
                    self.load_error = Some(
                        result
                            .ok()
                            .and_then(Result::err)
                            .unwrap_or_else(|| tr("Ошибка запуска", "Startup error").into()),
                    );
                }
            }
        }
        if let Some(err) = &self.load_error {
            background::draw(ctx, &self.state.prefs, None);
            let area = Rect::from_center_size(ctx.screen.center(), vec2(460.0, 200.0));
            let mut retry = false;
            region(ctx, "read-error", area, |ui| {
                ui.glass_panel(ui.ctx.theme.thick, |ui| {
                    ui.subheading(tr("Настройки недоступны", "Settings unavailable"));
                    ui.label(err);
                    retry = ui
                        .add(widgets::GlassButton::new(tr("Повторить", "Retry")).prominent())
                        .clicked();
                });
            });
            if retry {
                self.load_async();
                ctx.request_repaint();
            }
            return false;
        }
        true
    }

    fn with_state(state: Persisted) -> Self {
        let port_draft = state.connection.port.to_string();
        let pro_mode_toggle = state.experience.is_pro();
        let profile_name_draft = state
            .active_profile()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
        let nav_dock = if state.prefs.nav_layout == NavLayout::Dock {
            1.0
        } else {
            0.0
        };
        let nav_right = if state.prefs.home.sidebar_right {
            1.0
        } else {
            0.0
        };
        Self {
            tab: state.prefs.home.start_tab,
            last_tab: state.prefs.home.start_tab,
            settings_section: state.prefs.home.start_section,
            state,
            scroll_spring: Spring::new(0.0),
            scroll_pulse: 0.0,
            last_scroll: 0.0,
            editor: Editor::default(),
            sheet_open: false,
            delete_open: false,
            delete_id: None,
            profile_delete: None,
            reset_open: false,
            server_sheet_open: false,
            resize_id: None,
            runner: Controller::default(),
            fetching: HashMap::new(),
            fetch_errors: HashMap::new(),
            writer: jobs::Writer::new(),
            waker: None,
            downloads: None,
            photos: Default::default(),
            power_photo: Default::default(),
            appearance_draft: String::new(),
            picker: Default::default(),
            home_picker: Default::default(),
            customize_open: false,
            timings: Default::default(),
            hello_cache: Default::default(),
            dns_draft: None,
            startup: None,
            developer: None,
            secrets: Default::default(),
            load_error: None,
            icon: None,
            system_dark: None,
            horizon: None,
            aurora: None,
            art_rx: None,
            art_requested: 0,
            launch_at: None,
            running_since: None,
            first_frame: true,
            photo: None,
            brand: about::BrandAssets::default(),
            photo_loaded_path: None,
            photo_error: None,
            onboarding_step: 0,
            onboarding_transition: None,
            onboarding_original: None,
            onboarding_hello_at: 0.0,
            onboarding_veil_at: None,
            onboarding_name: String::new(),
            port_draft,
            split_draft: String::new(),
            split_error: None,
            running_processes: Vec::new(),
            running_processes_at: None,
            profile_sheet_open: false,
            new_profile_name: String::new(),

            port_error: None,
            dns_error: None,
            quick_link: String::new(),
            quick_error: false,

            pro_mode_toggle,
            profile_name_draft,
            profile_switch_request: None,
            profile_add_request: false,
            tray: None,
            tray_signature: None,
            tray_lists: Vec::new(),
            window_visible: true,
            quitting: false,
            nav_dock: Spring::new(nav_dock),
            nav_right: Spring::new(nav_right),
            nav_dock_target: nav_dock,
            nav_right_target: nav_right,
        }
    }

    /// Steps the springs that move the chrome between the dock and either
    /// sidebar. Called once per frame so the sidebar, dock bar and page all
    /// read the same values.
    fn step_navigation(&mut self, ctx: &mut Context) {
        let dock_target = if self.state.prefs.nav_layout == NavLayout::Dock {
            1.0
        } else {
            0.0
        };
        let right_target = if self.state.prefs.home.sidebar_right {
            1.0
        } else {
            0.0
        };
        if ctx.theme.reduce_motion {
            self.nav_dock.set(dock_target);
            self.nav_right.set(right_target);
        } else {
            // Coming out of the dock, start from the side the sidebar belongs
            // to instead of travelling across the window from its old side.
            let leaving_dock = self.nav_dock_target > 0.5 && dock_target <= 0.5;
            if leaving_dock && (self.nav_right.value - right_target).abs() > 0.01 {
                self.nav_right.set(right_target);
            }
            let tuning = self.state.prefs.effects.spring();
            if self.nav_dock.step(dock_target, tuning, ctx.dt) {
                ctx.request_repaint();
            }
            if self.nav_right.step(right_target, tuning, ctx.dt) {
                ctx.request_repaint();
            }
        }
        self.nav_dock_target = dock_target;
        self.nav_right_target = right_target;
    }

    /// Interpolated page rectangle while the chrome travels between layouts.
    fn page_rect(&self, screen: Rect) -> Rect {
        let prefs = &self.state.prefs;
        let sidebar_w = shell::sidebar_width(screen.width(), prefs.effects.mini_sidebar);
        let left_min = screen.min.x + shell::MARGIN + sidebar_w + shell::PAGE_GAP;
        let left_max = screen.max.x - shell::RIGHT_MARGIN;
        let right_min = screen.min.x + shell::RIGHT_MARGIN;
        let right_max = screen.max.x - (shell::MARGIN + sidebar_w + shell::PAGE_GAP);
        let right = self.nav_right.value;
        let side_min_x = left_min + (right_min - left_min) * right;
        let side_max_x = left_max + (right_max - left_max) * right;
        let dock_min_x = screen.min.x + shell::MARGIN;
        let dock_max_x = screen.max.x - shell::RIGHT_MARGIN;
        let side_min_y = screen.min.y;
        let side_max_y = screen.max.y;
        let dock_min_y = shell::content_top();
        let dock_max_y = screen.max.y - shell::DOCK_RESERVE;
        let dock = self.nav_dock.value;
        Rect {
            min: vec2(
                side_min_x + (dock_min_x - side_min_x) * dock,
                side_min_y + (dock_min_y - side_min_y) * dock,
            ),
            max: vec2(
                side_max_x + (dock_max_x - side_max_x) * dock,
                side_max_y + (dock_max_y - side_max_y) * dock,
            ),
        }
    }

    /// Readable text colors for whatever background is currently shown.
    pub(crate) fn bg_ink(&self) -> BackgroundInk {
        ink(background_luminance(&self.state.prefs, self.photo.as_ref()))
    }

    /// True when the advanced connection surface is shown.
    pub(crate) fn is_pro(&self) -> bool {
        self.state.experience.is_pro()
    }

    /// Feeds the page scroll offset into a spring so scrolling gets a soft
    /// elastic follow-through. Called from each page after its scroll area.
    pub(crate) fn note_scroll(&mut self, ui: &mut Ui, offset: f32) {
        let delta = offset - self.last_scroll;
        self.last_scroll = offset;
        if ui.ctx.theme.reduce_motion {
            self.scroll_pulse = 0.0;
            return;
        }
        if delta.abs() > 0.001 {
            self.scroll_spring.velocity += delta.clamp(-80.0, 80.0) * 0.85;
            ui.ctx.request_repaint();
        }
        let moving = self
            .scroll_spring
            .step(0.0, Tuning::new(0.50, 0.48), ui.ctx.dt);
        if moving {
            ui.ctx.request_repaint();
        }
        self.scroll_pulse = self.scroll_spring.value;
    }

    fn server_action(&mut self, ctx: &mut Context, server_action: Option<home::ServerSheetAction>) {
        match server_action {
            Some(home::ServerSheetAction::Pick { sub_id, server_id }) => {
                self.select_server(ctx, sub_id, server_id);
            }
            Some(home::ServerSheetAction::Refresh(target)) => {
                let ids: Vec<_> = self
                    .state
                    .subscriptions
                    .iter()
                    .filter(|s| target.is_none_or(|id| s.id == id))
                    .map(|s| s.id)
                    .collect();
                for id in ids {
                    self.start_fetch(ctx, id);
                }
            }
            Some(home::ServerSheetAction::Ping(target)) => {
                for sub in &self.state.subscriptions {
                    if target.is_none_or(|id| sub.id == id) {
                        for i in 0..sub.servers.len() {
                            self.timings.enqueue(sub, i);
                        }
                    }
                }
                ctx.request_repaint();
            }
            Some(home::ServerSheetAction::Close) | None => {}
        }
    }

    fn save(&self) {
        self.writer.save(&self.state, self.waker.clone());
    }

    /// Refreshes the running process list at most every two seconds.
    pub(crate) fn refresh_running_processes(&mut self, ctx: &Context, force: bool) {
        let stale = self
            .running_processes_at
            .is_none_or(|at| ctx.time - at >= 2.0);
        if force || stale {
            self.running_processes = processes::snapshot();
            self.running_processes_at = Some(ctx.time);
        }
    }

    /// Executables found by the last process refresh.
    pub(crate) fn running_processes(&self) -> &[processes::RunningProcess] {
        &self.running_processes
    }

    /// Decode exactly the selected illustration, once. A style change while
    /// decoding queues at most one more worker, even during rapid input.
    fn pump_art(&mut self, ctx: &mut Context) {
        if let Some(rx) = &self.art_rx {
            match rx.try_recv() {
                Ok((style, image)) => {
                    let id = image.ok().map(|(w, h, pixels)| ctx.add_image(w, h, pixels));
                    if style == 0 {
                        self.aurora = id;
                    } else {
                        self.horizon = id;
                    }
                    self.art_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if self.waker.is_none() {
                        ctx.request_repaint_after(Duration::from_millis(32));
                    }
                    return;
                }
                Err(_) => self.art_rx = None,
            }
        }
        let style = self.state.prefs.home.style;
        if !self.state.onboarded
            || self.tab != 0
            || !matches!(style, 0 | 2)
            || self.art_requested & (1 << style) != 0
        {
            return;
        }
        self.art_requested |= 1 << style;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.art_rx = Some(rx);
        let wake = ctx.waker();
        std::thread::spawn(move || {
            let source = if style == 0 {
                include_str!("../assets/aurora.svg")
            } else {
                include_str!("../assets/horizon.svg")
            };
            let _ = tx.send((style, about::render_svg(source)));
            if let Some(w) = wake {
                w.wake();
            }
        });
        if self.waker.is_none() {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
    }

    fn ensure_photo(&mut self, ctx: &mut Context) {
        if let Some(done) = self.photos.poll()
            && let Some((path, result)) = done.result
        {
            match result {
                Ok(data) => {
                    if let Some(old) = self.photo.take() {
                        ctx.remove_image(old.image);
                    }
                    self.photo = Some(LoadedPhoto {
                        image: ctx.add_image(data.width, data.height, data.rgba),
                        width: data.width,
                        height: data.height,
                        luminance: data.luminance,
                        path: path.clone(),
                    });
                    self.photo_error = None;
                    self.photo_loaded_path = Some(path.clone());
                    if done.adopt {
                        self.state.prefs.background = BackgroundMode::Photo;
                        self.state.prefs.background_photo = path.to_string_lossy().into_owned();
                        self.save();
                        ctx.notify(Some(Icon::Check), tr("Фон обновлён", "Background updated"));
                    }
                }
                Err(err) => {
                    if self.photo.is_none() {
                        self.photo_error = Some(err);
                    }
                    ctx.notify(
                        Some(Icon::Warning),
                        tr("Не удалось открыть изображение", "Could not open the image"),
                    );
                }
            }
            ctx.request_relayout();
        }
        let want = self.state.prefs.background_photo.trim();
        if self.state.prefs.background == BackgroundMode::Photo
            && !self.photos.busy()
            && !want.is_empty()
            && self.photo_loaded_path.as_deref() != Some(Path::new(want))
        {
            let path = PathBuf::from(want);
            self.photo_loaded_path = Some(path.clone());
            self.photos.request(ctx, PhotoSource::File(path), false);
        }
        if self.photos.busy() && ctx.waker().is_none() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    pub(crate) fn pick_photo(&mut self, ctx: &mut Context) {
        if pro::custom_background_allowed() && !self.photos.busy() {
            let dir = self
                .photo
                .as_ref()
                .and_then(|p| p.path.parent())
                .map(Path::to_owned);
            self.photos.request(ctx, PhotoSource::Picker(dir), true);
        }
    }

    /// Removes the chosen photo and returns to the gradient background.
    pub(crate) fn clear_photo(&mut self, ctx: &mut Context) {
        self.photos.cancel();
        if let Some(photo) = self.photo.take() {
            ctx.remove_image(photo.image);
        }
        self.photo_loaded_path = None;
        self.photo_error = None;
        self.state.prefs.background_photo.clear();
        if self.state.prefs.background == BackgroundMode::Photo {
            self.state.prefs.background = BackgroundMode::Solid;
        }
        self.save();
        ctx.notify(None, tr("Фото убрано", "Photo removed"));
        ctx.request_relayout();
    }

    /// Opens the sheet with empty fields for a new subscription.
    pub(crate) fn open_add(&mut self) {
        self.editor = Editor::default();
        self.sheet_open = true;
    }

    /// Opens the sheet filled with `sub` for editing.
    pub(crate) fn open_edit(&mut self, index: usize) {
        let sub = &self.state.subscriptions[index];
        self.editor = Editor {
            target: Some(sub.id),
            name: sub.name.clone(),
            url: sub.url.clone(),
            show_error: false,
            reveal: false,
        };
        self.sheet_open = true;
    }

    /// Asks for confirmation before deleting the subscription `id`.
    pub(crate) fn request_delete(&mut self, id: u64) {
        self.delete_id = Some(id);
        self.delete_open = true;
    }

    /// Starts downloading the servers of subscription `id` in a background
    /// thread. The result is applied by [`Self::poll_fetches`].
    pub(crate) fn start_fetch(&mut self, ctx: &mut Context, sub_id: u64) {
        let Some(sub) = self.state.subscriptions.iter().find(|s| s.id == sub_id) else {
            return;
        };
        if sub.url.trim().is_empty() {
            self.fetch_errors.insert(
                sub_id,
                tr("Пустая ссылка подписки", "Subscription link is empty").into(),
            );
            ctx.request_relayout();
            return;
        }
        self.fetching.entry(sub_id).or_default();
        self.fetch_errors.remove(&sub_id);
        ctx.request_repaint();
    }

    fn dispatch_fetches(&mut self, ctx: &mut Context) {
        if self.fetching.is_empty() {
            return;
        }
        let pool = self.downloads.get_or_insert_with(jobs::Downloads::new);
        for sub in &self.state.subscriptions {
            if let Some(req) = self.fetching.get_mut(&sub.id)
                && req.queued
                && !pool.submit(ctx, sub, req)
            {
                break;
            }
        }
        if ctx.waker().is_none() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    /// Applies finished downloads, keeping the previously selected server when
    /// it is still present in the refreshed list.
    fn poll_fetches(&mut self, ctx: &mut Context) {
        while let Some(done) = self
            .downloads
            .as_ref()
            .and_then(|d| d.results.try_recv().ok())
        {
            if !self
                .fetching
                .get(&done.id)
                .is_some_and(|req| done.token.ptr_eq(&Arc::downgrade(&req.token)))
            {
                continue;
            }
            self.fetching.remove(&done.id);
            let Some(sub) = self
                .state
                .subscriptions
                .iter_mut()
                .find(|s| s.id == done.id)
            else {
                continue;
            };
            match done.result {
                Ok(servers) => {
                    self.timings.forget(Some(done.id));
                    let old_key = sub.selected_server();
                    let count = servers.len();
                    let retained = old_key
                        .and_then(|key| servers.iter().find(|s| s.same_target(key)).map(|s| s.id));
                    let selected = retained.or_else(|| servers.first().map(|s| s.id));
                    if self.state.active == Some(sub.id) && self.state.enabled && retained.is_none()
                    {
                        self.state.enabled = false;
                    }
                    sub.remap_favorites(&servers);
                    sub.servers = Arc::new(servers);
                    self.picker.invalidate();
                    self.home_picker.invalidate();
                    sub.selected_server = selected;
                    let name = sub.name.clone();
                    self.fetch_errors.remove(&done.id);
                    self.save();
                    ctx.notify(
                        Some(Icon::Check),
                        if i18n::is_english() {
                            format!("“{}”: servers — {}", short(&name, 24), count)
                        } else {
                            format!("«{}»: серверов — {}", short(&name, 24), count)
                        },
                    );
                    ctx.request_relayout();
                }
                Err(err) => {
                    let name = sub.name.clone();
                    self.fetch_errors.insert(done.id, err);
                    ctx.notify(
                        Some(Icon::Warning),
                        if i18n::is_english() {
                            format!("Could not refresh “{}”", short(&name, 24))
                        } else {
                            format!("Не удалось обновить «{}»", short(&name, 24))
                        },
                    );
                    ctx.request_relayout();
                }
            }
        }
    }

    /// Makes `server_id` from `sub_id` the active connection target.
    fn select_server(&mut self, ctx: &mut Context, sub_id: u64, server_id: u64) {
        let mut picked = None;
        if let Some(sub) = self.state.subscriptions.iter_mut().find(|s| s.id == sub_id)
            && let Some(server) = sub.servers.iter().find(|s| s.id == server_id)
        {
            sub.selected_server = Some(server_id);
            picked = Some(server.name.clone());
        }
        if let Some(name) = picked {
            self.state.active = Some(sub_id);
            self.runner.clear_error();
            self.save();
            ctx.notify(
                Some(Icon::Check),
                if i18n::is_english() {
                    format!("Server: {}", short(&name, 28))
                } else {
                    format!("Сервер: {}", short(&name, 28))
                },
            );
            ctx.request_relayout();
        }
    }

    /// Reconcile intent before reading status, discarding failures for a
    /// superseded target. No OS, filesystem or process calls on this path.
    fn tick_runtime(&mut self, ctx: &mut Context) {
        let target = self
            .state
            .active_subscription()
            .filter(|_| self.state.enabled)
            .and_then(|sub| {
                sub.selected_server()
                    .filter(|s| s.is_valid())
                    .map(|s| (sub.id, s, &self.state.connection))
            });
        self.runner.sync(target, ctx.waker());
        if self.state.enabled && target.is_none() {
            self.state.enabled = false;
            self.save();
        }
        if let Some(err) = self.runner.poll() {
            self.state.enabled = false;
            self.save();
            ctx.notify(Some(Icon::Warning), short(&err, 72));
            ctx.request_relayout();
        }
        if self.runner.is_connected() {
            if self.running_since.is_none() {
                self.running_since = Some(ctx.time);
                ctx.request_relayout();
            }
            if self.tab == 0 {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        } else {
            self.running_since = None;
            if self.runner.is_connecting() && self.waker.is_none() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    /// Writes the subscription edited in the sheet into the state.
    /// Accepts both raw links/configuration text and Mecta/Incy crypt1
    /// envelopes, storing the decoded destination as the subscription URL.
    fn commit_editor(&mut self, ctx: &mut Context) -> bool {
        let raw = self.editor.url.trim().to_string();
        if raw.is_empty() {
            self.editor.show_error = true;
            ctx.request_relayout();
            return false;
        }
        let (url, embedded_name) = match crate::links::decode(&raw) {
            Ok(Some(link)) => (link.url, link.name),
            Ok(None) => (raw, String::new()),
            Err(err) => {
                self.editor.show_error = true;
                ctx.notify(Some(Icon::Warning), err);
                ctx.request_relayout();
                return false;
            }
        };
        let draft_name = self.editor.name.trim().to_string();
        let name = if draft_name.is_empty() {
            embedded_name
        } else {
            draft_name
        };
        if let Some(id) = self.editor.target {
            let mut display = String::new();
            let mut reload = false;
            if let Some(sub) = self.state.subscriptions.iter_mut().find(|s| s.id == id) {
                let old_url = sub.url.trim().to_string();
                display = if name.is_empty() {
                    derive_name(&url, id)
                } else {
                    name.clone()
                };
                self.picker.invalidate();
                self.home_picker.invalidate();
                sub.name = display.clone();
                sub.url = url.clone();
                if old_url != url {
                    sub.servers = Default::default();
                    sub.favorites.clear();
                    self.fetching.remove(&id);
                    self.timings.forget(Some(id));
                    sub.selected_server = None;
                    reload = true;
                    if self.state.active == Some(id) {
                        self.state.enabled = false;
                    }
                }
            }
            self.save();
            if reload {
                self.start_fetch(ctx, id);
                ctx.notify(
                    Some(Icon::Download),
                    if i18n::is_english() {
                        format!("“{}”: link changed, loading servers", short(&display, 24))
                    } else {
                        format!(
                            "«{}»: ссылка изменена, загружаю серверы",
                            short(&display, 24)
                        )
                    },
                );
            } else {
                ctx.notify(
                    Some(Icon::Check),
                    tr("Изменения сохранены", "Changes saved"),
                );
            }
            ctx.request_relayout();
        } else {
            let id = self.state.next_id.max(1);
            self.state.next_id = id + 1;
            let display = if name.is_empty() {
                derive_name(&url, id)
            } else {
                name
            };
            self.picker.invalidate();
            self.home_picker.invalidate();
            self.state.subscriptions.push(Subscription {
                id,
                name: display.clone(),
                url,
                servers: Default::default(),
                favorites: Default::default(),
                selected_server: None,
                size: TileSize::Small,
            });
            // The profile that was just added becomes the active one; the
            // connection waits for its servers to arrive.
            self.state.active = Some(id);
            self.state.enabled = false;
            self.save();
            self.start_fetch(ctx, id);
            ctx.notify(
                Some(Icon::Check),
                if i18n::is_english() {
                    format!("Subscription “{}” added", short(&display, 28))
                } else {
                    format!("Подписка «{}» добавлена", short(&display, 28))
                },
            );
            ctx.request_relayout();
        }
        true
    }

    /// Removes the subscription `id`, choosing a new active profile if needed.
    fn remove_subscription(&mut self, ctx: &mut Context, id: u64) {
        let was_active = self.state.active == Some(id);
        if was_active {
            self.state.enabled = false;
            self.runner.clear_error();
        }
        let name = self
            .state
            .subscriptions
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        self.state.subscriptions.retain(|s| s.id != id);
        if self.resize_id == Some(id) {
            self.resize_id = None;
        }
        self.picker.invalidate();
        self.home_picker.invalidate();
        self.fetching.remove(&id);
        self.timings.forget(Some(id));
        self.fetch_errors.remove(&id);
        if self.state.subscriptions.is_empty() {
            self.state.active = None;
            self.state.enabled = false;
        } else if was_active
            || !self
                .state
                .subscriptions
                .iter()
                .any(|s| Some(s.id) == self.state.active)
        {
            self.state.active = Some(self.state.subscriptions[0].id);
        }
        self.save();
        ctx.notify(
            Some(Icon::Trash),
            if i18n::is_english() {
                format!("Subscription “{}” removed", short(&name, 28))
            } else {
                format!("Подписка «{}» удалена", short(&name, 28))
            },
        );
        ctx.request_relayout();
    }

    /// Loads the servers of every empty subscription in the current profile.
    pub(crate) fn fetch_empty(&mut self, ctx: &mut Context) {
        let empty: Vec<u64> = self
            .state
            .subscriptions
            .iter()
            .filter(|s| s.servers.is_empty() && !self.fetching.contains_key(&s.id))
            .map(|s| s.id)
            .collect();
        for id in empty {
            self.start_fetch(ctx, id);
        }
    }

    /// Copies the current workspace into its profile entry before leaving it.
    fn store_current_profile(&mut self) {
        self.state.sync_active_profile();
    }

    /// Switches the active profile: stops the engine, saves the old workspace
    /// and loads the target profile with fresh, disconnected runtime state.
    pub(crate) fn switch_profile(&mut self, ctx: &mut Context, id: u64) {
        if id == self.state.active_profile || !self.state.profiles.iter().any(|p| p.id == id) {
            return;
        }
        let target = self
            .state
            .profiles
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .expect("profile checked above");
        self.runner.stop();
        self.runner.clear_error();
        // Leaving a profile always disconnects it.
        self.state.enabled = false;
        self.store_current_profile();
        // The target also starts disconnected so profiles never leak a live
        // tunnel into the next person's workspace.
        self.state.adopt_profile(&target);
        self.state.enabled = false;
        self.fetching.clear();
        self.picker = Default::default();
        self.home_picker = Default::default();
        self.timings.forget(None);
        self.dns_draft = None;
        self.dns_error = None;
        self.port_error = None;
        self.fetch_errors.clear();
        self.editor = Editor::default();
        self.sheet_open = false;
        self.delete_open = false;
        self.delete_id = None;
        self.reset_open = false;
        self.server_sheet_open = false;
        self.resize_id = None;
        self.profile_sheet_open = false;

        self.port_error = None;
        self.dns_error = None;
        self.quick_link.clear();
        self.quick_error = false;
        self.profile_name_draft = self
            .state
            .active_profile()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
        self.pro_mode_toggle = self.state.experience.is_pro();
        self.port_draft = self.state.connection.port.to_string();
        self.save();
        let name = self
            .state
            .active_profile()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        ctx.notify(
            Some(Icon::User),
            if i18n::is_english() {
                format!("Profile: {}", short(&name, 26))
            } else {
                format!("Профиль: {}", short(&name, 26))
            },
        );
        self.fetch_empty(ctx);
        ctx.request_relayout();
    }

    /// Creates a new profile and switches to it.
    pub(crate) fn add_profile(&mut self, ctx: &mut Context, name: &str) {
        let id = self.state.next_profile_id();
        let name = name.trim();
        let name = if name.is_empty() {
            if i18n::is_english() {
                format!("Profile {id}")
            } else {
                format!("Профиль {id}")
            }
        } else {
            short(name, 40).trim().to_string()
        };
        self.store_current_profile();
        self.state.profiles.push(Profile {
            id,
            name,
            ..Profile::default()
        });
        self.switch_profile(ctx, id);
    }

    /// Removes a profile. The last profile and the currently active one cannot
    /// be removed from the switcher (switch away first).
    pub(crate) fn remove_profile(&mut self, ctx: &mut Context, id: u64) {
        if id == self.state.active_profile || self.state.profiles.len() <= 1 {
            return;
        }
        let name = self
            .state
            .profiles
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.state.profiles.retain(|p| p.id != id);
        self.save();
        ctx.notify(
            Some(Icon::Trash),
            if i18n::is_english() {
                format!("Profile “{}” removed", short(&name, 24))
            } else {
                format!("Профиль «{}» удалён", short(&name, 24))
            },
        );
        ctx.request_relayout();
    }

    /// Replaces the profile with `new_name` and saves.
    pub(crate) fn rename_profile(&mut self, ctx: &mut Context, new_name: &str) {
        let name = new_name.trim();
        if name.is_empty() {
            return;
        }
        let name = short(name, 40).trim().to_string();
        let id = self.state.active_profile;
        if let Some(profile) = self.state.profiles.iter_mut().find(|p| p.id == id) {
            profile.name = name;
        }
        self.save();
        ctx.request_relayout();
    }

    /// Weak references prevent address reuse without retaining removed server
    /// data. Arc::make_mut dissociates them on edits, including in-place renames.
    fn tray_lists_current(&self) -> bool {
        self.tray_lists.len() == self.state.subscriptions.len()
            && self
                .tray_lists
                .iter()
                .zip(&self.state.subscriptions)
                .all(|(seen, sub)| {
                    std::ptr::eq(seen.as_ptr(), std::sync::Arc::as_ptr(&sub.servers))
                })
    }

    /// Keeps the tray menu and tooltip in sync with the current state.
    fn sync_tray(&mut self) {
        if self.tray.is_none() {
            return;
        }
        let ready = self
            .state
            .active_subscription()
            .and_then(|sub| sub.selected_server())
            .is_some_and(|server| server.is_valid());
        let connected = self.state.enabled && self.runner.is_connected();
        let split_available = !self.state.connection.split.apps.is_empty();
        let signature = {
            let mut hash = DefaultHasher::new();
            (
                i18n::is_english(),
                self.state.onboarded,
                connected,
                self.state.enabled,
                ready,
                self.state.active,
                self.state.connection.mode.index(),
                self.state.connection.engine.index(),
                self.state.connection.dns.index(),
                self.state.connection.split.enabled,
                split_available,
            )
                .hash(&mut hash);
            for sub in &self.state.subscriptions {
                (sub.id, &sub.name, sub.selected_server, sub.servers.len()).hash(&mut hash);
            }
            hash.finish()
        };
        if self.tray_signature == Some(signature) && self.tray_lists_current() {
            return;
        }
        self.tray_signature = Some(signature);
        self.tray_lists.clear();
        self.tray_lists.extend(
            self.state
                .subscriptions
                .iter()
                .map(|s| std::sync::Arc::downgrade(&s.servers)),
        );
        let state = tray::State {
            english: i18n::is_english(),
            onboarded: self.state.onboarded,
            connected,
            enabled: self.state.enabled,
            can_toggle: self.state.onboarded && (ready || self.state.enabled),
            active_sub: self.state.active,
            mode: self.state.connection.mode.index(),
            engine: self.state.connection.engine.index(),
            dns: self.state.connection.dns.index(),
            split_enabled: self.state.connection.split.enabled,
            split_available,
            subscriptions: self
                .state
                .subscriptions
                .iter()
                .map(|sub| tray::SubscriptionEntry {
                    id: sub.id,
                    name: sub.name.clone(),
                    selected: sub.selected_server,
                    servers: sub
                        .servers
                        .iter()
                        .map(|server| tray::ServerEntry {
                            id: server.id,
                            name: server.name.clone(),
                        })
                        .collect(),
                })
                .collect(),
        };
        if let Some(tray) = self.tray.as_mut() {
            tray.sync(state);
        }
    }

    /// Shows the window from the tray or hides it there.
    fn set_window_visible(&mut self, ctx: &mut Context, visible: bool) {
        let was_visible = self.window_visible;
        self.window_visible = visible;
        if visible {
            ctx.show_window();
            if !was_visible {
                if self.state.prefs.effects.launch && !ctx.theme.reduce_motion {
                    motion::reset(ctx);
                    self.launch_at = Some(ctx.motion.time);
                }
                ctx.request_repaint();
            }
        } else {
            ctx.hide_window();
        }
    }

    /// Mirrors the Home power button for the tray connection item.
    fn toggle_tray_connection(&mut self, ctx: &mut Context) {
        if !self.state.onboarded {
            return;
        }
        let ready = self
            .state
            .active_subscription()
            .and_then(|sub| sub.selected_server())
            .is_some_and(|server| server.is_valid());
        if ready || self.state.enabled {
            self.runner.clear_error();
            self.state.enabled = !self.state.enabled;
            self.save();
            ctx.request_relayout();
        }
    }

    /// Applies tray clicks and menu actions queued since the last frame.
    fn poll_tray(&mut self, ctx: &mut Context) {
        let actions = match &self.tray {
            Some(tray) => tray.drain(),
            None => return,
        };
        for action in actions {
            match action {
                tray::Action::Open => self.set_window_visible(ctx, true),
                tray::Action::ToggleVisibility => {
                    let visible = !self.window_visible;
                    self.set_window_visible(ctx, visible);
                }
                tray::Action::Toggle => self.toggle_tray_connection(ctx),
                tray::Action::Quit => {
                    self.quitting = true;
                    ctx.quit();
                    break;
                }
                tray::Action::SelectServer { sub, server } => {
                    self.select_server(ctx, sub, server);
                }
                tray::Action::Refresh => {
                    if self.state.onboarded {
                        let ids: Vec<u64> =
                            self.state.subscriptions.iter().map(|sub| sub.id).collect();
                        for id in ids {
                            self.start_fetch(ctx, id);
                        }
                        ctx.request_repaint();
                    }
                }
                tray::Action::SetMode(index) => {
                    if self.state.onboarded {
                        let mode = ConnectionMode::from_index(index);
                        if self.state.connection.mode != mode {
                            self.state.connection.mode = mode;
                            self.runner.clear_error();
                            self.save();
                            ctx.request_relayout();
                        }
                    }
                }
                tray::Action::SetEngine(index) => {
                    if self.state.onboarded {
                        let engine = Engine::from_index(index);
                        if self.state.connection.engine != engine {
                            self.state.connection.engine = engine;
                            self.runner.clear_error();
                            self.save();
                            ctx.request_relayout();
                        }
                    }
                }
                tray::Action::SetDns(index) => {
                    if self.state.onboarded && index < 4 {
                        let dns = DnsMode::from_index(index);
                        if self.state.connection.dns != dns {
                            self.state.connection.dns = dns;
                            if dns != DnsMode::Custom {
                                self.dns_draft = None;
                                self.dns_error = None;
                            }
                            self.runner.clear_error();
                            self.save();
                            ctx.request_relayout();
                        }
                    }
                }
                tray::Action::ToggleSplit => {
                    if self.state.onboarded && !self.state.connection.split.apps.is_empty() {
                        self.state.connection.split.enabled = !self.state.connection.split.enabled;
                        self.runner.clear_error();
                        self.save();
                        ctx.request_relayout();
                    }
                }
            }
        }
    }

    /// Applies the editable port draft if it is a valid proxy port.
    pub(crate) fn commit_port_draft(&mut self) -> bool {
        let Ok(port) = self.port_draft.trim().parse::<u16>() else {
            return false;
        };
        if !(1024..=65534).contains(&port) {
            return false;
        }
        if self.state.connection.port != port {
            self.state.connection.port = port;
            self.save();
            return true;
        }
        true
    }
}

/// Shortens `text` to at most `max` characters with an ellipsis.
pub(crate) fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Turns a Ctrl/Cmd+V that arrived as a plain `v` key into pasted text.
///
/// `rust-glass` 0.4 decides whether a key press is a paste using the
/// modifier state of the previous frame. A quick Ctrl+V therefore often
/// reaches the app as `Key::Char('v')` (with `command` set on the key's
/// saved modifiers) and focused text fields ignore it. Reading the clipboard
/// here and feeding `input.text` makes paste work no matter which frame the
/// modifier change landed in; when `rust-glass` did handle paste itself the
pub(crate) fn pull_clipboard_paste(ctx: &mut Context) {
    let paste = ctx.input.keys.iter().position(|(key, modifiers)| {
        let chord = modifiers.command || modifiers.ctrl;
        chord && matches!(key, Key::Char('v' | 'V' | 'м' | 'М' | '\x16'))
    });
    let Some(index) = paste else {
        return;
    };
    ctx.input.keys.remove(index);

    pull_clipboard_paste_with(ctx, || {
        arboard::Clipboard::new()
            .ok()
            .and_then(|mut clipboard| clipboard.get_text().ok())
    });
}

/// Testable core of [`pull_clipboard_paste`]: reads `read` and appends clean
/// text to `input.text`.
pub(crate) fn pull_clipboard_paste_with(ctx: &mut Context, read: impl FnOnce() -> Option<String>) {
    let Some(text) = read() else { return };
    // Keep newlines for multi-line fields; strip CR and other controls.
    let clean: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect();
    if !clean.is_empty() {
        ctx.input.text.push_str(&clean);
        ctx.request_relayout();
    }
}

impl App for Mecta {
    fn window_created(&mut self, window: &rust_glass::winit::window::Window) {
        self.system_dark = window
            .theme()
            .map(|t| t == rust_glass::winit::window::Theme::Dark);
    }

    fn setup(&mut self, ctx: &mut Context) {
        i18n::set(self.state.prefs.language);
        self.waker = ctx.waker();
        widgets::load_fonts(ctx);
        self.ensure_photo(ctx);
        if let Some(icon) = self.icon.take().or_else(app_window_icon) {
            if let Some(waker) = ctx.waker()
                && std::env::var_os("MECTA_NO_TRAY").is_none()
            {
                match tray::Tray::new(icon.clone(), waker) {
                    Ok(tray) => self.tray = Some(tray),
                    Err(err) => eprintln!("mecta: system tray unavailable: {err}"),
                }
            }
            self.brand.logo = Some(ctx.add_image(icon.width, icon.height, icon.rgba));
        }
        apply(ctx, &self.state.prefs);
    }

    fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        self.poll_tray(ctx);
        if !self.startup_ready(ctx) {
            self.sync_tray();
            return;
        }
        i18n::set(self.state.prefs.language);
        self.sync_tray();
        self.ensure_photo(ctx);
        if self.power_photo.update(ctx, &mut self.state.prefs) {
            self.save();
        }

        self.pump_art(ctx);
        if self.state.prefs.system_theme
            && let Some(dark) = self.system_dark
        {
            self.state.prefs.dark = dark;
        }
        apply(ctx, &self.state.prefs);
        diagnostics::begin(ctx, self, _info);
        self.step_navigation(ctx);
        if self.state.onboarded {
            background::draw(ctx, &self.state.prefs, self.photo.as_ref());
        }

        if let Some(t) = self.launch_at
            && (ctx.theme.reduce_motion
                || (ctx.motion.time - t) * self.state.prefs.effects.speed as f64 > 0.62
                || ctx.input.take_key(Key::Escape))
        {
            self.launch_at = None;
        }
        if self.first_frame {
            self.first_frame = false;
            if self.state.prefs.effects.launch && !ctx.theme.reduce_motion {
                self.launch_at = Some(ctx.motion.time);
            }
            if self.launch_at.is_some() && self.state.prefs.effects.morph {
                motion::reset(ctx);
            }
            ctx.request_repaint();
            let empty: Vec<u64> = self
                .state
                .subscriptions
                .iter()
                .filter(|s| s.servers.is_empty())
                .map(|s| s.id)
                .collect();
            for id in empty {
                self.start_fetch(ctx, id);
            }
        }
        self.poll_fetches(ctx);
        let checking = self.timings.progress().is_some();
        let changed_engine = self.timings.engine() != Some(self.state.connection.engine);
        self.timings.poll(ctx, self.state.connection.engine);
        if (changed_engine || checking && self.timings.progress().is_none())
            && self.state.prefs.effects.server_order == 2
        {
            self.picker.invalidate();
            self.home_picker.invalidate();
        }

        // Clipboard paste works even when the key arrives with a stale
        // modifier snapshot from the host layer.
        pull_clipboard_paste(ctx);

        // First launch owns the whole window until the mode and the first
        // profile are chosen.
        if !self.state.onboarded {
            self.tick_runtime(ctx);
            onboarding::screen(ctx, self);
            self.sync_tray();
            feedback::show(ctx, self);
            return;
        }

        if self.secrets.is_open() {
            self.tick_runtime(ctx);
            self.dispatch_fetches(ctx);
            self.sync_tray();
            if self.secrets.show(ctx, &mut self.state.secrets) {
                self.save();
            }
            diagnostics::end(ctx, self);
            return;
        }
        let screen = ctx.screen;
        let modal_open = self.sheet_open
            || self.delete_open
            || self.profile_delete.is_some()
            || self.reset_open
            || self.customize_open
            || self.server_sheet_open
            || self.profile_sheet_open;

        // Keyboard shortcuts: Ctrl/Cmd+1, +2 and +3 switch tabs, Ctrl/Cmd+N adds a
        // subscription on Home.
        if !modal_open && (ctx.input.modifiers.command || ctx.input.modifiers.ctrl) {
            if ctx.input.take_key(Key::Char('f')) {
                self.picker.open();
                self.server_sheet_open = true;
                ctx.request_relayout();
            }
            let mut switched = false;
            if ctx.input.take_key(Key::Char('1')) && self.tab != 0 {
                self.tab = 0;
                switched = true;
            }
            if ctx.input.take_key(Key::Char('2')) && self.tab != 1 {
                self.tab = 1;
                switched = true;
            }
            if ctx.input.take_key(Key::Char('3')) && self.tab != 2 {
                self.tab = 2;
                switched = true;
            }
            if switched {
                motion::reset(ctx);
                ctx.request_relayout();
            }
            if self.tab == 0 && ctx.input.take_key(Key::Char('n')) {
                self.open_add();
                ctx.request_relayout();
            }
        }

        // Requests collected by Settings during the UI pass.
        if let Some(id) = self.profile_switch_request.take() {
            self.switch_profile(ctx, id);
        }
        if std::mem::take(&mut self.profile_add_request) {
            let name = std::mem::take(&mut self.new_profile_name);
            self.add_profile(ctx, &name);
        }
        if self.pro_mode_toggle != self.state.experience.is_pro() {
            let new_mode = if self.pro_mode_toggle {
                Experience::Pro
            } else {
                Experience::Simple
            };
            self.state.experience = new_mode;
            if new_mode == Experience::Simple && self.settings_section == 3 {
                self.settings_section = 0;
            }
            self.save();
            motion::reset(ctx);
            ctx.request_relayout();
        }

        // Detect a tab change so the spring slides in from the right side.
        if self.tab != self.last_tab {
            self.last_tab = self.tab;
            self.last_scroll = 0.0;
            self.scroll_spring.set(0.0);
            self.scroll_pulse = 0.0;
            motion::reset(ctx);
        }

        // A stable spring tracks the selected index. Retargeting keeps velocity
        // even when a shortcut reverses direction during a transition.
        let offset = motion::page_offset(ctx, self.tab, &self.state.prefs);
        let mut area = self.page_rect(screen).translate(offset);
        // A subtle elastic follow-through while scrolling, without changing
        // the layout width/height so the scroll area stays stable.
        let pulse = self.scroll_pulse.clamp(-18.0, 18.0);
        if pulse.abs() > 0.001 {
            area = area.translate(vec2(0.0, pulse * 0.22));
        }
        let tab = self.tab;
        region(ctx, "page", area, |ui| match tab {
            1 => settings::page(ui, self),
            2 => support::page(ui, self),
            _ => home::page(ui, self),
        });

        // Escape leaves the block resize mode, unless a popup or sheet took it.
        if !modal_open
            && self.tab == 0
            && self.resize_id.is_some()
            && ctx.input.take_key(Key::Escape)
        {
            self.resize_id = None;
            ctx.request_relayout();
        }

        // Add/edit sheet, called every frame so it can animate out.
        let was_open = self.sheet_open;
        let outcome = home::editor_sheet(ctx, &mut self.sheet_open, &mut self.editor);
        if outcome == home::EditorOutcome::Save
            && (was_open || self.sheet_open)
            && !self.commit_editor(ctx)
        {
            self.sheet_open = true;
        }

        // Server picker sheet. It stays open while a refresh is running.
        let mut server_open = self.server_sheet_open;
        let server_action = home::server_sheet(ctx, &mut server_open, self);
        self.server_action(ctx, server_action);
        customize::sheet_editor(ctx, self);
        self.server_sheet_open = server_open;

        // Profile switcher sheet for shared computers.
        let mut profile_open = self.profile_sheet_open;
        let mut new_name = std::mem::take(&mut self.new_profile_name);
        let profile_action = shell::profile_sheet(ctx, &mut profile_open, self, &mut new_name);
        self.new_profile_name = new_name;
        self.profile_sheet_open = profile_open;
        match profile_action {
            Some(shell::ProfileSheetAction::Switch(id)) => self.switch_profile(ctx, id),
            Some(shell::ProfileSheetAction::Add) => {
                let name = std::mem::take(&mut self.new_profile_name);
                self.add_profile(ctx, &name);
            }
            Some(shell::ProfileSheetAction::Remove(id)) => {
                self.profile_delete = Some(id);
                ctx.request_relayout();
            }
            None => {}
        }

        let mut confirm_profile = self.profile_delete.is_some();
        let name = self
            .profile_delete
            .and_then(|id| self.state.profiles.iter().find(|p| p.id == id))
            .map(|p| short(&p.name, 35))
            .unwrap_or_default();
        let message = if i18n::is_english() {
            format!("“{name}” and its subscriptions will be permanently deleted.")
        } else {
            format!("Профиль «{name}» и его подписки будут удалены без возможности восстановления.")
        };
        if let Some(1) = glass_alert(
            ctx,
            Id::new("delete-profile"),
            &mut confirm_profile,
            tr("Удалить профиль?", "Delete profile?"),
            &message,
            &[tr("Отмена", "Cancel"), tr("Удалить", "Delete")],
        ) && let Some(id) = self.profile_delete
        {
            self.remove_profile(ctx, id);
        }
        if !confirm_profile {
            self.profile_delete = None;
        }

        // Delete confirmation.
        let pending = self.delete_id.and_then(|id| {
            self.state
                .subscriptions
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.name.clone())
        });
        let message = match pending {
            Some(name) => {
                if i18n::is_english() {
                    format!(
                        "Subscription “{}” will be deleted. This action cannot be undone.",
                        short(&name, 40)
                    )
                } else {
                    format!(
                        "Подписка «{}» будет удалена. Это действие нельзя отменить.",
                        short(&name, 40)
                    )
                }
            }
            None => String::new(),
        };
        let mut delete_open = self.delete_open;
        {
            if let Some(choice) = glass_alert(
                ctx,
                Id::new("delete-alert"),
                &mut delete_open,
                tr("Удалить подписку?", "Delete subscription?"),
                &message,
                if i18n::is_english() {
                    &["Cancel", "Delete"]
                } else {
                    &["Отмена", "Удалить"]
                },
            ) {
                if choice == 1
                    && let Some(id) = self.delete_id
                {
                    self.remove_subscription(ctx, id);
                }
                self.delete_id = None;
            }
        }
        if !delete_open {
            self.delete_id = None;
        }
        self.delete_open = delete_open;

        // Reset confirmation from Settings.
        let mut reset_open = self.reset_open;
        {
            if let Some(choice) = glass_alert(
                ctx,
                Id::new("reset-alert"),
                &mut reset_open,
                tr("Сбросить Mecta?", "Reset Mecta?"),
                tr(
                    "Все профили, подписки и настройки будут удалены без возможности восстановления.",
                    "All profiles, subscriptions and settings will be permanently deleted.",
                ),
                if i18n::is_english() {
                    &["Cancel", "Reset"]
                } else {
                    &["Отмена", "Сбросить"]
                },
            ) && choice == 1
            {
                self.runner.stop();
                self.runner.clear_error();
                self.fetching.clear();
                self.picker = Default::default();
                self.home_picker = Default::default();
                self.timings.forget(None);
                self.dns_draft = None;
                self.dns_error = None;
                self.port_error = None;
                self.split_error = None;
                self.split_draft.clear();
                self.fetch_errors.clear();
                self.server_sheet_open = false;
                self.profile_sheet_open = false;
                self.resize_id = None;

                self.photos.cancel();
                self.power_photo.clear(ctx);
                if let Some(photo) = self.photo.take() {
                    ctx.remove_image(photo.image);
                }
                self.photo_loaded_path = None;
                self.appearance_draft.clear();
                self.secrets = Default::default();
                self.quick_link.clear();
                self.quick_error = false;
                self.settings_section = 0;
                self.profile_delete = None;
                self.state = Persisted::default();
                // Reset returns to the first-launch tour so the next step is
                // choosing the mode and the first profile again.
                self.state.onboarded = false;
                self.state.experience = Experience::Simple;
                self.state.profiles.clear();
                self.state.active_profile = 0;
                self.onboarding_step = 0;
                self.onboarding_transition = None;
                self.onboarding_original = None;
                self.onboarding_hello_at = ctx.motion.time;
                self.onboarding_veil_at = None;
                self.onboarding_name.clear();
                self.port_error = None;
                self.dns_draft = None;
                self.pro_mode_toggle = false;
                motion::reset(ctx);
                self.new_profile_name.clear();
                self.editor = Editor::default();
                self.delete_open = false;
                self.delete_id = None;
                self.photo_error = None;
                self.port_draft = self.state.connection.port.to_string();
                self.ensure_photo(ctx);
                self.save();
                ctx.notify(
                    Some(Icon::Check),
                    tr(
                        "Настройки и подписки сброшены",
                        "Settings and subscriptions reset",
                    ),
                );
                ctx.request_relayout();
            }
        }
        self.reset_open = reset_open;

        // Bring the engine in line with the state changed by this frame.
        self.tick_runtime(ctx);

        // Floating glass navigation: vertical tabs or the built-in dock.
        // In dock mode a centered pill at the top holds the profile selector
        // and background/theme controls, outside the dock itself.
        if self.nav_dock.value < 0.998 {
            shell::sidebar(ctx, self);
        }
        if self.nav_dock.value > 0.002 {
            shell::top_bar(ctx, self);
            let items = shell::tabs();
            let visible_y = screen.max.y - 56.0;
            let hidden_y = screen.max.y + 76.0;
            let center = vec2(
                screen.center().x,
                hidden_y + (visible_y - hidden_y) * self.nav_dock.value,
            );
            if self.nav_dock.value >= 0.998 {
                feedback::arrival(
                    ctx,
                    self,
                    Rect::from_center_size(center, Vec2::splat(38.)),
                    true,
                );
            }
            if TabBar::new(&mut self.tab, &items)
                .style(shell::tab_style(self.state.prefs.effects.tab_style))
                .show_at(ctx, Id::new("dock-tabs"), center)
            {
                motion::reset(ctx);
                ctx.request_relayout();
            }
        }

        // The onboarding wash stays behind for a moment after the tour ends
        // and lifts while the app shell settles in, so the hand-off is one
        // continuous fade instead of a cut.
        if let Some(start) = self.onboarding_veil_at {
            let p = if ctx.theme.reduce_motion {
                1.0
            } else {
                ((ctx.motion.time - start) / onboarding::APP_VEIL_TIME).clamp(0.0, 1.0) as f32
            };
            if p >= 1.0 {
                self.onboarding_veil_at = None;
            } else {
                let wash = 1.0 - smoothstep(0.0, 1.0, p);
                let dark = ctx.theme.dark;
                let screen = ctx.screen;
                let layer = ctx.layer(Id::new("app-reveal"), Order::Modal);
                {
                    let mut painter = ctx.painter(layer, screen);
                    painter.fill(
                        screen,
                        0.0,
                        Color::black(if dark { 0.34 } else { 0.22 } * wash),
                    );
                    painter.gradient(
                        screen,
                        0.0,
                        Color::black(if dark { 0.16 } else { 0.04 } * wash),
                        Color::black(if dark { 0.48 } else { 0.30 } * wash),
                        vec2(0.0, 1.0),
                    );
                }
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }

        self.dispatch_fetches(ctx);
        self.sync_tray();
        feedback::show(ctx, self);
        diagnostics::end(ctx, self);
        if self.secrets.finish(
            ctx,
            &mut self.state.secrets,
            self.tab,
            self.settings_section,
            modal_open,
        ) {
            self.save();
        }
    }

    fn file_dropped(&mut self, ctx: &mut Context, path: &Path) {
        if pro::custom_background_allowed() {
            self.photos
                .request(ctx, PhotoSource::File(path.to_path_buf()), true);
            ctx.request_repaint();
        }
    }

    fn close_requested(&mut self, ctx: &mut Context) -> bool {
        if self.tray.is_some() && !self.quitting {
            self.set_window_visible(ctx, false);
            false
        } else {
            true
        }
    }

    fn wake(&mut self, ctx: &mut Context) {
        self.poll_tray(ctx);
        if !ctx.visible && self.startup.is_none() {
            self.poll_fetches(ctx);
            self.dispatch_fetches(ctx);
            self.timings.poll(ctx, self.state.connection.engine);
        }
        self.tick_runtime(ctx);
        self.sync_tray();
    }
}

fn main() -> Result<(), String> {
    // rustls 0.23.48 deprecated the ring provider in favour of post-quantum
    // capable providers, but Mecta builds without aws-lc-rs to keep the
    // dependency footprint small. Keep using ring until it is removed.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    provider
        .install_default()
        .map_err(|_| "Failed to install TLS crypto provider".to_string())?;

    #[cfg(target_os = "linux")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(runtime::linux_tun::FLAG))
    {
        return runtime::linux_tun::run(&std::env::args().skip(2).collect::<Vec<_>>())
            .map_err(|e| e.to_string());
    }
    ensure_linux_window_libs();
    let mut app = Mecta::with_state(Persisted::default());
    app.load_async();
    app.icon = app_window_icon();
    let options = Options {
        title: "Mecta".into(),
        size: (1240.0, 780.0),
        min_size: (640.0, 520.0),
        icon: app.icon.clone(),
        ..Default::default()
    };
    run(options, app)
}

/// On NixOS a minimal `nix-shell -p gcc` does not expose the runtime
/// libraries that winit/rust-glass load dynamically (Wayland/X11, xkbcommon,
/// EGL/Vulkan). Add the system and Nix store library directories to
/// `LD_LIBRARY_PATH` and re-exec once so the dynamic loader can find them.
#[cfg(target_os = "linux")]
fn ensure_linux_window_libs() {
    use std::env;
    use std::ffi::CString;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    const MARKER: &str = "MECTA_LINUX_LIBS_READY";
    if env::var_os(MARKER).is_some() {
        return;
    }

    let wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let wanted: &[&str] = if wayland {
        &[
            "libwayland-client.so.0",
            "libwayland-egl.so.1",
            "libwayland-cursor.so.0",
            "libxkbcommon.so.0",
            "libvulkan.so.1",
        ]
    } else {
        &[
            "libX11.so.6",
            "libX11-xcb.so.1",
            "libXcursor.so.1",
            "libXi.so.6",
            "libxkbcommon.so.0",
            "libxkbcommon-x11.so.0",
            "libvulkan.so.1",
        ]
    };

    let already_available = wanted.iter().all(|name| {
        let Ok(cname) = CString::new(*name) else {
            return false;
        };
        // SAFETY: dlopen with a valid NUL-terminated string; handle is closed.
        unsafe {
            let handle = libc::dlopen(cname.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
            if handle.is_null() {
                false
            } else {
                libc::dlclose(handle);
                true
            }
        }
    });
    if already_available {
        return;
    }

    let mut dirs: Vec<PathBuf> = env::var("LD_LIBRARY_PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    fn add_dir(dirs: &mut Vec<PathBuf>, path: PathBuf) {
        if path.is_dir() && !dirs.contains(&path) {
            dirs.push(path);
        }
    }
    fn store_token(lib: &str) -> String {
        if lib.starts_with("libwayland") {
            "wayland-".to_string()
        } else if lib.starts_with("libxkbcommon") {
            "libxkbcommon".to_string()
        } else if lib.starts_with("libX11") {
            "libx11".to_string()
        } else if lib.starts_with("libvulkan") {
            "vulkan".to_string()
        } else {
            lib.split(".so").next().unwrap_or(lib).to_ascii_lowercase()
        }
    }

    add_dir(&mut dirs, PathBuf::from("/run/current-system/sw/lib"));
    add_dir(&mut dirs, PathBuf::from("/run/opengl-driver/lib"));
    if let Ok(user) = env::var("USER") {
        add_dir(
            &mut dirs,
            PathBuf::from("/etc/profiles/per-user")
                .join(user)
                .join("lib"),
        );
    }
    if let Some(home) = env::var_os("HOME") {
        add_dir(&mut dirs, PathBuf::from(home).join(".nix-profile/lib"));
    }

    // Steam and other multilib users have both ELF classes in /nix/store.
    // A filename match alone can stop the search at a 32-bit copy.
    fn native_library(path: &Path) -> bool {
        use std::io::Read;
        let mut header = [0u8; 5];
        let class = if cfg!(target_pointer_width = "64") {
            2
        } else {
            1
        };
        std::fs::File::open(path)
            .and_then(|mut file| file.read_exact(&mut header))
            .is_ok()
            && &header[..4] == b"\x7fELF"
            && header[4] == class
    }
    let mut remaining: Vec<_> = wanted
        .iter()
        .copied()
        .filter(|lib| !dirs.iter().any(|dir| native_library(&dir.join(lib))))
        .map(|lib| (lib, store_token(lib)))
        .collect();
    let store = Path::new("/nix/store");
    if !remaining.is_empty()
        && store.is_dir()
        && let Ok(entries) = std::fs::read_dir(store)
    {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !remaining.iter().any(|(_, token)| name.contains(token)) {
                continue;
            }
            for sub in ["lib", "lib64"] {
                let lib_dir = entry.path().join(sub);
                let before = remaining.len();
                remaining.retain(|(lib, _)| !native_library(&lib_dir.join(lib)));
                if remaining.len() < before {
                    add_dir(&mut dirs, lib_dir);
                }
            }
            if remaining.is_empty() {
                break;
            }
        }
    }

    let new_path = env::join_paths(&dirs).ok();
    let old_path = env::var_os("LD_LIBRARY_PATH");
    if new_path.is_none() || new_path == old_path {
        return;
    }
    let Ok(exe) = env::current_exe() else { return };
    let err = Command::new(exe)
        .args(env::args_os().skip(1))
        .env("LD_LIBRARY_PATH", new_path.unwrap())
        .env(MARKER, "1")
        .exec();
    eprintln!("mecta: failed to re-exec with library paths: {err}");
}

#[cfg(not(target_os = "linux"))]
fn ensure_linux_window_libs() {}

fn app_window_icon() -> Option<WindowIcon> {
    let (width, height, rgba) = about::decode_logo().ok()?;
    Some(WindowIcon {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests;
