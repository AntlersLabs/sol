//! Background operation: system tray icon, its menu commands and best-effort desktop
//! notifications for alarms. Real sessions create the tray in `State::setup_images`; headless
//! runs and tests never touch D-Bus or the desktop shell.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Waker};

/// Stable application id for the tray item (`Id` on Linux, accessibility id on macOS).
pub const TRAY_ID: &str = "sol";
pub const MENU_OPEN: &str = "open";
pub const MENU_MUTE: &str = "mute";
pub const MENU_QUIT: &str = "quit";

/// Commands sent from the tray's callback thread to the app (drained in `State::poll`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    /// Primary click on the tray icon; carries an XDG activation token on Wayland when present.
    Open {
        token: Option<String>,
    },
    ToggleMute,
    Quit,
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
            MENU_MUTE => Some(TrayCommand::ToggleMute),
            MENU_QUIT => Some(TrayCommand::Quit),
            _ => None,
        },
        TrayEvent::HostChanged(shown) => Some(TrayCommand::HostShown(*shown)),
        _ => None,
    }
}

/// The tray context menu: open the window, mute/unmute alarm sounds, quit completely.
pub fn menu(muted: bool) -> Vec<TrayItem> {
    vec![
        TrayItem::Action {
            id: MENU_OPEN.to_string(),
            label: "Open Sol".to_string(),
            enabled: true,
        },
        TrayItem::Check {
            id: MENU_MUTE.to_string(),
            label: "Mute alarm sounds".to_string(),
            enabled: true,
            checked: muted,
        },
        TrayItem::Separator,
        TrayItem::Action {
            id: MENU_QUIT.to_string(),
            label: "Quit Sol".to_string(),
            enabled: true,
        },
    ]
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
        .menu(menu(false));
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

/// Escapes text for an XML text node / attribute value.
pub fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Toast XML shown by Windows notifications (kept pure so it can be tested anywhere).
pub fn toast_xml(title: &str, body: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        xml_escape(title),
        xml_escape(body)
    )
}

/// Best-effort desktop notification. Never blocks or fails the caller: if the platform's
/// notification tool is missing or unavailable it is simply skipped.
pub fn notify(urgency: &str, title: &str, body: &str) {
    platform_notify(urgency, title, body);
}

/// Critical alarm notification shown when an alarm rings.
pub fn notify_alarm(title: &str, body: &str) {
    notify("critical", title, body);
}

/// Normal background hint (for example "Sol is still running in the tray").
pub fn notify_info(title: &str, body: &str) {
    notify("normal", title, body);
}

#[cfg(target_os = "linux")]
fn platform_notify(urgency: &str, title: &str, body: &str) {
    use std::process::{Command, Stdio};
    let _ = Command::new("notify-send")
        .args([
            "--app-name=Sol",
            "--icon=sol",
            &format!("--urgency={urgency}"),
            title,
            body,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(target_os = "windows")]
fn platform_notify(_urgency: &str, title: &str, body: &str) {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let xml = toast_xml(title, body).replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='SilentlyContinue'; \
         [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType=WindowsRuntime] | Out-Null; \
         $x = New-Object Windows.Data.Xml.Dom.XmlDocument; \
         $x.LoadXml('{xml}'); \
         $t = New-Object Windows.UI.Notifications.ToastNotification $x; \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Sol').Show($t)"
    );
    let _ = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn platform_notify(_urgency: &str, _title: &str, _body: &str) {}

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
            command_for_event(&TrayEvent::Menu(MENU_MUTE.into())),
            Some(TrayCommand::ToggleMute)
        );
        assert_eq!(
            command_for_event(&TrayEvent::Menu(MENU_QUIT.into())),
            Some(TrayCommand::Quit)
        );
        assert_eq!(
            command_for_event(&TrayEvent::HostChanged(true)),
            Some(TrayCommand::HostShown(true))
        );
        assert_eq!(command_for_event(&TrayEvent::Menu("other".into())), None);
        assert_eq!(command_for_event(&TrayEvent::MenuOpened), None);
    }

    #[test]
    fn tray_menu_has_open_mute_and_quit_and_reflects_mute() {
        for muted in [false, true] {
            let items = menu(muted);
            assert_eq!(items.len(), 4);
            match &items[0] {
                TrayItem::Action { id, label, enabled } => {
                    assert_eq!(id, MENU_OPEN);
                    assert_eq!(label, "Open Sol");
                    assert!(*enabled);
                }
                other => panic!("expected Open action, got {other:?}"),
            }
            match &items[1] {
                TrayItem::Check {
                    id,
                    label,
                    enabled,
                    checked,
                } => {
                    assert_eq!(id, MENU_MUTE);
                    assert_eq!(label, "Mute alarm sounds");
                    assert!(*enabled);
                    assert_eq!(*checked, muted);
                }
                other => panic!("expected Mute check, got {other:?}"),
            }
            assert!(matches!(items[2], TrayItem::Separator));
            match &items[3] {
                TrayItem::Action { id, label, .. } => {
                    assert_eq!(id, MENU_QUIT);
                    assert_eq!(label, "Quit Sol");
                }
                other => panic!("expected Quit action, got {other:?}"),
            }
        }
    }

    #[test]
    fn notification_text_is_xml_escaped() {
        assert_eq!(
            xml_escape("Tea & <biscuits> \"now\" 'hot'"),
            "Tea &amp; &lt;biscuits&gt; &quot;now&quot; &apos;hot&apos;"
        );
        let xml = toast_xml("Sol alarm · 09:30", "Dentist & check-up");
        assert!(xml.contains("<text>Sol alarm · 09:30</text>"));
        assert!(xml.contains("<text>Dentist &amp; check-up</text>"));
        assert!(xml.starts_with("<toast>") && xml.ends_with("</toast>"));
    }
}
