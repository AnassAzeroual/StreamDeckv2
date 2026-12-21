//! Native tray icon: open/hide the window, live status and quit.

use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
};

/// Actions produced by polling tray events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    /// Show/focus the server window.
    Open,
    /// Quit the app and stop the server.
    Quit,
}

/// The live tray icon plus the menu items we update.
pub struct TrayState {
    _icon: TrayIcon,
    status: MenuItem,
    open_id: MenuId,
    quit_id: MenuId,
    last_status: String,
}

impl TrayState {
    /// Build the tray icon. Returns `None` when the platform tray is
    /// unavailable; the app still works as a regular window.
    #[must_use]
    pub fn new(rgba: Vec<u8>, width: u32, height: u32) -> Option<Self> {
        let icon = match tray_icon::Icon::from_rgba(rgba, width, height) {
            Ok(icon) => icon,
            Err(error) => {
                tracing::warn!(%error, "could not decode tray icon");
                return None;
            }
        };
        let menu = Menu::new();
        let status = MenuItem::new("StreamDeck Server", false, None);
        let open = MenuItem::new("Open StreamDeck Server", true, None);
        let quit = MenuItem::new("Quit", true, None);
        let separator = PredefinedMenuItem::separator();
        if let Err(error) = menu
            .append(&status)
            .and_then(|()| menu.append(&separator))
            .and_then(|()| menu.append(&open))
            .and_then(|()| menu.append(&PredefinedMenuItem::separator()))
            .and_then(|()| menu.append(&quit))
        {
            tracing::warn!(%error, "could not build the tray menu");
            return None;
        }
        let icon = match TrayIconBuilder::new()
            .with_tooltip("StreamDeck Server")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            // Left click should open/restore the window, right click opens the menu.
            .with_menu_on_left_click(false)
            .build()
        {
            Ok(icon) => icon,
            Err(error) => {
                tracing::warn!(%error, "could not create the tray icon");
                return None;
            }
        };
        let last_status = "StreamDeck Server".to_owned();
        Some(Self {
            _icon: icon,
            status,
            open_id: open.id().clone(),
            quit_id: quit.id().clone(),
            last_status,
        })
    }

    /// Poll pending menu/tray events (called from the eframe logic hook).
    #[must_use]
    pub fn poll(&mut self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => actions.push(TrayAction::Open),
                _ => {}
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.open_id {
                actions.push(TrayAction::Open);
            } else if event.id == self.quit_id {
                actions.push(TrayAction::Quit);
            }
        }
        actions
    }

    /// Update the tray tooltip and the first (disabled) menu row.
    pub fn set_status(&mut self, text: &str) {
        if self.last_status == text {
            return;
        }
        self.last_status = text.to_owned();
        self.status.set_text(text);
        let _ = self._icon.set_tooltip(Some(text));
    }
}
