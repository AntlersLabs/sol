//! Background operation: system tray icon, its menu commands and actionable desktop
//! notifications (with Snooze / Dismiss buttons) for alarms. Real sessions register the
//! notification identity and tray in `State::setup_images`; headless runs and tests never touch
//! D-Bus, the Windows registry or the desktop shell.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Waker};
use rune_notify::{Click, Identity, Notification, Urgency};

/// Stable application id for the tray item (`Id` on Linux, accessibility id on macOS).
pub const TRAY_ID: &str = "sol";
pub const MENU_OPEN: &str = "open";
pub const MENU_CAPTURE: &str = "capture";
pub const MENU_MUTE: &str = "mute";
pub const MENU_QUIT: &str = "quit";
pub const MENU_SNOOZE: &str = "snooze";
pub const MENU_DISMISS: &str = "dismiss";

/// Notification identity on Windows (AppUserModelID) and Linux app name/id.
pub const NOTIFY_ID: &str = "AntlersLabs.Sol";
/// Activation scheme for notification clicks (Windows protocol activation via rune-notify).
pub const NOTIFY_SCHEME: &str = "sol";
/// Id of the single active alarm notification (posting again replaces it, remove closes it).
pub const ALARM_NOTIFICATION_ID: &str = "sol-alarm";
pub const INFO_NOTIFICATION_ID: &str = "sol-info";
/// Button action ids on the alarm notification.
pub const ACTION_SNOOZE: &str = "snooze";
pub const ACTION_DISMISS: &str = "dismiss";
pub const ACTION_COMPLETE: &str = "complete";
pub const TODO_NOTIFICATION_PREFIX: &str = "sol-todo-";
pub const SHARED_TODO_NOTIFICATION_PREFIX: &str = "sol-shared-todo-";

/// Commands sent from the tray's callback thread (and notification clicks) to the app, drained
/// in `State::poll`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    /// Primary click on the tray icon; carries an XDG activation token on Wayland when present.
    Open {
        token: Option<String>,
    },
    QuickCapture,
    ToggleMute,
    Quit,
    /// Snooze / dismiss the currently ringing alarm from the tray menu or notification.
    SnoozeAlarm,
    DismissAlarm,
    /// Whether a desktop tray host is currently displaying the icon.
    HostShown(bool),
}

/// Maps a Rune tray event to an app command. Unknown events/ids are ignored.
pub fn command_for_event(event: &TrayEvent) -> Option<TrayCommand> {
    match event {
        TrayEvent::Activate { token } => Some(TrayCommand::Open {
            token: token.clone(),
        }),
        TrayEvent::Menu(id) => match id.as_str() {
            MENU_OPEN => Some(TrayCommand::Open { token: None }),
            MENU_CAPTURE => Some(TrayCommand::QuickCapture),
            MENU_MUTE => Some(TrayCommand::ToggleMute),
            MENU_QUIT => Some(TrayCommand::Quit),
            MENU_SNOOZE => Some(TrayCommand::SnoozeAlarm),
            MENU_DISMISS => Some(TrayCommand::DismissAlarm),
            _ => None,
        },
        TrayEvent::HostChanged(shown) => Some(TrayCommand::HostShown(*shown)),
        _ => None,
    }
}

/// The tray context menu. While an alarm is ringing, Snooze 5 min and Dismiss alarm appear at
/// the top so they are available from the system tray even without opening the window.
pub fn menu(muted: bool, ringing: bool) -> Vec<TrayItem> {
    let mut items = Vec::new();
    if ringing {
        items.push(TrayItem::Action {
            id: MENU_SNOOZE.to_string(),
            label: "Snooze 5 min".to_string(),
            enabled: true,
        });
        items.push(TrayItem::Action {
            id: MENU_DISMISS.to_string(),
            label: "Dismiss alarm".to_string(),
            enabled: true,
        });
        items.push(TrayItem::Separator);
    }
    items.push(TrayItem::Action {
        id: MENU_OPEN.to_string(),
        label: "Open Sol".to_string(),
        enabled: true,
    });
    items.push(TrayItem::Action {
        id: MENU_CAPTURE.to_string(),
        label: "Quick capture…".to_string(),
        enabled: true,
    });
    items.push(TrayItem::Check {
        id: MENU_MUTE.to_string(),
        label: "Mute alarm sounds".to_string(),
        enabled: true,
        checked: muted,
    });
    items.push(TrayItem::Separator);
    items.push(TrayItem::Action {
        id: MENU_QUIT.to_string(),
        label: "Quit Sol".to_string(),
        enabled: true,
    });
    items
}

/// The SOL logo as a tray bitmap (embedded PNG, decoded through Rune's tray icon support).
pub fn icon() -> TrayIcon {
    let png: &[u8] = include_bytes!("../assets/icons/sol-64.png");
    match TrayIcon::from_png_resized(png, 64) {
        Ok(icon) => icon,
        // Fallback if PNG decoding is unavailable: a solid blue tile so the tray still exists.
        Err(_) => {
            let mut rgba = Vec::with_capacity(32 * 32 * 4);
            for _ in 0..(32 * 32) {
                rgba.extend_from_slice(&[0x2f, 0x6f, 0xd8, 0xff]);
            }
            TrayIcon::rgba(32, 32, rgba)
        }
    }
}

/// Creates the tray icon and a channel of its commands. Any tray event wakes the app through
/// `waker` so `poll` drains the channel even while the window is hidden.
pub fn spawn(waker: Waker) -> Result<(Tray, Receiver<TrayCommand>), String> {
    let (sender, receiver) = mpsc::channel();
    let sender = Arc::new(Mutex::new(sender));
    let callback_sender = Arc::clone(&sender);
    let spec = TraySpec::new(TRAY_ID, "Sol", icon())
        .tooltip("Sol — alarms keep running in the background")
        .icon_name("sol")
        .menu(menu(false, false));
    let tray = Tray::new(spec, move |event| {
        let Some(command) = command_for_event(&event) else {
            return;
        };
        if let Ok(sender) = callback_sender.lock() {
            let _ = sender.send(command);
        }
        waker();
    })
    .map_err(|err| err.to_string())?;
    Ok((tray, receiver))
}

// ----- actionable system notifications (rune-notify) --------------------------------------

static NOTIFY_REGISTERED: AtomicBool = AtomicBool::new(false);
static PENDING_CLICKS: Mutex<Vec<Click>> = Mutex::new(Vec::new());
static NOTIFY_WAKER: Mutex<Option<Waker>> = Mutex::new(None);

/// Location of `sol.ico` for Windows toast branding: next to the installed exe, or the source
/// tree during development.
fn notification_icon_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for name in ["Sol.ico", "sol.ico", "assets/icons/sol.ico"] {
            let path = dir.join(name);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let dev = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons/sol.ico");
    dev.is_file().then_some(dev)
}

fn queue_click(click: Click) {
    if let Ok(mut pending) = PENDING_CLICKS.lock() {
        pending.push(click);
    }
    let waker = NOTIFY_WAKER.lock().ok().and_then(|slot| slot.clone());
    if let Some(waker) = waker {
        waker();
    }
}

/// Installs the notification click handler and registers Sol's notification identity
/// (Windows: AppUserModelID + `sol://` protocol activation for clicks when Sol isn't running;
/// Linux: app name/icon/desktop-entry). Call once in real sessions before the app runs.
pub fn init_notifications() -> Result<(), String> {
    if rune::is_headless() {
        return Ok(());
    }
    rune_notify::prepare();
    rune_notify::on_click(queue_click);
    let mut identity = Identity::new(NOTIFY_ID, "Sol")
        .icon_name("sol")
        .activation(NOTIFY_SCHEME);
    if let Some(icon) = notification_icon_path() {
        identity = identity.icon(icon);
    }
    let result = rune_notify::register(&identity);
    if result.is_ok() {
        NOTIFY_REGISTERED.store(true, Ordering::Relaxed);
    }
    result
}

/// Waker used by notification clicks to run `poll` even while the window is hidden.
pub fn set_notification_waker(waker: Waker) {
    if let Ok(mut slot) = NOTIFY_WAKER.lock() {
        *slot = Some(waker);
    }
}

/// Queues a click parsed from a protocol link (Windows `on_open_url`).
pub fn deliver_click(click: Click) {
    queue_click(click);
}

/// Takes every notification click queued since the last poll.
pub fn drain_clicks() -> Vec<Click> {
    PENDING_CLICKS
        .lock()
        .map(|mut pending| std::mem::take(&mut *pending))
        .unwrap_or_default()
}

/// Posts the alarm notification with **Snooze 5 min** and **Dismiss** buttons. It replaces any
/// earlier alarm notification and stays in Notification Center until acted on or removed.
pub fn show_alarm_notification(title: &str, body: &str) -> bool {
    if !NOTIFY_REGISTERED.load(Ordering::Relaxed) {
        return false;
    }
    let notification = Notification::new(ALARM_NOTIFICATION_ID, title)
        .body(body)
        .action(ACTION_SNOOZE, "Snooze 5 min")
        .action(ACTION_DISMISS, "Dismiss")
        .urgency(Urgency::Critical)
        .group("sol-alarm")
        .sound(false);
    rune_notify::post(&notification)
}

/// Posts an actionable reminder for one to-do (Complete / Snooze 10 min).
pub fn show_todo_notification(todo_id: u64, title: &str, body: &str) -> bool {
    if !NOTIFY_REGISTERED.load(Ordering::Relaxed) {
        return false;
    }
    let id = format!("{TODO_NOTIFICATION_PREFIX}{todo_id}");
    let notification = Notification::new(&id, title)
        .body(body)
        .action(ACTION_COMPLETE, "Complete")
        .action(ACTION_SNOOZE, "Snooze 10 min")
        .urgency(Urgency::Normal)
        .group("sol-todo")
        .sound(false);
    rune_notify::post(&notification)
}

/// Removes a to-do reminder notification once it has been acted on.
pub fn close_todo_notification(todo_id: u64) {
    if NOTIFY_REGISTERED.load(Ordering::Relaxed) {
        let id = format!("{TODO_NOTIFICATION_PREFIX}{todo_id}");
        rune_notify::remove(&[id.as_str()]);
    }
}

/// Posts an actionable reminder for a shared to-do (Complete / Snooze 10 min).
pub fn show_shared_todo_notification(
    owner_user_id: i64,
    todo_id: &str,
    title: &str,
    body: &str,
) -> bool {
    if !NOTIFY_REGISTERED.load(Ordering::Relaxed) {
        return false;
    }
    let id = format!("{SHARED_TODO_NOTIFICATION_PREFIX}{owner_user_id}:{todo_id}");
    let notification = Notification::new(&id, title)
        .body(body)
        .action(ACTION_COMPLETE, "Complete")
        .action(ACTION_SNOOZE, "Snooze 10 min")
        .urgency(Urgency::Normal)
        .group("sol-shared-todo")
        .sound(false);
    rune_notify::post(&notification)
}

/// Removes a shared to-do reminder notification once it has been acted on.
pub fn close_shared_todo_notification(owner_user_id: i64, todo_id: &str) {
    if NOTIFY_REGISTERED.load(Ordering::Relaxed) {
        let id = format!("{SHARED_TODO_NOTIFICATION_PREFIX}{owner_user_id}:{todo_id}");
        rune_notify::remove(&[id.as_str()]);
    }
}

/// Removes the ringing alarm notification (after Snooze / Dismiss or when the ring ends).
pub fn close_alarm_notification() {
    if NOTIFY_REGISTERED.load(Ordering::Relaxed) {
        rune_notify::remove(&[ALARM_NOTIFICATION_ID]);
    }
}

/// Small background hint notification (for example "Sol is still running in the tray").
pub fn notify_info(title: &str, body: &str) {
    if !NOTIFY_REGISTERED.load(Ordering::Relaxed) {
        return;
    }
    let notification = Notification::new(INFO_NOTIFICATION_ID, title)
        .body(body)
        .urgency(Urgency::Normal)
        .group("sol-info")
        .sound(false)
        .expires_after(std::time::Duration::from_secs(6));
    let _ = rune_notify::post(&notification);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_events_map_to_app_commands() {
        assert_eq!(
            command_for_event(&TrayEvent::Activate {
                token: Some("tok".into())
            }),
            Some(TrayCommand::Open {
                token: Some("tok".into())
            })
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(MENU_OPEN.into())),
            Some(TrayCommand::Open { token: None })
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(MENU_CAPTURE.into())),
            Some(TrayCommand::QuickCapture)
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(MENU_MUTE.into())),
            Some(TrayCommand::ToggleMute)
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(MENU_QUIT.into())),
            Some(TrayCommand::Quit)
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(MENU_SNOOZE.into())),
            Some(TrayCommand::SnoozeAlarm)
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(MENU_DISMISS.into())),
            Some(TrayCommand::DismissAlarm)
        );
        assert_eq!(
            command_for_event(&TrayEvent::HostChanged(true)),
            Some(TrayCommand::HostShown(true))
        );
        assert_eq!(command_for_event(&TrayEvent::Menu("other".into())), None);
        assert_eq!(command_for_event(&TrayEvent::MenuOpened), None);
    }

    #[test]
    fn tray_menu_has_open_mute_and_quit_and_reflects_alarm_and_mute() {
        for muted in [false, true] {
            let items = menu(muted, false);
            assert_eq!(items.len(), 5);
            assert!(
                matches!(&items[0], TrayItem::Action { id, label, .. } if id == MENU_OPEN && label == "Open Sol")
            );
            assert!(
                matches!(&items[1], TrayItem::Action { id, label, .. } if id == MENU_CAPTURE && label == "Quick capture…")
            );
            assert!(
                matches!(&items[2], TrayItem::Check { id, checked, .. } if id == MENU_MUTE && *checked == muted)
            );
            assert!(matches!(items[3], TrayItem::Separator));
            assert!(
                matches!(&items[4], TrayItem::Action { id, label, .. } if id == MENU_QUIT && label == "Quit Sol")
            );
        }
        let ringing = menu(false, true);
        assert_eq!(ringing.len(), 8);
        assert!(
            matches!(&ringing[0], TrayItem::Action { id, label, .. } if id == MENU_SNOOZE && label == "Snooze 5 min")
        );
        assert!(
            matches!(&ringing[1], TrayItem::Action { id, label, .. } if id == MENU_DISMISS && label == "Dismiss alarm")
        );
        assert!(matches!(ringing[2], TrayItem::Separator));
        assert!(matches!(&ringing[3], TrayItem::Action { id, .. } if id == MENU_OPEN));
        assert!(matches!(&ringing[4], TrayItem::Action { id, .. } if id == MENU_CAPTURE));
        assert!(matches!(&ringing[6], TrayItem::Separator));
        assert!(matches!(&ringing[7], TrayItem::Action { id, .. } if id == MENU_QUIT));
    }

    #[test]
    fn protocol_links_parse_to_snooze_and_dismiss_clicks() {
        for (action, expected) in [(ACTION_SNOOZE, "snooze"), (ACTION_DISMISS, "dismiss")] {
            let url = format!(
                "sol://notification/{ALARM_NOTIFICATION_ID}?rune.action={action}&rune.id={ALARM_NOTIFICATION_ID}"
            );
            let click = rune_notify::click_from_url_with_scheme(&url, NOTIFY_SCHEME)
                .expect("valid Sol notification protocol link");
            assert_eq!(click.id, ALARM_NOTIFICATION_ID);
            assert_eq!(click.action(), Some(expected));
        }
        assert!(
            rune_notify::click_from_url_with_scheme("https://example.com/x", NOTIFY_SCHEME)
                .is_none()
        );
        assert!(rune_notify::click_from_url_with_scheme("sol://other/1", NOTIFY_SCHEME).is_none());
    }
}
