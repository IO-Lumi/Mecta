//! Mecta — subscription profiles and the connection switch, drawn as an
//! Apple-style Liquid Glass desktop app with [`rust_glass`].
//!
//! The window holds a floating dock with two tabs: Home manages the
//! subscriptions and turns the connection on and off, Settings shapes the
//! appearance. Everything is stored in `config.json`.

mod about;
mod appearance;
mod background;
mod blocks;
mod config;
mod home;
mod runtime;
mod settings;
mod state;
mod subscription;
mod widgets;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use rust_glass::input::Key;
use rust_glass::prelude::*;

use crate::appearance::apply;
use crate::background::{BackgroundInk, LoadedPhoto, background_luminance, ink};
use crate::runtime::{Controller, SessionKey};
use crate::state::{
    BackgroundMode, Persisted, Server, Subscription, TileSize, derive_name,
};
use crate::widgets::glass_alert;

/// Result of one background subscription download.
struct FetchResult {
    sub_id: u64,
    url: String,
    result: Result<Vec<Server>, String>,
}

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
}

/// The whole application state.
pub struct Mecta {
    pub(crate) state: Persisted,
    /// The selected dock tab: 0 Home, 1 Settings.
    pub(crate) tab: usize,
    pub(crate) editor: Editor,
    pub(crate) sheet_open: bool,
    pub(crate) delete_open: bool,
    pub(crate) delete_id: Option<u64>,
    pub(crate) reset_open: bool,
    /// Server picker sheet on Home.
    pub(crate) server_sheet_open: bool,
    /// Subscription block that is waiting for a new grid size, if any.
    pub(crate) resize_id: Option<u64>,
    /// Engine process supervisor.
    pub(crate) runner: Controller,
    /// Subscriptions whose servers are being downloaded, with the URL that is
    /// being fetched so an edited link cannot apply an old result.
    pub(crate) fetching: HashMap<u64, String>,
    /// Last download error per subscription. Old servers are kept.
    pub(crate) fetch_errors: HashMap<u64, String>,
    fetch_tx: Sender<FetchResult>,
    fetch_rx: Receiver<FetchResult>,
    /// Downloads servers of empty subscriptions once after startup.
    first_frame: bool,
    /// Decoded background photo uploaded to the GPU, if any.
    pub(crate) photo: Option<LoadedPhoto>,
    /// App logo and the custom SVG banner shown in About.
    pub(crate) brand: about::BrandAssets,
    /// Photo path the upload state belongs to, including failed attempts.
    photo_loaded_path: Option<PathBuf>,
    /// Why the chosen photo could not be shown, if it failed.
    pub(crate) photo_error: Option<String>,
}

impl Mecta {
    /// Loads persisted subscriptions and preferences.
    fn new() -> Self {
        let (fetch_tx, fetch_rx) = mpsc::channel();
        Self {
            state: Persisted::load(),
            tab: 0,
            editor: Editor::default(),
            sheet_open: false,
            delete_open: false,
            delete_id: None,
            reset_open: false,
            server_sheet_open: false,
            resize_id: None,
            runner: Controller::default(),
            fetching: HashMap::new(),
            fetch_errors: HashMap::new(),
            fetch_tx,
            fetch_rx,
            first_frame: true,
            photo: None,
            brand: about::BrandAssets::default(),
            photo_loaded_path: None,
            photo_error: None,
        }
    }

    /// Readable text colors for whatever background is currently shown.
    pub(crate) fn bg_ink(&self) -> BackgroundInk {
        ink(background_luminance(&self.state.prefs, self.photo.as_ref()))
    }

    /// Keeps the uploaded photo in sync with `prefs.background_photo`.
    fn ensure_photo(&mut self, ctx: &mut Context) {
        let want = self.state.prefs.background_photo.trim().to_string();
        if want.is_empty() {
            if let Some(photo) = self.photo.take() {
                ctx.remove_image(photo.image);
            }
            self.photo_loaded_path = None;
            return;
        }
        let want_path = PathBuf::from(&want);
        if self.photo_loaded_path.as_deref() == Some(want_path.as_path())
            && (self.photo.is_some() || self.photo_error.is_some())
        {
            return;
        }
        self.photo_loaded_path = Some(want_path.clone());
        match self.upload_photo(ctx, &want_path) {
            Ok(()) => self.photo_error = None,
            Err(err) => self.photo_error = Some(err),
        }
    }

    /// Decodes `path`, uploads it and makes it the current photo. On failure
    /// the previous photo is kept.
    fn upload_photo(&mut self, ctx: &mut Context, path: &Path) -> Result<(), String> {
        let prepared = background::prepare_photo(path)?;
        if let Some(old) = self.photo.take() {
            ctx.remove_image(old.image);
        }
        let image = ctx.add_image(prepared.width, prepared.height, prepared.rgba);
        self.photo = Some(LoadedPhoto {
            image,
            width: prepared.width,
            height: prepared.height,
            path: path.to_path_buf(),
            luminance: prepared.luminance,
        });
        self.photo_loaded_path = Some(path.to_path_buf());
        Ok(())
    }

    /// Uses `path` as the background photo, switching to photo mode.
    fn adopt_photo(&mut self, ctx: &mut Context, path: PathBuf) {
        match self.upload_photo(ctx, &path) {
            Ok(()) => {
                self.photo_error = None;
                self.state.prefs.background = BackgroundMode::Photo;
                self.state.prefs.background_photo = path.to_string_lossy().into_owned();
                self.state.save();
                ctx.toast(Some(Icon::Check), "Фон обновлён");
                ctx.request_relayout();
            }
            Err(err) => {
                // Keep the details only when there is no working photo to show.
                if self.photo.is_none() {
                    self.photo_error = Some(err);
                    let kept = self.state.prefs.background_photo.trim();
                    self.photo_loaded_path = if kept.is_empty() { None } else { Some(PathBuf::from(kept)) };
                }
                ctx.toast(Some(Icon::Warning), "Не удалось открыть изображение");
                ctx.request_relayout();
            }
        }
    }

    /// Opens the system file picker and adopts the chosen image.
    pub(crate) fn pick_photo(&mut self, ctx: &mut Context) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Выбрать фон")
            .add_filter("Изображения", &background::PHOTO_EXTENSIONS[..]);
        if let Some(dir) = self.photo.as_ref().and_then(|p| p.path.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.adopt_photo(ctx, path);
        }
    }

    /// Removes the chosen photo and returns to the gradient background.
    pub(crate) fn clear_photo(&mut self, ctx: &mut Context) {
        if let Some(photo) = self.photo.take() {
            ctx.remove_image(photo.image);
        }
        self.photo_loaded_path = None;
        self.photo_error = None;
        self.state.prefs.background_photo.clear();
        if self.state.prefs.background == BackgroundMode::Photo {
            self.state.prefs.background = BackgroundMode::Gradient;
        }
        self.state.save();
        ctx.toast(None, "Фото убрано");
        ctx.request_relayout();
    }

    /// Opens the sheet with empty fields for a new subscription.
    pub(crate) fn open_add(&mut self) {
        self.editor = Editor::default();
        self.sheet_open = true;
    }

    /// Opens the sheet filled with `sub` for editing.
    pub(crate) fn open_edit(&mut self, sub: &Subscription) {
        self.editor = Editor {
            target: Some(sub.id),
            name: sub.name.clone(),
            url: sub.url.clone(),
            show_error: false,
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
        let url = sub.url.trim().to_string();
        if url.is_empty() {
            self.fetch_errors
                .insert(sub_id, "Пустая ссылка подписки".into());
            ctx.request_relayout();
            return;
        }
        if self.fetching.get(&sub_id) == Some(&url) {
            return;
        }
        self.fetching.insert(sub_id, url.clone());
        self.fetch_errors.remove(&sub_id);
        let tx = self.fetch_tx.clone();
        let waker = ctx.waker();
        std::thread::spawn(move || {
            let result = subscription::load_servers(&url);
            let _ = tx.send(FetchResult { sub_id, url, result });
            if let Some(waker) = waker {
                waker.wake();
            }
        });
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    /// Applies finished downloads, keeping the previously selected server when
    /// it is still present in the refreshed list.
    fn poll_fetches(&mut self, ctx: &mut Context) {
        loop {
            let done = match self.fetch_rx.try_recv() {
                Ok(done) => done,
                Err(_) => break,
            };
            if self.fetching.get(&done.sub_id) == Some(&done.url) {
                self.fetching.remove(&done.sub_id);
            }
            let Some(sub) = self
                .state
                .subscriptions
                .iter_mut()
                .find(|s| s.id == done.sub_id)
            else {
                continue;
            };
            // A stale answer for a link that was edited in the meantime.
            if sub.url.trim() != done.url {
                continue;
            }
            match done.result {
                Ok(servers) => {
                    let old_key = sub.selected_server().map(|s| s.match_key());
                    let count = servers.len();
                    let selected = old_key
                        .and_then(|key| {
                            servers
                                .iter()
                                .find(|s| s.match_key() == key)
                                .map(|s| s.id)
                        })
                        .or_else(|| servers.first().map(|s| s.id));
                    sub.servers = servers;
                    sub.selected_server = selected;
                    let name = sub.name.clone();
                    self.fetch_errors.remove(&done.sub_id);
                    self.state.save();
                    ctx.toast(
                        Some(Icon::Check),
                        format!("«{}»: серверов — {}", short(&name, 24), count),
                    );
                    ctx.request_relayout();
                }
                Err(err) => {
                    let name = sub.name.clone();
                    self.fetch_errors.insert(done.sub_id, err);
                    ctx.toast(
                        Some(Icon::Warning),
                        format!("Не удалось обновить «{}»", short(&name, 24)),
                    );
                    ctx.request_relayout();
                }
            }
        }
    }

    /// Makes `server_id` from `sub_id` the active connection target.
    fn select_server(&mut self, ctx: &mut Context, sub_id: u64, server_id: u64) {
        let mut picked = None;
        if let Some(sub) = self
            .state
            .subscriptions
            .iter_mut()
            .find(|s| s.id == sub_id)
            && let Some(server) = sub.servers.iter().find(|s| s.id == server_id)
        {
            sub.selected_server = Some(server_id);
            picked = Some(server.name.clone());
        }
        if let Some(name) = picked {
            self.state.active = Some(sub_id);
            self.state.save();
            ctx.toast(Some(Icon::Check), format!("Сервер: {}", short(&name, 28)));
            ctx.request_relayout();
        }
    }

    /// The session the preferences ask for right now.
    fn desired_session(&self) -> Option<SessionKey> {
        if !self.state.enabled {
            return None;
        }
        let sub = self.state.active_subscription()?;
        let server = sub.selected_server()?.clone();
        if !server.is_valid() {
            return None;
        }
        Some(SessionKey {
            sub_id: sub.id,
            server_id: server.id,
            server,
            prefs: self.state.connection.clone(),
        })
    }

    /// Starts, restarts or stops the engine to match the current state.
    fn tick_runtime(&mut self, ctx: &mut Context) {
        if let Some(message) = self.runner.poll() {
            if self.state.enabled {
                self.state.enabled = false;
                self.state.save();
            }
            ctx.toast(
                Some(Icon::Warning),
                format!("Подключение прервано: {}", short(&message, 70)),
            );
            ctx.request_relayout();
        }
        let desired = self.desired_session();
        if let Err(err) = self.runner.sync(desired) {
            if self.state.enabled {
                self.state.enabled = false;
                self.state.save();
            }
            ctx.toast(
                Some(Icon::Warning),
                format!("Не удалось подключиться: {}", short(&err, 70)),
            );
            ctx.request_relayout();
        }
        if self.runner.is_connecting() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.runner.is_connected() {
            // Keep checking the process so a crash is noticed.
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    /// Writes the subscription edited in the sheet into the state.
    fn commit_editor(&mut self, ctx: &mut Context) {
        let url = self.editor.url.trim().to_string();
        let name = self.editor.name.trim().to_string();
        if let Some(id) = self.editor.target {
            let mut display = String::new();
            let mut reload = false;
            if let Some(sub) = self.state.subscriptions.iter_mut().find(|s| s.id == id) {
                let old_url = sub.url.trim().to_string();
                display = if name.is_empty() { derive_name(&url, id) } else { name };
                sub.name = display.clone();
                sub.url = url.clone();
                if old_url != url {
                    sub.servers.clear();
                    sub.selected_server = None;
                    reload = true;
                    if self.state.active == Some(id) {
                        self.state.enabled = false;
                    }
                }
            }
            self.state.save();
            if reload {
                self.start_fetch(ctx, id);
                ctx.toast(
                    Some(Icon::Download),
                    format!("«{}»: ссылка изменена, загружаю серверы", short(&display, 24)),
                );
            } else {
                ctx.toast(Some(Icon::Check), "Изменения сохранены");
            }
            ctx.request_relayout();
        } else {
            let id = self.state.next_id.max(1);
            self.state.next_id = id + 1;
            let display = if name.is_empty() { derive_name(&url, id) } else { name };
            self.state.subscriptions.push(Subscription {
                id,
                name: display.clone(),
                url,
                servers: Vec::new(),
                selected_server: None,
                size: TileSize::Small,
            });
            // The profile that was just added becomes the active one; the
            // connection waits for its servers to arrive.
            self.state.active = Some(id);
            self.state.enabled = false;
            self.state.save();
            self.start_fetch(ctx, id);
            ctx.toast(
                Some(Icon::Check),
                format!("Подписка «{}» добавлена", short(&display, 28)),
            );
            ctx.request_relayout();
        }
    }

    /// Removes the subscription `id`, choosing a new active profile if needed.
    fn remove_subscription(&mut self, ctx: &mut Context, id: u64) {
        let was_active = self.state.active == Some(id);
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
        self.fetching.remove(&id);
        self.fetch_errors.remove(&id);
        if self.state.subscriptions.is_empty() {
            self.state.active = None;
            self.state.enabled = false;
        } else if was_active || !self.state.subscriptions.iter().any(|s| Some(s.id) == self.state.active) {
            self.state.active = Some(self.state.subscriptions[0].id);
        }
        self.state.save();
        ctx.toast(Some(Icon::Trash), format!("Подписка «{}» удалена", short(&name, 28)));
        ctx.request_relayout();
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

impl App for Mecta {
    fn setup(&mut self, ctx: &mut Context) {
        self.ensure_photo(ctx);
        if !self.brand.loaded {
            self.brand = about::BrandAssets::load(ctx);
        }
        apply(ctx, &self.state.prefs);
    }

    fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        self.ensure_photo(ctx);
        if !self.brand.loaded {
            self.brand = about::BrandAssets::load(ctx);
        }
        apply(ctx, &self.state.prefs);
        background::draw(ctx, &self.state.prefs, self.photo.as_ref());

        if self.first_frame {
            self.first_frame = false;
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

        let screen = ctx.screen;
        let modal_open = self.sheet_open || self.delete_open || self.reset_open || self.server_sheet_open;

        // Keyboard shortcuts: Ctrl/Cmd+1 and +2 switch tabs, Ctrl/Cmd+N adds a
        // subscription on Home.
        if !modal_open && ctx.input.modifiers.command {
            let mut switched = false;
            if ctx.input.take_key(Key::Char('1')) && self.tab != 0 {
                self.tab = 0;
                switched = true;
            }
            if ctx.input.take_key(Key::Char('2')) && self.tab != 1 {
                self.tab = 1;
                switched = true;
            }
            if switched {
                ctx.set(Id::new("page-appear"), Spring::new(0.0));
                ctx.request_relayout();
            }
            if self.tab == 0 && ctx.input.take_key(Key::Char('n')) {
                self.open_add();
                ctx.request_relayout();
            }
        }

        // The page fades and settles in when a tab is opened.
        let appear = ctx.animate(Id::new("page-appear"), 1.0, Tuning::new(0.30, 0.90));
        let k = appear.clamp(0.0, 1.0);
        let dy = (1.0 - k) * 10.0;
        let area = Rect {
            min: vec2(screen.min.x + 28.0, screen.min.y + dy),
            max: vec2(screen.max.x - 28.0, screen.max.y + dy),
        };
        let tab = self.tab;
        region(ctx, "page", area, |ui| {
            ui.opacity *= k;
            if tab == 0 {
                home::page(ui, self);
            } else {
                settings::page(ui, self);
            }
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
        if outcome == home::EditorOutcome::Save && (was_open || self.sheet_open) {
            self.commit_editor(ctx);
        }

        // Server picker sheet. It stays open while a refresh is running.
        let mut server_open = self.server_sheet_open;
        let server_action = home::server_sheet(ctx, &mut server_open, self);
        match server_action {
            Some(home::ServerSheetAction::Pick { sub_id, server_id }) => {
                self.select_server(ctx, sub_id, server_id);
            }
            Some(home::ServerSheetAction::Refresh(id)) => self.start_fetch(ctx, id),
            Some(home::ServerSheetAction::Close) | None => {}
        }
        self.server_sheet_open = server_open;

        // Delete confirmation.
        let pending = self.delete_id.and_then(|id| {
            self.state
                .subscriptions
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.name.clone())
        });
        let message = match pending {
            Some(name) => format!(
                "Подписка «{}» будет удалена. Это действие нельзя отменить.",
                short(&name, 40)
            ),
            None => String::new(),
        };
        let mut delete_open = self.delete_open;
        if delete_open {
            if let Some(choice) = glass_alert(
                ctx,
                Id::new("delete-alert"),
                &mut delete_open,
                "Удалить подписку?",
                &message,
                &["Отмена", "Удалить"],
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
        if reset_open {
            if let Some(choice) = glass_alert(
                ctx,
                Id::new("reset-alert"),
                &mut reset_open,
                "Сбросить Mecta?",
                "Все подписки и настройки оформления будут удалены без возможности восстановления.",
                &["Отмена", "Сбросить"],
            ) && choice == 1
            {
                self.runner.stop();
                self.runner.clear_error();
                self.fetching.clear();
                self.fetch_errors.clear();
                self.server_sheet_open = false;
                self.state = Persisted::default();
                self.editor = Editor::default();
                self.delete_open = false;
                self.delete_id = None;
                self.photo_error = None;
                self.ensure_photo(ctx);
                self.state.save();
                ctx.toast(Some(Icon::Check), "Настройки и подписки сброшены");
                ctx.request_relayout();
            }
        }
        self.reset_open = reset_open;

        // Bring the engine in line with the state changed by this frame.
        self.tick_runtime(ctx);

        // Floating dock with the two tabs.
        let tabs = [(Icon::Home, "Главная"), (Icon::Gear, "Настройки")];
        let center = vec2(screen.center().x, screen.max.y - 56.0);
        if TabBar::new(&mut self.tab, &tabs).show_at(ctx, Id::new("dock"), center) {
            ctx.set(Id::new("page-appear"), Spring::new(0.0));
            ctx.request_relayout();
        }

        // Keep polling while a download runs, even without a window waker.
        if !self.fetching.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    fn file_dropped(&mut self, ctx: &mut Context, path: &Path) {
        if path.is_file() {
            self.adopt_photo(ctx, path.to_path_buf());
        }
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some(runtime::HELPER_FLAG) {
        let rest: Vec<String> = args.collect();
        std::process::exit(runtime::run_tun_helper(&rest));
    }
    let options = Options {
        title: "Mecta".into(),
        size: (1080.0, 740.0),
        min_size: (640.0, 520.0),
        ..Default::default()
    };
    run(options, Mecta::new())
}

#[cfg(test)]
mod tests;
