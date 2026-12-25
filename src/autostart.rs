//! Launch-at-sign-in management for Sol.
//!
//! - **Windows:** a per-user string value `Sol` under
//!   `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run`, containing the quoted executable path.
//!   Windows launches every value in that key when the user signs in; no administrator rights are
//!   needed and the entry is visible in Task Manager → Startup apps.
//! - **Linux:** a freedesktop autostart entry at `$XDG_CONFIG_HOME/autostart/sol.desktop`
//!   (default `~/.config/autostart/sol.desktop`).
//!
//! Both mechanisms are per-user, reversible, and only touched by real interactive sessions —
//! headless snapshots, scripted runs and tests never write OS startup state.

use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Sol";
/// File name of the Linux autostart entry.
pub const LINUX_FILE_NAME: &str = "sol.desktop";

#[cfg(windows)]
const WINDOWS_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const WINDOWS_VALUE: &str = "Sol";

/// Enables or disables opening Sol at sign-in for the current user, using the given executable.
pub fn apply(enabled: bool, exe: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        apply_windows(enabled, exe)
    }
    #[cfg(target_os = "linux")]
    {
        apply_linux(enabled, exe)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (enabled, exe);
        Err("Opening at startup is only supported on Windows and Linux.".into())
    }
}

/// The path that should be registered for "open at startup": when Sol runs from an AppImage,
/// the AppImage file itself (its temporary mount disappears), otherwise the current executable.
pub fn launch_target(current_exe: &Path, appimage: Option<&str>) -> PathBuf {
    if let Some(appimage) = appimage.map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(appimage);
        if path.is_absolute() && path.is_file() {
            return path;
        }
    }
    current_exe.to_path_buf()
}

/// Like [`apply`], using the currently running executable (or the AppImage wrapping it).
pub fn apply_current(enabled: bool) -> Result<(), String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("Couldn't locate the Sol executable: {e}"))?;
    let appimage = std::env::var("APPIMAGE").ok();
    let target = launch_target(&exe, appimage.as_deref());
    apply(enabled, &target)
}

/// The freedesktop autostart file for the current user. Honors `XDG_CONFIG_HOME` when it is an
/// absolute path, otherwise `$HOME/.config/autostart/sol.desktop`.
pub fn linux_autostart_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Some(xdg.join("autostart").join(LINUX_FILE_NAME));
    }
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)?;
    home.is_absolute()
        .then(|| home.join(".config").join("autostart").join(LINUX_FILE_NAME))
}

/// Quotes one `Exec` argument for a Desktop Entry file: double quotes with `\"`, `\``, `\$`
/// and `\\` escaped, and `%` doubled (the field-code escape).
pub fn desktop_exec_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for ch in arg.chars() {
        match ch {
            '%' => out.push_str("%%"),
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Contents of `sol.desktop`: starts Sol at login via XDG autostart.
pub fn desktop_entry(exe: &Path) -> String {
    let exec = desktop_exec_arg(&exe.to_string_lossy());
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Name=Sol\n\
Comment=Notes, to-dos and alarms\n\
Exec={exec}\n\
Terminal=false\n\
Hidden=false\n\
X-GNOME-Autostart-enabled=true\n"
    )
}

/// Writes or removes the Linux autostart entry at an explicit path (unit-testable).
pub fn apply_linux_at(enabled: bool, exe: &Path, path: &Path) -> Result<(), String> {
    if enabled {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Couldn't create {}: {e}", parent.display()))?;
        }
        std::fs::write(path, desktop_entry(exe))
            .map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
        Ok(())
    } else {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Couldn't remove {}: {e}", path.display())),
        }
    }
}

/// The command line Windows stores in the Run key: the executable in quotes so spaces survive.
pub fn windows_startup_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

#[cfg(target_os = "linux")]
fn apply_linux(enabled: bool, exe: &Path) -> Result<(), String> {
    let path = linux_autostart_path()
        .ok_or_else(|| "Couldn't find your config folder (HOME is not set).".to_string())?;
    apply_linux_at(enabled, exe, &path)
}

#[cfg(windows)]
fn apply_windows_at(
    subkey: &str,
    value_name: &str,
    enabled: bool,
    exe: &Path,
) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        let (run, _) = hkcu
            .create_subkey(subkey)
            .map_err(|e| format!("Couldn't open the Windows startup registry key: {e}"))?;
        run.set_value(value_name, &windows_startup_command(exe))
            .map_err(|e| format!("Couldn't add Sol to Windows startup apps: {e}"))?;
        Ok(())
    } else {
        let run = match hkcu.open_subkey_with_flags(subkey, KEY_SET_VALUE) {
            Ok(key) => key,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => {
                return Err(format!(
                    "Couldn't open the Windows startup registry key: {e}"
                ));
            }
        };
        match run.delete_value(value_name) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!(
                "Couldn't remove Sol from Windows startup apps: {e}"
            )),
        }
    }
}

#[cfg(windows)]
fn apply_windows(enabled: bool, exe: &Path) -> Result<(), String> {
    apply_windows_at(WINDOWS_RUN_KEY, WINDOWS_VALUE, enabled, exe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sol-autostart-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn desktop_exec_quoting_follows_the_spec() {
        assert_eq!(
            desktop_exec_arg("/usr/local/bin/sol"),
            "\"/usr/local/bin/sol\""
        );
        assert_eq!(desktop_exec_arg("/opt/Sol App/sol"), "\"/opt/Sol App/sol\"");
        assert_eq!(
            desktop_exec_arg("/opt/100%/sol$app"),
            "\"/opt/100%%/sol\\$app\""
        );
        assert_eq!(desktop_exec_arg("a\"b`c\\d"), "\"a\\\"b\\`c\\\\d\"");
    }

    #[test]
    fn desktop_entry_has_exec_and_autostart_keys() {
        let entry = desktop_entry(Path::new("/home/sam/.local/bin/sol"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("Type=Application\n"));
        assert!(entry.contains("Name=Sol\n"));
        assert!(entry.contains("Exec=\"/home/sam/.local/bin/sol\"\n"));
        assert!(entry.contains("Hidden=false\n"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true\n"));
        assert!(entry.ends_with('\n'));
        let spaced = desktop_entry(Path::new("/home/sam my/Apps/sol"));
        assert!(spaced.contains("Exec=\"/home/sam my/Apps/sol\"\n"));
    }

    #[test]
    fn linux_entry_enable_disable_roundtrip_is_idempotent() {
        let dir = temp_dir("linux");
        let path = dir.join("autostart").join(LINUX_FILE_NAME);
        let exe = Path::new("/home/sam/.local/bin/sol");

        apply_linux_at(true, exe, &path).unwrap();
        assert!(path.exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), desktop_entry(exe));
        apply_linux_at(true, exe, &path).unwrap(); // enabling twice is fine
        assert_eq!(std::fs::read_to_string(&path).unwrap(), desktop_entry(exe));

        apply_linux_at(false, exe, &path).unwrap();
        assert!(!path.exists());
        apply_linux_at(false, exe, &path).unwrap(); // disabling a missing entry is fine

        // A new executable path replaces the previous Exec line.
        apply_linux_at(true, exe, &path).unwrap();
        apply_linux_at(true, Path::new("/opt/Sol/sol"), &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("Exec=\"/opt/Sol/sol\"\n"));
        assert!(!text.contains(".local/bin/sol"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn launch_target_prefers_an_existing_appimage_file() {
        let dir = temp_dir("appimage");
        let appimage = dir.join("Sol-0.1.0-x86_64.AppImage");
        std::fs::write(&appimage, b"appimage").unwrap();
        let mounted = Path::new("/tmp/.mount_Sol123/usr/bin/sol");
        assert_eq!(launch_target(mounted, appimage.to_str()), appimage);
        // Missing, relative or empty APPIMAGE values fall back to the real executable.
        assert_eq!(
            launch_target(mounted, Some("/no/such/Sol.AppImage")),
            mounted.to_path_buf()
        );
        assert_eq!(
            launch_target(mounted, Some("relative/Sol.AppImage")),
            mounted.to_path_buf()
        );
        assert_eq!(launch_target(mounted, Some("  ")), mounted.to_path_buf());
        assert_eq!(launch_target(mounted, None), mounted.to_path_buf());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_startup_command_quotes_paths_with_spaces() {
        assert_eq!(
            windows_startup_command(Path::new(r"C:\Program Files\Sol\sol.exe")),
            r#""C:\Program Files\Sol\sol.exe""#
        );
        assert_eq!(
            windows_startup_command(Path::new(r"C:\sol\sol.exe")),
            r#""C:\sol\sol.exe""#
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_path_honors_absolute_xdg_config_home_and_falls_back_to_home() {
        // The resolver reads process env, so only assert the shape of whatever is set here:
        // either an absolute XDG_CONFIG_HOME/autostart/sol.desktop or HOME/.config/autostart/sol.desktop.
        let path = linux_autostart_path().expect("HOME or XDG_CONFIG_HOME is set in tests");
        assert!(path.is_absolute());
        assert!(path.ends_with("autostart/sol.desktop"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_run_key_roundtrip_in_an_isolated_test_subkey() {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;
        let subkey = format!(r"Software\Sol\AutostartTest-{}", std::process::id());
        let exe = Path::new(r"C:\Program Files\Sol\sol.exe");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(&subkey);

        apply_windows_at(&subkey, "Sol", true, exe).unwrap();
        {
            let key = hkcu.open_subkey(&subkey).unwrap();
            let stored: String = key.get_value("Sol").unwrap();
            assert_eq!(stored, r#""C:\Program Files\Sol\sol.exe""#);
        }
        apply_windows_at(&subkey, "Sol", true, exe).unwrap();
        apply_windows_at(&subkey, "Sol", false, exe).unwrap();
        {
            let key = hkcu.open_subkey(&subkey).unwrap();
            assert!(
                key.get_value::<String, _>("Sol").is_err(),
                "value must be gone after disabling"
            );
        }
        apply_windows_at(&subkey, "Sol", false, exe).unwrap();
        let _ = hkcu.delete_subkey_all(&subkey);
    }
}
