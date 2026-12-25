//! In-app updates from GitHub Releases.
//!
//! Flow: the app checks `/repos/{repo}/releases/latest` in a background thread, compares the tag
//! with its own version, selects the asset for this platform (AppImage, standalone Linux binary or
//! Windows .exe), downloads it to the data folder, verifies size + magic + optional GitHub SHA-256
//! digest, then spawns the downloaded binary as a tiny helper:
//!
//! ```text
//! Sol-<version>-<platform> --sol-apply-update <install target> <downloaded file> --launch
//! ```
//!
//! The helper waits (retrying) until it can atomically replace the install target, relaunches it
//! and exits; the old process exits right after spawning the helper. No uninstall/reinstall.

use std::cmp::Ordering;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Version of the running binary.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Fallback repository used when neither `SOL_UPDATE_REPO` nor a build-time repository is set.
pub const DEFAULT_REPO: &str = "anomalyco/sol";
/// First argument that switches Sol from the GUI into updater-helper mode.
pub const HELPER_FLAG: &str = "--sol-apply-update";
const HELPER_ENV: &str = "SOL_APPIMAGE_HELPER";

pub fn user_agent() -> String {
    format!("Sol/{CURRENT_VERSION}")
}

/// Repository checked for releases: runtime `SOL_UPDATE_REPO` (`owner/name`), else the value baked
/// in at build time by CI (`SOL_UPDATE_REPO${{ github.repository }}`), else [`DEFAULT_REPO`].
pub fn default_repo() -> String {
    std::env::var("SOL_UPDATE_REPO")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            option_env!("SOL_UPDATE_REPO")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_REPO.to_string())
}

/// GitHub API base URL; override with `SOL_UPDATE_API` (used by tests / mirrors).
pub fn api_base() -> String {
    std::env::var("SOL_UPDATE_API")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://api.github.com".to_string())
}

/// Folder where downloaded update files are staged.
pub fn updates_dir() -> PathBuf {
    rune::dirs::AppDirs::new("sol")
        .map(|dirs| dirs.data().join("updates"))
        .unwrap_or_else(|| std::env::temp_dir().join("sol-updates"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    LinuxAppImage,
    LinuxBinary,
    WindowsExe,
}

impl Platform {
    pub fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Platform::WindowsExe
        }
        #[cfg(target_os = "linux")]
        {
            if appimage_path().is_some() {
                Platform::LinuxAppImage
            } else {
                Platform::LinuxBinary
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            Platform::LinuxBinary
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Platform::LinuxAppImage => "Linux AppImage",
            Platform::LinuxBinary => "Linux binary",
            Platform::WindowsExe => "Windows executable",
        }
    }
}

/// The AppImage file when Sol was launched from one (`APPIMAGE` is set by the AppImage runtime).
pub fn appimage_path() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("APPIMAGE")?);
    (path.is_absolute() && path.is_file()).then_some(path)
}

/// A release version: `v0.2.0`, `1.2.3`, `0.3.0-beta.1`. A pre-release sorts before the same
/// numeric release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: bool,
}

impl Version {
    pub fn parse(input: &str) -> Option<Self> {
        let s = input.trim().trim_start_matches(['v', 'V']);
        let s = s.split('+').next().unwrap_or(s);
        let (core, prerelease) = match s.split_once('-') {
            Some((core, _)) => (core, true),
            None => (s, false),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next().unwrap_or("0").parse().ok()?;
        let patch = parts.next().unwrap_or("0").parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Version {
            major,
            minor,
            patch,
            prerelease,
        })
    }

    fn rank(self) -> (u64, u64, u64, u8) {
        (
            self.major,
            self.minor,
            self.patch,
            u8::from(!self.prerelease),
        )
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.rank().cmp(&other.rank())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A newer release of Sol with the asset that matches this installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    /// Release tag, e.g. `v0.2.0`.
    pub tag: String,
    /// Version without the leading `v`, e.g. `0.2.0`.
    pub version: String,
    /// Release page on GitHub.
    pub html_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    /// Optional GitHub asset digest (`sha256:…`).
    pub asset_digest: Option<String>,
    pub platform: Platform,
    /// File replaced by the helper when installing: the AppImage, current exe, etc.
    pub install_target: PathBuf,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// Does a release asset belong to this platform?
pub fn asset_matches(name: &str, platform: Platform) -> bool {
    match platform {
        Platform::LinuxAppImage => name.starts_with("Sol-") && name.ends_with("-x86_64.AppImage"),
        Platform::LinuxBinary => name.starts_with("Sol-") && name.ends_with("-x86_64-linux"),
        Platform::WindowsExe => {
            (name.starts_with("Sol-") && name.ends_with("-Windows-x64.exe")) || name == "Sol.exe"
        }
    }
}

fn http_agent(timeout: Duration) -> ureq::Agent {
    let builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout(timeout);
    // On Linux/macOS ureq's compiled-in rustls connector is used by default. On Windows the
    // native-tls (Schannel) backend must be attached explicitly, otherwise ureq has no TLS
    // connector and every HTTPS request fails with "no TLS backend is configured".
    #[cfg(target_os = "windows")]
    let builder = match ureq::native_tls::TlsConnector::new() {
        Ok(connector) => builder.tls_connector(std::sync::Arc::new(connector)),
        Err(_) => builder,
    };
    builder.build()
}

/// Checks the latest GitHub release. `Ok(None)` means Sol is up to date; `Ok(Some(info))` means a
/// newer compatible release exists. Safe to call from a worker thread.
pub fn check_latest(
    api_base: &str,
    repo: &str,
    current_version: &str,
    platform: Platform,
) -> Result<Option<UpdateInfo>, String> {
    let url = format!(
        "{}/repos/{}/releases/latest",
        api_base.trim_end_matches('/'),
        repo.trim_matches('/')
    );
    let agent = http_agent(Duration::from_secs(30));
    let response = match agent
        .get(&url)
        .set("User-Agent", &user_agent())
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::Status(404, _)) => {
            return Err(format!("No GitHub releases found for {repo}."));
        }
        Err(ureq::Error::Status(code, _)) => {
            return Err(format!("GitHub returned HTTP {code}."));
        }
        Err(ureq::Error::Transport(transport)) => {
            return Err(format!("Couldn't reach GitHub: {transport}"));
        }
    };
    let body = response
        .into_string()
        .map_err(|e| format!("Couldn't read GitHub response: {e}"))?;
    let release: GhRelease =
        serde_json::from_str(&body).map_err(|e| format!("Unexpected GitHub response: {e}"))?;
    let Some(latest) = Version::parse(&release.tag_name) else {
        return Err(format!(
            "Release tag '{}' is not a version.",
            release.tag_name
        ));
    };
    let Some(current) = Version::parse(current_version) else {
        return Err(format!(
            "Built-in version '{current_version}' is not a version."
        ));
    };
    if latest <= current {
        return Ok(None);
    }
    let Some(asset) = release
        .assets
        .iter()
        .find(|a| asset_matches(&a.name, platform))
    else {
        return Err(format!(
            "Release {} has no {} download ({repo}).",
            release.tag_name,
            platform.label()
        ));
    };
    let install_target = match platform {
        Platform::LinuxAppImage => appimage_path()
            .ok_or_else(|| "Sol is not running from an AppImage file.".to_string())?,
        _ => std::env::current_exe()
            .map_err(|e| format!("Couldn't locate the Sol executable: {e}"))?,
    };
    Ok(Some(UpdateInfo {
        version: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        tag: release.tag_name.clone(),
        html_url: release.html_url.clone(),
        asset_name: asset.name.clone(),
        asset_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
        asset_digest: asset.digest.clone(),
        platform,
        install_target,
    }))
}

/// Safe local file name for a downloaded asset.
pub fn download_path(dir: &Path, asset_name: &str) -> PathBuf {
    let mut safe: String = asset_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() || safe.starts_with('.') {
        safe = format!("update-{safe}");
    }
    dir.join(safe)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Checks a downloaded payload: non-empty, expected size, executable magic and (when GitHub
/// provides one) the `sha256:…` digest.
pub fn verify_download(bytes: &[u8], info: &UpdateInfo) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("Downloaded update is empty.".into());
    }
    if info.asset_size > 0 && bytes.len() as u64 != info.asset_size {
        return Err(format!(
            "Download size mismatch: expected {} bytes, got {}.",
            info.asset_size,
            bytes.len()
        ));
    }
    let magic_ok = match info.platform {
        Platform::WindowsExe => bytes.starts_with(b"MZ"),
        Platform::LinuxAppImage | Platform::LinuxBinary => bytes.starts_with(b"\x7fELF"),
    };
    if !magic_ok {
        return Err("Downloaded update is not an executable for this platform.".into());
    }
    if let Some(expected) = info
        .asset_digest
        .as_deref()
        .and_then(|d| d.trim().strip_prefix("sha256:"))
    {
        let actual = sha256_hex(bytes);
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err("Downloaded update failed its SHA-256 checksum.".into());
        }
    }
    Ok(())
}

/// Downloads, verifies and atomically stores a release asset at `dest`.
pub fn download_asset(info: &UpdateInfo, dest: &Path) -> Result<(), String> {
    let agent = http_agent(Duration::from_secs(300));
    let response = agent
        .get(&info.asset_url)
        .set("User-Agent", &user_agent())
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("Download failed: HTTP {code}."),
            ureq::Error::Transport(transport) => format!("Download failed: {transport}"),
        })?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(512 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Download failed: {e}"))?;
    verify_download(&bytes, info)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Couldn't create {}: {e}", parent.display()))?;
    }
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "update".to_string());
    let tmp = dest.with_file_name(format!(".{name}.part"));
    fs::write(&tmp, &bytes).map_err(|e| format!("Couldn't write {}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Couldn't make {} executable: {e}", tmp.display()))?;
    }
    fs::rename(&tmp, dest).map_err(|e| format!("Couldn't store {}: {e}", dest.display()))?;
    Ok(())
}

// ----- updater helper (runs from the downloaded new binary) --------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperRequest {
    pub target: PathBuf,
    pub source: PathBuf,
    pub launch: bool,
}

pub fn helper_args(target: &Path, source: &Path, launch: bool) -> Vec<OsString> {
    let mut args = vec![
        OsString::from(HELPER_FLAG),
        target.as_os_str().to_os_string(),
        source.as_os_str().to_os_string(),
    ];
    if launch {
        args.push(OsString::from("--launch"));
    }
    args
}

pub fn parse_helper_args(args: impl IntoIterator<Item = OsString>) -> Option<HelperRequest> {
    let args: Vec<OsString> = args.into_iter().collect();
    if args.len() < 3 || args.len() > 4 || args.first()?.to_str()? != HELPER_FLAG {
        return None;
    }
    let launch = match args.get(3) {
        None => false,
        Some(flag) if flag == "--launch" => true,
        Some(_) => return None,
    };
    Some(HelperRequest {
        target: PathBuf::from(&args[1]),
        source: PathBuf::from(&args[2]),
        launch,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperPlan {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub envs: Vec<(String, String)>,
}

/// Command-line plan for spawning the downloaded binary as updater helper. AppImages are started
/// with `APPIMAGE_EXTRACT_AND_RUN=1` when extraction mode is not already requested, so the helper
/// works even without FUSE; the helper removes that helper-only variable when relaunching.
pub fn helper_plan_for(
    source: &Path,
    target: &Path,
    platform: Platform,
    extract_and_run_set: bool,
) -> HelperPlan {
    let mut envs = Vec::new();
    if platform == Platform::LinuxAppImage && !extract_and_run_set {
        envs.push(("APPIMAGE_EXTRACT_AND_RUN".to_string(), "1".to_string()));
        envs.push((HELPER_ENV.to_string(), "1".to_string()));
    }
    HelperPlan {
        program: source.to_path_buf(),
        args: helper_args(target, source, true),
        envs,
    }
}

pub fn helper_plan(source: &Path, target: &Path, platform: Platform) -> HelperPlan {
    helper_plan_for(
        source,
        target,
        platform,
        std::env::var_os("APPIMAGE_EXTRACT_AND_RUN").is_some(),
    )
}

/// Spawns the downloaded binary in helper mode. On success the caller should exit so the helper
/// can replace the executable and relaunch Sol.
pub fn spawn_helper(info: &UpdateInfo, source: &Path) -> Result<(), String> {
    if !source.is_file() {
        return Err("Downloaded update file is missing.".into());
    }
    let plan = helper_plan(source, &info.install_target, info.platform);
    let mut cmd = Command::new(&plan.program);
    cmd.args(&plan.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (key, value) in &plan.envs {
        cmd.env(key, value);
    }
    cmd.spawn()
        .map_err(|e| format!("Couldn't start the update helper: {e}"))?;
    Ok(())
}

/// Returns `Some(exit code)` when Sol was started as the updater helper.
pub fn run_helper_if_requested() -> Option<i32> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.first().and_then(|a| a.to_str()) != Some(HELPER_FLAG) {
        return None;
    }
    let Some(request) = parse_helper_args(args) else {
        eprintln!("sol: invalid {HELPER_FLAG} arguments");
        return Some(2);
    };
    Some(run_helper(&request))
}

/// Replaces `target` with `source` (retrying on Windows while the old process exits), then
/// optionally relaunches `target`.
pub fn run_helper(request: &HelperRequest) -> i32 {
    if let Err(err) = replace_file_retrying(&request.target, &request.source) {
        eprintln!("sol updater: {err}");
        return 1;
    }
    if request.launch {
        let mut cmd = Command::new(&request.target);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if std::env::var_os(HELPER_ENV).is_some() {
            cmd.env_remove("APPIMAGE_EXTRACT_AND_RUN");
            cmd.env_remove(HELPER_ENV);
        }
        if let Err(err) = cmd.spawn() {
            eprintln!(
                "sol updater: couldn't relaunch {}: {err}",
                request.target.display()
            );
            return 1;
        }
    }
    if request.source != request.target {
        let _ = fs::remove_file(&request.source);
    }
    0
}

fn replace_file_retrying(target: &Path, source: &Path) -> Result<(), String> {
    if !source.is_file() {
        return Err(format!("downloaded update {} is missing", source.display()));
    }
    let Some(parent) = target.parent() else {
        return Err(format!("{} has no parent folder", target.display()));
    };
    let tmp = parent.join(format!(".sol-update-{}.tmp", std::process::id()));
    let mut last_error = String::from("unknown error");
    for attempt in 0..100 {
        let result = (|| -> std::io::Result<()> {
            let _ = fs::remove_file(&tmp);
            fs::copy(source, &tmp)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
            }
            fs::rename(&tmp, target)?;
            Ok(())
        })();
        match result {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_error = err.to_string();
                let _ = fs::remove_file(&tmp);
            }
        }
        if attempt < 99 {
            // On Windows the old process may still hold the exe for a moment after spawning us.
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Err(format!(
        "couldn't replace {}: {last_error}",
        target.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(platform: Platform, bytes: &[u8], digest: bool) -> UpdateInfo {
        UpdateInfo {
            tag: "v0.2.0".into(),
            version: "0.2.0".into(),
            html_url: "https://github.com/test/sol/releases/tag/v0.2.0".into(),
            asset_name: "Sol-0.2.0-x86_64-linux".into(),
            asset_url: "http://127.0.0.1:9/asset".into(),
            asset_size: bytes.len() as u64,
            asset_digest: digest.then(|| format!("sha256:{}", sha256_hex(bytes))),
            platform,
            install_target: PathBuf::from("/tmp/sol"),
        }
    }

    #[test]
    fn version_parsing_and_ordering() {
        let v = |s| Version::parse(s);
        assert_eq!(
            v("v0.2.0"),
            Some(Version {
                major: 0,
                minor: 2,
                patch: 0,
                prerelease: false
            })
        );
        assert_eq!(
            v("0.2").map(|x| (x.major, x.minor, x.patch)),
            Some((0, 2, 0))
        );
        assert!(v("0.2.0") > v("0.1.9"));
        assert!(v("v1.0.0") > v("0.99.99"));
        assert!(
            v("v0.2.0") > v("0.2.0-beta.1"),
            "release beats its pre-release"
        );
        assert!(v("0.2.0-beta.1") > v("0.1.9"));
        assert_eq!(v("0.1.0"), v("v0.1.0"));
        assert!(v("latest").is_none());
        assert!(v("1.2.3.4").is_none());
        assert!(v("").is_none());
        assert!(v("1.x.0").is_none());
    }

    #[test]
    fn assets_match_platform_naming() {
        assert!(asset_matches(
            "Sol-0.2.0-x86_64.AppImage",
            Platform::LinuxAppImage
        ));
        assert!(!asset_matches(
            "Sol-0.2.0-x86_64-linux",
            Platform::LinuxAppImage
        ));
        assert!(asset_matches(
            "Sol-0.2.0-x86_64-linux",
            Platform::LinuxBinary
        ));
        assert!(!asset_matches(
            "Sol-0.2.0-x86_64.AppImage",
            Platform::LinuxBinary
        ));
        assert!(asset_matches(
            "Sol-0.2.0-Windows-x64.exe",
            Platform::WindowsExe
        ));
        assert!(
            asset_matches("Sol.exe", Platform::WindowsExe),
            "legacy release asset name"
        );
        assert!(!asset_matches(
            "Sol-0.2.0-Windows-x64.zip",
            Platform::WindowsExe
        ));
    }

    #[test]
    fn download_path_is_sanitized() {
        let dir = Path::new("/tmp/updates");
        assert_eq!(
            download_path(dir, "Sol-0.2.0-x86_64.AppImage"),
            dir.join("Sol-0.2.0-x86_64.AppImage")
        );
        assert_eq!(
            download_path(dir, "../../etc/passwd"),
            dir.join("update-.._.._etc_passwd")
        );
        assert_eq!(download_path(dir, "..hidden"), dir.join("update-..hidden"));
        assert_eq!(download_path(dir, ""), dir.join("update-"));
    }

    #[test]
    fn verify_checks_size_magic_and_digest() {
        let elf = b"\x7fELF-rest-of-file";
        let good = info(Platform::LinuxBinary, elf, true);
        assert!(verify_download(elf, &good).is_ok());
        let mut wrong_magic = good.clone();
        wrong_magic.asset_size = 0;
        assert!(
            verify_download(b"MZ-windows", &wrong_magic)
                .unwrap_err()
                .contains("executable")
        );
        assert!(
            verify_download(elf, &info(Platform::LinuxBinary, b"longer-than-elf", false)).is_err()
        );
        let mut bad_digest = good.clone();
        bad_digest.asset_digest = Some(format!("sha256:{}", "0".repeat(64)));
        assert!(
            verify_download(elf, &bad_digest)
                .unwrap_err()
                .contains("checksum")
        );
        let mut no_digest = good.clone();
        no_digest.asset_digest = None;
        assert!(
            verify_download(elf, &no_digest).is_ok(),
            "magic + size suffice without a digest"
        );
        assert!(verify_download(&[], &info(Platform::WindowsExe, b"", false)).is_err());
        let win = b"MZ-win";
        assert!(verify_download(win, &info(Platform::WindowsExe, win, true)).is_ok());
        assert!(
            verify_download(b"\x7fELF", &info(Platform::WindowsExe, b"\x7fELF", false)).is_err()
        );
    }

    #[test]
    fn helper_args_round_trip() {
        let args = helper_args(
            Path::new("/home/sam/.local/bin/sol"),
            Path::new("/home/sam/.local/share/sol/updates/Sol-0.2.0-x86_64-linux"),
            true,
        );
        let parsed = parse_helper_args(args.clone()).unwrap();
        assert_eq!(parsed.target, PathBuf::from("/home/sam/.local/bin/sol"));
        assert_eq!(
            parsed.source,
            PathBuf::from("/home/sam/.local/share/sol/updates/Sol-0.2.0-x86_64-linux")
        );
        assert!(parsed.launch);
        assert!(
            !parse_helper_args(helper_args(Path::new("/t"), Path::new("/s"), false))
                .unwrap()
                .launch
        );
        assert!(parse_helper_args([OsString::from("--other")]).is_none());
        assert!(parse_helper_args(args[..2].to_vec()).is_none());
    }

    #[test]
    fn helper_plan_uses_the_downloaded_binary_and_extracts_appimages() {
        let source = Path::new("/home/sam/.local/share/sol/updates/Sol-0.2.0-x86_64.AppImage");
        let target = Path::new("/home/sam/Apps/Sol-0.1.0-x86_64.AppImage");
        let plan = helper_plan_for(source, target, Platform::LinuxAppImage, false);
        assert_eq!(plan.program, source);
        assert_eq!(plan.args[0], OsString::from(HELPER_FLAG));
        assert_eq!(plan.args[1], OsString::from(target.as_os_str()));
        assert_eq!(plan.args[2], OsString::from(source.as_os_str()));
        assert_eq!(plan.args[3], OsString::from("--launch"));
        assert!(
            plan.envs
                .iter()
                .any(|(k, v)| k == "APPIMAGE_EXTRACT_AND_RUN" && v == "1")
        );

        let plan = helper_plan_for(source, target, Platform::LinuxAppImage, true);
        assert!(
            plan.envs.is_empty(),
            "no helper-only env when extract-and-run was already set"
        );

        let plan = helper_plan_for(
            Path::new("/tmp/Sol-0.2.0-Windows-x64.exe"),
            Path::new("/tmp/Sol.exe"),
            Platform::WindowsExe,
            false,
        );
        assert!(plan.envs.is_empty());
        assert_eq!(
            plan.program,
            PathBuf::from("/tmp/Sol-0.2.0-Windows-x64.exe")
        );
    }

    #[test]
    fn helper_replaces_target_in_place_and_keeps_it_executable() {
        let dir = std::env::temp_dir().join(format!("sol-helper-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("sol");
        let source = dir.join("Sol-0.2.0-x86_64-linux");
        fs::write(&target, b"old binary").unwrap();
        fs::write(&source, b"new binary").unwrap();

        let request = HelperRequest {
            target: target.clone(),
            source: source.clone(),
            launch: false,
        };
        assert_eq!(run_helper(&request), 0);
        assert_eq!(fs::read(&target).unwrap(), b"new binary");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target).unwrap().permissions().mode();
            assert_ne!(mode & 0o111, 0, "updated binary must stay executable");
        }
        assert!(
            !source.exists(),
            "staged download is cleaned up after install"
        );
        assert!(
            !dir.join(format!(".sol-update-{}.tmp", std::process::id()))
                .exists()
        );

        let missing = HelperRequest {
            target: target.clone(),
            source: dir.join("nope"),
            launch: false,
        };
        assert_eq!(run_helper(&missing), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_native_tls_connector_builds_for_https_updates() {
        let connector = ureq::native_tls::TlsConnector::new();
        assert!(
            connector.is_ok(),
            "Windows Schannel TLS connector must be available for HTTPS update checks"
        );
        let _agent = http_agent(Duration::from_secs(1));
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
