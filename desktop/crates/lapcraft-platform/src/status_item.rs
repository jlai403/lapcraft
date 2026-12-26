use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuAction {
    Connect,
    Disconnect,
    CaptureLap,
    CancelCapture,
    OpenWindow,
    Quit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConnectionMenuState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Capturing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MenuState {
    pub ps5_configured: bool,
    pub connection: ConnectionMenuState,
    pub capture_eligible: bool,
    pub pending_capture: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuEntry {
    pub label: &'static str,
    pub action: Option<MenuAction>,
    pub enabled: bool,
}

impl MenuState {
    pub fn title(&self) -> &'static str {
        match self.connection {
            ConnectionMenuState::Disconnected => "LapCraft disconnected",
            ConnectionMenuState::Connecting => "LapCraft connecting",
            ConnectionMenuState::Connected => "LapCraft connected",
            ConnectionMenuState::Capturing => "LapCraft capturing",
        }
    }

    pub fn menu_entries(&self) -> Vec<MenuEntry> {
        let mut entries = Vec::with_capacity(5);
        if !self.ps5_configured {
            entries.push(MenuEntry {
                label: "Set the PS5 address in LapCraft",
                action: None,
                enabled: false,
            });
            if self.connection != ConnectionMenuState::Disconnected {
                entries.push(MenuEntry {
                    label: "Disconnect",
                    action: Some(MenuAction::Disconnect),
                    enabled: true,
                });
                if self.pending_capture {
                    entries.push(MenuEntry {
                        label: "Cancel capture",
                        action: Some(MenuAction::CancelCapture),
                        enabled: true,
                    });
                }
            }
            entries.push(MenuEntry {
                label: "Open LapCraft",
                action: Some(MenuAction::OpenWindow),
                enabled: true,
            });
            entries.push(MenuEntry {
                label: "Quit",
                action: Some(MenuAction::Quit),
                enabled: true,
            });
            return entries;
        }
        if self.connection == ConnectionMenuState::Disconnected {
            entries.push(MenuEntry {
                label: "Connect",
                action: Some(MenuAction::Connect),
                enabled: true,
            });
        } else {
            entries.push(MenuEntry {
                label: "Disconnect",
                action: Some(MenuAction::Disconnect),
                enabled: true,
            });
        }
        if self.pending_capture {
            entries.push(MenuEntry {
                label: "Cancel capture",
                action: Some(MenuAction::CancelCapture),
                enabled: true,
            });
        } else {
            entries.push(MenuEntry {
                label: "Capture this lap",
                action: Some(MenuAction::CaptureLap),
                enabled: self.capture_eligible,
            });
        }
        entries.push(MenuEntry {
            label: "Open LapCraft",
            action: Some(MenuAction::OpenWindow),
            enabled: true,
        });
        entries.push(MenuEntry {
            label: "Quit",
            action: Some(MenuAction::Quit),
            enabled: true,
        });
        entries
    }
}

pub type StatusHandler = Arc<dyn Fn(MenuAction) + Send + Sync>;

pub trait StatusItem: Send + Sync {
    fn update(&self, state: &MenuState);
    fn set_handler(&self, handler: StatusHandler);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnavailableStatusItem;

impl UnavailableStatusItem {
    pub fn new() -> Self {
        Self
    }
}

impl StatusItem for UnavailableStatusItem {
    fn update(&self, _state: &MenuState) {}

    fn set_handler(&self, _handler: StatusHandler) {}
}

pub fn system_status_item() -> Arc<dyn StatusItem> {
    #[cfg(target_os = "macos")]
    {
        if let Some(item) = system::SystemStatusItem::new() {
            return Arc::new(item);
        }
    }
    Arc::new(UnavailableStatusItem)
}

#[cfg(target_os = "macos")]
pub use system::SystemStatusItem;

#[cfg(target_os = "macos")]
mod system {
    use std::sync::Mutex;

    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
    };
    use objc2_foundation::{NSInteger, NSObject, NSObjectProtocol, NSString};

    use super::{MenuAction, MenuState, StatusHandler, StatusItem};

    struct StatusMenuTargetIvars {
        handler: Mutex<Option<StatusHandler>>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = StatusMenuTargetIvars]
        struct StatusMenuTarget;

        unsafe impl NSObjectProtocol for StatusMenuTarget {}

        impl StatusMenuTarget {
            #[unsafe(method(menuItemSelected:))]
            fn menu_item_selected(&self, sender: &NSMenuItem) {
                let Some(action) = action_from_tag(sender.tag()) else {
                    return;
                };
                let handler = self
                    .ivars()
                    .handler
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone();
                if let Some(handler) = handler {
                    handler(action);
                }
            }
        }
    );

    impl StatusMenuTarget {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(StatusMenuTargetIvars {
                handler: Mutex::new(None),
            });
            unsafe { msg_send![super(this), init] }
        }

        fn set_handler(&self, handler: StatusHandler) {
            *self
                .ivars()
                .handler
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(handler);
        }
    }

    pub struct SystemStatusItem {
        item: Retained<NSStatusItem>,
        menu: Retained<NSMenu>,
        target: Retained<StatusMenuTarget>,
    }

    unsafe impl Send for SystemStatusItem {}
    unsafe impl Sync for SystemStatusItem {}

    impl SystemStatusItem {
        pub fn new() -> Option<Self> {
            let mtm = MainThreadMarker::new()?;
            Some(Self::new_on_main(mtm))
        }

        fn new_on_main(mtm: MainThreadMarker) -> Self {
            let item =
                NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
            let menu = NSMenu::new(mtm);
            menu.setAutoenablesItems(false);
            item.setMenu(Some(&menu));
            let target = StatusMenuTarget::new(mtm);
            let status_item = Self { item, menu, target };
            status_item.update_on_main(mtm, &MenuState::default());
            status_item
        }

        fn update_on_main(&self, mtm: MainThreadMarker, state: &MenuState) {
            if let Some(button) = self.item.button(mtm) {
                button.setTitle(&NSString::from_str(state.title()));
            }
            self.menu.removeAllItems();
            for entry in state.menu_entries() {
                let title = NSString::from_str(entry.label);
                let key_equivalent = NSString::from_str("");
                let selector = entry.action.map(|_| sel!(menuItemSelected:));
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &title,
                        selector,
                        &key_equivalent,
                    )
                };
                item.setEnabled(entry.enabled);
                if let Some(action) = entry.action {
                    item.setTag(action_tag(action));
                    let target_view: &StatusMenuTarget = &self.target;
                    let target: &AnyObject = target_view.as_ref();
                    unsafe {
                        item.setTarget(Some(target));
                    }
                }
                self.menu.addItem(&item);
            }
        }
    }

    impl StatusItem for SystemStatusItem {
        fn update(&self, state: &MenuState) {
            if let Some(mtm) = MainThreadMarker::new() {
                self.update_on_main(mtm, state);
            }
        }

        fn set_handler(&self, handler: StatusHandler) {
            if MainThreadMarker::new().is_some() {
                self.target.set_handler(handler);
            }
        }
    }

    fn action_tag(action: MenuAction) -> NSInteger {
        match action {
            MenuAction::Connect => 1,
            MenuAction::Disconnect => 2,
            MenuAction::CaptureLap => 3,
            MenuAction::CancelCapture => 4,
            MenuAction::OpenWindow => 5,
            MenuAction::Quit => 6,
        }
    }

    fn action_from_tag(tag: NSInteger) -> Option<MenuAction> {
        match tag {
            1 => Some(MenuAction::Connect),
            2 => Some(MenuAction::Disconnect),
            3 => Some(MenuAction::CaptureLap),
            4 => Some(MenuAction::CancelCapture),
            5 => Some(MenuAction::OpenWindow),
            6 => Some(MenuAction::Quit),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ConnectionMenuState, MenuAction, MenuState, StatusItem, UnavailableStatusItem};

    #[test]
    fn titles_cover_each_connection_state() {
        assert_eq!(
            menu_state(ConnectionMenuState::Disconnected).title(),
            "LapCraft disconnected"
        );
        assert_eq!(
            menu_state(ConnectionMenuState::Connecting).title(),
            "LapCraft connecting"
        );
        assert_eq!(
            menu_state(ConnectionMenuState::Connected).title(),
            "LapCraft connected"
        );
        assert_eq!(
            menu_state(ConnectionMenuState::Capturing).title(),
            "LapCraft capturing"
        );
    }

    #[test]
    fn menu_entries_offer_connect_and_capture_when_eligible() {
        let entries = MenuState {
            ps5_configured: true,
            connection: ConnectionMenuState::Connected,
            capture_eligible: true,
            pending_capture: false,
        }
        .menu_entries();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].label, "Disconnect");
        assert_eq!(entries[0].action, Some(MenuAction::Disconnect));
        assert_eq!(entries[1].label, "Capture this lap");
        assert_eq!(entries[1].action, Some(MenuAction::CaptureLap));
        assert!(entries[1].enabled);
        assert_eq!(entries[2].label, "Open LapCraft");
        assert_eq!(entries[2].action, Some(MenuAction::OpenWindow));
        assert_eq!(entries[3].label, "Quit");
        assert_eq!(entries[3].action, Some(MenuAction::Quit));
    }

    #[test]
    fn menu_entries_disconnect_and_cancel_pending_capture() {
        let entries = MenuState {
            ps5_configured: true,
            connection: ConnectionMenuState::Capturing,
            capture_eligible: false,
            pending_capture: true,
        }
        .menu_entries();
        assert_eq!(entries[0].label, "Disconnect");
        assert_eq!(entries[1].label, "Cancel capture");
        assert_eq!(entries[1].action, Some(MenuAction::CancelCapture));
        assert!(entries[1].enabled);
    }

    #[test]
    fn menu_entries_connect_when_disconnected_and_disable_capture_when_ineligible() {
        let entries = MenuState {
            ps5_configured: true,
            connection: ConnectionMenuState::Disconnected,
            capture_eligible: false,
            pending_capture: false,
        }
        .menu_entries();
        assert_eq!(entries[0].label, "Connect");
        assert_eq!(entries[0].action, Some(MenuAction::Connect));
        assert_eq!(entries[1].label, "Capture this lap");
        assert!(!entries[1].enabled);
    }

    #[test]
    fn menu_entries_guide_to_settings_when_ps5_address_is_unset() {
        let entries = MenuState {
            ps5_configured: false,
            connection: ConnectionMenuState::Disconnected,
            capture_eligible: false,
            pending_capture: false,
        }
        .menu_entries();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].label, "Set the PS5 address in LapCraft");
        assert_eq!(entries[0].action, None);
        assert!(!entries[0].enabled);
        assert_eq!(entries[1].label, "Open LapCraft");
        assert_eq!(entries[2].label, "Quit");
    }

    #[test]
    fn menu_entries_keep_disconnect_and_cancel_when_address_unset_but_active() {
        for connection in [
            ConnectionMenuState::Connecting,
            ConnectionMenuState::Connected,
        ] {
            let entries = MenuState {
                ps5_configured: false,
                connection,
                capture_eligible: false,
                pending_capture: false,
            }
            .menu_entries();
            assert_eq!(entries.len(), 4);
            assert_eq!(entries[0].label, "Set the PS5 address in LapCraft");
            assert_eq!(entries[1].label, "Disconnect");
            assert_eq!(entries[1].action, Some(MenuAction::Disconnect));
            assert!(entries[1].enabled);
            assert_eq!(entries[2].label, "Open LapCraft");
            assert_eq!(entries[3].label, "Quit");
        }

        let capturing = MenuState {
            ps5_configured: false,
            connection: ConnectionMenuState::Capturing,
            capture_eligible: false,
            pending_capture: true,
        }
        .menu_entries();
        assert_eq!(capturing.len(), 5);
        assert_eq!(capturing[0].label, "Set the PS5 address in LapCraft");
        assert_eq!(capturing[1].label, "Disconnect");
        assert_eq!(capturing[1].action, Some(MenuAction::Disconnect));
        assert_eq!(capturing[2].label, "Cancel capture");
        assert_eq!(capturing[2].action, Some(MenuAction::CancelCapture));
        assert!(capturing[2].enabled);
        assert_eq!(capturing[3].label, "Open LapCraft");
        assert_eq!(capturing[4].label, "Quit");
    }

    #[test]
    fn unavailable_status_item_ignores_updates_and_handlers() {
        let item = UnavailableStatusItem::new();
        item.set_handler(std::sync::Arc::new(|_| {}));
        for connection in [
            ConnectionMenuState::Disconnected,
            ConnectionMenuState::Connecting,
            ConnectionMenuState::Connected,
            ConnectionMenuState::Capturing,
        ] {
            item.update(&menu_state(connection));
        }
    }

    fn menu_state(connection: ConnectionMenuState) -> MenuState {
        MenuState {
            ps5_configured: true,
            connection,
            capture_eligible: false,
            pending_capture: false,
        }
    }
}
