//! System tray icon for Linux (StatusNotifierItem over KSNI) and Windows.
//!
//! The tray stays available while the window is hidden. Clicking the icon
//! toggles the window, its menu opens Mecta, toggles the connection, picks a
//! server, changes the routing mode, engine or DNS, toggles split tunneling,
//! refreshes subscriptions and quits the app.

/// One selectable server in the tray menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEntry {
    /// Server id inside its subscription.
    pub id: u64,
    /// Display name, including any country prefix.
    pub name: String,
}

/// A subscription with its servers, grouped in the tray menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionEntry {
    /// Subscription id.
    pub id: u64,
    /// Display name.
    pub name: String,
    /// Currently selected server in this subscription.
    pub selected: Option<u64>,
    /// Servers available in the subscription.
    pub servers: Vec<ServerEntry>,
}

/// Visual state and quick actions shown in the tray menu and tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// Interface language is English.
    pub english: bool,
    /// The app has completed onboarding.
    pub onboarded: bool,
    /// Engine is running.
    pub connected: bool,
    /// Connection is switched on (including while it is starting).
    pub enabled: bool,
    /// The connection item can be activated.
    pub can_toggle: bool,
    /// Active subscription id.
    pub active_sub: Option<u64>,
    /// Index into `ConnectionMode::ALL`.
    pub mode: usize,
    /// Index into `Engine::ALL`.
    pub engine: usize,
    /// Index into `DnsMode::ALL`.
    pub dns: usize,
    /// Split tunneling is switched on.
    pub split_enabled: bool,
    /// At least one split tunneling application is configured.
    pub split_available: bool,
    /// Subscriptions and their servers for the selection submenu.
    pub subscriptions: Vec<SubscriptionEntry>,
}

impl State {
    /// Name of the currently selected server, if any.
    pub fn current_server(&self) -> Option<&str> {
        let sub = self
            .subscriptions
            .iter()
            .find(|sub| Some(sub.id) == self.active_sub)?;
        let selected = sub.selected?;
        sub.servers
            .iter()
            .find(|server| server.id == selected)
            .map(|server| server.name.as_str())
    }
}

/// Action requested by the tray icon or its menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Show and focus the window.
    Open,
    /// Toggle the connection.
    Toggle,
    /// Hide the window when it is visible, or show it when hidden.
    ToggleVisibility,
    /// Exit the application.
    Quit,
    /// Refresh all subscriptions.
    Refresh,
    /// Select `server` from subscription `sub`.
    SelectServer {
        /// Subscription id.
        sub: u64,
        /// Server id.
        server: u64,
    },
    /// Change the connection mode by index.
    SetMode(usize),
    /// Change the engine by index.
    SetEngine(usize),
    /// Change the DNS mode by index.
    SetDns(usize),
    /// Toggle per-app split tunneling.
    ToggleSplit,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
mod imp {
    use std::sync::mpsc::{self, Receiver};
    use std::sync::{Arc, Mutex};

    use rust_glass::Waker;
    use tray_icon::menu::{
        CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    };
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use crate::WindowIcon;
    use crate::i18n::is_english;

    use super::{Action, State};

    const OPEN_ID: &str = "mecta.tray.open";
    const TOGGLE_ID: &str = "mecta.tray.toggle";
    const REFRESH_ID: &str = "mecta.tray.refresh";
    const SPLIT_ID: &str = "mecta.tray.split";
    const QUIT_ID: &str = "mecta.tray.quit";

    fn label(english: bool, ru: &'static str, en: &'static str) -> &'static str {
        if english { en } else { ru }
    }

    fn parse_action(id: &str) -> Option<Action> {
        match id {
            OPEN_ID => return Some(Action::Open),
            TOGGLE_ID => return Some(Action::Toggle),
            REFRESH_ID => return Some(Action::Refresh),
            SPLIT_ID => return Some(Action::ToggleSplit),
            QUIT_ID => return Some(Action::Quit),
            _ => {}
        }
        let rest = id.strip_prefix("mecta.tray.")?;
        let (kind, value) = rest.split_once('.')?;
        match kind {
            "mode" => value.parse().ok().map(Action::SetMode),
            "engine" => value.parse().ok().map(Action::SetEngine),
            "dns" => value.parse().ok().map(Action::SetDns),
            "server" => {
                let (sub, server) = value.split_once('.')?;
                Some(Action::SelectServer {
                    sub: sub.parse().ok()?,
                    server: server.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    fn truncate(text: &str, max: usize) -> String {
        if text.chars().count() <= max {
            text.to_string()
        } else {
            let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
            out.push('…');
            out
        }
    }

    fn add(menu: &Menu, item: &dyn IsMenuItem) -> Result<(), String> {
        menu.append(item).map_err(|err| err.to_string())
    }

    fn add_sub(menu: &Submenu, item: &dyn IsMenuItem) -> Result<(), String> {
        menu.append(item).map_err(|err| err.to_string())
    }

    fn append_servers(
        menu: &Submenu,
        state: &State,
        sub: &super::SubscriptionEntry,
    ) -> Result<(), String> {
        if sub.servers.is_empty() {
            add_sub(
                menu,
                &MenuItem::new(
                    label(state.english, "Серверы не загружены", "Servers not loaded"),
                    false,
                    None,
                ),
            )?;
            return Ok(());
        }
        for server in &sub.servers {
            let checked = state.active_sub == Some(sub.id) && sub.selected == Some(server.id);
            let item = CheckMenuItem::with_id(
                format!("mecta.tray.server.{}.{}", sub.id, server.id),
                &server.name,
                true,
                checked,
                None,
            );
            add_sub(menu, &item)?;
        }
        Ok(())
    }

    fn build_menu(state: &State) -> Result<Menu, String> {
        let menu = Menu::new();
        add(
            &menu,
            &MenuItem::with_id(
                OPEN_ID,
                label(state.english, "Открыть Mecta", "Open Mecta"),
                true,
                None,
            ),
        )?;
        add(
            &menu,
            &MenuItem::with_id(
                TOGGLE_ID,
                if state.enabled {
                    label(state.english, "Отключить", "Disconnect")
                } else {
                    label(state.english, "Подключить", "Connect")
                },
                state.can_toggle,
                None,
            ),
        )?;
        add(&menu, &PredefinedMenuItem::separator())?;

        // Server / country selection, grouped by subscription.
        let server_menu = Submenu::with_id(
            "mecta.tray.servers",
            label(state.english, "Сервер", "Server"),
            true,
        );
        if state.subscriptions.is_empty() {
            add_sub(
                &server_menu,
                &MenuItem::new(
                    label(
                        state.english,
                        "Добавьте подписку в Mecta",
                        "Add a subscription in Mecta",
                    ),
                    false,
                    None,
                ),
            )?;
        } else if state.subscriptions.len() == 1 {
            append_servers(&server_menu, state, &state.subscriptions[0])?;
        } else {
            for sub in &state.subscriptions {
                let child = Submenu::new(&sub.name, true);
                append_servers(&child, state, sub)?;
                add_sub(&server_menu, &child)?;
            }
        }
        add(&menu, &server_menu)?;

        // Connection mode.
        let mode_menu = Submenu::with_id(
            "mecta.tray.modes",
            label(state.english, "Режим", "Mode"),
            true,
        );
        let mode_labels = if state.english {
            ["Mixed", "TUN only", "Proxy only"]
        } else {
            ["Смешанный", "Только TUN", "Только прокси"]
        };
        for (i, text) in mode_labels.iter().enumerate() {
            let item = CheckMenuItem::with_id(
                format!("mecta.tray.mode.{i}"),
                text,
                state.onboarded,
                state.mode == i,
                None,
            );
            add_sub(&mode_menu, &item)?;
        }
        add(&menu, &mode_menu)?;

        // Engine.
        let engine_menu = Submenu::with_id(
            "mecta.tray.engines",
            label(state.english, "Движок", "Engine"),
            true,
        );
        for (i, text) in crate::state::Engine::LABELS.iter().enumerate() {
            let item = CheckMenuItem::with_id(
                format!("mecta.tray.engine.{i}"),
                text,
                state.onboarded,
                state.engine == i,
                None,
            );
            add_sub(&engine_menu, &item)?;
        }
        add(&menu, &engine_menu)?;

        // DNS.
        let dns_menu = Submenu::with_id("mecta.tray.dns", "DNS", true);
        let dns_labels = if state.english {
            ["Proxy", "Cloudflare", "Google", "Quad9"]
        } else {
            ["Прокси", "Cloudflare", "Google", "Quad9"]
        };
        for (i, text) in dns_labels.iter().enumerate() {
            let item = CheckMenuItem::with_id(
                format!("mecta.tray.dns.{i}"),
                text,
                state.onboarded,
                state.dns == i,
                None,
            );
            add_sub(&dns_menu, &item)?;
        }
        add(&menu, &dns_menu)?;

        // Split tunneling quick toggle.
        let split = CheckMenuItem::with_id(
            SPLIT_ID,
            label(
                state.english,
                "Раздельное туннелирование",
                "Split tunneling",
            ),
            state.onboarded && state.split_available,
            state.split_enabled && state.split_available,
            None,
        );
        add(&menu, &split)?;

        add(&menu, &PredefinedMenuItem::separator())?;
        add(
            &menu,
            &MenuItem::with_id(
                REFRESH_ID,
                label(state.english, "Обновить подписки", "Refresh subscriptions"),
                state.onboarded,
                None,
            ),
        )?;
        add(&menu, &PredefinedMenuItem::separator())?;
        add(
            &menu,
            &MenuItem::with_id(QUIT_ID, label(state.english, "Выход", "Quit"), true, None),
        )?;
        Ok(menu)
    }

    /// A live tray icon and its menu.
    pub struct Tray {
        // The icon owns its tray window and must be dropped before the menu
        // items and the root menu it references.
        icon: TrayIcon,
        _menu: Menu,
        rx: Receiver<Action>,
        last: Option<State>,
        tooltip: String,
    }

    impl Tray {
        pub fn new(icon: WindowIcon, waker: Waker) -> Result<Self, String> {
            let icon = Icon::from_rgba(icon.rgba, icon.width, icon.height)
                .map_err(|err| err.to_string())?;
            let initial = State {
                english: is_english(),
                onboarded: false,
                connected: false,
                enabled: false,
                can_toggle: false,
                active_sub: None,
                mode: 0,
                engine: 0,
                dns: 0,
                split_enabled: false,
                split_available: false,
                subscriptions: Vec::new(),
            };
            let menu = build_menu(&initial)?;

            let (tx, rx) = mpsc::channel::<Action>();
            let tx = Arc::new(Mutex::new(tx));
            {
                let tx = Arc::clone(&tx);
                let wake = waker.clone();
                TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        if let Ok(tx) = tx.lock() {
                            let _ = tx.send(Action::ToggleVisibility);
                        }
                        wake.wake();
                    }
                }));
            }
            {
                let tx = Arc::clone(&tx);
                let wake = waker;
                MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                    if let Some(action) = parse_action(event.id.as_ref()) {
                        if let Ok(tx) = tx.lock() {
                            let _ = tx.send(action);
                        }
                        wake.wake();
                    }
                })));
            }

            let icon = TrayIconBuilder::new()
                .with_title("Mecta")
                .with_tooltip("Mecta")
                .with_icon(icon)
                .with_menu(Box::new(menu.clone()))
                // Left click toggles the window; the menu opens on right click
                // on Windows. KSNI ignores this and uses its own activation.
                .with_menu_on_left_click(false)
                .build()
                .map_err(|err| err.to_string())?;

            Ok(Self {
                icon,
                _menu: menu,
                rx,
                last: None,
                tooltip: "Mecta".to_string(),
            })
        }

        /// Takes all events queued by the tray since the last call.
        pub fn drain(&self) -> Vec<Action> {
            let mut actions = Vec::new();
            while let Ok(action) = self.rx.try_recv() {
                actions.push(action);
            }
            actions
        }

        /// Rebuilds the menu and tooltip when anything in the state changed.
        pub fn sync(&mut self, state: State) {
            if self.last.as_ref() == Some(&state) {
                return;
            }
            match build_menu(&state) {
                Ok(menu) => {
                    self.icon.set_menu(Some(Box::new(menu.clone())));
                    self._menu = menu;
                }
                Err(err) => eprintln!("mecta: could not update tray menu: {err}"),
            }
            let server = state
                .current_server()
                .map(|name| truncate(name, 40))
                .unwrap_or_default();
            let base = if state.connected {
                label(state.english, "Mecta — подключено", "Mecta — connected")
            } else if state.enabled {
                label(state.english, "Mecta — подключение…", "Mecta — connecting…")
            } else {
                "Mecta"
            };
            let tooltip = if server.is_empty() {
                base.to_string()
            } else {
                format!("{base} · {server}")
            };
            if self.tooltip != tooltip {
                let _ = self.icon.set_tooltip(Some(&tooltip));
                self.tooltip = tooltip;
            }
            self.last = Some(state);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn tray_menu_ids_map_to_actions() {
            assert_eq!(parse_action(OPEN_ID), Some(Action::Open));
            assert_eq!(parse_action(TOGGLE_ID), Some(Action::Toggle));
            assert_eq!(parse_action(REFRESH_ID), Some(Action::Refresh));
            assert_eq!(parse_action(SPLIT_ID), Some(Action::ToggleSplit));
            assert_eq!(parse_action(QUIT_ID), Some(Action::Quit));
            assert_eq!(parse_action("mecta.tray.mode.2"), Some(Action::SetMode(2)));
            assert_eq!(
                parse_action("mecta.tray.engine.1"),
                Some(Action::SetEngine(1))
            );
            assert_eq!(parse_action("mecta.tray.dns.3"), Some(Action::SetDns(3)));
            assert_eq!(
                parse_action("mecta.tray.server.12.34"),
                Some(Action::SelectServer {
                    sub: 12,
                    server: 34
                })
            );
            assert_eq!(parse_action("mecta.tray.servers"), None);
            assert_eq!(parse_action("mecta.tray.mode.x"), None);
            assert_eq!(parse_action("mecta.tray.server.12"), None);
            assert_eq!(parse_action("mecta.tray.unknown.1"), None);
            assert_eq!(parse_action("other"), None);
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod imp {
    use rust_glass::Waker;

    use crate::WindowIcon;

    use super::{Action, State};

    /// Placeholder for platforms without the tray integration.
    pub struct Tray;

    impl Tray {
        pub fn new(_icon: WindowIcon, _waker: Waker) -> Result<Self, String> {
            Err("system tray is only available on Linux and Windows".into())
        }

        pub fn drain(&self) -> Vec<Action> {
            Vec::new()
        }

        pub fn sync(&mut self, _state: State) {}
    }
}

pub use imp::Tray;

#[cfg(test)]
mod tests {
    use super::{ServerEntry, State, SubscriptionEntry};

    #[test]
    fn current_server_follows_the_active_subscription() {
        let state = State {
            english: false,
            onboarded: true,
            connected: false,
            enabled: false,
            can_toggle: false,
            active_sub: Some(2),
            mode: 0,
            engine: 0,
            dns: 0,
            split_enabled: false,
            split_available: false,
            subscriptions: vec![
                SubscriptionEntry {
                    id: 1,
                    name: "Домашняя".into(),
                    selected: Some(7),
                    servers: vec![ServerEntry {
                        id: 7,
                        name: "Германия · Франкфурт".into(),
                    }],
                },
                SubscriptionEntry {
                    id: 2,
                    name: "Рабочая".into(),
                    selected: Some(8),
                    servers: vec![
                        ServerEntry {
                            id: 8,
                            name: "Нидерланды · Амстердам".into(),
                        },
                        ServerEntry {
                            id: 9,
                            name: "Швеция · Стокгольм".into(),
                        },
                    ],
                },
            ],
        };
        assert_eq!(state.current_server(), Some("Нидерланды · Амстердам"));

        let mut no_selection = state.clone();
        no_selection.subscriptions[1].selected = None;
        assert_eq!(no_selection.current_server(), None);

        let mut no_active = state;
        no_active.active_sub = None;
        assert_eq!(no_active.current_server(), None);
    }
}
