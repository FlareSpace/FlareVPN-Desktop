use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedReceiver;
use futures::StreamExt as _;

use gpui::{
    div, ease_out_quint, prelude::*, px, rgb, size, Animation, AnimationExt as _, AnyElement, App,
    Bounds, ClickEvent, ClipboardItem, Context, Entity, FocusHandle, Image, ImageSource,
    IntoElement, PathPromptOptions, Pixels, Point, Render, ScrollHandle, SharedString, TextAlign,
    Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions,
};
use gpui_base::input::{EditorState, InputEvent, InputState};

use crate::components::{
    advanced_view, basic_dialog, basic_view, home_view, language_view, management_view,
    personalization_view, ping_tab_view, routing_dialog, routing_view, subscriptions_tab_view,
};
use crate::dns;
use crate::i18n::{Language, Translations};
use crate::json_highlight;
use crate::model::{self, ParsedSubscription, Profile, Subscription, VIRTUAL_SOURCE};
use crate::ping::{self, PingOutcome};
use crate::processes::ProcessInfo;
use crate::settings::{self, AppSettings, ModifierKey, PingDisplayStyle, PingType};
use crate::theme as colors;
use crate::traffic::{self, TrafficApi};
use crate::tunnel::{self, Tunnel};
use crate::updater::{self, UpdateCheckFrequency, UpdateRelease, UpdateStatus};

pub const SETTINGS_EXIT_MS: u64 = 200;
pub const SUBMENU_EXIT_MS: u64 = 180;
const SUBMENU_EXIT_SECS: f32 = SUBMENU_EXIT_MS as f32 / 1000.;
const DIALOG_ENTER_SECS: f32 = 0.18;
pub const DIALOG_EXIT_MS: u64 = 160;
pub const TOAST_EXIT_MS: u64 = 180;
pub const TOAST_EXIT_SECS: f32 = TOAST_EXIT_MS as f32 / 1000.;
const TOAST_LIMIT: usize = 4;
const TOAST_DEFAULT_SECONDS: f32 = 4.;
/// Profiles rendered per subscription before the "show more" row appears.
pub const PROFILE_PAGE: usize = 200;
/// TCP/ICMP pings run on a fixed set of worker threads; a subscription can
/// hold hundreds of profiles and one thread per profile starves the process.
const PING_WORKERS: usize = 12;
/// Ping results settle in bursts, so repaints are flushed on a timer instead
/// of once per result.
const PING_FLUSH_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VpnStatus {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TunnelMode {
    Mixed,
    Proxy,
    #[default]
    Tun,
}

impl TunnelMode {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Mixed => "layers",
            Self::Proxy => "waypoints",
            Self::Tun => "shield",
        }
    }

    pub fn label(self, t: &Translations) -> &'static str {
        match self {
            Self::Mixed => t.mode_mixed,
            Self::Proxy => t.mode_proxy,
            Self::Tun => t.mode_tun,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Ping,
    Subscriptions,
    Personalization,
    Language,
    Basic,
    Advanced,
    Routing,
    Management,
}

impl Tab {
    pub fn label(self, t: &Translations) -> &'static str {
        match self {
            Self::Ping => t.ping,
            Self::Subscriptions => t.subscriptions,
            Self::Personalization => t.personalization,
            Self::Language => t.language,
            Self::Basic => t.basic,
            Self::Advanced => t.advanced,
            Self::Routing => t.routing,
            Self::Management => t.management,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Ping => "icons/ping.svg",
            Self::Subscriptions => "icons/subscriptions.svg",
            Self::Personalization => "icons/personalization.svg",
            Self::Language => "icons/language.svg",
            Self::Basic => "icons/basic.svg",
            Self::Advanced => "icons/advanced.svg",
            Self::Routing => "icons/routing.svg",
            Self::Management => "icons/management.svg",
        }
    }
}

pub struct FlareVpnApp {
    pub status: VpnStatus,
    pub active_tab: Tab,
    pub tunnel_mode: TunnelMode,
    pub language: Language,
    pub font_family: SharedString,

    pub subscriptions: Vec<Subscription>,
    pub subscription_store: model::SubscriptionStore,
    pub expanded_subscriptions: HashSet<String>,
    /// Per-subscription counter bumped every time its expansion changes; the
    /// expand/collapse animation replays whenever it moves.
    pub expand_gens: HashMap<String, u64>,
    /// When each subscription last toggled; the expand animation is only
    /// attached within a short window after this moment so remounts never
    /// replay settled transitions.
    pub expand_started: HashMap<String, Instant>,
    pub selected_profile: Option<String>,
    pub hovered_profile: Option<String>,
    pub ping_results: HashMap<String, PingState>,
    /// When each profile's last ping settled; the result reveal animation is
    /// only attached within a short window so remounts never replay it.
    pub ping_settled: HashMap<String, Instant>,
    /// A ping-repaint flush is already scheduled on the timer.
    ping_flush_pending: bool,
    pub importing: bool,
    pub refreshing: HashSet<String>,
    pub toasts: Vec<Toast>,
    pub sub_menu: Option<SubMenu>,
    sub_menu_transition: Option<(Instant, f32)>,
    sub_menu_closing: Option<SubMenu>,
    sub_menu_close_token: u64,
    pub profile_menu: Option<ProfileMenu>,
    profile_menu_transition: Option<(Instant, f32)>,
    profile_menu_closing: Option<ProfileMenu>,
    profile_menu_close_token: u64,
    qr_images: HashMap<String, Arc<Image>>,

    pub settings_open: bool,
    pub settings_closing: bool,
    settings_exit_started: Option<Instant>,
    settings_close_token: u64,
    pub home_menu: Option<HomeMenu>,
    pub(crate) capsule_motion: crate::components::CapsuleMotion,
    app_menu_transition: Option<(Instant, f32)>,
    mode_menu_transition: Option<(Instant, f32)>,
    add_menu_transition: Option<(Instant, f32)>,
    pub profile_editor: Option<ProfileEditor>,
    pub home_dialog: Option<HomeDialog>,
    pub home_dialog_closing: bool,
    home_dialog_opened_at: Option<Instant>,
    home_dialog_close_started: Option<Instant>,
    home_dialog_close_token: u64,
    pub home_focus: FocusHandle,
    pub profile_scroll: ScrollHandle,
    pub settings_scroll: ScrollHandle,
    pub search_collapsed: HashSet<String>,
    pub profile_pages: HashMap<String, usize>,
    pub journal: Vec<String>,
    pub journal_tab: JournalTab,
    pub journal_tab_gen: u64,
    journal_poll_gen: u64,
    pub core_log: crate::journal::CoreLog,
    pub connected_at: Option<Instant>,
    pub download_speed: u64,
    pub upload_speed: u64,
    tunnel: Option<Tunnel>,
    tunnel_session: u64,
    reload_gen: u64,
    active_mode: TunnelMode,
    blocker: Option<Tunnel>,
    blocker_gen: u64,
    reconnect_attempt: u32,
    reconnect_gen: u64,
    launched_hidden: bool,
    pub previous_selection: Option<(String, Instant)>,

    /// Persisted client settings (Advanced / Ping / Subscriptions tabs).
    pub settings: AppSettings,
    pub settings_menu: Option<SettingsMenu>,
    settings_menu_transition: Option<(Instant, f32)>,
    settings_menu_closing: Option<SettingsMenu>,
    /// Bounds of each dropdown trigger, refreshed every frame by its wrapper.
    dropdown_triggers: HashMap<&'static str, Rc<Cell<Bounds<Pixels>>>>,
    /// Settings tab-switch generation; the content reveal replays on every change.
    settings_tab_gen: u64,
    pub slider_drag: Option<SliderDrag>,
    /// Track bounds per slider key, refreshed every frame by the track canvas
    /// and read by the press handler and the drag overlay.
    pub slider_tracks: HashMap<&'static str, Rc<Cell<Bounds<Pixels>>>>,
    pub split_dialog: Option<SplitDialog>,
    pub split_dialog_gen: u64,
    pub split_tab_gen: u64,
    pub split_tab_indicator_gen: u64,
    pub split_apps_mode_gen: u64,
    pub split_domains_mode_gen: u64,
    pub split_processes: Vec<ProcessInfo>,
    pub routing_dialog: Option<RoutingDialog>,
    pub routing_dialog_gen: u64,
    pub routing_matcher_gen: u64,
    pub routing_action_gen: u64,
    pub inputs: HashMap<&'static str, InputField>,
    pub focused_input: Option<&'static str>,
    /// Event subscriptions of the created inputs; keeping them alive keeps
    /// the Change/Focus/Blur handlers wired.
    pub input_subscriptions: Vec<gpui::Subscription>,
    /// Next scheduled auto-update attempt per subscription (`"__global"` for
    /// the forced full-update timer), mirroring the Tauri `useAutoUpdater`.
    next_auto_updates: HashMap<String, Instant>,

    pub status_changed_at: Instant,
    pub previous_status: VpnStatus,
    pub status_anim_gen: u64,
    toast_id: u64,
    tray: Option<crate::tray::TrayHandle>,
    pub mgmt: crate::management::ManagementState,
    pub update_status: UpdateStatus,
    pub last_update_release: Option<UpdateRelease>,
    update_cancel: Option<Arc<AtomicBool>>,
    update_gen: u64,
    install_after_download: bool,
    window_bounds: Option<Bounds<Pixels>>,
}

#[derive(Clone, Debug)]
pub enum PingState {
    Loading,
    Done(PingOutcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub kind: ToastKind,
    pub message: String,
    pub id: u64,
    pub duration: Duration,
    pub remaining: Duration,
    pub last_tick: Instant,
    pub paused: bool,
    pub closing_at: Option<Instant>,
}

#[derive(Clone, Debug)]
pub struct SubMenu {
    pub subscription_id: String,
    pub origin: Point<Pixels>,
}

#[derive(Clone, Debug)]
pub struct ProfileMenu {
    pub profile_id: String,
    pub origin: Point<Pixels>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HomeMenu {
    Add,
    App,
    Mode,
}

#[derive(Clone)]
pub enum HomeDialog {
    Import,
    Edit(String),
    QrCode(String),
    About,
    Journal,
    Update,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum JournalTab {
    App,
    Core,
}

pub struct ProfileEditor {
    pub profile_id: String,
    pub editor: Entity<EditorState>,
    pub error: Option<SharedString>,
    pub saved: bool,
    _changes: gpui::Subscription,
}

/// Which dropdown menu of the settings screens is open. Values double as
/// element-id parts, so each variant needs a stable `&'static str` key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsMenuId {
    FragmentationFallback,
    MuxProtocol,
    MuxPadding,
    TlsFingerprint,
    TlsSpoofMethod,
    RemoteDns,
    RemoteDnsType,
    SecondaryRemoteDns,
    SecondaryRemoteDnsType,
    NetworkStack,
    PingStyle,
    Language,
    PingModifier,
    ChainModifier,
    CoreLogLevel,
    UpdateCheckFrequency,
}

impl SettingsMenuId {
    pub(crate) fn trigger_key(self) -> &'static str {
        match self {
            Self::FragmentationFallback => "fragmentation-fallback",
            Self::MuxProtocol => "mux-protocol",
            Self::MuxPadding => "mux-padding",
            Self::TlsFingerprint => "tls-fingerprint",
            Self::TlsSpoofMethod => "tls-spoof-method",
            Self::RemoteDns => "remote-dns",
            Self::RemoteDnsType => "remote-dns-type",
            Self::SecondaryRemoteDns => "secondary-remote-dns",
            Self::SecondaryRemoteDnsType => "secondary-remote-dns-type",
            Self::NetworkStack => "network-stack",
            Self::PingStyle => "ping-style",
            Self::Language => "language",
            Self::PingModifier => "ping-modifier",
            Self::ChainModifier => "chain-modifier",
            Self::CoreLogLevel => "core-log-level",
            Self::UpdateCheckFrequency => "update-check-frequency",
        }
    }

    fn width(self) -> f32 {
        match self {
            Self::RemoteDns | Self::SecondaryRemoteDns | Self::TlsFingerprint => 220.0,
            Self::TlsSpoofMethod => 200.0,
            Self::Language => 190.0,
            Self::UpdateCheckFrequency => 180.0,
            Self::CoreLogLevel => 150.0,
            _ => 170.0,
        }
    }

    fn height(self) -> f32 {
        let options = match self {
            Self::TlsFingerprint => 9,
            Self::TlsSpoofMethod => 5,
            Self::RemoteDns => 6,
            Self::SecondaryRemoteDns => 5,
            Self::RemoteDnsType | Self::SecondaryRemoteDnsType => 3,
            Self::MuxProtocol
            | Self::NetworkStack
            | Self::PingStyle
            | Self::Language
            | Self::UpdateCheckFrequency => 3,
            Self::PingModifier => 4,
            Self::ChainModifier => 5,
            Self::CoreLogLevel => 5,
            _ => 2,
        };
        12. + options as f32 * 34.
    }
}

fn log_level_label(level: &str) -> String {
    let mut label = level.to_string();
    if let Some(first) = label.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    label
}

#[derive(Clone, Debug)]
pub struct SettingsMenu {
    pub id: SettingsMenuId,
    pub origin: Point<Pixels>,
}
#[derive(Clone, Debug)]
pub struct SliderDrag {
    pub key: &'static str,
    pub min: i64,
    pub max: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitTab {
    Apps,
    Domains,
}

#[derive(Clone, Debug)]
pub struct SplitDialog {
    pub tab: SplitTab,
    pub apps: Vec<String>,
    pub domains: Vec<String>,
    pub apps_mode: String,
    pub domains_mode: String,
    pub picker: bool,
}

#[derive(Clone, Debug)]
pub struct RoutingDialog {
    pub rule_id: Option<String>,
    pub matcher: String,
    pub action: String,
    pub values: Vec<String>,
}

pub struct InputField {
    pub key: &'static str,
    pub state: Entity<InputState>,
}

fn find_subscription_profile<'a>(
    subscriptions: &'a [Subscription],
    id: &str,
) -> Option<&'a Profile> {
    subscriptions
        .iter()
        .flat_map(|subscription| subscription.profiles.iter())
        .find(|profile| profile.id == id)
}

impl FlareVpnApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.on_app_quit(|app, _| {
            app.subscription_store.flush();
            if let Some(tunnel) = app.tunnel.take() {
                tunnel.shutdown();
            }
            std::future::ready(())
        })
        .detach();
        Self::start_auto_update_loop(cx);
        Self::start_management_loop(cx);
        let fonts = cx.text_system().all_font_names();
        let font_family = ["Inter", "Segoe UI Variable", "Segoe UI", "Noto Sans"]
            .into_iter()
            .find(|name| fonts.iter().any(|family| family == name))
            .unwrap_or("sans-serif");
        let subscriptions = model::load_subscriptions();
        let mut settings = settings::load();
        colors::set_accent(settings.accent_color);
        let subscription_store = model::SubscriptionStore::new(cx.background_executor().clone());
        let language = Language::resolve(&settings.language);
        let first = subscriptions
            .iter()
            .find(|sub| !sub.is_virtual())
            .or_else(|| subscriptions.first());
        let expanded_subscriptions = if settings.expand_subscriptions_on_start {
            subscriptions.iter().map(|sub| sub.id.clone()).collect()
        } else {
            HashSet::new()
        };
        let selected_profile = settings
            .selected_profile_id
            .as_deref()
            .filter(|id| find_subscription_profile(&subscriptions, id).is_some())
            .map(str::to_owned)
            .or_else(|| {
                first
                    .and_then(|sub| sub.profiles.first())
                    .or_else(|| subscriptions.iter().find_map(|sub| sub.profiles.first()))
                    .map(|profile| profile.id.clone())
            });
        if settings.selected_profile_id != selected_profile {
            settings.selected_profile_id = selected_profile.clone();
            settings::save(&settings);
        }

        Self {
            status: VpnStatus::Disconnected,
            active_tab: Tab::Basic,
            tunnel_mode: settings.tunnel_mode,
            language,
            font_family: font_family.into(),
            subscriptions,
            subscription_store,
            expanded_subscriptions,
            expand_gens: HashMap::new(),
            expand_started: HashMap::new(),
            selected_profile,
            hovered_profile: None,
            ping_results: HashMap::new(),
            ping_settled: HashMap::new(),
            ping_flush_pending: false,
            importing: false,
            refreshing: HashSet::new(),
            toasts: Vec::new(),
            sub_menu: None,
            sub_menu_transition: None,
            sub_menu_closing: None,
            sub_menu_close_token: 0,
            profile_menu: None,
            profile_menu_transition: None,
            profile_menu_closing: None,
            profile_menu_close_token: 0,
            qr_images: HashMap::new(),
            settings_open: false,
            settings_closing: false,
            settings_exit_started: None,
            settings_close_token: 0,
            home_menu: None,
            capsule_motion: Default::default(),
            app_menu_transition: None,
            mode_menu_transition: None,
            add_menu_transition: None,
            profile_editor: None,
            home_dialog: None,
            home_dialog_closing: false,
            home_dialog_opened_at: None,
            home_dialog_close_started: None,
            home_dialog_close_token: 0,
            home_focus: cx.focus_handle(),
            profile_scroll: ScrollHandle::new(),
            settings_scroll: ScrollHandle::new(),
            search_collapsed: HashSet::new(),
            profile_pages: HashMap::new(),
            journal: Vec::new(),
            journal_tab: JournalTab::App,
            journal_tab_gen: 0,
            journal_poll_gen: 0,
            core_log: crate::journal::CoreLog::default(),
            connected_at: None,
            download_speed: 0,
            upload_speed: 0,
            tunnel: None,
            tunnel_session: 0,
            reload_gen: 0,
            active_mode: settings.tunnel_mode,
            blocker: None,
            blocker_gen: 0,
            reconnect_attempt: 0,
            reconnect_gen: 0,
            launched_hidden: false,
            previous_selection: None,
            settings,
            settings_menu: None,
            settings_menu_transition: None,
            settings_menu_closing: None,
            dropdown_triggers: HashMap::new(),
            settings_tab_gen: 0,
            slider_drag: None,
            slider_tracks: HashMap::new(),
            split_dialog: None,
            split_dialog_gen: 0,
            split_tab_gen: 0,
            split_tab_indicator_gen: 0,
            split_apps_mode_gen: 0,
            split_domains_mode_gen: 0,
            split_processes: Vec::new(),
            routing_dialog: None,
            routing_dialog_gen: 0,
            routing_matcher_gen: 0,
            routing_action_gen: 0,
            inputs: HashMap::new(),
            focused_input: None,
            input_subscriptions: Vec::new(),
            next_auto_updates: HashMap::new(),
            status_changed_at: Instant::now(),
            previous_status: VpnStatus::Disconnected,
            status_anim_gen: 0,
            toast_id: 0,
            tray: None,
            mgmt: crate::management::ManagementState::new(),
            update_status: UpdateStatus::Idle,
            last_update_release: None,
            update_cancel: None,
            update_gen: 0,
            install_after_download: false,
            window_bounds: None,
        }
    }

    pub fn start_tray(&mut self, cx: &mut Context<Self>) {
        if self.tray.is_some() {
            return;
        }
        let t = self.strings();
        let labels = crate::tray::Labels {
            open: t.tray_open,
            connect: t.tray_connect,
            disconnect: t.tray_disconnect,
            quit: t.tray_quit,
        };
        let (commands, receiver) = futures::channel::mpsc::unbounded();
        self.tray = Some(crate::tray::start(
            labels,
            self.status != VpnStatus::Disconnected,
            commands,
        ));
        Self::handle_tray_commands(receiver, cx);
    }

    fn handle_tray_commands(
        mut commands: UnboundedReceiver<crate::tray::Command>,
        cx: &mut Context<Self>,
    ) {
        let app = cx.entity();
        cx.spawn(async move |_this, cx| {
            while let Some(command) = commands.next().await {
                match command {
                    crate::tray::Command::Open => {
                        let has_window = cx.update(|cx| {
                            let Some(window) = cx.windows().first().copied() else {
                                return false;
                            };
                            let _ = window.update(cx, |_, window, cx| {
                                crate::window_actions::show(window, cx);
                            });
                            true
                        });
                        if !has_window {
                            app.update(cx, |app, _| app.prepare_reopen());
                            cx.update(|cx| Self::open_window(cx, app.clone()));
                        }
                    }
                    crate::tray::Command::ToggleConnection => {
                        app.update(cx, |app, cx| app.toggle_connection(cx));
                    }
                    crate::tray::Command::Quit => {
                        app.update(cx, |app, cx| app.quit(cx));
                    }
                }
            }
        })
        .detach();
    }

    pub fn prepare_reopen(&mut self) {
        self.inputs.clear();
        self.input_subscriptions.clear();
        self.focused_input = None;
        self.slider_drag = None;
    }

    pub fn open_window(cx: &mut App, root: Entity<FlareVpnApp>) {
        let bounds = root
            .read(cx)
            .window_bounds
            .unwrap_or_else(|| Bounds::centered(None, size(px(1024.0), px(640.0)), cx));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            window_min_size: Some(size(px(370.0), px(460.0))),
            app_id: Some("com.flare.vpn".to_string()),
            ..Default::default()
        };

        let app = root.clone();
        cx.open_window(options, move |window, cx| {
            window.set_window_title("Flare VPN 2.0 Obsidian");
            window.on_window_should_close(cx, move |window: &mut Window, cx: &mut App| {
                if !app.read(cx).settings.close_to_tray {
                    app.update(cx, |app, cx| app.quit(cx));
                    return true;
                }
                app.update(cx, |app, _| app.window_bounds = Some(window.bounds()));
                let handle = window.window_handle();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                });
                false
            });
            root
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    }

    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.close_to_tray {
            self.window_bounds = Some(window.bounds());
            window.remove_window();
        } else {
            self.quit(cx);
        }
    }

    pub fn quit(&mut self, cx: &mut Context<Self>) {
        if let Some(blocker) = self.blocker.take() {
            blocker.shutdown();
        }
        if let Some(tunnel) = self.tunnel.take() {
            tunnel.shutdown();
        }
        crate::system_proxy::restore();
        cx.quit();
    }

    /// Ten-second auto-update heartbeat, started once at construction. If
    /// neither auto-update mode is on the tick is a cheap no-op.
    fn start_auto_update_loop(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(10))
                    .await;

                // `Err` means the app entity is gone (window closed).
                if this
                    .update(cx, |app, cx| app.run_auto_update_tick(cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn strings(&self) -> &'static Translations {
        self.language.strings()
    }

    fn start_management_loop(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;
            if this.update(cx, |app, cx| app.mgmt_tick(cx)).is_err() {
                break;
            }
        })
        .detach();
    }

    fn set_status(&mut self, status: VpnStatus, cx: &mut Context<Self>) {
        if self.status == status {
            return;
        }

        if status == VpnStatus::Disconnected {
            self.tunnel.take();
            if self.settings.reset_chain_on_disconnect
                && !self.settings.chain_profile_ids.is_empty()
            {
                self.settings.chain_profile_ids.clear();
                settings::save(&self.settings);
            }
        }
        self.previous_status = self.status;
        self.status = status;
        self.status_changed_at = Instant::now();
        self.status_anim_gen = self.status_anim_gen.wrapping_add(1);
        self.connected_at = (status == VpnStatus::Connected).then(Instant::now);
        if status != VpnStatus::Connected {
            self.download_speed = 0;
            self.upload_speed = 0;
        }
        if let Some(tray) = &self.tray {
            tray.set_connected(status != VpnStatus::Disconnected);
        }
        self.record_event(self.language.status(status).to_owned());
        cx.notify();
    }

    pub fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        match self.status {
            VpnStatus::Connecting | VpnStatus::Connected => {
                let has_tunnel = self.tunnel.is_some();
                if let Some(tunnel) = &self.tunnel {
                    tunnel.stop();
                }
                self.reconnect_gen = self.reconnect_gen.wrapping_add(1);
                self.reconnect_attempt = 0;
                if has_tunnel {
                    self.set_status(VpnStatus::Disconnecting, cx);
                } else {
                    self.set_status(VpnStatus::Disconnected, cx);
                }
                return;
            }
            VpnStatus::Disconnecting => return,
            VpnStatus::Disconnected => {}
        }
        self.reconnect_attempt = 0;
        let _ = self.connect(cx);
    }

    pub fn set_launched_hidden(&mut self, hidden: bool) {
        self.launched_hidden = hidden;
    }

    pub fn connect_on_launch(&mut self, cx: &mut Context<Self>) {
        if self.selected_profile.is_some() {
            self.reconnect_attempt = 0;
            let _ = self.connect(cx);
        }
    }

    fn connect(&mut self, cx: &mut Context<Self>) -> bool {
        self.reconnect_gen = self.reconnect_gen.wrapping_add(1);
        if let Some(blocker) = self.blocker.take() {
            self.blocker_gen = self.blocker_gen.wrapping_add(1);
            let gen = self.reconnect_gen;
            self.set_status(VpnStatus::Connecting, cx);
            cx.spawn(async move |this, cx| {
                blocker.shutdown_async().await;
                let _ = this.update(cx, |app, cx| {
                    if app.reconnect_gen != gen || app.status != VpnStatus::Connecting {
                        return;
                    }
                    if !app.launch_session(true, cx) {
                        app.set_status(VpnStatus::Disconnected, cx);
                    }
                });
            })
            .detach();
            return true;
        }
        self.launch_session(false, cx)
    }

    fn launch_session(&mut self, restore_blocker: bool, cx: &mut Context<Self>) -> bool {
        let Some(profile) = self
            .selected_profile
            .as_deref()
            .and_then(|id| self.find_profile(id))
            .cloned()
        else {
            if restore_blocker && self.settings.kill_switch {
                self.start_blocker(cx);
            }
            return false;
        };
        if self.tunnel_mode != TunnelMode::Proxy {
            crate::system_proxy::restore();
        }
        #[cfg(windows)]
        if self.tunnel_mode != TunnelMode::Proxy && !crate::elevation::is_elevated() {
            return self.relaunch_elevated(cx);
        }
        let chain = self
            .settings
            .chain_profile_ids
            .iter()
            .filter_map(|id| self.find_profile(id))
            .filter(|hop| hop.id != profile.id)
            .cloned()
            .collect();
        if self.tunnel_mode == TunnelMode::Proxy {
            let _ = crate::system_proxy::capture();
        }
        self.active_mode = self.tunnel_mode;
        if self.settings.core_log_enabled {
            self.core_log.clear();
        }
        let (tunnel, mut events) = match Tunnel::start(
            profile.clone(),
            chain,
            self.tunnel_mode,
            self.settings.clone(),
            self.core_log.clone(),
        ) {
            Ok(session) => session,
            Err(error) => {
                self.show_toast(ToastKind::Error, error.to_string(), cx);
                if self.tunnel_mode == TunnelMode::Proxy {
                    crate::system_proxy::restore();
                }
                let blocked =
                    !restore_blocker || !self.settings.kill_switch || self.start_blocker(cx);
                if self.reconnect_attempt > 0 && blocked {
                    self.schedule_reconnect(cx);
                }
                return false;
            }
        };
        self.reload_gen = self.reload_gen.wrapping_add(1);
        self.tunnel_session = self.tunnel_session.wrapping_add(1);
        let session = self.tunnel_session;
        self.tunnel = Some(tunnel);
        self.set_status(VpnStatus::Connecting, cx);
        let transition = self.status_anim_gen;
        cx.spawn(async move |this, cx| {
            let mut generation = transition;
            while let Some(event) = events.next().await {
                let next = this
                    .update(cx, |app, cx| {
                        if app.tunnel_session != session {
                            return None;
                        }
                        let stopping = app.status == VpnStatus::Disconnecting
                            && app.status_anim_gen == generation.wrapping_add(1);
                        if app.status_anim_gen != generation && !stopping {
                            return None;
                        }
                        match event {
                            tunnel::Event::Started(_) if stopping => Some(generation),
                            tunnel::Event::Started(traffic) => {
                                app.reconnect_attempt = 0;
                                app.set_status(VpnStatus::Connected, cx);
                                if let Some(api) = traffic {
                                    app.watch_traffic(api, session, cx);
                                }
                                Some(app.status_anim_gen)
                            }
                            tunnel::Event::Exited(error) => {
                                app.set_status(VpnStatus::Disconnected, cx);
                                if stopping {
                                    if let Some(error) = error {
                                        crate::diagnostics::log_warn(
                                            "tunnel",
                                            &format!("shutdown exited with error: {error}"),
                                        );
                                    }
                                    app.reconnect_attempt = 0;
                                    app.release_network_state();
                                } else {
                                    if let Some(error) = error {
                                        app.show_toast(ToastKind::Error, error, cx);
                                    }
                                    app.handle_unexpected_exit(cx);
                                }
                                None
                            }
                        }
                    })
                    .ok()
                    .flatten();
                let Some(next) = next else { break };
                generation = next;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let active = this
                .update(cx, |app, cx| {
                    if app.tunnel_session != session {
                        return false;
                    }
                    if app.status_anim_gen == transition {
                        return true;
                    }
                    if app.status == VpnStatus::Connected
                        && app.status_anim_gen == transition.wrapping_add(1)
                    {
                        cx.notify();
                        return true;
                    }
                    false
                })
                .unwrap_or(false);
            if !active {
                break;
            }
        })
        .detach();
        true
    }

    fn handle_unexpected_exit(&mut self, cx: &mut Context<Self>) {
        if !self.settings.kill_switch {
            if self.settings.auto_reconnect {
                self.schedule_reconnect(cx);
            } else {
                self.reconnect_attempt = 0;
                self.release_network_state();
            }
            return;
        }
        if !self.start_blocker(cx) {
            self.reconnect_attempt = 0;
            return;
        }
        if self.settings.auto_reconnect {
            self.schedule_reconnect(cx);
        } else {
            self.reconnect_attempt = 0;
        }
    }

    fn schedule_reconnect(&mut self, cx: &mut Context<Self>) {
        const DELAYS: [u64; 8] = [1, 2, 3, 5, 8, 13, 21, 30];
        let attempt = self.reconnect_attempt as usize;
        if attempt >= DELAYS.len() {
            self.reconnect_attempt = 0;
            if !self.settings.kill_switch {
                self.release_network_state();
            }
            let message = self.strings().common.reconnect_failed.to_string();
            self.show_toast(ToastKind::Warning, message, cx);
            return;
        }
        self.reconnect_attempt += 1;
        let delay = DELAYS[attempt];
        let gen = self.reconnect_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(delay))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.reconnect_gen != gen || app.status != VpnStatus::Disconnected {
                    return;
                }
                let _ = app.connect(cx);
            });
        })
        .detach();
    }

    fn start_blocker(&mut self, cx: &mut Context<Self>) -> bool {
        if self.blocker.is_some() {
            return true;
        }
        self.blocker_gen = self.blocker_gen.wrapping_add(1);
        let gen = self.blocker_gen;
        match Tunnel::start_blocker(self.active_mode, self.settings.clone()) {
            Ok((tunnel, mut events)) => {
                self.blocker = Some(tunnel);
                cx.spawn(async move |this, cx| {
                    while let Some(event) = events.next().await {
                        let tunnel::Event::Exited(error) = event else {
                            continue;
                        };
                        let _ = this.update(cx, |app, cx| {
                            if app.blocker_gen != gen {
                                return;
                            }
                            app.blocker = None;
                            app.reconnect_gen = app.reconnect_gen.wrapping_add(1);
                            app.reconnect_attempt = 0;
                            let text = error.unwrap_or_else(|| {
                                app.strings().common.kill_switch_stopped.to_string()
                            });
                            app.record_event(format!("kill switch: {text}"));
                            app.show_toast(ToastKind::Error, text, cx);
                        });
                        break;
                    }
                })
                .detach();
                true
            }
            Err(error) => {
                self.record_event(format!("kill switch: {error}"));
                self.show_toast(ToastKind::Error, error.to_string(), cx);
                false
            }
        }
    }

    fn release_network_state(&mut self) {
        self.blocker_gen = self.blocker_gen.wrapping_add(1);
        if let Some(blocker) = self.blocker.take() {
            blocker.shutdown();
        }
        crate::system_proxy::restore();
    }

    #[cfg(windows)]
    fn relaunch_elevated(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(blocker) = self.blocker.take() {
            blocker.shutdown();
        }
        crate::system_proxy::restore();
        let args = if self.launched_hidden {
            "--hidden --elevated-connect"
        } else {
            "--elevated-connect"
        };
        crate::instance::release();
        match crate::elevation::relaunch(args) {
            Ok(()) => {
                cx.quit();
                true
            }
            Err(error) => {
                crate::instance::acquire();
                self.show_toast(ToastKind::Error, error.to_string(), cx);
                false
            }
        }
    }

    fn watch_traffic(&mut self, api: TrafficApi, session: u64, cx: &mut Context<Self>) {
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let mut previous: Option<(u64, u64, Instant)> = None;
            loop {
                executor.timer(Duration::from_secs(1)).await;
                let sample = traffic::totals(client.clone(), &api).await;
                let now = Instant::now();
                let speeds = match (sample, previous) {
                    (Some((download, upload)), Some((old_download, old_upload, at))) => {
                        let elapsed = now.duration_since(at).as_secs_f64().max(0.001);
                        let download = download.saturating_sub(old_download) as f64 / elapsed;
                        let upload = upload.saturating_sub(old_upload) as f64 / elapsed;
                        Some((download as u64, upload as u64))
                    }
                    _ => None,
                };
                if let Some((download, upload)) = sample {
                    previous = Some((download, upload, now));
                }
                let active = this
                    .update(cx, |app, cx| {
                        if app.tunnel_session != session || app.status != VpnStatus::Connected {
                            return false;
                        }
                        if let Some((download, upload)) = speeds {
                            app.download_speed = download;
                            app.upload_speed = upload;
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !active {
                    break;
                }
            }
        })
        .detach();
    }

    fn hot_reload(&mut self, cx: &mut Context<Self>, token: u64) {
        self.tunnel_session = self.tunnel_session.wrapping_add(1);
        let tunnel = self.tunnel.take();
        self.set_status(VpnStatus::Disconnecting, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            if let Some(tunnel) = tunnel {
                tunnel.shutdown_async().await;
            }
            let _ = this.update(cx, |app, cx| {
                if app.reload_gen != token {
                    return;
                }
                if !app.connect(cx) {
                    app.set_status(VpnStatus::Disconnected, cx);
                }
            });
        })
        .detach();
    }

    pub fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.active_tab != tab {
            self.close_settings_menu(cx);
            self.slider_drag = None;
            self.settings_scroll.set_offset(gpui::point(px(0.), px(0.)));
            self.active_tab = tab;
            self.settings_tab_gen = self.settings_tab_gen.wrapping_add(1);
            self.mgmt_on_tab(tab, cx);
            cx.notify();
        }
    }

    pub fn toggle_home_menu(&mut self, menu: HomeMenu, cx: &mut Context<Self>) {
        self.close_sub_menu(cx);
        self.close_profile_menu(cx);
        self.set_home_menu((self.home_menu != Some(menu)).then_some(menu));
        cx.notify();
    }

    pub fn close_home_menus(&mut self, cx: &mut Context<Self>) {
        self.set_home_menu(None);
        self.set_sub_menu(None, cx);
        self.set_profile_menu(None, cx);
    }

    fn set_home_menu(&mut self, menu: Option<HomeMenu>) {
        let now = Instant::now();
        for animated_menu in [HomeMenu::App, HomeMenu::Mode, HomeMenu::Add] {
            if (self.home_menu == Some(animated_menu)) != (menu == Some(animated_menu)) {
                let transition = Some((now, self.home_menu_progress(animated_menu, now)));
                match animated_menu {
                    HomeMenu::App => self.app_menu_transition = transition,
                    HomeMenu::Mode => self.mode_menu_transition = transition,
                    HomeMenu::Add => self.add_menu_transition = transition,
                }
            }
        }
        self.home_menu = menu;
    }

    pub fn home_menu_progress(&self, menu: HomeMenu, now: Instant) -> f32 {
        let open = self.home_menu == Some(menu);
        let transition = match menu {
            HomeMenu::App => self.app_menu_transition,
            HomeMenu::Mode => self.mode_menu_transition,
            HomeMenu::Add => self.add_menu_transition,
        };
        let Some((started, from)) = transition else {
            return if open { 1. } else { 0. };
        };
        let duration = if open { 0.24 } else { 0.18 };
        let elapsed = now.saturating_duration_since(started).as_secs_f32() / duration;
        if open {
            (from + elapsed).min(1.)
        } else {
            (from - elapsed).max(0.)
        }
    }

    pub fn open_home_dialog(
        &mut self,
        dialog: HomeDialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_home_menus(cx);
        let mut name = None;
        let mut url = None;
        let mut focus = None;
        match &dialog {
            HomeDialog::Edit(id) => {
                if let Some(sub) = self.subscriptions.iter().find(|sub| &sub.id == id) {
                    name = Some(sub.name.clone());
                    url = Some(sub.url_or_base64.clone());
                    focus = Some("dialog_name");
                }
            }
            HomeDialog::Import => {
                self.input("dialog_source")
                    .clone()
                    .update(cx, |state, cx| state.set_value("", window, cx));
                focus = Some("dialog_source");
            }
            _ => {}
        }
        self.home_dialog = Some(dialog);
        self.home_dialog_closing = false;
        self.home_dialog_opened_at = Some(Instant::now());
        self.home_dialog_close_started = None;
        self.home_dialog_close_token = self.home_dialog_close_token.wrapping_add(1);
        if matches!(self.home_dialog, Some(HomeDialog::Journal)) {
            self.start_journal_poll(cx);
        }
        if let Some(value) = url {
            self.input("dialog_url")
                .clone()
                .update(cx, |state, cx| state.set_value(value, window, cx));
        }
        if let Some(value) = name {
            self.input("dialog_name")
                .clone()
                .update(cx, |state, cx| state.set_value(value, window, cx));
        }
        if let Some(key) = focus {
            self.input(key)
                .clone()
                .update(cx, |state, cx| state.focus(window, cx));
        }
        cx.notify();
    }

    pub fn close_home_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.home_dialog.is_none() || self.home_dialog_closing {
            return;
        }
        self.home_focus.focus(window, cx);
        if cx.reduce_motion() {
            self.finish_home_dialog_close(cx);
            return;
        }

        self.home_dialog_closing = true;
        self.home_dialog_close_started = Some(Instant::now());
        self.home_dialog_close_token = self.home_dialog_close_token.wrapping_add(1);
        let token = self.home_dialog_close_token;
        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(DIALOG_EXIT_MS));
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |app, cx| {
                if app.home_dialog_close_token == token && app.home_dialog_closing {
                    app.finish_home_dialog_close(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_home_dialog_close(&mut self, cx: &mut Context<Self>) {
        self.home_dialog = None;
        self.home_dialog_closing = false;
        self.home_dialog_opened_at = None;
        self.home_dialog_close_started = None;
        self.qr_images.clear();
        cx.notify();
    }

    fn start_journal_poll(&mut self, cx: &mut Context<Self>) {
        self.journal_poll_gen = self.journal_poll_gen.wrapping_add(1);
        let generation = self.journal_poll_gen;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let active = this
                .update(cx, |app, cx| {
                    if app.journal_poll_gen != generation
                        || !matches!(app.home_dialog, Some(HomeDialog::Journal))
                    {
                        return false;
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !active {
                break;
            }
        })
        .detach();
    }

    pub fn set_journal_tab(&mut self, tab: JournalTab, cx: &mut Context<Self>) {
        if self.journal_tab != tab {
            self.journal_tab = tab;
            self.journal_tab_gen = self.journal_tab_gen.wrapping_add(1);
            cx.notify();
        }
    }

    pub fn clear_journal(&mut self, cx: &mut Context<Self>) {
        match self.journal_tab {
            JournalTab::App => self.journal.clear(),
            JournalTab::Core => self.core_log.clear(),
        }
        cx.notify();
    }

    pub fn copy_journal(&mut self, cx: &mut Context<Self>) {
        let lines = match self.journal_tab {
            JournalTab::App => self.journal.clone(),
            JournalTab::Core => self.core_log.lines(),
        };
        if !lines.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
        }
    }

    pub fn home_dialog_enter_progress(&self) -> f32 {
        let Some(started) = self.home_dialog_opened_at else {
            return 0.;
        };
        (started.elapsed().as_secs_f32() / DIALOG_ENTER_SECS).min(1.)
    }

    pub fn home_dialog_exit_progress(&self) -> f32 {
        let Some(started) = self.home_dialog_close_started else {
            return 0.;
        };
        (started.elapsed().as_secs_f32() / (DIALOG_EXIT_MS as f32 / 1000.)).min(1.)
    }

    pub fn open_profile_editor(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let doh = self.settings.remote_dns_type == "doh";
        let Some(text) = self
            .find_profile(id)
            .map(|profile| profile_editor_text(profile, doh))
        else {
            return;
        };

        self.close_home_menus(cx);
        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(json_highlight::JSON_LANGUAGE)
                .line_number(true)
                .folding(false)
                .soft_wrap(false)
                .default_value(text);
            state.set_editor_style(profile_editor_style());
            state.set_editor_paddings(gpui::Edges {
                top: px(10.),
                right: px(12.),
                bottom: px(10.),
                left: px(6.),
            });
            state.set_highlighter_factory(json_highlight::highlighter_factory(), cx);
            state
        });
        let changes = cx.subscribe_in(&editor, window, |app, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                if let Some(editor) = &mut app.profile_editor {
                    editor.error = None;
                    editor.saved = false;
                }
                cx.notify();
            }
        });

        self.profile_editor = Some(ProfileEditor {
            profile_id: id.to_owned(),
            editor: editor.clone(),
            error: None,
            saved: false,
            _changes: changes,
        });
        editor.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub fn close_profile_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.profile_editor.take().is_some() {
            self.home_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn save_profile_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.profile_editor else {
            return;
        };
        let text = editor.editor.read(cx).value().to_string();
        let profile_id = editor.profile_id.clone();

        let Some((subscription_index, profile_index)) = self
            .subscriptions
            .iter()
            .enumerate()
            .find_map(|(sub, subscription)| {
                subscription
                    .profiles
                    .iter()
                    .position(|profile| profile.id == profile_id)
                    .map(|profile| (sub, profile))
            })
        else {
            if let Some(editor) = &mut self.profile_editor {
                editor.error = Some("Profile not found".into());
                editor.saved = false;
            }
            cx.notify();
            return;
        };

        let doh = self.settings.remote_dns_type == "doh";
        let strings = *self.strings();
        let existing = self.subscriptions[subscription_index].profiles[profile_index].clone();
        let parsed = parse_profile_editor(&text, &existing);
        let (name, parsed) = match parsed {
            Ok(parsed) => parsed,
            Err(error) => {
                if let Some(editor) = &mut self.profile_editor {
                    editor.error = Some(format!("{}: {error}", strings.json_invalid).into());
                    editor.saved = false;
                }
                self.focus_profile_editor(window, cx);
                return;
            }
        };
        if name.is_empty() {
            if let Some(editor) = &mut self.profile_editor {
                editor.error =
                    Some(format!("{}: {}", strings.json_invalid, strings.json_required).into());
                editor.saved = false;
            }
            self.focus_profile_editor(window, cx);
            return;
        }

        let unchanged_config = tunnel::profile_config(&existing, doh)
            .ok()
            .and_then(|config| serde_json::to_string_pretty(&config).ok())
            .is_some_and(|config| config == parsed.config_json);
        let updated = if unchanged_config {
            let mut updated = existing;
            updated.name = name;
            updated
        } else {
            self.ping_results.remove(&profile_id);
            self.ping_settled.remove(&profile_id);
            parsed
        };

        self.subscriptions[subscription_index].profiles[profile_index] = updated;
        self.subscription_store.save(&self.subscriptions);

        if let Some(editor) = &mut self.profile_editor {
            editor.error = None;
            editor.saved = true;
        }
        self.focus_profile_editor(window, cx);
        self.show_toast(ToastKind::Success, strings.json_saved.to_owned(), cx);
    }

    fn focus_profile_editor(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &self.profile_editor {
            editor
                .editor
                .update(cx, |state, cx| state.focus(window, cx));
        }
    }

    pub fn open_split_dialog(
        &mut self,
        tab: SplitTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.split_dialog = Some(SplitDialog {
            tab,
            apps: self.settings.split_tunneling_apps.clone(),
            domains: self.settings.split_tunneling_domains.clone(),
            apps_mode: self.settings.split_tunneling_apps_mode.clone(),
            domains_mode: self.settings.split_tunneling_domains_mode.clone(),
            picker: false,
        });
        self.split_dialog_gen = self.split_dialog_gen.wrapping_add(1);
        self.split_tab_gen = 0;
        self.split_tab_indicator_gen = 0;
        self.split_apps_mode_gen = 0;
        self.split_domains_mode_gen = 0;
        self.clear_split_inputs(window, cx);
        self.input(if tab == SplitTab::Apps {
            "split_app_input"
        } else {
            "split_domain_input"
        })
        .clone()
        .update(cx, |state, cx| state.focus(window, cx));
        self.refresh_split_processes(cx);
        cx.notify();
    }

    pub fn close_split_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split_dialog = None;
        self.home_focus.focus(window, cx);
        cx.notify();
    }

    pub fn save_split_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.split_dialog.take() else {
            return;
        };
        self.settings.split_tunneling_apps = settings::normalize_split_apps(&dialog.apps);
        self.settings.split_tunneling_domains = settings::normalize_split_domains(&dialog.domains);
        self.settings.split_tunneling_apps_mode = dialog.apps_mode;
        self.settings.split_tunneling_domains_mode = dialog.domains_mode;
        settings::save(&self.settings);
        self.show_toast(ToastKind::Success, self.strings().basic_tab.saved, cx);
        self.home_focus.focus(window, cx);
        cx.notify();
    }

    pub fn set_split_tab(&mut self, tab: SplitTab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.split_dialog else {
            return;
        };
        if dialog.tab != tab {
            dialog.tab = tab;
            dialog.picker = false;
            self.split_tab_gen = self.split_tab_gen.wrapping_add(1);
            self.split_tab_indicator_gen = self.split_tab_indicator_gen.wrapping_add(1);
            self.input(if tab == SplitTab::Apps {
                "split_app_input"
            } else {
                "split_domain_input"
            })
            .clone()
            .update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
        }
    }

    pub fn set_split_picker(&mut self, picker: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.split_dialog else {
            return;
        };
        if dialog.picker != picker {
            dialog.picker = picker;
            self.split_tab_gen = self.split_tab_gen.wrapping_add(1);
            if picker {
                self.input("split_search").clone().update(cx, |state, cx| {
                    state.set_value("", window, cx);
                    state.focus(window, cx);
                });
            }
            cx.notify();
        }
    }

    pub fn set_split_mode(&mut self, tab: SplitTab, mode: &str, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.split_dialog else {
            return;
        };
        let current = match tab {
            SplitTab::Apps => &mut dialog.apps_mode,
            SplitTab::Domains => &mut dialog.domains_mode,
        };
        if current != mode {
            *current = mode.to_string();
            match tab {
                SplitTab::Apps => {
                    self.split_apps_mode_gen = self.split_apps_mode_gen.wrapping_add(1)
                }
                SplitTab::Domains => {
                    self.split_domains_mode_gen = self.split_domains_mode_gen.wrapping_add(1)
                }
            }
            cx.notify();
        }
    }

    pub fn refresh_split_processes(&mut self, cx: &mut Context<Self>) {
        let task = cx
            .background_executor()
            .spawn(async move { crate::processes::list() });
        cx.spawn(async move |this, cx| {
            let processes = task.await;
            let _ = this.update(cx, |app, cx| {
                app.split_processes = processes;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn add_split_from_input(
        &mut self,
        key: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = self.input(key).read(cx).value().trim().to_string();
        let added = match key {
            "split_app_input" => {
                settings::normalize_split_app(&value).is_some_and(|app| self.push_split_app(app))
            }
            "split_domain_input" => settings::normalize_split_domain(&value)
                .is_some_and(|domain| self.push_split_domain(domain)),
            _ => false,
        };
        if added {
            self.input(key)
                .clone()
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.input(key)
                .clone()
                .update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
        }
    }

    pub fn remove_split_app(&mut self, app: &str, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.split_dialog else {
            return;
        };
        dialog
            .apps
            .retain(|existing| !existing.eq_ignore_ascii_case(app));
        cx.notify();
    }

    pub fn remove_split_domain(&mut self, domain: &str, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.split_dialog else {
            return;
        };
        dialog
            .domains
            .retain(|existing| !existing.eq_ignore_ascii_case(domain));
        cx.notify();
    }

    pub fn toggle_split_process(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(dialog) = &self.split_dialog else {
            return;
        };
        if dialog.apps.iter().any(|app| app.eq_ignore_ascii_case(name)) {
            self.remove_split_app(name, cx);
        } else {
            self.push_split_app(name.to_string());
            cx.notify();
        }
    }

    fn push_split_app(&mut self, app: String) -> bool {
        let Some(dialog) = &mut self.split_dialog else {
            return false;
        };
        if dialog
            .apps
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&app))
        {
            return false;
        }
        dialog.apps.push(app);
        true
    }

    fn push_split_domain(&mut self, domain: String) -> bool {
        let Some(dialog) = &mut self.split_dialog else {
            return false;
        };
        if dialog
            .domains
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&domain))
        {
            return false;
        }
        dialog.domains.push(domain);
        true
    }

    fn clear_split_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for key in ["split_app_input", "split_domain_input", "split_search"] {
            self.input(key)
                .clone()
                .update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    pub fn open_routing_dialog(
        &mut self,
        rule_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let existing = rule_id
            .as_deref()
            .and_then(|id| {
                self.settings
                    .routing_rules
                    .iter()
                    .find(|rule| rule.id == id)
            })
            .cloned();
        let (dialog, name) = match existing {
            Some(rule) => (
                RoutingDialog {
                    rule_id: Some(rule.id),
                    matcher: rule.matcher,
                    action: rule.action,
                    values: rule.values,
                },
                rule.name,
            ),
            None => (
                RoutingDialog {
                    rule_id: None,
                    matcher: "domain_suffix".to_string(),
                    action: "proxy".to_string(),
                    values: Vec::new(),
                },
                String::new(),
            ),
        };

        self.input("routing_rule_name")
            .clone()
            .update(cx, |state, cx| state.set_value(name, window, cx));
        self.input("routing_value_input")
            .clone()
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.update_routing_value_placeholder(&dialog.matcher, window, cx);

        self.routing_dialog = Some(dialog);
        self.routing_dialog_gen = self.routing_dialog_gen.wrapping_add(1);
        self.routing_matcher_gen = 0;
        self.routing_action_gen = 0;
        self.input("routing_rule_name")
            .clone()
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub fn close_routing_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.routing_dialog.take().is_some() {
            self.home_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn set_routing_matcher(
        &mut self,
        matcher: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let matcher = settings::normalize_routing_matcher(matcher).to_string();
        let Some(dialog) = &mut self.routing_dialog else {
            return;
        };
        if dialog.matcher == matcher {
            return;
        }
        dialog.matcher = matcher;
        dialog.values = std::mem::take(&mut dialog.values)
            .into_iter()
            .filter_map(|value| settings::normalize_routing_value(&dialog.matcher, &value))
            .collect();
        let matcher = dialog.matcher.clone();
        self.routing_matcher_gen = self.routing_matcher_gen.wrapping_add(1);
        self.input("routing_value_input")
            .clone()
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.update_routing_value_placeholder(&matcher, window, cx);
        if matcher != "rule_set" {
            self.input("routing_value_input")
                .clone()
                .update(cx, |state, cx| state.focus(window, cx));
        }
        cx.notify();
    }

    pub fn set_routing_action(&mut self, action: &str, cx: &mut Context<Self>) {
        let action = settings::normalize_routing_action(action).to_string();
        let Some(dialog) = &mut self.routing_dialog else {
            return;
        };
        if dialog.action != action {
            dialog.action = action;
            self.routing_action_gen = self.routing_action_gen.wrapping_add(1);
            cx.notify();
        }
    }

    pub fn add_routing_value(
        &mut self,
        key: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = &self.routing_dialog else {
            return;
        };
        let matcher = dialog.matcher.clone();
        let raw = self.input(key).read(cx).value().trim().to_string();
        let Some(value) = settings::normalize_routing_value(&matcher, &raw) else {
            return;
        };
        let added = self.push_routing_value(value);
        self.input(key)
            .clone()
            .update(cx, |state, cx| state.set_value("", window, cx));
        if added {
            self.input(key)
                .clone()
                .update(cx, |state, cx| state.focus(window, cx));
        }
        cx.notify();
    }

    pub fn remove_routing_value(&mut self, value: &str, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.routing_dialog else {
            return;
        };
        dialog
            .values
            .retain(|existing| !existing.eq_ignore_ascii_case(value));
        cx.notify();
    }

    pub fn toggle_routing_asset_value(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(dialog) = &self.routing_dialog else {
            return;
        };
        if dialog
            .values
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(name))
        {
            self.remove_routing_value(name, cx);
        } else {
            self.push_routing_value(name.to_string());
            cx.notify();
        }
    }

    fn push_routing_value(&mut self, value: String) -> bool {
        let Some(dialog) = &mut self.routing_dialog else {
            return false;
        };
        if dialog
            .values
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&value))
        {
            return false;
        }
        dialog.values.push(value);
        true
    }

    fn update_routing_value_placeholder(
        &self,
        matcher: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placeholder = match matcher {
            "domain" | "domain_suffix" => "example.com",
            "domain_keyword" => "ads",
            "ip_cidr" => "10.0.0.0/8",
            "process_name" => "chrome",
            "port" => "443",
            _ => "",
        };
        self.input("routing_value_input")
            .clone()
            .update(cx, |state, cx| {
                state.set_placeholder(placeholder, window, cx)
            });
    }

    pub fn save_routing_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut dialog) = self.routing_dialog.take() else {
            return;
        };
        if dialog.matcher != "rule_set" {
            let raw = self
                .input("routing_value_input")
                .read(cx)
                .value()
                .trim()
                .to_string();
            if let Some(value) = settings::normalize_routing_value(&dialog.matcher, &raw) {
                if !dialog
                    .values
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&value))
                {
                    dialog.values.push(value);
                }
            }
        }
        if dialog.values.is_empty() {
            let focus_value_input = dialog.matcher != "rule_set";
            self.routing_dialog = Some(dialog);
            if focus_value_input {
                self.input("routing_value_input")
                    .clone()
                    .update(cx, |state, cx| state.focus(window, cx));
            }
            cx.notify();
            return;
        }

        let name = self
            .input("routing_rule_name")
            .read(cx)
            .value()
            .trim()
            .to_string();
        let enabled = dialog
            .rule_id
            .as_deref()
            .and_then(|id| {
                self.settings
                    .routing_rules
                    .iter()
                    .find(|rule| rule.id == id)
                    .map(|rule| rule.enabled)
            })
            .unwrap_or(true);
        let rule = settings::sanitize_routing_rule(settings::RoutingRule {
            id: dialog.rule_id.unwrap_or_default(),
            name,
            enabled,
            matcher: dialog.matcher,
            values: dialog.values,
            action: dialog.action,
        });

        match self
            .settings
            .routing_rules
            .iter_mut()
            .find(|existing| existing.id == rule.id)
        {
            Some(existing) => *existing = rule,
            None => self.settings.routing_rules.push(rule),
        }
        settings::save(&self.settings);
        let message = self.strings().routing_tab.saved.to_string();
        self.show_toast(ToastKind::Success, message, cx);
        self.home_focus.focus(window, cx);
        cx.notify();
    }

    pub fn toggle_routing_rule(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(rule) = self
            .settings
            .routing_rules
            .iter_mut()
            .find(|rule| rule.id == id)
        else {
            return;
        };
        rule.enabled = !rule.enabled;
        settings::save(&self.settings);
        cx.notify();
    }

    pub fn delete_routing_rule(&mut self, id: &str, cx: &mut Context<Self>) {
        let before = self.settings.routing_rules.len();
        self.settings.routing_rules.retain(|rule| rule.id != id);
        if self.settings.routing_rules.len() != before {
            settings::save(&self.settings);
            cx.notify();
        }
    }

    pub fn move_routing_rule(&mut self, id: &str, delta: i32, cx: &mut Context<Self>) {
        let Some(index) = self
            .settings
            .routing_rules
            .iter()
            .position(|rule| rule.id == id)
        else {
            return;
        };
        let target = index as i32 + delta;
        if target < 0 || target >= self.settings.routing_rules.len() as i32 {
            return;
        }
        self.settings.routing_rules.swap(index, target as usize);
        settings::save(&self.settings);
        cx.notify();
    }

    pub fn toggle_geo_asset(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(asset) = self
            .settings
            .geo_assets
            .iter_mut()
            .find(|asset| asset.id == id)
        else {
            return;
        };
        asset.enabled = !asset.enabled;
        settings::save(&self.settings);
        cx.notify();
    }

    pub fn delete_geo_asset(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(index) = self
            .settings
            .geo_assets
            .iter()
            .position(|asset| asset.id == id)
        else {
            return;
        };
        let asset = self.settings.geo_assets.remove(index);
        if let Some(dir) = settings::rulesets_dir() {
            if std::path::Path::new(&asset.path).starts_with(&dir) {
                let _ = std::fs::remove_file(&asset.path);
            }
        }
        for rule in &mut self.settings.routing_rules {
            if rule.matcher == "rule_set" {
                rule.values
                    .retain(|value| !value.eq_ignore_ascii_case(&asset.name));
            }
        }
        self.settings.routing_rules =
            settings::sanitize_routing_rules(std::mem::take(&mut self.settings.routing_rules));
        settings::save(&self.settings);
        cx.notify();
    }

    pub fn import_geo_assets(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(dir) = settings::rulesets_dir() else {
                return;
            };
            let task = cx.background_executor().spawn(async move {
                paths
                    .into_iter()
                    .filter_map(|path| copy_geo_asset(&dir, path))
                    .collect::<Vec<_>>()
            });
            let imported = task.await;
            let _ = this.update(cx, |app, cx| {
                if imported.is_empty() {
                    let message = app.strings().routing_tab.upload_failed.to_string();
                    app.show_toast(ToastKind::Error, message, cx);
                    return;
                }
                app.settings.geo_assets.extend(imported);
                app.settings.geo_assets =
                    settings::sanitize_geo_assets(std::mem::take(&mut app.settings.geo_assets));
                settings::save(&app.settings);
                let message = app.strings().routing_tab.upload_success.to_string();
                app.show_toast(ToastKind::Success, message, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn submit_home_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.home_dialog.clone() {
            Some(HomeDialog::Import) => {
                let source = self
                    .input("dialog_source")
                    .read(cx)
                    .value()
                    .trim()
                    .to_owned();
                if !self.import_source(source, cx) {
                    return;
                }
                self.input("profile_search")
                    .clone()
                    .update(cx, |state, cx| {
                        state.set_value("", window, cx);
                    });
            }
            Some(HomeDialog::Edit(id)) => {
                let name: String = self
                    .input("dialog_name")
                    .read(cx)
                    .value()
                    .trim()
                    .chars()
                    .take(80)
                    .collect();
                let url = self.input("dialog_url").read(cx).value().trim().to_owned();
                if name.is_empty() || url.is_empty() {
                    return;
                }

                if let Some(subscription) = self.subscriptions.iter_mut().find(|sub| sub.id == id) {
                    subscription.name = name;
                    subscription.custom_name = true;
                    subscription.url_or_base64 = url;
                    self.subscription_store.save(&self.subscriptions);
                }
            }
            _ => return,
        }
        self.close_home_dialog(window, cx);
    }

    fn record_event(&mut self, message: String) {
        crate::diagnostics::log_journal(&message);
        if self.journal.len() == 100 {
            self.journal.remove(0);
        }
        self.journal.push(format!(
            "{}  {message}",
            chrono::Local::now().format("%H:%M:%S")
        ));
    }

    pub fn open_settings(&mut self, tab: Option<Tab>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_home_menus(cx);
        self.set_tab(tab.unwrap_or(Tab::Basic), cx);
        self.settings_open = true;
        self.settings_closing = false;
        self.settings_exit_started = None;
        self.settings_close_token = self.settings_close_token.wrapping_add(1);
        self.home_focus.focus(window, cx);
        cx.notify();
    }

    pub fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_open || self.settings_closing {
            return;
        }

        self.settings_menu = None;
        self.settings_menu_transition = None;
        self.settings_menu_closing = None;
        self.slider_drag = None;
        self.home_focus.focus(window, cx);

        if cx.reduce_motion() {
            self.settings_open = false;
            cx.notify();
            return;
        }

        self.settings_closing = true;
        self.settings_exit_started = Some(Instant::now());
        self.settings_close_token = self.settings_close_token.wrapping_add(1);
        let token = self.settings_close_token;
        cx.notify();

        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(SETTINGS_EXIT_MS));
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |app, cx| {
                if app.settings_closing && app.settings_close_token == token {
                    app.settings_open = false;
                    app.settings_closing = false;
                    app.settings_exit_started = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn settings_exit_progress(&self) -> f32 {
        let Some(started) = self.settings_exit_started else {
            return 0.;
        };
        let duration = SETTINGS_EXIT_MS as f32 / 1000.;
        (started.elapsed().as_secs_f32() / duration).clamp(0., 1.)
    }

    pub fn set_tunnel_mode(&mut self, mode: TunnelMode, cx: &mut Context<Self>) {
        self.close_home_menus(cx);
        if self.tunnel_mode != mode {
            self.set_status(VpnStatus::Disconnected, cx);
            self.tunnel_mode = mode;
            self.settings.tunnel_mode = mode;
            settings::save(&self.settings);
            self.record_event(mode.label(self.strings()).to_owned());
            cx.notify();
        }
    }

    pub fn is_subscription_expanded(&self, id: &str) -> bool {
        self.expanded_subscriptions.contains(id)
    }

    /// Expansion counter bump of a subscription card or a named settings
    /// collapsible, so its expand/collapse animation replays. The moment is
    /// marked so the animation stays attached only while it runs.
    pub fn bump_expand(&mut self, id: &str) {
        let gen = self.expand_gens.entry(id.to_string()).or_insert(0);
        *gen = gen.wrapping_add(1);
        self.expand_started.insert(id.to_string(), Instant::now());
    }

    pub fn open_sub_menu(&mut self, id: &str, origin: Point<Pixels>, cx: &mut Context<Self>) {
        self.set_home_menu(None);
        self.close_profile_menu(cx);
        if self
            .sub_menu
            .as_ref()
            .is_some_and(|menu| menu.subscription_id == id)
        {
            self.close_sub_menu(cx);
            return;
        }
        self.set_sub_menu(
            Some(SubMenu {
                subscription_id: id.to_string(),
                origin,
            }),
            cx,
        );
    }

    pub fn close_sub_menu(&mut self, cx: &mut Context<Self>) {
        if self.sub_menu.is_some() {
            self.set_sub_menu(None, cx);
        }
    }

    fn set_sub_menu(&mut self, menu: Option<SubMenu>, cx: &mut Context<Self>) {
        let now = Instant::now();
        if menu.is_some() != self.sub_menu.is_some() {
            self.sub_menu_transition = Some((now, self.sub_menu_progress(now)));
        }
        match menu {
            Some(menu) => {
                self.sub_menu = Some(menu);
                self.sub_menu_closing = None;
            }
            None => {
                if let Some(menu) = self.sub_menu.take() {
                    self.sub_menu_closing = Some(menu);
                    self.schedule_sub_menu_cleanup(cx);
                }
            }
        }
        cx.notify();
    }

    fn schedule_sub_menu_cleanup(&mut self, cx: &mut Context<Self>) {
        self.sub_menu_close_token = self.sub_menu_close_token.wrapping_add(1);
        let token = self.sub_menu_close_token;
        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(SUBMENU_EXIT_MS));
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |app, cx| {
                if app.sub_menu_close_token == token && app.sub_menu.is_none() {
                    app.sub_menu_closing = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn visible_sub_menu(&self) -> Option<&SubMenu> {
        self.sub_menu.as_ref().or(self.sub_menu_closing.as_ref())
    }

    pub fn sub_menu_progress(&self, now: Instant) -> f32 {
        let open = self.sub_menu.is_some();
        let Some((started, from)) = self.sub_menu_transition else {
            return if open { 1. } else { 0. };
        };
        let duration = if open { 0.24 } else { SUBMENU_EXIT_SECS };
        let elapsed = now.saturating_duration_since(started).as_secs_f32() / duration;
        if open {
            (from + elapsed).min(1.)
        } else {
            (from - elapsed).max(0.)
        }
    }

    pub fn open_profile_menu(&mut self, id: &str, origin: Point<Pixels>, cx: &mut Context<Self>) {
        self.set_home_menu(None);
        self.close_sub_menu(cx);
        if self
            .profile_menu
            .as_ref()
            .is_some_and(|menu| menu.profile_id == id)
        {
            self.close_profile_menu(cx);
            return;
        }
        self.set_profile_menu(
            Some(ProfileMenu {
                profile_id: id.to_string(),
                origin,
            }),
            cx,
        );
    }

    pub fn close_profile_menu(&mut self, cx: &mut Context<Self>) {
        if self.profile_menu.is_some() {
            self.set_profile_menu(None, cx);
        }
    }

    fn set_profile_menu(&mut self, menu: Option<ProfileMenu>, cx: &mut Context<Self>) {
        let now = Instant::now();
        if menu.is_some() != self.profile_menu.is_some() {
            self.profile_menu_transition = Some((now, self.profile_menu_progress(now)));
        }
        match menu {
            Some(menu) => {
                self.profile_menu = Some(menu);
                self.profile_menu_closing = None;
            }
            None => {
                if let Some(menu) = self.profile_menu.take() {
                    self.profile_menu_closing = Some(menu);
                    self.schedule_profile_menu_cleanup(cx);
                }
            }
        }
        cx.notify();
    }

    fn schedule_profile_menu_cleanup(&mut self, cx: &mut Context<Self>) {
        self.profile_menu_close_token = self.profile_menu_close_token.wrapping_add(1);
        let token = self.profile_menu_close_token;
        let timer = cx
            .background_executor()
            .timer(Duration::from_millis(SUBMENU_EXIT_MS));
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |app, cx| {
                if app.profile_menu_close_token == token && app.profile_menu.is_none() {
                    app.profile_menu_closing = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn visible_profile_menu(&self) -> Option<&ProfileMenu> {
        self.profile_menu
            .as_ref()
            .or(self.profile_menu_closing.as_ref())
    }

    pub fn profile_menu_progress(&self, now: Instant) -> f32 {
        let open = self.profile_menu.is_some();
        let Some((started, from)) = self.profile_menu_transition else {
            return if open { 1. } else { 0. };
        };
        let duration = if open { 0.24 } else { SUBMENU_EXIT_SECS };
        let elapsed = now.saturating_duration_since(started).as_secs_f32() / duration;
        if open {
            (from + elapsed).min(1.)
        } else {
            (from - elapsed).max(0.)
        }
    }

    pub fn profile_link(&self, id: &str) -> Option<String> {
        self.find_profile(id)
            .and_then(crate::share::profile_share_link)
    }

    pub fn copy_profile_link(&mut self, id: &str, cx: &mut Context<Self>) {
        self.close_profile_menu(cx);
        let Some(link) = self.profile_link(id) else {
            let message = self.strings().home.operation_failed.to_string();
            self.show_toast(ToastKind::Error, message, cx);
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(link));
        let message = self.strings().home.link_copied.to_string();
        self.show_toast(ToastKind::Success, message, cx);
    }

    pub fn open_profile_qr(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_profile_menu(cx);
        let Some(link) = self.profile_link(id) else {
            let message = self.strings().home.operation_failed.to_string();
            self.show_toast(ToastKind::Error, message, cx);
            return;
        };
        let Some(image) = crate::share::qr_image(&link) else {
            let message = self.strings().home.operation_failed.to_string();
            self.show_toast(ToastKind::Error, message, cx);
            return;
        };
        self.qr_images.insert(id.to_string(), image);
        self.open_home_dialog(HomeDialog::QrCode(id.to_string()), window, cx);
    }

    pub fn qr_image(&self, id: &str) -> Option<Arc<Image>> {
        self.qr_images.get(id).cloned()
    }

    pub fn toggle_subscription(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self
            .input("profile_search")
            .read(cx)
            .value()
            .trim()
            .is_empty()
        {
            if !self.search_collapsed.remove(id) {
                self.search_collapsed.insert(id.to_owned());
            }
            cx.notify();
            return;
        }
        if !self.expanded_subscriptions.remove(id) {
            self.expanded_subscriptions.insert(id.to_string());
        }
        self.bump_expand(id);
        self.hovered_profile = None;
        cx.notify();
    }

    pub fn profile_page(&self, subscription_id: &str) -> usize {
        self.profile_pages
            .get(subscription_id)
            .copied()
            .unwrap_or(PROFILE_PAGE)
    }

    pub fn show_more_profiles(&mut self, subscription_id: &str, cx: &mut Context<Self>) {
        let page = self.profile_page(subscription_id) + PROFILE_PAGE;
        self.profile_pages.insert(subscription_id.to_owned(), page);
        cx.notify();
    }

    pub fn select_profile(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.selected_profile.as_deref() == Some(id) {
            return;
        }

        let reloading = self.status == VpnStatus::Disconnecting && self.tunnel.is_none();
        let running = matches!(self.status, VpnStatus::Connecting | VpnStatus::Connected);
        if !running && !reloading {
            self.set_status(VpnStatus::Disconnected, cx);
        }
        if let Some(index) = self.chain_position(id) {
            self.settings.chain_profile_ids.remove(index);
        }
        self.previous_selection = self
            .selected_profile
            .replace(id.to_owned())
            .map(|id| (id, Instant::now()));
        self.settings.selected_profile_id = Some(id.to_owned());
        settings::save(&self.settings);
        if running {
            self.reload_gen = self.reload_gen.wrapping_add(1);
            let token = self.reload_gen;
            self.hot_reload(cx, token);
        } else if !reloading {
            cx.notify();
        }
    }

    pub fn chain_position(&self, id: &str) -> Option<usize> {
        self.settings
            .chain_profile_ids
            .iter()
            .position(|hop| hop == id)
    }

    pub fn toggle_chain_profile(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.status != VpnStatus::Disconnected || self.selected_profile.as_deref() == Some(id) {
            return;
        }
        if let Some(index) = self.chain_position(id) {
            self.settings.chain_profile_ids.remove(index);
        } else {
            self.settings.chain_profile_ids.push(id.to_owned());
        }
        settings::save(&self.settings);
        cx.notify();
    }

    pub fn find_profile(&self, id: &str) -> Option<&Profile> {
        find_subscription_profile(&self.subscriptions, id)
    }

    pub fn ping_profile(&mut self, id: &str, cx: &mut Context<Self>) {
        self.ping_profiles(vec![id.to_string()], cx);
    }

    pub fn import_from_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.importing {
            return;
        }

        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            let message = self.strings().import_failed.to_string();
            self.show_toast(ToastKind::Error, message, cx);
            return;
        };

        self.import_source(text.trim().to_owned(), cx);
    }

    fn import_source(&mut self, text: String, cx: &mut Context<Self>) -> bool {
        if self.importing {
            return false;
        }
        if text.is_empty() {
            self.show_toast(ToastKind::Error, self.strings().import_failed, cx);
            return false;
        }
        if !model::is_http_url(&text) {
            return self.finish_import(model::parse_text(&text), None, cx);
        }

        self.importing = true;
        cx.notify();
        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        let settings = self.settings.clone();

        cx.spawn(async move |this, cx| {
            let result = model::fetch_subscription(client, executor, &text, &settings).await;
            let _ = this.update(cx, |app, cx| app.finish_import(result, Some(text), cx));
        })
        .detach();
        true
    }

    fn finish_import(
        &mut self,
        result: Result<ParsedSubscription, String>,
        source: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.importing = false;
        let parsed = match result {
            Ok(parsed) => parsed,
            Err(error) => {
                let message = format!("{}: {error}", self.strings().import_failed);
                self.show_toast(ToastKind::Error, message, cx);
                return false;
            }
        };
        let is_url = source.is_some();

        let profiles = parsed.profiles;
        let first_profile = profiles.first().map(|profile| profile.id.clone());
        let mut added_name = self.strings().server_list.to_owned();
        let expanded_id = if let Some(sub) = self
            .subscriptions
            .iter_mut()
            .find(|sub| !is_url && sub.is_virtual())
        {
            sub.profiles.extend(profiles);
            sub.id.clone()
        } else {
            if is_url {
                added_name = if parsed.name.trim().is_empty() {
                    "Subscription".into()
                } else {
                    parsed.name
                };
            }
            let id = model::new_id();
            self.subscriptions.push(Subscription {
                id: id.clone(),
                name: added_name.clone(),
                custom_name: false,
                url_or_base64: source.unwrap_or_else(|| VIRTUAL_SOURCE.to_owned()),
                profiles,
                upload: parsed.upload,
                download: parsed.download,
                total: parsed.total,
                expire: parsed.expire,
                update_interval: parsed.update_interval,
                description: parsed.description,
                support_url: parsed.support_url,
                web_page_url: parsed.web_page_url,
            });
            id
        };
        self.expanded_subscriptions.insert(expanded_id);
        if let Some(id) = first_profile.filter(|_| !is_url || self.selected_profile.is_none()) {
            self.select_profile(&id, cx);
        }

        self.subscription_store.save(&self.subscriptions);

        let message = format!("{}: {}", self.strings().added, added_name);
        self.show_toast(ToastKind::Success, message, cx);
        true
    }

    pub fn refresh_subscription(&mut self, id: String, cx: &mut Context<Self>) {
        if self.refreshing.contains(&id) {
            return;
        }

        let Some(subscription) = self
            .subscriptions
            .iter()
            .find(|subscription| subscription.id == id)
        else {
            return;
        };

        if !subscription.is_http() {
            let message = self.strings().update_failed.to_string();
            self.show_toast(ToastKind::Error, message, cx);
            return;
        }

        let url = subscription.url_or_base64.clone();
        let name = subscription.name.clone();

        self.refreshing.insert(id.clone());
        cx.notify();

        let client = cx.http_client();
        let executor = cx.background_executor().clone();
        let settings = self.settings.clone();

        cx.spawn(async move |this, cx| {
            let result = model::fetch_subscription(client, executor, &url, &settings).await;
            let _ = this.update(cx, |app, cx| {
                app.finish_refresh(id, name, result, true, cx);
            });
        })
        .detach();
    }

    /// Downloaded subscription application. `announce` shows the success/failure
    /// toast (manual refreshes announce, auto-updates only count). Returns
    /// whether the refresh succeeded.
    fn finish_refresh(
        &mut self,
        id: String,
        name: String,
        result: Result<ParsedSubscription, String>,
        announce: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.refreshing.remove(&id);

        match result {
            Ok(parsed) => {
                if let Some(subscription) = self
                    .subscriptions
                    .iter_mut()
                    .find(|subscription| subscription.id == id)
                {
                    subscription.profiles =
                        model::merge_profiles(&subscription.profiles, parsed.profiles);

                    subscription.upload = parsed.upload;
                    subscription.download = parsed.download;
                    subscription.total = parsed.total;
                    subscription.expire = parsed.expire;
                    subscription.update_interval = parsed.update_interval;
                    subscription.description = parsed.description;
                    subscription.support_url = parsed.support_url;
                    subscription.web_page_url = parsed.web_page_url;

                    if !subscription.custom_name
                        && !parsed.name.trim().is_empty()
                        && parsed.name != "Imported Profiles"
                        && parsed.name != "URI Profile"
                    {
                        subscription.name = parsed.name;
                    }
                }

                let valid_profiles: HashSet<_> = self
                    .subscriptions
                    .iter()
                    .flat_map(|sub| sub.profiles.iter().map(|profile| profile.id.as_str()))
                    .collect();
                self.ping_results
                    .retain(|id, _| valid_profiles.contains(id.as_str()));
                self.ping_settled
                    .retain(|id, _| valid_profiles.contains(id.as_str()));
                self.reconcile_selection(cx);
                self.subscription_store.save(&self.subscriptions);

                if announce {
                    let message = format!("{}: {}", self.strings().subscription_updated, name);
                    self.show_toast(ToastKind::Success, message, cx);
                }
                true
            }
            Err(error) => {
                if announce {
                    let message = format!("{}: {} ({})", self.strings().update_failed, name, error);
                    self.show_toast(ToastKind::Error, message, cx);
                }
                false
            }
        }
    }

    pub fn delete_subscription(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(index) = self
            .subscriptions
            .iter()
            .position(|subscription| subscription.id == id)
        else {
            return;
        };

        let name = self.subscriptions[index].name.clone();
        let profile_ids: HashSet<String> = self.subscriptions[index]
            .profiles
            .iter()
            .map(|profile| profile.id.clone())
            .collect();

        self.subscriptions.remove(index);
        self.expanded_subscriptions.remove(&id);
        self.expand_gens.remove(&id);
        self.expand_started.remove(&id);
        if self
            .hovered_profile
            .as_deref()
            .is_some_and(|hovered| profile_ids.contains(hovered))
        {
            self.hovered_profile = None;
        }
        self.ping_results
            .retain(|profile_id, _| !profile_ids.contains(profile_id));
        self.ping_settled
            .retain(|profile_id, _| !profile_ids.contains(profile_id));
        self.reconcile_selection(cx);
        self.subscription_store.save(&self.subscriptions);

        let message = format!("{}: {}", self.strings().subscription_deleted, name);
        self.show_toast(ToastKind::Success, message, cx);
    }

    pub fn delete_profile(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some((sub_index, profile_index)) =
            self.subscriptions
                .iter()
                .enumerate()
                .find_map(|(sub_index, subscription)| {
                    subscription
                        .profiles
                        .iter()
                        .position(|profile| profile.id == id)
                        .map(|profile_index| (sub_index, profile_index))
                })
        else {
            return;
        };

        let name = self.subscriptions[sub_index]
            .profiles
            .remove(profile_index)
            .name;
        if self.hovered_profile.as_deref() == Some(id) {
            self.hovered_profile = None;
        }
        self.ping_results.remove(id);
        self.ping_settled.remove(id);
        self.qr_images.remove(id);
        self.reconcile_selection(cx);
        self.subscription_store.save(&self.subscriptions);

        let message = format!("{}: {}", self.strings().profile_deleted, name);
        self.show_toast(ToastKind::Success, message, cx);
    }

    fn reconcile_selection(&mut self, cx: &mut Context<Self>) {
        let valid_chain: Vec<_> = self
            .settings
            .chain_profile_ids
            .iter()
            .filter(|id| self.find_profile(id).is_some())
            .cloned()
            .collect();
        let chain_changed = self.settings.chain_profile_ids != valid_chain;
        if chain_changed {
            self.settings.chain_profile_ids = valid_chain;
        }
        if self
            .selected_profile
            .as_deref()
            .is_some_and(|id| self.find_profile(id).is_none())
        {
            self.selected_profile = None;
            self.reconnect_gen = self.reconnect_gen.wrapping_add(1);
            self.reconnect_attempt = 0;
            self.set_status(VpnStatus::Disconnected, cx);
        }
        let selection_changed = self.settings.selected_profile_id != self.selected_profile;
        if chain_changed || selection_changed {
            self.settings.selected_profile_id = self.selected_profile.clone();
            settings::save(&self.settings);
        }
    }

    pub fn ping_subscription(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(subscription) = self
            .subscriptions
            .iter()
            .find(|subscription| subscription.id == id)
        else {
            return;
        };

        let ids: Vec<String> = subscription
            .profiles
            .iter()
            .map(|profile| profile.id.clone())
            .collect();

        // Auto-expanding for the speed test animates like a manual toggle.
        self.search_collapsed.remove(id);
        if self.expanded_subscriptions.insert(id.to_string()) {
            self.bump_expand(id);
        }
        self.ping_profiles(ids, cx);
    }

    fn ping_profiles(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }

        let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let ping_type = self.settings.ping_type;
        let timeout = Duration::from_secs(self.settings.ping_timeout.max(1) as u64);

        if ping_type == PingType::Proxy {
            let profiles: Vec<Profile> = self
                .subscriptions
                .iter()
                .flat_map(|subscription| subscription.profiles.iter())
                .filter(|profile| {
                    wanted.contains(profile.id.as_str())
                        && !matches!(self.ping_results.get(&profile.id), Some(PingState::Loading))
                })
                .cloned()
                .collect();

            if profiles.is_empty() {
                return;
            }

            for profile in &profiles {
                self.ping_settled.remove(&profile.id);
                self.ping_results
                    .insert(profile.id.clone(), PingState::Loading);
            }
            cx.notify();

            let test_url = self.settings.ping_test_url.clone();
            let settings = self.settings.clone();
            let executor = cx.background_executor().clone();

            cx.spawn(async move |this, cx| {
                let mut results = futures::stream::iter(profiles)
                    .map(|profile| {
                        let settings = settings.clone();
                        let executor = executor.clone();
                        let test_url = test_url.clone();
                        async move {
                            let outcome =
                                ping::proxy_ping(&profile, &settings, &test_url, timeout, executor)
                                    .await;
                            (profile.id, outcome)
                        }
                    })
                    .buffer_unordered(4);

                while let Some((id, outcome)) = results.next().await {
                    if this
                        .update(cx, |app, cx| app.finish_ping(id, outcome, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            return;
        }

        let targets: Vec<(String, String, u16)> = self
            .subscriptions
            .iter()
            .flat_map(|subscription| subscription.profiles.iter())
            .filter(|profile| {
                wanted.contains(profile.id.as_str())
                    && !matches!(self.ping_results.get(&profile.id), Some(PingState::Loading))
            })
            .map(|profile| (profile.id.clone(), profile.server.clone(), profile.port))
            .collect();

        if targets.is_empty() {
            return;
        }

        for (id, _, _) in &targets {
            self.ping_settled.remove(id);
            self.ping_results.insert(id.clone(), PingState::Loading);
        }
        cx.notify();

        let workers = targets.len().min(PING_WORKERS);
        let queue = Arc::new(Mutex::new(VecDeque::from(targets)));
        let (sender, mut receiver) = futures::channel::mpsc::unbounded();

        for _ in 0..workers {
            let queue = queue.clone();
            let sender = sender.clone();
            std::thread::spawn(move || loop {
                let next = queue
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .pop_front();
                let Some((id, host, port)) = next else {
                    break;
                };
                let outcome = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if ping_type == PingType::Icmp {
                        ping::icmp_ping(&host, timeout)
                    } else {
                        ping::tcp_ping(&host, port, timeout)
                    }
                })) {
                    Ok(outcome) => outcome,
                    Err(payload) => {
                        crate::diagnostics::log_error(
                            "ping",
                            &format!(
                                "worker panicked for '{host}:{port}': {}",
                                crate::diagnostics::format_panic_payload(&*payload)
                            ),
                        );
                        PingOutcome::Failed
                    }
                };
                if sender.unbounded_send((id, outcome)).is_err() {
                    break;
                }
            });
        }
        drop(sender);

        cx.spawn(async move |this, cx| {
            while let Some((id, outcome)) = receiver.next().await {
                if this
                    .update(cx, |app, cx| app.finish_ping(id, outcome, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn finish_ping(&mut self, id: String, outcome: PingOutcome, cx: &mut Context<Self>) {
        if self.find_profile(&id).is_some() {
            self.ping_settled.insert(id.clone(), Instant::now());
            self.ping_results.insert(id, PingState::Done(outcome));
            self.schedule_ping_flush(cx);
        }
    }

    /// Ping results settle in bursts; repainting once per result re-lays out
    /// every visible profile row hundreds of times, so they are coalesced into
    /// a fixed low-rate flush.
    fn schedule_ping_flush(&mut self, cx: &mut Context<Self>) {
        if self.ping_flush_pending {
            return;
        }
        self.ping_flush_pending = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PING_FLUSH_INTERVAL).await;
            let _ = this.update(cx, |app, cx| {
                app.ping_flush_pending = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn show_toast(
        &mut self,
        kind: ToastKind,
        message: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        self.show_toast_for(kind, message, TOAST_DEFAULT_SECONDS, cx);
    }

    pub fn show_toast_for(
        &mut self,
        kind: ToastKind,
        message: impl Into<String>,
        seconds: f32,
        cx: &mut Context<Self>,
    ) {
        self.toast_id = self.toast_id.wrapping_add(1);
        let id = self.toast_id;
        let message = message.into();
        match kind {
            ToastKind::Success => self.record_event(message.clone()),
            ToastKind::Warning => self.record_event(format!("WARN: {message}")),
            ToastKind::Error => {
                if message.trim().is_empty() {
                    self.record_event(format!("ERROR: {}", self.strings().home.operation_failed));
                } else {
                    self.record_event(format!("ERROR: {message}"));
                }
            }
        }
        let duration = Duration::from_secs_f32(seconds.max(0.));
        if self.toasts.len() >= TOAST_LIMIT {
            self.toasts.remove(0);
        }
        self.toasts.push(Toast {
            kind,
            message,
            id,
            duration,
            remaining: duration,
            last_tick: Instant::now(),
            paused: false,
            closing_at: None,
        });
        cx.notify();

        if duration.is_zero() {
            return;
        }
        cx.spawn(async move |this, cx| loop {
            let now = Instant::now();
            let alive = this
                .update(cx, |app, cx| {
                    let Some(toast) = app.toasts.iter_mut().find(|toast| toast.id == id) else {
                        return false;
                    };
                    if let Some(closing_at) = toast.closing_at {
                        if now.saturating_duration_since(closing_at).as_secs_f32()
                            >= TOAST_EXIT_SECS
                        {
                            app.toasts.retain(|toast| toast.id != id);
                            cx.notify();
                            return false;
                        }
                        cx.notify();
                        return true;
                    }
                    if !toast.paused {
                        let elapsed = now.saturating_duration_since(toast.last_tick);
                        toast.remaining = toast.remaining.saturating_sub(elapsed);
                        if toast.remaining.is_zero() {
                            toast.closing_at = Some(now);
                        }
                        cx.notify();
                    }
                    toast.last_tick = now;
                    true
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
        })
        .detach();
    }

    /// Boolean settings field lookup by key name. Unknown keys read as
    /// `false`; the callers only pass the keys listed below.
    pub fn setting_flag(&self, key: &str) -> bool {
        match key {
            "fragmentation_enabled" => self.settings.fragmentation_enabled,
            "mux_enabled" => self.settings.mux_enabled,
            "tls_spoof_enabled" => self.settings.tls_spoof_enabled,
            "remote_dns_strictly_tun" => self.settings.remote_dns_strictly_tun,
            "dns_optimistic" => self.settings.dns_optimistic,
            "parallel_dns_enabled" => self.settings.parallel_dns_enabled,
            "fake_ip_enabled" => self.settings.fake_ip_enabled,
            "split_tunneling_enabled" => self.settings.split_tunneling_enabled,
            "reset_chain_on_disconnect" => self.settings.reset_chain_on_disconnect,
            "mtu_auto" => self.settings.mtu_auto,
            "update_interval" => self.settings.update_interval,
            "auto_update" => self.settings.auto_update,
            "send_hwid" => self.settings.send_hwid,
            "send_os" => self.settings.send_os,
            "send_model" => self.settings.send_model,
            "close_to_tray" => self.settings.close_to_tray,
            "autostart" => self.settings.autostart,
            "auto_connect" => self.settings.auto_connect,
            "auto_reconnect" => self.settings.auto_reconnect,
            "kill_switch" => self.settings.kill_switch,
            "expand_subscriptions_on_start" => self.settings.expand_subscriptions_on_start,
            "core_log_enabled" => self.settings.core_log_enabled,
            "auto_check_updates" => self.settings.auto_check_updates,
            "auto_download_updates" => self.settings.auto_download_updates,
            "auto_install_updates" => self.settings.auto_install_updates,
            "ping_sort_reachable" => self.settings.ping_sort_reachable,
            _ => false,
        }
    }

    /// Boolean settings field write with persistence. The two
    /// auto-update modes stay mutually exclusive, like in the Tauri client.
    pub fn update_setting_flag(&mut self, key: &str, value: bool, cx: &mut Context<Self>) {
        let changed = match key {
            "fragmentation_enabled" => {
                self.settings.fragmentation_enabled = value;
                true
            }
            "mux_enabled" => {
                self.settings.mux_enabled = value;
                true
            }
            "tls_spoof_enabled" => {
                self.settings.tls_spoof_enabled = value;
                true
            }
            "remote_dns_strictly_tun" => {
                self.settings.remote_dns_strictly_tun = value;
                true
            }
            "dns_optimistic" => {
                self.settings.dns_optimistic = value;
                true
            }
            "parallel_dns_enabled" => {
                self.settings.parallel_dns_enabled = value;
                true
            }
            "fake_ip_enabled" => {
                self.settings.fake_ip_enabled = value;
                true
            }
            "split_tunneling_enabled" => {
                self.settings.split_tunneling_enabled = value;
                true
            }
            "reset_chain_on_disconnect" => {
                self.settings.reset_chain_on_disconnect = value;
                true
            }
            "mtu_auto" => {
                self.settings.mtu_auto = value;
                true
            }
            "update_interval" => {
                self.settings.update_interval = value;
                if value && self.settings.auto_update {
                    self.settings.auto_update = false;
                }
                true
            }
            "auto_update" => {
                self.settings.auto_update = value;
                if value && self.settings.update_interval {
                    self.settings.update_interval = false;
                }
                true
            }
            "send_hwid" => {
                self.settings.send_hwid = value;
                if value {
                    self.settings.ensure_subscription_device_id();
                }
                true
            }
            "send_os" => {
                self.settings.send_os = value;
                true
            }
            "send_model" => {
                self.settings.send_model = value;
                true
            }
            "close_to_tray" => {
                self.settings.close_to_tray = value;
                true
            }
            "autostart" => {
                if let Err(error) = crate::autostart::apply(value) {
                    self.show_toast(ToastKind::Error, error.to_string(), cx);
                    false
                } else {
                    self.settings.autostart = value;
                    true
                }
            }
            "auto_connect" => {
                self.settings.auto_connect = value;
                true
            }
            "auto_reconnect" => {
                self.settings.auto_reconnect = value;
                if !value {
                    self.reconnect_gen = self.reconnect_gen.wrapping_add(1);
                    self.reconnect_attempt = 0;
                    if self.blocker.is_some() && !self.settings.kill_switch {
                        self.release_network_state();
                    }
                }
                true
            }
            "kill_switch" => {
                self.settings.kill_switch = value;
                if !value && self.blocker.is_some() {
                    self.release_network_state();
                }
                true
            }
            "expand_subscriptions_on_start" => {
                self.settings.expand_subscriptions_on_start = value;
                true
            }
            "core_log_enabled" => {
                self.settings.core_log_enabled = value;
                if !value {
                    self.core_log.clear();
                }
                true
            }
            "auto_check_updates" => {
                self.settings.auto_check_updates = value;
                true
            }
            "auto_download_updates" => {
                self.settings.auto_download_updates = value;
                true
            }
            "auto_install_updates" => {
                self.settings.auto_install_updates = value;
                true
            }
            "ping_sort_reachable" => {
                self.settings.ping_sort_reachable = value;
                true
            }
            _ => false,
        };

        if changed {
            match key {
                "fragmentation_enabled" => self.bump_expand("adv-fragmentation"),
                "mux_enabled" => self.bump_expand("adv-mux"),
                "tls_spoof_enabled" => self.bump_expand("adv-tls-spoof"),
                "split_tunneling_enabled" => self.bump_expand("basic-split"),
                "core_log_enabled" => self.bump_expand("basic-logging"),
                "auto_check_updates" => self.bump_expand("basic-updates"),
                "update_interval" | "auto_update" => {
                    self.bump_expand("subs-autoupdate");
                    self.next_auto_updates.clear();
                }
                _ => {}
            }
            settings::save(&self.settings);
            cx.notify();
        }
    }

    pub fn setting_number(&self, key: &str) -> i64 {
        match key {
            "fragmentation_timeout" => self.settings.fragmentation_timeout,
            "mux_concurrency" => self.settings.mux_concurrency,
            "mtu_value" => self.settings.mtu_value,
            "auto_update_interval" => self.settings.auto_update_interval,
            "update_timeout" => self.settings.update_timeout,
            "ping_timeout" => self.settings.ping_timeout,
            "accent_hue" => colors::rgb_to_hsl(self.settings.accent_color).0.round() as i64,
            "accent_saturation" => {
                (colors::rgb_to_hsl(self.settings.accent_color).1 * 100.).round() as i64
            }
            "accent_lightness" => {
                (colors::rgb_to_hsl(self.settings.accent_color).2 * 100.).round() as i64
            }
            _ => 0,
        }
    }

    pub fn update_setting_number(&mut self, key: &str, value: i64, cx: &mut Context<Self>) {
        let changed = match key {
            "fragmentation_timeout" => {
                self.settings.fragmentation_timeout = value;
                true
            }
            "mux_concurrency" => {
                self.settings.mux_concurrency = value;
                true
            }
            "mtu_value" => {
                self.settings.mtu_value = value;
                true
            }
            "auto_update_interval" => {
                self.settings.auto_update_interval = value;
                self.next_auto_updates.remove("__global");
                true
            }
            "update_timeout" => {
                self.settings.update_timeout = value;
                true
            }
            "ping_timeout" => {
                self.settings.ping_timeout = value;
                true
            }
            "accent_hue" | "accent_saturation" | "accent_lightness" => {
                let (hue, saturation, lightness) = colors::rgb_to_hsl(self.settings.accent_color);
                let (hue, saturation, lightness) = match key {
                    "accent_hue" => (value as f32, saturation, lightness),
                    "accent_saturation" => (hue, value as f32 / 100., lightness),
                    _ => (hue, saturation, value as f32 / 100.),
                };
                self.settings.accent_color = colors::hsl_to_rgb(hue, saturation, lightness);
                self.settings.accent_custom = true;
                colors::set_accent(self.settings.accent_color);
                Self::refresh_theme_assets(cx);
                true
            }
            _ => false,
        };

        if changed {
            settings::save(&self.settings);
            cx.notify();
        }
    }

    const THEMED_ARTWORK: [&'static str; 8] = [
        "obsidian/capsule-compact.svg",
        "obsidian/capsule-lit-compact.svg",
        "obsidian/capsule-lit.svg",
        "obsidian/capsule.svg",
        "obsidian/disc-idle.svg",
        "obsidian/disc-lit.svg",
        "obsidian/disc-pending.svg",
        "obsidian/reflection.svg",
    ];

    fn refresh_theme_assets(cx: &mut Context<Self>) {
        for path in Self::THEMED_ARTWORK {
            ImageSource::from(path).remove_asset(cx);
        }
    }

    pub fn select_accent_preset(&mut self, color: u32, cx: &mut Context<Self>) {
        if self.settings.accent_color == color && !self.settings.accent_custom {
            return;
        }
        self.settings.accent_color = color;
        self.settings.accent_custom = false;
        colors::set_accent(color);
        Self::refresh_theme_assets(cx);
        settings::save(&self.settings);
        cx.notify();
    }

    pub fn select_custom_accent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.accent_custom {
            return;
        }
        self.settings.accent_custom = true;
        let state = self.input("accent_hex").clone();
        let value = format!("#{:06X}", self.settings.accent_color);
        state.update(cx, |state, cx| state.set_value(value, window, cx));
        settings::save(&self.settings);
        cx.notify();
    }

    pub fn pick_background_image(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let Some(path) = path.to_str().map(str::to_string) else {
                return;
            };
            let _ = this.update(cx, |app, cx| {
                app.settings.background_image = Some(path);
                settings::save(&app.settings);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear_background_image(&mut self, cx: &mut Context<Self>) {
        if self.settings.background_image.take().is_some() {
            settings::save(&self.settings);
            cx.notify();
        }
    }

    pub fn update_ping_type(&mut self, value: PingType, cx: &mut Context<Self>) {
        if self.settings.ping_type != value {
            self.settings.ping_type = value;
            settings::save(&self.settings);
            cx.notify();
        }
    }

    fn update_ping_display_style(&mut self, value: PingDisplayStyle, cx: &mut Context<Self>) {
        if self.settings.ping_display_style != value {
            self.settings.ping_display_style = value;
            settings::save(&self.settings);
            cx.notify();
        }
    }

    fn update_ping_modifier(&mut self, value: ModifierKey, cx: &mut Context<Self>) {
        if self.settings.ping_modifier != value {
            self.settings.ping_modifier = value;
            settings::save(&self.settings);
            cx.notify();
        }
    }

    fn update_chain_modifier(&mut self, value: ModifierKey, cx: &mut Context<Self>) {
        if self.settings.chain_modifier != value {
            self.settings.chain_modifier = value;
            settings::save(&self.settings);
            cx.notify();
        }
    }

    fn update_language(&mut self, value: &'static str, cx: &mut Context<Self>) {
        if self.settings.language == value {
            return;
        }
        self.settings.language = value.to_string();
        settings::save(&self.settings);
        self.language = Language::resolve(&self.settings.language);
        if self.tray.is_some() {
            self.tray = None;
            self.start_tray(cx);
        }
        cx.notify();
    }

    /// Expansion generation of a named collapsible group (also reused as the
    /// toggle animation counter).
    pub fn expand_gen(&self, key: &str) -> u64 {
        self.expand_gens.get(key).copied().unwrap_or(0)
    }

    pub fn expand_animating(&self, key: &str) -> bool {
        self.expand_started
            .get(key)
            .is_some_and(|started| started.elapsed() < std::time::Duration::from_millis(300))
    }

    pub fn ping_animating(&self, id: &str) -> bool {
        self.ping_settled
            .get(id)
            .is_some_and(|settled| settled.elapsed() < std::time::Duration::from_millis(300))
    }

    pub fn open_settings_menu(
        &mut self,
        id: SettingsMenuId,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();

        let viewport = window.viewport_size();
        let width = px(id.width());
        let height = px(id.height());
        let margin = px(8.);
        let gap = px(6.);

        // The trigger bounds are measured in window coordinates, matching the
        // root-rendered menu overlay. The click position is only a fallback
        // for the first frame before the wrapper has reported its bounds.
        let anchor = self
            .dropdown_triggers
            .get(id.trigger_key())
            .map(|cell| cell.get())
            .filter(|bounds| bounds.size.width > px(0.))
            .unwrap_or_else(|| Bounds {
                origin: event.position(),
                size: size(px(0.), px(0.)),
            });

        let x = (anchor.right() - width)
            .min(viewport.width - width - margin)
            .max(margin);
        let below = anchor.bottom() + gap;
        let y = if below + height <= viewport.height - margin {
            below
        } else {
            (anchor.top() - height - gap).max(margin)
        };

        let now = Instant::now();
        self.settings_menu_transition = Some((now, self.settings_menu_progress(now)));
        self.settings_menu_closing = None;
        self.settings_menu = Some(SettingsMenu {
            id,
            origin: gpui::point(x, y),
        });
        cx.notify();
    }

    pub fn close_settings_menu(&mut self, cx: &mut Context<Self>) {
        if self.settings_menu.is_some() {
            let now = Instant::now();
            let from = self.settings_menu_progress(now);
            self.settings_menu_closing = self.settings_menu.take();
            self.settings_menu_transition = Some((now, from));
            cx.notify();
        }
    }

    fn settings_menu_progress(&self, now: Instant) -> f32 {
        let open = self.settings_menu.is_some();
        let Some((started, from)) = self.settings_menu_transition else {
            return if open { 1. } else { 0. };
        };
        let duration = if open { 0.2 } else { 0.16 };
        let elapsed = now.saturating_duration_since(started).as_secs_f32() / duration;
        if open {
            (from + elapsed).min(1.)
        } else {
            (from - elapsed).max(0.)
        }
    }

    pub fn settings_menu_value(&self, id: SettingsMenuId) -> String {
        let t = self.strings();

        match id {
            SettingsMenuId::FragmentationFallback => {
                if self.settings.fragmentation_fallback == "enabled" {
                    t.adv_tab.fallback_enable.to_string()
                } else {
                    t.adv_tab.fallback_disable.to_string()
                }
            }
            SettingsMenuId::MuxProtocol => self.settings.mux_protocol.clone(),
            SettingsMenuId::MuxPadding => {
                if self.settings.mux_padding {
                    t.common.yes.to_string()
                } else {
                    t.common.no.to_string()
                }
            }
            SettingsMenuId::TlsFingerprint => match self.settings.tls_fingerprint.as_str() {
                "qq" => "QQ".to_string(),
                other => {
                    let mut label = other.to_string();
                    if let Some(first) = label.get_mut(0..1) {
                        first.make_ascii_uppercase();
                    }
                    label
                }
            },
            SettingsMenuId::TlsSpoofMethod => self.settings.tls_spoof_method.clone(),
            SettingsMenuId::RemoteDns => self.dns_provider_label(&self.settings.remote_dns),
            SettingsMenuId::RemoteDnsType => {
                let encryption = dns::normalize_encryption(
                    &self.settings.remote_dns,
                    &self.settings.remote_dns_type,
                );
                dns::encryption_label(encryption).to_string()
            }
            SettingsMenuId::SecondaryRemoteDns => {
                self.dns_provider_label(&self.settings.secondary_remote_dns)
            }
            SettingsMenuId::SecondaryRemoteDnsType => {
                let encryption = dns::normalize_encryption(
                    &self.settings.secondary_remote_dns,
                    &self.settings.secondary_remote_dns_type,
                );
                dns::encryption_label(encryption).to_string()
            }
            SettingsMenuId::NetworkStack => self.settings.network_stack.clone(),
            SettingsMenuId::PingStyle => match self.settings.ping_display_style {
                PingDisplayStyle::Time => t.ping_tab.style_time.to_string(),
                PingDisplayStyle::Icon => t.ping_tab.style_icon.to_string(),
                PingDisplayStyle::Both => t.ping_tab.style_both.to_string(),
            },
            SettingsMenuId::Language => match self.settings.language.as_str() {
                "en" => t.language_tab.english.to_string(),
                "ru" => t.language_tab.russian.to_string(),
                _ => t.language_tab.auto.to_string(),
            },
            SettingsMenuId::PingModifier => self.modifier_label(self.settings.ping_modifier),
            SettingsMenuId::ChainModifier => self.modifier_label(self.settings.chain_modifier),
            SettingsMenuId::CoreLogLevel => log_level_label(&self.settings.core_log_level),
            SettingsMenuId::UpdateCheckFrequency => {
                self.update_frequency_label(self.settings.update_check_frequency).to_string()
            }
        }
    }

    pub fn update_frequency_label(&self, freq: UpdateCheckFrequency) -> &'static str {
        let u = self.strings().updates;
        match freq {
            UpdateCheckFrequency::Daily => u.freq_daily,
            UpdateCheckFrequency::Weekly => u.freq_weekly,
            UpdateCheckFrequency::Monthly => u.freq_monthly,
        }
    }

    fn dns_provider_label(&self, provider: &str) -> String {
        let t = self.strings();
        match provider {
            "auto" => t.common.auto.to_string(),
            "cloudflare" => "Cloudflare".to_string(),
            "google" => "Google".to_string(),
            "adguard" => "AdGuard".to_string(),
            "quad9" => "Quad9".to_string(),
            "custom" => t.adv_tab.custom_dns.to_string(),
            other => other.to_string(),
        }
    }

    fn modifier_label(&self, modifier: ModifierKey) -> String {
        match modifier {
            ModifierKey::Control => "Ctrl".to_string(),
            ModifierKey::Alt => "Alt".to_string(),
            ModifierKey::Shift => "Shift".to_string(),
            ModifierKey::Super => "Super".to_string(),
            ModifierKey::None => self.strings().basic_tab.binding_none.to_string(),
        }
    }

    /// The root-rendered dropdown popup. Items are built per menu id against
    /// the current settings; selecting one writes through and closes.
    pub fn settings_menu_view(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.settings_menu.is_some();
        let menu = self
            .settings_menu
            .clone()
            .or_else(|| self.settings_menu_closing.clone())?;
        let t = self.strings();

        use crate::components::ui;

        let mut items: Vec<AnyElement> = Vec::new();

        match menu.id {
            SettingsMenuId::FragmentationFallback => {
                for (key, value, label) in [
                    ("fallback-enabled", "enabled", t.adv_tab.fallback_enable),
                    ("fallback-disabled", "disabled", t.adv_tab.fallback_disable),
                ] {
                    let selected = self.settings.fragmentation_fallback == value;
                    items.push(ui::dropdown_menu_item(
                        key,
                        label.to_string(),
                        selected,
                        move |app, cx| {
                            app.settings.fragmentation_fallback = value.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::MuxProtocol => {
                for (index, protocol) in ["h2mux", "smux", "yamux"].iter().enumerate() {
                    let protocol = *protocol;
                    let selected = self.settings.mux_protocol == protocol;
                    let key = match index {
                        0 => "mux-h2mux",
                        1 => "mux-smux",
                        _ => "mux-yamux",
                    };
                    items.push(ui::dropdown_menu_item(
                        key,
                        protocol.to_string(),
                        selected,
                        move |app, cx| {
                            app.settings.mux_protocol = protocol.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::MuxPadding => {
                let padding = self.settings.mux_padding;
                items.push(ui::dropdown_menu_item(
                    "mux-padding-yes",
                    t.common.yes.to_string(),
                    padding,
                    |app, cx| {
                        app.settings.mux_padding = true;
                        settings::save(&app.settings);
                        app.close_settings_menu(cx);
                    },
                    cx,
                ));
                items.push(ui::dropdown_menu_item(
                    "mux-padding-no",
                    t.common.no.to_string(),
                    !padding,
                    |app, cx| {
                        app.settings.mux_padding = false;
                        settings::save(&app.settings);
                        app.close_settings_menu(cx);
                    },
                    cx,
                ));
            }
            SettingsMenuId::TlsFingerprint => {
                const FINGERPRINTS: [&str; 11] = [
                    "auto",
                    "chrome",
                    "firefox",
                    "edge",
                    "safari",
                    "360",
                    "qq",
                    "ios",
                    "android",
                    "random",
                    "randomized",
                ];
                for (index, fingerprint) in FINGERPRINTS.iter().enumerate() {
                    let fingerprint = *fingerprint;
                    let selected = self.settings.tls_fingerprint == fingerprint;
                    let label = match fingerprint {
                        "auto" => "Auto".to_string(),
                        "qq" => "QQ".to_string(),
                        other => {
                            let mut label = other.to_string();
                            if let Some(first) = label.get_mut(0..1) {
                                first.make_ascii_uppercase();
                            }
                            label
                        }
                    };
                    let key = match index {
                        0 => "fp-auto",
                        1 => "fp-chrome",
                        2 => "fp-firefox",
                        3 => "fp-edge",
                        4 => "fp-safari",
                        5 => "fp-360",
                        6 => "fp-qq",
                        7 => "fp-ios",
                        8 => "fp-android",
                        9 => "fp-random",
                        _ => "fp-randomized",
                    };
                    items.push(ui::dropdown_menu_item(
                        key,
                        label,
                        selected,
                        move |app, cx| {
                            app.settings.tls_fingerprint = fingerprint.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::TlsSpoofMethod => {
                for method in [
                    "wrong-sequence",
                    "wrong-checksum",
                    "wrong-ack",
                    "wrong-md5",
                    "wrong-timestamp",
                ] {
                    let selected = self.settings.tls_spoof_method == method;
                    items.push(ui::dropdown_menu_item(
                        method,
                        method.to_string(),
                        selected,
                        move |app, cx| {
                            app.settings.tls_spoof_method = method.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::RemoteDns => {
                for (key, mode) in [
                    ("dns-auto", "auto"),
                    ("dns-cloudflare", "cloudflare"),
                    ("dns-adguard", "adguard"),
                    ("dns-google", "google"),
                    ("dns-quad9", "quad9"),
                    ("dns-custom", "custom"),
                ] {
                    let selected = self.settings.remote_dns == mode;
                    let label = self.dns_provider_label(mode);
                    items.push(ui::dropdown_menu_item(
                        key,
                        label,
                        selected,
                        move |app, cx| {
                            app.settings.remote_dns = mode.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::RemoteDnsType => {
                let provider = self.settings.remote_dns.clone();
                for encryption in dns::supported_encryption(&provider) {
                    let encryption = *encryption;
                    let selected =
                        dns::normalize_encryption(&provider, &self.settings.remote_dns_type)
                            == encryption;
                    let key = encryption_key("dns-type", encryption);
                    items.push(ui::dropdown_menu_item(
                        key,
                        dns::encryption_label(encryption).to_string(),
                        selected,
                        move |app, cx| {
                            app.settings.remote_dns_type = encryption.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::SecondaryRemoteDns => {
                for (key, mode) in [
                    ("secondary-dns-google", "google"),
                    ("secondary-dns-cloudflare", "cloudflare"),
                    ("secondary-dns-adguard", "adguard"),
                    ("secondary-dns-quad9", "quad9"),
                    ("secondary-dns-custom", "custom"),
                ] {
                    let selected = self.settings.secondary_remote_dns == mode;
                    let label = self.dns_provider_label(mode);
                    items.push(ui::dropdown_menu_item(
                        key,
                        label,
                        selected,
                        move |app, cx| {
                            app.settings.secondary_remote_dns = mode.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::SecondaryRemoteDnsType => {
                let provider = self.settings.secondary_remote_dns.clone();
                for encryption in dns::supported_encryption(&provider) {
                    let encryption = *encryption;
                    let selected = dns::normalize_encryption(
                        &provider,
                        &self.settings.secondary_remote_dns_type,
                    ) == encryption;
                    let key = encryption_key("secondary-dns-type", encryption);
                    items.push(ui::dropdown_menu_item(
                        key,
                        dns::encryption_label(encryption).to_string(),
                        selected,
                        move |app, cx| {
                            app.settings.secondary_remote_dns_type = encryption.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::NetworkStack => {
                for (index, stack) in ["mixed", "system", "gvisor"].iter().enumerate() {
                    let stack = *stack;
                    let selected = self.settings.network_stack == stack;
                    let key = match index {
                        0 => "stack-mixed",
                        1 => "stack-system",
                        _ => "stack-gvisor",
                    };
                    items.push(ui::dropdown_menu_item(
                        key,
                        stack.to_string(),
                        selected,
                        move |app, cx| {
                            app.settings.network_stack = stack.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::PingStyle => {
                for (key, style, label) in [
                    (
                        "ping-style-time",
                        PingDisplayStyle::Time,
                        t.ping_tab.style_time,
                    ),
                    (
                        "ping-style-icon",
                        PingDisplayStyle::Icon,
                        t.ping_tab.style_icon,
                    ),
                    (
                        "ping-style-both",
                        PingDisplayStyle::Both,
                        t.ping_tab.style_both,
                    ),
                ] {
                    let selected = self.settings.ping_display_style == style;
                    items.push(ui::dropdown_menu_item(
                        key,
                        label.to_string(),
                        selected,
                        move |app, cx| {
                            app.update_ping_display_style(style, cx);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::Language => {
                for (key, value, label) in [
                    ("language-auto", "auto", t.language_tab.auto),
                    ("language-english", "en", t.language_tab.english),
                    ("language-russian", "ru", t.language_tab.russian),
                ] {
                    let selected = self.settings.language == value;
                    items.push(ui::dropdown_menu_item(
                        key,
                        label.to_string(),
                        selected,
                        move |app, cx| {
                            app.update_language(value, cx);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::PingModifier => {
                for (key, value) in [
                    ("ping-modifier-control", ModifierKey::Control),
                    ("ping-modifier-alt", ModifierKey::Alt),
                    ("ping-modifier-shift", ModifierKey::Shift),
                    ("ping-modifier-super", ModifierKey::Super),
                ] {
                    let selected = self.settings.ping_modifier == value;
                    let label = self.modifier_label(value);
                    items.push(ui::dropdown_menu_item(
                        key,
                        label,
                        selected,
                        move |app, cx| {
                            app.update_ping_modifier(value, cx);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::ChainModifier => {
                for (key, value) in [
                    ("chain-modifier-control", ModifierKey::Control),
                    ("chain-modifier-alt", ModifierKey::Alt),
                    ("chain-modifier-shift", ModifierKey::Shift),
                    ("chain-modifier-super", ModifierKey::Super),
                    ("chain-modifier-none", ModifierKey::None),
                ] {
                    let selected = self.settings.chain_modifier == value;
                    let label = self.modifier_label(value);
                    items.push(ui::dropdown_menu_item(
                        key,
                        label,
                        selected,
                        move |app, cx| {
                            app.update_chain_modifier(value, cx);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::CoreLogLevel => {
                for (key, level) in [
                    ("log-level-debug", "debug"),
                    ("log-level-info", "info"),
                    ("log-level-warn", "warn"),
                    ("log-level-error", "error"),
                    ("log-level-fatal", "fatal"),
                ] {
                    let selected = self.settings.core_log_level == level;
                    items.push(ui::dropdown_menu_item(
                        key,
                        log_level_label(level),
                        selected,
                        move |app, cx| {
                            app.settings.core_log_level = level.to_string();
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
            SettingsMenuId::UpdateCheckFrequency => {
                for (key, freq) in [
                    ("update-freq-daily", UpdateCheckFrequency::Daily),
                    ("update-freq-weekly", UpdateCheckFrequency::Weekly),
                    ("update-freq-monthly", UpdateCheckFrequency::Monthly),
                ] {
                    let selected = self.settings.update_check_frequency == freq;
                    let label = self.update_frequency_label(freq).to_string();
                    items.push(ui::dropdown_menu_item(
                        key,
                        label,
                        selected,
                        move |app, cx| {
                            app.settings.update_check_frequency = freq;
                            settings::save(&app.settings);
                            app.close_settings_menu(cx);
                        },
                        cx,
                    ));
                }
            }
        }

        let progress = if cx.reduce_motion() {
            if open {
                1.
            } else {
                0.
            }
        } else {
            self.settings_menu_progress(Instant::now())
        };
        if !open && progress == 0. {
            self.settings_menu_closing = None;
            return None;
        }
        if !open || progress < 1. {
            window.request_animation_frame();
        }
        let reveal = progress * progress * (3. - 2. * progress);

        Some(ui::dropdown_overlay(
            menu.origin,
            menu.id.width(),
            menu.id.height(),
            reveal,
            items,
            cx,
        ))
    }

    /// Track-bounds cell for a slider key, created on first render of the
    /// slider. The canvas refreshes it every frame.
    pub fn slider_track_cell(&mut self, key: &'static str) -> Rc<Cell<Bounds<Pixels>>> {
        self.slider_tracks
            .entry(key)
            .or_insert_with(|| Rc::new(Cell::new(Bounds::default())))
            .clone()
    }

    /// Bounds cell for a dropdown trigger, refreshed by its wrapper every frame
    /// and read when the menu opens.
    pub fn dropdown_trigger_cell(&mut self, key: &'static str) -> Rc<Cell<Bounds<Pixels>>> {
        self.dropdown_triggers
            .entry(key)
            .or_insert_with(|| Rc::new(Cell::new(Bounds::default())))
            .clone()
    }

    pub fn slider_pressed(
        &mut self,
        key: &'static str,
        min: i64,
        max: i64,
        bounds: &Rc<Cell<Bounds<Pixels>>>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.slider_drag = Some(SliderDrag { key, min, max });
        self.slider_apply_position(key, min, max, bounds, position, cx);
    }

    pub fn slider_moved(&mut self, event: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            self.slider_released(cx);
            return;
        }

        let Some(drag) = self
            .slider_drag
            .as_ref()
            .map(|drag| (drag.key, drag.min, drag.max))
        else {
            return;
        };
        let (key, min, max) = drag;

        // Clone the handle so the map borrow ends before the state update.
        if let Some(bounds) = self.slider_tracks.get(key).cloned() {
            self.slider_apply_position(key, min, max, &bounds, event.position, cx);
        }
    }

    pub fn slider_released(&mut self, cx: &mut Context<Self>) {
        if self.slider_drag.take().is_some() {
            cx.notify();
        }
    }

    fn slider_apply_position(
        &mut self,
        key: &'static str,
        min: i64,
        max: i64,
        bounds: &Rc<Cell<Bounds<Pixels>>>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let track = bounds.get();
        let thumb = px(crate::components::ui::SLIDER_THUMB);
        let travel = track.size.width - thumb;
        if travel <= px(0.) {
            return;
        }

        let fraction = ((position.x - track.origin.x - thumb / 2.) / travel).clamp(0., 1.);
        let value = (min as f32 + fraction * (max - min) as f32).round() as i64;

        if self.setting_number(key) != value {
            self.update_setting_number(key, value, cx);
        }
    }

    pub fn slider_overlay_view(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.slider_drag.as_ref()?;

        Some(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full()
                .occlude()
                .cursor(gpui::CursorStyle::PointingHand)
                .on_mouse_move(cx.listener(|app, event: &gpui::MouseMoveEvent, _, cx| {
                    app.slider_moved(event, cx);
                }))
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|app, _, _, cx| app.slider_released(cx)),
                )
                .into_any_element(),
        )
    }

    /// Every settings input, created up front on the first frame. The inputs
    /// are tiny; creating them eagerly keeps the tab render paths free of
    /// window plumbing.
    const INPUT_KEYS: [&'static str; 21] = [
        "fragmentation_timeout",
        "mux_concurrency",
        "mtu_value",
        "custom_remote_dns",
        "secondary_custom_remote_dns",
        "tls_spoof_domain",
        "ping_test_url",
        "user_agent",
        "auto_update_interval",
        "profile_search",
        "dialog_name",
        "dialog_url",
        "dialog_source",
        "split_app_input",
        "split_domain_input",
        "split_search",
        "routing_rule_name",
        "routing_value_input",
        "mgmt_key",
        "mgmt_rename",
        "accent_hex",
    ];

    fn ensure_all_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for key in Self::INPUT_KEYS {
            if self.inputs.contains_key(key) {
                continue;
            }

            let numeric = matches!(
                key,
                "fragmentation_timeout" | "mux_concurrency" | "mtu_value" | "auto_update_interval"
            );

            let placeholder = match key {
                "custom_remote_dns" => self.strings().adv_tab.custom_dns_placeholder,
                "secondary_custom_remote_dns" => self.strings().adv_tab.custom_dns_placeholder,
                "tls_spoof_domain" => self.strings().adv_tab.tls_spoof_placeholder,
                "ping_test_url" => "https://www.google.com/generate_204",
                "user_agent" => model::USER_AGENT,
                "profile_search" => self.strings().home.search,
                "dialog_name" => "",
                "dialog_url" => self.strings().home.source_example,
                "dialog_source" => self.strings().home.source_example,
                "split_app_input" => self.strings().basic_tab.app_placeholder,
                "split_domain_input" => self.strings().basic_tab.domain_placeholder,
                "split_search" => self.strings().basic_tab.search_apps,
                "routing_rule_name" => self.strings().routing_tab.rule_name_placeholder,
                "mgmt_key" => self.strings().mgmt.key_placeholder,
                _ => "",
            };

            let initial = self.input_initial_value(key);

            let entity = cx.new(|cx| {
                let mut state = InputState::new(window, cx);
                if !placeholder.is_empty() {
                    state = state.placeholder(placeholder);
                }
                let mut style = settings_editor_style();
                if matches!(
                    key,
                    "profile_search" | "dialog_name" | "dialog_url" | "dialog_source"
                ) {
                    style.muted_foreground = rgb(0x8f8b92).into();
                }
                state.set_editor_style(style);
                if numeric {
                    state.set_text_align(TextAlign::Right, cx);
                }
                state.set_value(initial, window, cx);
                state
            });

            let subscription = cx.subscribe_in(&entity, window, {
                move |app: &mut FlareVpnApp,
                      input,
                      event: &gpui_base::input::InputEvent,
                      window,
                      cx| {
                    match event {
                        gpui_base::input::InputEvent::Change => app.handle_input_change(key, cx),
                        gpui_base::input::InputEvent::Focus => {
                            app.focused_input = Some(key);
                            if key == "accent_hex" {
                                let value = format!("#{:06X}", app.settings.accent_color);
                                if input.read(cx).value().as_ref() != value {
                                    input
                                        .update(cx, |state, cx| state.set_value(value, window, cx));
                                }
                            }
                            cx.notify();
                        }
                        gpui_base::input::InputEvent::Blur => {
                            if app.focused_input == Some(key) {
                                app.focused_input = None;
                            }
                            if numeric
                                || matches!(key, "ping_test_url" | "user_agent" | "accent_hex")
                            {
                                let saved = app.input_initial_value(key);
                                if input.read(cx).value().as_ref() != saved {
                                    input
                                        .update(cx, |state, cx| state.set_value(saved, window, cx));
                                }
                            }
                            cx.notify();
                        }
                        gpui_base::input::InputEvent::PressEnter { .. } => {
                            if matches!(key, "split_app_input" | "split_domain_input") {
                                app.add_split_from_input(key, window, cx);
                            }
                            if key == "routing_value_input" {
                                app.add_routing_value(key, window, cx);
                            }
                            if key == "routing_rule_name"
                                && app
                                    .routing_dialog
                                    .as_ref()
                                    .is_some_and(|dialog| dialog.matcher != "rule_set")
                            {
                                app.input("routing_value_input")
                                    .clone()
                                    .update(cx, |state, cx| state.focus(window, cx));
                            }
                            if key == "mgmt_key" {
                                app.mgmt_login_with_key(cx);
                            }
                        }
                    }
                }
            });
            self.input_subscriptions.push(subscription);

            self.inputs.insert(key, InputField { key, state: entity });
        }
    }

    pub fn input(&self, key: &'static str) -> &Entity<InputState> {
        &self
            .inputs
            .get(key)
            .expect("settings inputs are created on the first frame")
            .state
    }

    pub fn input_focused(&self, state: &Entity<InputState>) -> bool {
        let Some(field) = self
            .inputs
            .values()
            .find(|field| field.state.entity_id() == state.entity_id())
        else {
            return false;
        };

        self.focused_input == Some(field.key)
    }

    fn input_initial_value(&self, key: &str) -> String {
        match key {
            "fragmentation_timeout" => self.settings.fragmentation_timeout.to_string(),
            "mux_concurrency" => self.settings.mux_concurrency.to_string(),
            "mtu_value" => self.settings.mtu_value.to_string(),
            "auto_update_interval" => self.settings.auto_update_interval.to_string(),
            "custom_remote_dns" => self.settings.custom_remote_dns.clone(),
            "secondary_custom_remote_dns" => self.settings.secondary_custom_remote_dns.clone(),
            "tls_spoof_domain" => self.settings.tls_spoof_domain.clone(),
            "ping_test_url" => self.settings.ping_test_url.clone(),
            "user_agent" => self.settings.user_agent.clone(),
            "accent_hex" => format!("#{:06X}", self.settings.accent_color),
            _ => String::new(),
        }
    }

    /// A text change on one of the settings inputs: parse, clamp, persist.
    /// Invalid (unparsable) numbers leave the stored value untouched instead
    /// of fighting the editor text.
    fn handle_input_change(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let Some(field) = self.inputs.get(key) else {
            return;
        };
        let text = field.state.read(cx).value().trim().to_string();

        match key {
            "fragmentation_timeout" => {
                if let Ok(value) = text.parse::<i64>() {
                    self.update_setting_number(key, value.clamp(10, 3600), cx);
                }
            }
            "mux_concurrency" => {
                if let Ok(value) = text.parse::<i64>() {
                    self.update_setting_number(key, value.clamp(1, 128), cx);
                }
            }
            "mtu_value" => {
                if let Ok(value) = text.parse::<i64>() {
                    self.update_setting_number(key, value.clamp(576, 65535), cx);
                }
            }
            "auto_update_interval" => {
                if let Ok(value) = text.parse::<i64>() {
                    self.update_setting_number(key, value.clamp(60, i32::MAX.into()), cx);
                }
            }
            "custom_remote_dns" => {
                self.settings.custom_remote_dns = text;
                settings::save(&self.settings);
                cx.notify();
            }
            "secondary_custom_remote_dns" => {
                self.settings.secondary_custom_remote_dns = text;
                settings::save(&self.settings);
                cx.notify();
            }
            "tls_spoof_domain" => {
                self.settings.tls_spoof_domain = text;
                settings::save(&self.settings);
                cx.notify();
            }
            "ping_test_url" => {
                if !text.is_empty() {
                    self.settings.ping_test_url = text;
                    settings::save(&self.settings);
                    cx.notify();
                }
            }
            "profile_search" => {
                self.search_collapsed.clear();
                self.profile_pages.clear();
                self.hovered_profile = None;
                self.close_sub_menu(cx);
                self.profile_scroll.set_offset(gpui::point(px(0.), px(0.)));
                cx.notify();
            }
            "user_agent" => {
                self.settings.user_agent = if text.is_empty() {
                    model::USER_AGENT.to_owned()
                } else {
                    text
                };
                settings::save(&self.settings);
                cx.notify();
            }
            "accent_hex" => {
                let digits = text.trim_start_matches('#');
                if digits.len() == 6 {
                    if let Ok(color) = u32::from_str_radix(digits, 16) {
                        self.settings.accent_color = color;
                        self.settings.accent_custom = true;
                        colors::set_accent(color);
                        Self::refresh_theme_assets(cx);
                        settings::save(&self.settings);
                        cx.notify();
                    }
                }
            }
            _ => {}
        }
    }

    /// One heartbeat of the auto-updater, mirroring the Tauri
    /// `useAutoUpdater`: either the forced global interval or the per-
    /// subscription announced intervals.
    fn run_auto_update_tick(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let mut to_update: Vec<String> = Vec::new();

        if self.settings.auto_update {
            let interval = Duration::from_secs(self.settings.auto_update_interval.max(60) as u64);
            let next = self
                .next_auto_updates
                .entry("__global".to_string())
                .or_insert(now + interval);
            if now >= *next {
                *next = now + interval;
                to_update.extend(
                    self.subscriptions
                        .iter()
                        .filter(|subscription| subscription.is_http())
                        .map(|subscription| subscription.id.clone()),
                );
            }
        } else if self.settings.update_interval {
            for subscription in &self.subscriptions {
                if !subscription.is_http() || subscription.update_interval <= 0 {
                    continue;
                }

                let interval = Duration::from_secs(subscription.update_interval.max(60) as u64);
                let next = self
                    .next_auto_updates
                    .entry(subscription.id.clone())
                    .or_insert(now + interval);
                if now >= *next {
                    *next = now + interval;
                    to_update.push(subscription.id.clone());
                }
            }
        }

        if !to_update.is_empty() {
            self.auto_update_subscriptions(to_update, cx);
        }

        if self.settings.auto_check_updates
            && !self.update_status.is_busy()
            && !matches!(
                self.update_status,
                UpdateStatus::Available(_) | UpdateStatus::ReadyToInstall { .. }
            )
        {
            let now_unix = chrono::Utc::now().timestamp();
            let interval = self.settings.update_check_frequency.interval_secs();
            let due = self
                .settings
                .last_update_check
                .is_none_or(|last| now_unix.saturating_sub(last) >= interval);
            if due {
                self.check_for_updates(false, cx);
            }
        }
    }

    pub fn check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.update_status.is_busy() {
            return;
        }
        self.update_status = UpdateStatus::Checking;
        self.settings.last_update_check = Some(chrono::Utc::now().timestamp());
        settings::save(&self.settings);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = updater::check_latest().await;
            let _ = this.update(cx, |app, cx| match result {
                Ok(Some(release)) => {
                    let found_msg = format!("{} {}", app.strings().updates.found_toast, release.version);
                    app.last_update_release = Some(release.clone());
                    app.update_status = UpdateStatus::Available(release);
                    app.show_toast_for(ToastKind::Success, found_msg, 6., cx);
                    if app.settings.auto_download_updates {
                        app.start_update_download(cx);
                    }
                    cx.notify();
                }
                Ok(None) => {
                    app.last_update_release = None;
                    app.update_status = UpdateStatus::UpToDate;
                    if manual {
                        app.show_toast(ToastKind::Success, app.strings().updates.up_to_date, cx);
                    }
                    cx.notify();
                }
                Err(error) => {
                    app.update_status = UpdateStatus::Error(error.to_string());
                    if manual {
                        app.show_toast(
                            ToastKind::Error,
                            format!("{}: {error}", app.strings().updates.check_failed),
                            cx,
                        );
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn start_update_download(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self
            .update_status
            .release()
            .cloned()
            .or_else(|| self.last_update_release.clone())
        else {
            return;
        };
        if matches!(
            self.update_status,
            UpdateStatus::Downloading { .. }
                | UpdateStatus::Verifying { .. }
                | UpdateStatus::Installing { .. }
        ) {
            return;
        }

        if let Some(prev) = self.update_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.update_cancel = Some(cancel.clone());
        self.update_gen = self.update_gen.wrapping_add(1);
        let gen = self.update_gen;
        let total = release.asset_size;
        self.update_status = UpdateStatus::Downloading {
            release: release.clone(),
            downloaded: 0,
            total,
        };
        cx.notify();

        let (progress_tx, mut progress_rx) = futures::channel::mpsc::unbounded::<(u64, u64)>();
        let progress_release = release.clone();
        cx.spawn(async move |this, cx| {
            while let Some((downloaded, reported_total)) = progress_rx.next().await {
                let updated = this.update(cx, |app, cx| {
                    if app.update_gen != gen {
                        return false;
                    }
                    if matches!(app.update_status, UpdateStatus::Downloading { .. }) {
                        app.update_status = UpdateStatus::Downloading {
                            release: progress_release.clone(),
                            downloaded,
                            total: if reported_total > 0 {
                                reported_total
                            } else {
                                progress_release.asset_size
                            },
                        };
                        cx.notify();
                    }
                    true
                });
                if !matches!(updated, Ok(true)) {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            let result = updater::download_release(&release, cancel.clone(), move |dl, tot| {
                let _ = progress_tx.unbounded_send((dl, tot));
            })
            .await;

            match result {
                Ok(path) => {
                    let active = this
                        .update(cx, |app, cx| {
                            if app.update_gen != gen {
                                return false;
                            }
                            app.update_status = UpdateStatus::Verifying {
                                release: release.clone(),
                            };
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !active {
                        let _ = std::fs::remove_file(&path);
                        return;
                    }

                    let verify = updater::verify_sha256(
                        path.clone(),
                        release.sums_url.clone(),
                        release.asset_name.clone(),
                    )
                    .await;
                    let _ = this.update(cx, |app, cx| {
                        if app.update_gen != gen {
                            let _ = std::fs::remove_file(&path);
                            return;
                        }
                        app.update_cancel = None;
                        match verify {
                            Ok(()) => {
                                app.update_status = UpdateStatus::ReadyToInstall {
                                    release,
                                    path,
                                };
                                let should_install =
                                    app.settings.auto_install_updates || app.install_after_download;
                                app.install_after_download = false;
                                if should_install {
                                    app.start_update_install(cx);
                                } else {
                                    app.show_toast_for(
                                        ToastKind::Success,
                                        app.strings().updates.ready_toast,
                                        6.,
                                        cx,
                                    );
                                }
                            }
                            Err(error) => {
                                let _ = std::fs::remove_file(&path);
                                app.install_after_download = false;
                                app.update_status = UpdateStatus::Error(error.to_string());
                                app.show_toast(ToastKind::Error, error.to_string(), cx);
                            }
                        }
                        cx.notify();
                    });
                }
                Err(error) => {
                    let _ = this.update(cx, |app, cx| {
                        if app.update_gen != gen {
                            return;
                        }
                        app.update_cancel = None;
                        app.install_after_download = false;
                        if !cancel.load(Ordering::Relaxed) {
                            app.update_status = UpdateStatus::Error(error.to_string());
                            app.show_toast(ToastKind::Error, error.to_string(), cx);
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub fn cancel_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cancel) = self.update_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.update_gen = self.update_gen.wrapping_add(1);
        self.install_after_download = false;
        if let UpdateStatus::ReadyToInstall { path, .. } = &self.update_status {
            let _ = std::fs::remove_file(path);
        }
        if matches!(
            self.update_status,
            UpdateStatus::Available(_)
                | UpdateStatus::Downloading { .. }
                | UpdateStatus::Verifying { .. }
                | UpdateStatus::ReadyToInstall { .. }
                | UpdateStatus::Error(_)
        ) {
            self.update_status = UpdateStatus::Idle;
        }
        self.close_home_dialog(window, cx);
        cx.notify();
    }

    pub fn start_update_install(&mut self, cx: &mut Context<Self>) {
        match self.update_status.clone() {
            UpdateStatus::ReadyToInstall { release, path } => {
                self.update_status = UpdateStatus::Installing {
                    release: release.clone(),
                };
                if let Some(blocker) = self.blocker.take() {
                    blocker.shutdown();
                }
                if let Some(tunnel) = self.tunnel.take() {
                    tunnel.shutdown();
                }
                crate::system_proxy::restore();
                self.set_status(VpnStatus::Disconnected, cx);
                cx.notify();

                let kind = release.kind;
                let task = cx
                    .background_executor()
                    .spawn(async move { updater::install_update(kind, &path) });
                cx.spawn(async move |this, cx| {
                    let result = task.await;
                    let _ = this.update(cx, |app, cx| match result {
                        Ok(()) => {
                            app.update_status = UpdateStatus::Idle;
                            app.quit(cx);
                        }
                        Err(error) => {
                            app.update_status = UpdateStatus::Error(error.to_string());
                            app.show_toast(ToastKind::Error, error.to_string(), cx);
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            UpdateStatus::Available(_) | UpdateStatus::Error(_) => {
                self.install_after_download = true;
                self.start_update_download(cx);
            }
            _ => {}
        }
    }

    fn auto_update_subscriptions(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let mut batch: Vec<(String, String, String)> = Vec::new();

        for id in ids {
            let Some(subscription) = self
                .subscriptions
                .iter()
                .find(|subscription| subscription.id == id)
            else {
                continue;
            };
            if !subscription.is_http() || self.refreshing.contains(&id) {
                continue;
            }

            self.refreshing.insert(id.clone());
            batch.push((
                id,
                subscription.name.clone(),
                subscription.url_or_base64.clone(),
            ));
        }

        if batch.is_empty() {
            return;
        }
        cx.notify();

        let client = cx.http_client();
        let executor = cx.background_executor().clone();

        cx.spawn(async move |this, cx| {
            let mut successes = 0usize;
            let total = batch.len();

            for (id, name, url) in batch {
                let Ok(settings) = this.read_with(cx, |app, _| app.settings.clone()) else {
                    break;
                };
                let result =
                    model::fetch_subscription(client.clone(), executor.clone(), &url, &settings)
                        .await;

                let succeeded = this
                    .update(cx, |app, cx| {
                        app.finish_refresh(id.clone(), name.clone(), result, false, cx)
                    })
                    .unwrap_or(false);

                if succeeded {
                    successes += 1;
                }
            }

            if successes > 0 {
                let _ = this.update(cx, |app, cx| {
                    let message = app
                        .strings()
                        .subs_tab
                        .auto_update_success
                        .replace("{{count}}", &successes.to_string());
                    let kind = if successes < total {
                        ToastKind::Warning
                    } else {
                        ToastKind::Success
                    };
                    app.show_toast(kind, message, cx);
                });
            }
        })
        .detach();
    }
}

impl Render for FlareVpnApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_all_inputs(window, cx);

        home_view(self, window, cx)
    }
}

impl FlareVpnApp {
    pub fn render_settings_content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let content = match self.active_tab {
            Tab::Basic => basic_view(self, cx),
            Tab::Ping => ping_tab_view(self, cx),
            Tab::Subscriptions => subscriptions_tab_view(self, cx),
            Tab::Advanced => advanced_view(self, cx),
            Tab::Routing => routing_view(self, cx),
            Tab::Personalization => personalization_view(self, cx),
            Tab::Language => language_view(self, cx),
            Tab::Management => management_view(self, cx),
        };

        div()
            .flex()
            .flex_1()
            .h_full()
            .min_w(px(0.0))
            .relative()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .h_full()
                    .min_w(px(0.0))
                    .relative()
                    .child(content)
                    .with_animation(
                        ("settings-tab-reveal", self.settings_tab_gen),
                        Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                        |element, delta| element.opacity(delta).top(px(8.0 * (1.0 - delta))),
                    ),
            )
            .when_some(basic_dialog(self, cx), |root, dialog| root.child(dialog))
            .when_some(routing_dialog(self, cx), |root, dialog| root.child(dialog))
            .into_any_element()
    }
}

fn copy_geo_asset(dir: &std::path::Path, path: std::path::PathBuf) -> Option<settings::GeoAsset> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(extension.as_str(), "srs" | "json") {
        return None;
    }
    let size = std::fs::metadata(&path).ok()?.len();
    if size == 0 || size > 64 * 1024 * 1024 {
        return None;
    }
    let valid = if extension == "srs" {
        std::fs::read(&path)
            .ok()
            .is_some_and(|bytes| bytes.starts_with(b"SRS"))
    } else {
        std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|value| value["rules"].is_array())
    };
    if !valid {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let name = settings::sanitize_asset_name(stem).unwrap_or_else(|| "geo".to_string());
    let id = uuid::Uuid::new_v4().to_string();
    let destination = dir.join(format!("{id}.{extension}"));
    std::fs::copy(&path, &destination).ok()?;
    let destination = destination.to_string_lossy().into_owned();
    Some(settings::GeoAsset {
        id,
        name,
        format: settings::rule_set_format(&destination).to_string(),
        path: destination,
        size,
        enabled: true,
    })
}

fn encryption_key(prefix: &'static str, encryption: &'static str) -> &'static str {
    match (prefix, encryption) {
        ("dns-type", "dot") => "dns-type-dot",
        ("dns-type", "doq") => "dns-type-doq",
        ("dns-type", _) => "dns-type-doh",
        ("secondary-dns-type", "dot") => "secondary-dns-type-dot",
        ("secondary-dns-type", "doq") => "secondary-dns-type-doq",
        _ => "secondary-dns-type-doh",
    }
}

fn settings_editor_style() -> gpui_base::input::InputEditorStyle {
    gpui_base::input::InputEditorStyle {
        foreground: gpui::rgb(colors::TEXT_PRIMARY).into(),
        muted_foreground: gpui::rgb(colors::TEXT_SECONDARY).into(),
        background: gpui::transparent_black(),
        border: gpui::transparent_black(),
        selection: gpui::rgb(colors::accent()).opacity(0.35).into(),
        caret: gpui::rgb(colors::accent()).into(),
        ..Default::default()
    }
}

fn profile_editor_style() -> gpui_base::input::InputEditorStyle {
    gpui_base::input::InputEditorStyle {
        foreground: gpui::rgb(0xded9df).into(),
        muted_foreground: gpui::rgb(0x807b84).into(),
        background: gpui::transparent_black(),
        border: gpui::transparent_black(),
        selection: gpui::rgba(colors::accent_alpha(0x44)).into(),
        caret: gpui::rgb(colors::accent()).into(),
        editor_active_line: Some(gpui::rgba(0xffffff06).into()),
        editor_gutter_background: Some(gpui::rgb(0x19181d).into()),
        ..Default::default()
    }
}

fn profile_editor_text(profile: &Profile, doh: bool) -> String {
    let config = tunnel::profile_config(profile, doh)
        .ok()
        .or_else(|| serde_json::from_str::<serde_json::Value>(&profile.config_json).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let document = serde_json::json!({
        "name": profile.name,
        "config": config,
    });
    serde_json::to_string_pretty(&document).unwrap_or_else(|_| "{}".to_owned())
}

fn parse_profile_editor(text: &str, existing: &Profile) -> Result<(String, Profile), String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let object = value
        .as_object()
        .ok_or_else(|| "root must be a JSON object".to_owned())?;
    let name = object
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let config = object
        .get("config")
        .ok_or_else(|| "config is required".to_owned())?;
    if !config.is_object() {
        return Err("config must be a JSON object".to_owned());
    }
    let config_text = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    let mut parsed = model::profile_from_json(&config_text)
        .ok_or_else(|| "config must contain a profile".to_owned())?;
    parsed.id = existing.id.clone();
    parsed.name = name.clone();
    parsed.uri = existing.uri.clone();
    parsed.server_description = existing.server_description.clone();
    Ok((name, parsed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size, Focusable, Modifiers, QuitMode, TestAppContext, VisualTestContext};

    #[gpui::test]
    fn profile_paging_grows_by_one_page(cx: &mut TestAppContext) {
        cx.update(|cx| gpui_kit::init(cx));
        let app = cx.update(|cx| cx.new(FlareVpnApp::new));

        app.update(cx, |app, cx| {
            assert_eq!(app.profile_page("big"), PROFILE_PAGE);
            app.show_more_profiles("big", cx);
            assert_eq!(app.profile_page("big"), PROFILE_PAGE * 2);
        });
    }

    #[gpui::test]
    fn profile_editor_save_keeps_the_screen_open(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let window = cx.open_window(size(px(900.), px(640.)), |_, cx| {
            let mut app = FlareVpnApp::new(cx);
            app.subscriptions = vec![Subscription {
                id: "editor-test".into(),
                name: "Subscription".into(),
                url_or_base64: "https://example.com".into(),
                profiles: vec![Profile {
                    id: "profile-test".into(),
                    name: "Old name".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }];
            app
        });
        let app = window.root(cx).unwrap();

        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| {
                app.open_profile_editor("profile-test", window, cx)
            });
        })
        .unwrap();
        let editor = cx.read(|cx| {
            app.read(cx)
                .profile_editor
                .as_ref()
                .expect("editor screen is open")
                .editor
                .clone()
        });
        let edited = r#"{
            "name": "New name",
            "config": {
                "outbounds": [{
                    "type": "vless",
                    "tag": "proxy",
                    "server": "example.com",
                    "server_port": 443
                }]
            }
        }"#;

        cx.update_window(window.into(), |_, window, cx| {
            editor.update(cx, |state, cx| state.set_value(edited, window, cx));
            app.update(cx, |app, cx| app.save_profile_editor(window, cx));
        })
        .unwrap();

        cx.read(|cx| {
            let app = app.read(cx);
            let profile = &app.subscriptions[0].profiles[0];
            assert!(app.profile_editor.is_some());
            assert!(app.profile_editor.as_ref().unwrap().saved);
            assert_eq!(profile.name, "New name");
            assert_eq!(profile.id, "profile-test");
            assert_eq!(profile.protocol, "vless");
            assert_eq!(profile.server, "example.com");
            assert_eq!(profile.port, 443);
            assert!(profile.config_json.contains("\"type\": \"vless\""));
        });

        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| app.close_profile_editor(window, cx));
        })
        .unwrap();
        cx.read(|cx| assert!(app.read(cx).profile_editor.is_none()));
    }

    #[gpui::test]
    fn profile_editor_rename_keeps_the_uri_config(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let window = cx.open_window(size(px(900.), px(640.)), |_, cx| {
            let mut app = FlareVpnApp::new(cx);
            let profile = model::parse_text(
                "vless://00000000-0000-0000-0000-000000000001@example.invalid:443?type=ws&security=tls#Node",
            )
            .unwrap()
            .profiles
            .remove(0);
            app.subscriptions = vec![Subscription {
                id: "editor-test".into(),
                name: "Subscription".into(),
                url_or_base64: "https://example.com".into(),
                profiles: vec![profile],
                ..Default::default()
            }];
            app
        });
        let app = window.root(cx).unwrap();

        let id = cx.read(|cx| app.read(cx).subscriptions[0].profiles[0].id.clone());
        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| app.open_profile_editor(&id, window, cx));
        })
        .unwrap();
        let editor = cx.read(|cx| {
            app.read(cx)
                .profile_editor
                .as_ref()
                .expect("editor screen is open")
                .editor
                .clone()
        });

        cx.update_window(window.into(), |_, window, cx| {
            let mut document: serde_json::Value =
                serde_json::from_str(&editor.read(cx).value()).unwrap();
            document["name"] = serde_json::Value::String("Renamed".into());
            editor.update(cx, |state, cx| {
                state.set_value(serde_json::to_string_pretty(&document).unwrap(), window, cx)
            });
            app.update(cx, |app, cx| app.save_profile_editor(window, cx));
        })
        .unwrap();

        cx.read(|cx| {
            let profile = &app.read(cx).subscriptions[0].profiles[0];
            assert_eq!(profile.name, "Renamed");
            assert!(profile.config_json.is_empty());
            assert!(profile.uri.starts_with("vless://"));
        });
    }

    #[test]
    fn profile_editor_keeps_the_profile_metadata() {
        let existing = Profile {
            id: "profile-id".into(),
            uri: "vless://node@example.com:443".into(),
            server_description: "URI Profile".into(),
            ..Default::default()
        };
        let text = r#"{
            "name": "Profile",
            "config": {
                "outbounds": [{
                    "type": "vless",
                    "tag": "proxy",
                    "server": "example.com",
                    "server_port": 443
                }]
            }
        }"#;

        let (name, parsed) = parse_profile_editor(text, &existing).unwrap();

        assert_eq!(name, "Profile");
        assert_eq!(parsed.id, "profile-id");
        assert_eq!(parsed.name, "Profile");
        assert_eq!(parsed.uri, existing.uri);
        assert_eq!(parsed.server_description, "URI Profile");
        assert_eq!(parsed.server, "example.com");
        assert_eq!(parsed.port, 443);
    }

    #[test]
    fn profile_editor_shows_the_converted_config() {
        let profile = Profile {
            id: "uri-profile".into(),
            name: "URI profile".into(),
            uri: "vless://00000000-0000-0000-0000-000000000001@example.invalid:443?type=ws&security=tls#Node"
                .into(),
            protocol: "vless".into(),
            server: "example.invalid".into(),
            port: 443,
            ..Default::default()
        };

        let text = profile_editor_text(&profile, false);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let config = value["config"].as_object().expect("config object");

        assert_eq!(value["name"], "URI profile");
        assert!(value.get("config_json").is_none());
        assert!(config.contains_key("log"));
        assert!(config.contains_key("dns"));
        assert!(config.contains_key("outbounds"));
    }

    #[test]
    fn profile_editor_embeds_raw_json_configs() {
        let profile = model::profile_from_json(
            r#"{
                "outbounds": [{
                    "type": "trojan",
                    "tag": "node",
                    "server": "example.com",
                    "server_port": 443
                }]
            }"#,
        )
        .unwrap();

        let text = profile_editor_text(&profile, false);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();

        assert_eq!(value["name"], "node");
        assert!(value.get("config_json").is_none());
        assert_eq!(value["config"]["outbounds"][0]["type"], "trojan");
        assert_eq!(value["config"]["outbounds"][0]["tag"], "node");
    }

    #[gpui::test]
    fn home_routes_menu_clicks(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let window = cx.open_window(size(px(866.), px(530.)), |_, cx| {
            let mut app = FlareVpnApp::new(cx);
            let profiles = model::parse_text(
                "vless://00000000-0000-0000-0000-000000000001@example.invalid:443#Frankfurt",
            )
            .unwrap()
            .profiles;
            app.selected_profile = Some(profiles[0].id.clone());
            app.subscriptions = vec![Subscription {
                id: "local".into(),
                name: "Local".into(),
                url_or_base64: VIRTUAL_SOURCE.into(),
                profiles,
                ..Default::default()
            }];
            app
        });
        let app = window.root(cx).unwrap();
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        let click = |ui: &mut VisualTestContext, x, y| {
            ui.simulate_click(point(px(x), px(y)), Modifiers::none());
            ui.run_until_parked();
        };
        cx.run_until_parked();

        click(&mut ui, 283., 77.);
        cx.read(|cx| assert!(app.read(cx).home_menu == Some(HomeMenu::Add)));
        click(&mut ui, 221., 151.);
        cx.update_window(window.into(), |_, window, cx| {
            let app = app.read(cx);
            assert!(matches!(app.home_dialog, Some(HomeDialog::Import)));
            assert!(app
                .input("dialog_source")
                .read(cx)
                .focus_handle(cx)
                .is_focused(window));
        })
        .unwrap();
        ui.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.read(|cx| assert!(app.read(cx).home_dialog.is_none()));
    }

    #[gpui::test]
    fn basic_split_tunneling_editor_persists_entries(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let window = cx.open_window(size(px(900.), px(640.)), |_, cx| {
            let mut app = FlareVpnApp::new(cx);
            app.settings.split_tunneling_enabled = true;
            app
        });
        let app = window.root(cx).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| {
                app.open_settings(Some(Tab::Basic), window, cx)
            });
        })
        .unwrap();
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();

        let click = |ui: &mut VisualTestContext, selector| {
            let position = ui.debug_bounds(selector).expect(selector).center();
            ui.simulate_click(position, Modifiers::none());
            ui.run_until_parked();
        };

        click(&mut ui, "split-edit");
        cx.read(|cx| assert!(app.read(cx).split_dialog.is_some()));
        cx.update_window(window.into(), |_, window, cx| {
            assert!(app
                .read(cx)
                .input("split_app_input")
                .read(cx)
                .focus_handle(cx)
                .is_focused(window));
        })
        .unwrap();
        ui.simulate_input("chrome");
        ui.simulate_keystrokes("enter");
        ui.run_until_parked();
        cx.read(|cx| {
            let dialog = app.read(cx).split_dialog.as_ref().unwrap();
            assert_eq!(dialog.apps, vec!["chrome".to_string()]);
        });

        click(&mut ui, "split-tab-Domains");
        ui.simulate_input("example.com");
        ui.simulate_keystrokes("enter");
        ui.run_until_parked();
        click(&mut ui, "split-dialog-save");
        cx.read(|cx| {
            let app = app.read(cx);
            assert!(app.split_dialog.is_none());
            assert_eq!(
                app.settings.split_tunneling_apps,
                vec!["chrome".to_string()]
            );
            assert_eq!(
                app.settings.split_tunneling_domains,
                vec!["example.com".to_string()]
            );
        });
    }

    #[gpui::test]
    fn routing_tab_renders_rules_and_geo_assets(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let window = cx.open_window(size(px(900.), px(900.)), |_, cx| {
            let mut app = FlareVpnApp::new(cx);
            app.settings.routing_rules = vec![crate::settings::RoutingRule {
                id: "rule-1".into(),
                name: "Block ads".into(),
                enabled: true,
                matcher: "domain_keyword".into(),
                values: vec!["ads".into()],
                action: "block".into(),
            }];
            app.settings.geo_assets = vec![crate::settings::GeoAsset {
                id: "asset-1".into(),
                name: "geosite-test".into(),
                path: "/tmp/geosite-test.json".into(),
                format: "source".into(),
                size: 512,
                enabled: true,
            }];
            app
        });
        let app = window.root(cx).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| {
                app.open_settings(Some(Tab::Routing), window, cx)
            });
        })
        .unwrap();
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();

        assert!(ui.debug_bounds("routing-add-rule").is_some());
        assert!(ui.debug_bounds("routing-upload-geo").is_some());
        assert_eq!(
            app.read_with(cx, |app, _| app.settings.routing_rules.len()),
            1
        );
        assert_eq!(app.read_with(cx, |app, _| app.settings.geo_assets.len()), 1);
    }

    #[gpui::test]
    fn routing_tab_creates_a_rule_with_values_and_action(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let window = cx.open_window(size(px(900.), px(800.)), |_, cx| FlareVpnApp::new(cx));
        let app = window.root(cx).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| {
                app.open_settings(Some(Tab::Routing), window, cx)
            });
        })
        .unwrap();
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();

        let click = |ui: &mut VisualTestContext, selector| {
            let position = ui.debug_bounds(selector).expect(selector).center();
            ui.simulate_click(position, Modifiers::none());
            ui.run_until_parked();
        };

        click(&mut ui, "routing-add-rule");
        cx.read(|cx| assert!(app.read(cx).routing_dialog.is_some()));
        ui.simulate_input("Block ads");
        click(&mut ui, "routing-matcher-domain_keyword");
        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| {
                app.input("routing_value_input")
                    .clone()
                    .update(cx, |state, cx| state.focus(window, cx));
            });
        })
        .unwrap();
        ui.simulate_input("ads");
        ui.simulate_keystrokes("enter");
        ui.run_until_parked();
        click(&mut ui, "routing-action-block");
        click(&mut ui, "routing-dialog-save");

        cx.read(|cx| {
            let app = app.read(cx);
            assert!(app.routing_dialog.is_none());
            let rule = app
                .settings
                .routing_rules
                .iter()
                .rev()
                .find(|rule| rule.name == "Block ads")
                .expect("saved rule");
            assert_eq!(rule.matcher, "domain_keyword");
            assert_eq!(rule.values, vec!["ads".to_string()]);
            assert_eq!(rule.action, "block");
        });
    }

    #[gpui::test]
    #[gpui::test]
    fn personalization_screen_renders_accent_and_background_controls(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let image = format!("{}/assets/icons/app.png", env!("CARGO_MANIFEST_DIR"));
        let window = cx.open_window(size(px(900.), px(1000.)), |_, cx| {
            let mut app = FlareVpnApp::new(cx);
            app.settings.accent_custom = true;
            app.settings.background_image = Some(image);
            app
        });
        let app = window.root(cx).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| {
                app.open_settings(Some(Tab::Personalization), window, cx)
            });
        })
        .unwrap();
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();

        assert!(ui.debug_bounds("accent-custom").is_some());
        assert!(ui.debug_bounds("accent-hex").is_some());
        assert!(ui.debug_bounds("background-replace").is_some());
        assert!(ui.debug_bounds("background-remove").is_some());
    }

    #[gpui::test]
    fn management_screen_renders_auth_dashboard_and_dialogs(cx: &mut TestAppContext) {
        use crate::management::{KeyInfo, MgmtDialog, SubInfo};

        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let window = cx.open_window(size(px(1000.), px(820.)), |_, cx| FlareVpnApp::new(cx));
        let app = window.root(cx).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| app.open_settings(None, window, cx));
        })
        .unwrap();
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();

        let click = |ui: &mut VisualTestContext, selector| {
            let position = ui.debug_bounds(selector).expect(selector).center();
            ui.simulate_click(position, Modifiers::none());
            ui.run_until_parked();
        };
        click(&mut ui, "settings-tab-Management");
        cx.read(|cx| assert_eq!(app.read(cx).active_tab, Tab::Management));
        assert!(ui.debug_bounds("mgmt-auth").is_some());
        assert!(ui.debug_bounds("mgmt-dashboard").is_none());

        cx.update(|cx| {
            app.update(cx, |app, cx| {
                app.settings.jwt_token = Some("test-token".into());
                app.mgmt.loaded = true;
                app.mgmt.info = Some(SubInfo {
                    balance: 350,
                    has_telegram: true,
                    keys: Some(vec![KeyInfo {
                        id: 7,
                        plan: "pro".into(),
                        status: "active".into(),
                        expires_at: "2099-01-01T00:00:00".into(),
                        name: Some("Test key".into()),
                        used_traffic: Some(5_000),
                        data_limit: Some(10_000),
                        sub_link: Some("https://example.com/sub".into()),
                        ..Default::default()
                    }]),
                });
                cx.notify();
            });
        });
        ui.run_until_parked();
        assert!(ui.debug_bounds("mgmt-dashboard").is_some());
        assert!(ui.debug_bounds("mgmt-key-7").is_some());

        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| {
                app.mgmt_open_dialog(MgmtDialog::TopUp, window, cx)
            });
        })
        .unwrap();
        ui.run_until_parked();
        assert!(ui.debug_bounds("mgmt-topup-panel").is_some());

        cx.update(|cx| app.update(cx, |app, cx| app.mgmt_close_dialog(cx)));
        ui.run_until_parked();
        assert!(ui.debug_bounds("mgmt-topup-panel").is_none());
    }

    #[gpui::test]
    fn slider_drag_ends_when_button_is_up(cx: &mut TestAppContext) {
        cx.update(|cx| gpui_kit::init(cx));
        let app = cx.update(|cx| cx.new(FlareVpnApp::new));

        app.update(cx, |app, cx| {
            app.slider_drag = Some(SliderDrag {
                key: "accent_hue",
                min: 0,
                max: 359,
            });
            // A release outside the window leaves the drag open until the next
            // move arrives without a held button.
            app.slider_moved(
                &gpui::MouseMoveEvent {
                    position: point(px(10.), px(10.)),
                    pressed_button: None,
                    modifiers: Modifiers::none(),
                },
                cx,
            );
            assert!(app.slider_drag.is_none());
        });
    }

    #[gpui::test]
    fn settings_navigation_stays_in_the_main_window(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let window = cx.open_window(size(px(370.), px(460.)), |_, cx| FlareVpnApp::new(cx));
        let app = window.root(cx).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            app.update(cx, |app, cx| app.open_settings(None, window, cx));
        })
        .unwrap();
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();

        let click = |ui: &mut VisualTestContext, selector| {
            let position = ui.debug_bounds(selector).expect(selector).center();
            ui.simulate_click(position, Modifiers::none());
            ui.run_until_parked();
        };
        assert_eq!(cx.windows().len(), 1);
        click(&mut ui, "settings-tab-Ping");
        cx.read(|cx| assert_eq!(app.read(cx).active_tab, Tab::Ping));
        let dropdown = ui.debug_bounds("settings-dropdown-ping-style").unwrap();
        ui.simulate_event(gpui::ScrollEvent {
            position: point(px(200.), px(360.)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(330.) - dropdown.center().y)),
            ..Default::default()
        });
        ui.run_until_parked();
        click(&mut ui, "settings-dropdown-ping-style");
        cx.read(|cx| assert!(app.read(cx).settings_menu.is_some()));

        ui.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.read(|cx| {
            let app = app.read(cx);
            assert!(app.settings_menu.is_none());
            assert!(app.settings_open);
        });
        click(&mut ui, "settings-tab-Subscriptions");
        cx.read(|cx| {
            let app = app.read(cx);
            assert_eq!(app.active_tab, Tab::Subscriptions);
            assert!(app.slider_tracks["update_timeout"].get().size.width > px(90.));
        });
        click(&mut ui, "settings-back");
        cx.read(|cx| assert!(!app.read(cx).settings_open));
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui::test]
    fn reopens_main_window_after_closing_to_tray(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_quit_mode(QuitMode::Explicit));
        let window = cx.open_window(size(px(900.), px(640.)), |_, cx| FlareVpnApp::new(cx));
        let app = window.root(cx).unwrap();
        cx.update_window(window.into(), |_, window, _| {
            window.remove_window();
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 0);

        cx.update(|cx| FlareVpnApp::open_window(cx, app.clone()));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui::test]
    fn deletes_hovered_profile_on_delete_key(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(true);
        });
        let window = cx.open_window(size(px(866.), px(530.)), |_, cx| {
            let mut app = FlareVpnApp::new(cx);
            let profiles = vec![
                Profile {
                    id: "first-profile".into(),
                    name: "First".into(),
                    ..Default::default()
                },
                Profile {
                    id: "second-profile".into(),
                    name: "Second".into(),
                    ..Default::default()
                },
            ];
            app.selected_profile = Some("first-profile".into());
            app.expanded_subscriptions.insert("local".into());
            app.subscriptions = vec![Subscription {
                id: "local".into(),
                name: "Local".into(),
                url_or_base64: VIRTUAL_SOURCE.into(),
                profiles,
                ..Default::default()
            }];
            app
        });
        let app = window.root(cx).unwrap();
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();

        let first_pos = ui
            .debug_bounds("profile-row-first-profile")
            .expect("first profile row bounds")
            .center();
        ui.simulate_mouse_move(first_pos, None, Modifiers::none());
        ui.run_until_parked();
        cx.read(|cx| {
            assert_eq!(
                app.read(cx).hovered_profile.as_deref(),
                Some("first-profile")
            );
        });

        ui.simulate_keystrokes("ctrl-delete");
        ui.run_until_parked();
        cx.read(|cx| assert_eq!(app.read(cx).subscriptions[0].profiles.len(), 2));

        cx.update_window(window.into(), |_, window, cx| {
            app.read(cx)
                .input("profile_search")
                .clone()
                .update(cx, |state, cx| state.focus(window, cx));
        })
        .unwrap();
        ui.run_until_parked();
        ui.simulate_keystrokes("delete");
        ui.run_until_parked();
        cx.read(|cx| assert_eq!(app.read(cx).subscriptions[0].profiles.len(), 2));

        cx.update_window(window.into(), |_, window, cx| {
            let focus = app.read(cx).home_focus.clone();
            focus.focus(window, cx);
        })
        .unwrap();
        ui.run_until_parked();
        ui.simulate_keystrokes("delete");
        ui.run_until_parked();
        cx.read(|cx| {
            let app = app.read(cx);
            assert_eq!(app.subscriptions[0].profiles.len(), 1);
            assert_eq!(app.subscriptions[0].profiles[0].id, "second-profile");
            assert_eq!(app.hovered_profile.as_deref(), Some("second-profile"));
            assert!(app.selected_profile.is_none());
            assert_eq!(app.status, VpnStatus::Disconnected);
        });

        ui.simulate_keystrokes("delete");
        ui.run_until_parked();
        cx.read(|cx| {
            let app = app.read(cx);
            assert!(app.subscriptions[0].profiles.is_empty());
            assert!(app.hovered_profile.is_none());
        });
    }
}
