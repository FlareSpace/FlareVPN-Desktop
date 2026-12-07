use std::sync::mpsc::{self, Sender};

use futures::channel::mpsc::UnboundedSender;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Open,
    ToggleConnection,
    Quit,
}

#[derive(Clone, Copy, Debug)]
pub struct Labels {
    pub open: &'static str,
    pub connect: &'static str,
    pub disconnect: &'static str,
    pub quit: &'static str,
}

struct Update {
    connected: bool,
}

pub struct TrayHandle {
    updates: Sender<Update>,
}

impl TrayHandle {
    pub fn set_connected(&self, connected: bool) {
        let _ = self.updates.send(Update { connected });
    }
}

pub fn start(labels: Labels, connected: bool, commands: UnboundedSender<Command>) -> TrayHandle {
    let (updates, receiver) = mpsc::channel();
    platform::start(labels, connected, commands, receiver);
    TrayHandle { updates }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::sync::mpsc::Receiver;

    use futures::channel::mpsc::UnboundedSender;
    use image::GenericImageView as _;
    use ksni::{blocking::TrayMethods as _, menu::StandardItem, MenuItem, Status};

    use super::{Command, Labels, Update};

    struct StatusTray {
        labels: Labels,
        connected: bool,
        commands: UnboundedSender<Command>,
        icons: Vec<ksni::Icon>,
    }

    impl ksni::Tray for StatusTray {
        fn id(&self) -> String {
            "flarevpn-obsidian".to_string()
        }

        fn title(&self) -> String {
            "Flare VPN".to_string()
        }

        fn status(&self) -> Status {
            Status::Active
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.icons.clone()
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip {
                title: "Flare VPN".to_string(),
                description: self.labels.open.to_string(),
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.commands.unbounded_send(Command::Open);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let open = self.commands.clone();
            let toggle = self.commands.clone();
            let quit = self.commands.clone();

            vec![
                StandardItem {
                    label: self.labels.open.to_string(),
                    activate: Box::new(move |_| {
                        let _ = open.unbounded_send(Command::Open);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: if self.connected {
                        self.labels.disconnect
                    } else {
                        self.labels.connect
                    }
                    .to_string(),
                    activate: Box::new(move |_| {
                        let _ = toggle.unbounded_send(Command::ToggleConnection);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: self.labels.quit.to_string(),
                    activate: Box::new(move |_| {
                        let _ = quit.unbounded_send(Command::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    pub fn start(
        labels: Labels,
        connected: bool,
        commands: UnboundedSender<Command>,
        updates: Receiver<Update>,
    ) {
        let icons = icons();
        let _ = std::thread::Builder::new()
            .name("flarevpn-tray".to_string())
            .spawn(move || {
                let tray = StatusTray {
                    labels,
                    connected,
                    commands,
                    icons,
                };
                let Ok(handle) = tray.spawn() else {
                    return;
                };
                while let Ok(update) = updates.recv() {
                    handle.update(|tray| tray.connected = update.connected);
                }
            });
    }

    fn icons() -> Vec<ksni::Icon> {
        let Ok(image) = image::load_from_memory(include_bytes!("../assets/icons/app.png")) else {
            return Vec::new();
        };
        [22u32, 32, 64]
            .into_iter()
            .map(|size| {
                let resized = image.resize(size, size, image::imageops::FilterType::Lanczos3);
                let (width, height) = resized.dimensions();
                let mut data = resized.into_rgba8().into_vec();
                for pixel in data.chunks_exact_mut(4) {
                    pixel.rotate_right(1);
                }
                ksni::Icon {
                    width: width as i32,
                    height: height as i32,
                    data,
                }
            })
            .collect()
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    use futures::channel::mpsc::UnboundedSender;
    use image::GenericImageView as _;
    use tray_icon::{
        menu::{Menu, MenuEvent, MenuItem},
        Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };

    use super::{Command, Labels, Update};

    const OPEN_ID: &str = "flarevpn-open";
    const TOGGLE_ID: &str = "flarevpn-toggle";
    const QUIT_ID: &str = "flarevpn-quit";

    pub fn start(
        labels: Labels,
        connected: bool,
        commands: UnboundedSender<Command>,
        updates: Receiver<Update>,
    ) {
        let _ = std::thread::Builder::new()
            .name("flarevpn-tray".to_string())
            .spawn(move || {
                let menu = Menu::new();
                let open = MenuItem::with_id(OPEN_ID, labels.open, true, None);
                let toggle =
                    MenuItem::with_id(TOGGLE_ID, toggle_label(labels, connected), true, None);
                let quit = MenuItem::with_id(QUIT_ID, labels.quit, true, None);
                if menu.append_items(&[&open, &toggle, &quit]).is_err() {
                    return;
                }
                let Ok(icon) = icon() else {
                    return;
                };
                let Ok(_tray) = TrayIconBuilder::new()
                    .with_menu(Box::new(menu))
                    .with_icon(icon)
                    .with_tooltip("Flare VPN")
                    .with_menu_on_left_click(false)
                    .build()
                else {
                    return;
                };
                let mut connected = connected;

                loop {
                    pump_messages();

                    while let Ok(event) = MenuEvent::receiver().try_recv() {
                        match event.id.as_ref() {
                            OPEN_ID => {
                                let _ = commands.unbounded_send(Command::Open);
                            }
                            TOGGLE_ID => {
                                let _ = commands.unbounded_send(Command::ToggleConnection);
                            }
                            QUIT_ID => {
                                let _ = commands.unbounded_send(Command::Quit);
                            }
                            _ => {}
                        }
                    }
                    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let _ = commands.unbounded_send(Command::Open);
                        }
                    }
                    while let Ok(update) = updates.try_recv() {
                        if update.connected != connected {
                            connected = update.connected;
                            toggle.set_text(toggle_label(labels, connected));
                        }
                    }

                    std::thread::sleep(Duration::from_millis(16));
                }
            });
    }

    fn toggle_label(labels: Labels, connected: bool) -> &'static str {
        if connected {
            labels.disconnect
        } else {
            labels.connect
        }
    }

    fn icon() -> Result<Icon, tray_icon::BadIcon> {
        let image = image::load_from_memory(include_bytes!("../assets/icons/app.png"))
            .expect("bundled tray icon");
        let resized = image.resize(32, 32, image::imageops::FilterType::Lanczos3);
        let (width, height) = resized.dimensions();
        Icon::from_rgba(resized.into_rgba8().into_vec(), width, height)
    }

    fn pump_messages() {
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod platform {
    use std::sync::mpsc::Receiver;

    use futures::channel::mpsc::UnboundedSender;

    use super::{Command, Labels, Update};

    pub fn start(
        _labels: Labels,
        _connected: bool,
        _commands: UnboundedSender<Command>,
        _updates: Receiver<Update>,
    ) {
    }
}
