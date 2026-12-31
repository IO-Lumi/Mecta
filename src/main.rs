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
mod home;
mod i18n;
mod onboarding;
mod pro;
mod runtime;
mod settings;
mod shell;
mod state;
mod subscription;
mod widgets;
mod hello_paths;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use rust_glass::geometry::smoothstep;
use rust_glass::input::Key;
use rust_glass::prelude::*;
use rust_glass::WindowIcon;

use crate::appearance::apply;
use crate::i18n::tr;
use crate::background::{BackgroundInk, LoadedPhoto, background_luminance, ink};
use crate::runtime::{Controller, SessionKey};
use crate::state::{
    BackgroundMode, Experience, NavLayout, Persisted, Profile, Server, Subscription, TileSize,
    derive_name,
};
use crate::widgets::glass_alert;

/// Result of one background subscription download.
struct FetchResult {
    /// Profile that started the download; stale answers are ignored.
    profile_id: u64,
    sub_id: u64,
    url: String,
    result: Result<Vec<Server>, String>,
}

/// Success animation shown after a new VPN subscription is added, played
/// once when the add sheet closes.
pub struct PayFlash {
    /// Subscription that was just added.
    pub sub_id: u64,
    /// Display name shown next to the checkmark.
    pub name: String,
    /// When the animation started, in context seconds.
    pub started: f64,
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
    /// Last frame's tab, for choosing the slide direction on a spring switch.
    last_tab: usize,
    /// Direction of the last tab change: +1 to the right, -1 to the left.
    tab_dir: f32,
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
    /// Onboarding step: 0 hello, 1 mode and profile name.
    pub(crate) onboarding_step: u8,
    /// Animated hand-off between onboarding steps, if one is running.
    pub(crate) onboarding_transition: Option<onboarding::Transition>,
    /// Start of the closing onboarding animation, in context seconds.
    pub(crate) onboarding_exit_at: Option<f64>,
    /// Context time when the greeting loop last started from "hello".
    pub(crate) onboarding_hello_at: f64,
    /// Start of the soft veil that fades out while the app appears.
    pub(crate) onboarding_veil_at: Option<f64>,
    /// Draft name of the first profile on the onboarding screen.
    pub(crate) onboarding_name: String,
    /// Editable text of the local proxy port in Pro settings.
    pub(crate) port_draft: String,
    /// Profile switcher sheet.
    pub(crate) profile_sheet_open: bool,
    /// Draft name for a new profile in the switcher sheet.
    pub(crate) new_profile_name: String,
    /// Apple Pay style confirmation shown after adding a subscription.
    pub(crate) pay_flash: Option<PayFlash>,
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
}

impl Mecta {
    /// Loads persisted subscriptions and preferences.
    fn new() -> Self {
        let (fetch_tx, fetch_rx) = mpsc::channel();
        let state = Persisted::load();
        let port_draft = state.connection.port.to_string();
        let pro_mode_toggle = state.experience.is_pro();
        let profile_name_draft = state
            .active_profile()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| tr("Мой профиль", "My profile").into());
        Self {
            state,
            tab: 0,
            last_tab: 0,
            tab_dir: 1.0,
            scroll_spring: Spring::new(0.0),
            scroll_pulse: 0.0,
            last_scroll: 0.0,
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
            onboarding_step: 0,
            onboarding_transition: None,
            onboarding_exit_at: None,
            onboarding_hello_at: 0.0,
            onboarding_veil_at: None,
            onboarding_name: String::new(),
            port_draft,
            profile_sheet_open: false,
            new_profile_name: String::new(),
            pay_flash: None,
            port_error: None,
            dns_error: None,
            quick_link: String::new(),
            quick_error: false,
            settings_section: 0,
            pro_mode_toggle,
            profile_name_draft,
            profile_switch_request: None,
            profile_add_request: false,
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
        let moving = self.scroll_spring.step(0.0, Tuning::new(0.50, 0.48), ui.ctx.dt);
        if moving {
            ui.ctx.request_repaint();
        }
        self.scroll_pulse = self.scroll_spring.value;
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
                ctx.toast(Some(Icon::Check), tr("Фон обновлён", "Background updated"));
                ctx.request_relayout();
            }
            Err(err) => {
                // Keep the details only when there is no working photo to show.
                if self.photo.is_none() {
                    self.photo_error = Some(err);
                    let kept = self.state.prefs.background_photo.trim();
                    self.photo_loaded_path = if kept.is_empty() { None } else { Some(PathBuf::from(kept)) };
                }
                ctx.toast(Some(Icon::Warning), tr("Не удалось открыть изображение", "Could not open the image"));
                ctx.request_relayout();
            }
        }
    }

    /// Opens the system file picker and adopts the chosen image.
    pub(crate) fn pick_photo(&mut self, ctx: &mut Context) {
        if !pro::custom_background_allowed() {
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title(tr("Выбрать фон", "Choose background"))
            .add_filter(tr("Изображения", "Images"), &background::PHOTO_EXTENSIONS[..]);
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
            self.state.prefs.background = BackgroundMode::Solid;
        }
        self.state.save();
        ctx.toast(None, tr("Фото убрано", "Photo removed"));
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
                .insert(sub_id, tr("Пустая ссылка подписки", "Subscription link is empty").into());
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
        let profile_id = self.state.active_profile;
        std::thread::spawn(move || {
            let result = subscription::load_servers(&url);
            let _ = tx.send(FetchResult {
                profile_id,
                sub_id,
                url,
                result,
            });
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
            // A download that belongs to a profile the user already left must
            // never touch the current one, even if subscription ids collide.
            if done.profile_id != self.state.active_profile {
                continue;
            }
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
                    self.fetch_errors.insert(done.sub_id, err);
                    ctx.toast(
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
            ctx.toast(Some(Icon::Check), if i18n::is_english() { format!("Server: {}", short(&name, 28)) } else { format!("Сервер: {}", short(&name, 28)) });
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
                if i18n::is_english() {
                    format!("Connection interrupted: {}", short(&message, 70))
                } else {
                    format!("Подключение прервано: {}", short(&message, 70))
                },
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
                if i18n::is_english() {
                    format!("Could not connect: {}", short(&err, 70))
                } else {
                    format!("Не удалось подключиться: {}", short(&err, 70))
                },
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
                    if i18n::is_english() {
                        format!("“{}”: link changed, loading servers", short(&display, 24))
                    } else {
                        format!("«{}»: ссылка изменена, загружаю серверы", short(&display, 24))
                    },
                );
            } else {
                ctx.toast(Some(Icon::Check), tr("Изменения сохранены", "Changes saved"));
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
            self.pay_flash = Some(PayFlash {
                sub_id: id,
                name: display.clone(),
                started: ctx.time,
            });
            ctx.toast(
                Some(Icon::Check),
                if i18n::is_english() {
                    format!("Subscription “{}” added", short(&display, 28))
                } else {
                    format!("Подписка «{}» добавлена", short(&display, 28))
                },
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
        ctx.toast(Some(Icon::Trash), if i18n::is_english() { format!("Subscription “{}” removed", short(&name, 28)) } else { format!("Подписка «{}» удалена", short(&name, 28)) });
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
        if id == self.state.active_profile
            || !self.state.profiles.iter().any(|p| p.id == id)
        {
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
        self.fetch_errors.clear();
        self.editor = Editor::default();
        self.sheet_open = false;
        self.delete_open = false;
        self.delete_id = None;
        self.reset_open = false;
        self.server_sheet_open = false;
        self.resize_id = None;
        self.profile_sheet_open = false;
        self.pay_flash = None;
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
        self.state.save();
        let name = self
            .state
            .active_profile()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        ctx.toast(Some(Icon::User), if i18n::is_english() { format!("Profile: {}", short(&name, 26)) } else { format!("Профиль: {}", short(&name, 26)) });
        self.fetch_empty(ctx);
        ctx.request_relayout();
    }

    /// Creates a new profile and switches to it.
    pub(crate) fn add_profile(&mut self, ctx: &mut Context, name: &str) {
        let id = self.state.next_profile_id();
        let name = name.trim();
        let name = if name.is_empty() {
            if i18n::is_english() { format!("Profile {id}") } else { format!("Профиль {id}") }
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
        self.state.save();
        ctx.toast(Some(Icon::Trash), if i18n::is_english() { format!("Profile “{}” removed", short(&name, 24)) } else { format!("Профиль «{}» удалён", short(&name, 24)) });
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
        self.state.save();
        ctx.request_relayout();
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
            self.state.save();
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
    let mod_down = ctx.input.modifiers.command || ctx.input.modifiers.ctrl;
    if !mod_down {
        return;
    }

    let is_paste = ctx.input.take_key(Key::Char('v'))
        || ctx.input.take_key(Key::Char('V'))
        || ctx.input.take_key(Key::Char('м'))
        || ctx.input.take_key(Key::Char('М'))
        || ctx.input.take_key(Key::Char('\x16'));

    if !is_paste {
        return;
    }

    pull_clipboard_paste_with(ctx, || {
        arboard::Clipboard::new()
            .ok()
            .and_then(|mut clipboard| clipboard.get_text().ok())
    });
}


/// Testable core of [`pull_clipboard_paste`]: reads `read` and appends clean
/// text to `input.text`.
pub(crate) fn pull_clipboard_paste_with(
    ctx: &mut Context,
    read: impl FnOnce() -> Option<String>,
) {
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
    fn setup(&mut self, ctx: &mut Context) {
        i18n::set(self.state.prefs.language);
        widgets::load_fonts(ctx);
        self.ensure_photo(ctx);
        if !self.brand.loaded {
            self.brand = about::BrandAssets::load(ctx);
        }
        apply(ctx, &self.state.prefs);
    }

    fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        i18n::set(self.state.prefs.language);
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

        // Clipboard paste works even when the key arrives with a stale
        // modifier snapshot from the host layer.
        pull_clipboard_paste(ctx);

        // First launch owns the whole window until the mode and the first
        // profile are chosen.
        if !self.state.onboarded {
            self.tick_runtime(ctx);
            onboarding::screen(ctx, self);
            return;
        }

        let screen = ctx.screen;
        let modal_open = self.sheet_open
            || self.delete_open
            || self.reset_open
            || self.server_sheet_open
            || self.profile_sheet_open;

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
            self.state.save();
            ctx.set(Id::new("page-appear"), Spring::new(0.0));
            ctx.request_relayout();
        }

        // Detect a tab change so the spring slides in from the right side.
        if self.tab != self.last_tab {
            self.tab_dir = if self.tab > self.last_tab { 1.0 } else { -1.0 };
            self.last_tab = self.tab;
            self.last_scroll = 0.0;
            self.scroll_spring.set(0.0);
            self.scroll_pulse = 0.0;
            ctx.set(Id::new("page-appear"), Spring::new(0.0));
        }

        // The page springs in when a tab is opened (with a little overshoot).
        let appear = ctx.animate(Id::new("page-appear"), 1.0, Tuning::new(0.44, 0.62));
        let k = appear.clamp(0.0, 1.0);
        let eased = k * k * (3.0 - 2.0 * k);
        let dx = (1.0 - appear) * 48.0 * self.tab_dir;
        let dy = (1.0 - k) * 10.0;
        let (page_left, page_top, page_bottom) = match self.state.prefs.nav_layout {
            NavLayout::Sidebar => {
                let sidebar_w = shell::sidebar_width(screen.width());
                (
                    screen.min.x + shell::MARGIN + sidebar_w + shell::PAGE_GAP,
                    screen.min.y,
                    screen.max.y,
                )
            }
            NavLayout::Dock => (
                screen.min.x + shell::MARGIN,
                shell::content_top(),
                screen.max.y - shell::DOCK_RESERVE,
            ),
        };
        let mut area = Rect {
            min: vec2(page_left + dx, page_top + dy),
            max: vec2(screen.max.x - shell::RIGHT_MARGIN + dx, page_bottom + dy),
        };
        // A subtle elastic follow-through while scrolling, without changing
        // the layout width/height so the scroll area stays stable.
        let pulse = self.scroll_pulse.clamp(-18.0, 18.0);
        if pulse.abs() > 0.001 {
            area = area.translate(vec2(0.0, pulse * 0.22));
        }
        let tab = self.tab;
        region(ctx, "page", area, |ui| {
            ui.opacity *= eased;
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
            Some(shell::ProfileSheetAction::Remove(id)) => self.remove_profile(ctx, id),
            None => {}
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
            Some(name) => if i18n::is_english() {
                format!("Subscription “{}” will be deleted. This action cannot be undone.", short(&name, 40))
            } else {
                format!("Подписка «{}» будет удалена. Это действие нельзя отменить.", short(&name, 40))
            },
            None => String::new(),
        };
        let mut delete_open = self.delete_open;
        if delete_open {
            if let Some(choice) = glass_alert(
                ctx,
                Id::new("delete-alert"),
                &mut delete_open,
                tr("Удалить подписку?", "Delete subscription?"),
                &message,
                if i18n::is_english() { &["Cancel", "Delete"] } else { &["Отмена", "Удалить"] },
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
                tr("Сбросить Mecta?", "Reset Mecta?"),
                tr("Все подписки и настройки оформления будут удалены без возможности восстановления.", "All subscriptions and appearance settings will be permanently deleted."),
                if i18n::is_english() { &["Cancel", "Reset"] } else { &["Отмена", "Сбросить"] },
            ) && choice == 1
            {
                self.runner.stop();
                self.runner.clear_error();
                self.fetching.clear();
                self.fetch_errors.clear();
                self.server_sheet_open = false;
                self.profile_sheet_open = false;
                self.resize_id = None;
                self.pay_flash = None;
                self.state = Persisted::default();
                // Reset returns to the first-launch tour so the next step is
                // choosing the mode and the first profile again.
                self.state.onboarded = false;
                self.state.experience = Experience::Simple;
                self.state.profiles.clear();
                self.state.active_profile = 0;
                self.onboarding_step = 0;
                self.onboarding_transition = None;
                self.onboarding_exit_at = None;
                self.onboarding_hello_at = ctx.time;
                self.onboarding_veil_at = None;
                self.onboarding_name.clear();
                self.new_profile_name.clear();
                self.editor = Editor::default();
                self.delete_open = false;
                self.delete_id = None;
                self.photo_error = None;
                self.port_draft = self.state.connection.port.to_string();
                self.ensure_photo(ctx);
                self.state.save();
                ctx.toast(Some(Icon::Check), tr("Настройки и подписки сброшены", "Settings and subscriptions reset"));
                ctx.request_relayout();
            }
        }
        self.reset_open = reset_open;

        // Bring the engine in line with the state changed by this frame.
        self.tick_runtime(ctx);

        // Floating glass navigation: vertical tabs or the built-in dock.
        // In dock mode a centered pill at the top holds the profile selector
        // and background/theme controls, outside the dock itself.
        match self.state.prefs.nav_layout {
            NavLayout::Sidebar => shell::sidebar(ctx, self),
            NavLayout::Dock => {
                shell::top_bar(ctx, self);
                let items = [
                    (Icon::Home, tr("Главная", "Home")),
                    (Icon::Gear, tr("Настройки", "Settings")),
                ];
                let center = vec2(screen.center().x, screen.max.y - 56.0);
                if TabBar::new(&mut self.tab, &items)
                    .show_at(ctx, Id::new("dock-tabs"), center)
                {
                    ctx.set(Id::new("page-appear"), Spring::new(0.0));
                    ctx.request_relayout();
                }
            }
        }

        // The onboarding wash stays behind for a moment after the tour ends
        // and lifts while the app shell settles in, so the hand-off is one
        // continuous fade instead of a cut.
        if let Some(start) = self.onboarding_veil_at {
            let p = ((ctx.time - start) / onboarding::APP_VEIL_TIME).clamp(0.0, 1.0) as f32;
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
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| "Failed to install TLS crypto provider".to_string())?;

    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some(runtime::HELPER_FLAG) {
        let rest: Vec<String> = args.collect();
        std::process::exit(runtime::run_tun_helper(&rest));
    }
    ensure_linux_window_libs();
    let options = Options {
        title: "Mecta".into(),
        size: (1080.0, 740.0),
        min_size: (640.0, 520.0),
        icon: app_window_icon(),
        ..Default::default()
    };
    run(options, Mecta::new())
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
            "libxkbcommon.so.0",
            "libxkbcommon-x11.so.0",
            "libvulkan.so.1",
        ]
    };

    let already_available = wanted.iter().all(|name| {
        let Ok(cname) = CString::new(*name) else { return false };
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
            PathBuf::from("/etc/profiles/per-user").join(user).join("lib"),
        );
    }
    if let Some(home) = env::var_os("HOME") {
        add_dir(&mut dirs, PathBuf::from(home).join(".nix-profile/lib"));
    }

    let mut remaining: Vec<&str> = wanted.to_vec();
    for dir in &dirs {
        remaining.retain(|name| !dir.join(name).exists());
    }
    let store = Path::new("/nix/store");
    if !remaining.is_empty() && store.is_dir() {
        if let Ok(entries) = std::fs::read_dir(store) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                let relevant = remaining
                    .iter()
                    .any(|lib| name.contains(&store_token(lib)));
                if !relevant {
                    continue;
                }
                for sub in ["lib", "lib64"] {
                    let lib_dir = entry.path().join(sub);
                    if remaining.iter().any(|lib| lib_dir.join(lib).exists()) {
                        add_dir(&mut dirs, lib_dir);
                    }
                }
                remaining.retain(|lib| !dirs.iter().any(|dir| dir.join(lib).exists()));
                if remaining.is_empty() {
                    break;
                }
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
    let image = image::load_from_memory(include_bytes!("../logo.png")).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(WindowIcon {
        width,
        height,
        rgba: image.into_raw(),
    })
}

#[cfg(test)]
mod tests;
