//! Auto-updates from GitHub Releases (macOS `.app` zip, Windows `.zip`).
//!
//! - `check_latest` asks GitHub for the newest release and picks this platform's download
//! - `download_release` streams it to a staging folder, verifying the size GitHub announced and
//!   that it really is a zip archive – a partial or broken file is never offered for install
//! - `install_and_restart` unpacks and checks the new build, then hands over to a small helper
//!   that waits for Syll to quit, swaps the files (keeping a backup that is restored if the swap
//!   fails) and starts the new version
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST_RELEASE_API: &str = "https://api.github.com/repos/edgar-kessler/syll/releases/latest";
/// Public page of the newest release (for manual downloads).
pub const RELEASES_PAGE: &str = "https://github.com/edgar-kessler/syll/releases/latest";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    Installing,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateState {
    pub status: UpdateStatus,
    pub version: String,
    pub download_url: String,
    /// Size GitHub announced for the download (0 = unknown).
    pub size: u64,
    pub progress: f32,
    pub staged_archive: Option<PathBuf>,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct ReleaseInfo {
    pub version: String,
    pub download_url: String,
    pub size: u64,
}

/// Expected GitHub Release asset name for the current platform (`None`: no automatic updates).
pub fn expected_asset_name() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("Syll-macOS-arm64.zip")
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        Some("Syll-Windows-x64.zip")
    } else {
        None
    }
}

/// Parses a semver string like `"v2.1.0"` or `"2.0.3"` into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` if `remote` is strictly newer than `current`.
pub fn is_newer(remote: &str, current: &str) -> bool {
    match (parse_semver(remote), parse_semver(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

fn agent(read_timeout: Duration) -> ureq::Agent {
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(12))
        .timeout_read(read_timeout)
        .user_agent(&format!("Syll/{CURRENT_VERSION}"));
    if let Ok(tls) = native_tls::TlsConnector::new() {
        builder = builder.tls_connector(std::sync::Arc::new(tls));
    }
    builder.build()
}

/// Picks this platform's download out of a GitHub release JSON. `Ok(None)` = already current.
pub fn release_from_json(json: &serde_json::Value) -> Result<Option<ReleaseInfo>, String> {
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or("The release information is incomplete.")?;
    if !is_newer(tag, CURRENT_VERSION) {
        return Ok(None);
    }
    let Some(wanted) = expected_asset_name() else {
        return Ok(None);
    };
    let asset = json
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| {
            assets.iter().find(|asset| {
                asset
                    .get("name")
                    .and_then(|n| n.as_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(wanted))
            })
        })
        .ok_or_else(|| {
            format!(
                "Version {} is still being built – try again soon.",
                tag.trim_start_matches('v')
            )
        })?;
    let url = asset
        .get("browser_download_url")
        .and_then(|u| u.as_str())
        .filter(|u| u.starts_with("https://"))
        .ok_or("The release download link is missing.")?;
    Ok(Some(ReleaseInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        download_url: url.to_string(),
        size: asset.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
    }))
}

/// Queries GitHub Releases for the latest Syll version.
pub fn check_latest() -> Result<Option<ReleaseInfo>, String> {
    if expected_asset_name().is_none() {
        return Ok(None);
    }
    let resp = agent(Duration::from_secs(20))
        .get(LATEST_RELEASE_API)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(403 | 429, _) => {
                "GitHub is busy right now – Syll will check again later.".to_string()
            }
            ureq::Error::Status(code, _) => format!("Update check failed (HTTP {code})."),
            ureq::Error::Transport(_) => {
                "No connection to GitHub – check your network.".to_string()
            }
        })?;
    let json: serde_json::Value = resp
        .into_json()
        .map_err(|_| "The release information could not be read.".to_string())?;
    release_from_json(&json)
}

fn staging_dir() -> PathBuf {
    std::env::temp_dir().join("syll-updates")
}

/// Downloads a release archive into the staging folder while reporting progress (`0.0..=1.0`).
/// The finished file is checked against `expected_size` (when known) and the zip signature.
pub fn download_release(
    url: &str,
    version: &str,
    expected_size: u64,
    on_progress: impl Fn(f32),
) -> Result<PathBuf, String> {
    let resp = agent(Duration::from_secs(60))
        .get(url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    let total: u64 = resp
        .header("Content-Length")
        .and_then(|h| h.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(expected_size);

    let stage = staging_dir();
    // Old downloads from earlier updates are no longer useful.
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("Cannot prepare the download folder: {e}"))?;
    let safe_version: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .collect();
    let archive_path = stage.join(format!("Syll-{safe_version}.zip"));
    let part_path = stage.join(format!("Syll-{safe_version}.zip.part"));

    let mut reader = resp.into_reader();
    let mut file = File::create(&part_path).map_err(|e| format!("Cannot save the update: {e}"))?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    let mut last_step = -1i32;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("The download was interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Cannot save the update: {e}"))?;
        done += n as u64;
        if total > 0 {
            let step = ((done as f64 / total as f64) * 200.0) as i32;
            if step != last_step {
                last_step = step;
                on_progress((done as f32 / total as f32).clamp(0.0, 0.99));
            }
        }
    }
    file.sync_all()
        .map_err(|e| format!("Cannot save the update: {e}"))?;
    drop(file);

    if expected_size > 0 && done != expected_size {
        let _ = fs::remove_file(&part_path);
        return Err("The download was incomplete – Syll will try again.".into());
    }
    let mut magic = [0u8; 4];
    let is_zip = File::open(&part_path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && magic == *b"PK\x03\x04";
    if !is_zip {
        let _ = fs::remove_file(&part_path);
        return Err("The download is not a valid Syll package.".into());
    }
    fs::rename(&part_path, &archive_path).map_err(|e| format!("Cannot save the update: {e}"))?;
    on_progress(1.0);
    Ok(archive_path)
}

/// Unpacks and checks the downloaded release, then starts a helper that swaps it in once Syll
/// has quit and launches the new version. The caller must quit right after `Ok`.
pub fn install_and_restart(archive: &Path) -> Result<(), String> {
    if !archive.exists() {
        return Err("The downloaded update is missing – download it again.".into());
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};

        let target_app = running_macos_app_bundle().ok_or(
            "Syll isn't running from an app bundle – install the update from the Releases page.",
        )?;
        let parent = target_app
            .parent()
            .ok_or("Cannot find the folder Syll is installed in.")?;
        if !dir_is_writable(parent) {
            return Err(format!(
                "Syll can't write to {} – drag the new version there yourself.",
                parent.display()
            ));
        }

        let unpack_dir = staging_dir().join(format!("unpack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&unpack_dir);
        fs::create_dir_all(&unpack_dir).map_err(|e| format!("Cannot unpack the update: {e}"))?;
        let status = Command::new("/usr/bin/ditto")
            .arg("-x")
            .arg("-k")
            .arg(archive)
            .arg(&unpack_dir)
            .status()
            .map_err(|e| format!("Cannot unpack the update: {e}"))?;
        if !status.success() {
            return Err("The update package could not be unpacked.".into());
        }
        let new_app = unpack_dir.join("Syll.app");
        if !new_app.join("Contents/MacOS/syll").is_file() {
            return Err("The update package doesn't contain Syll.app.".into());
        }
        let _ = Command::new("/usr/bin/xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(&new_app)
            .status();
        // The bundle's signature must be intact (catches damaged or tampered downloads).
        let verified = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep"])
            .arg(&new_app)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !verified {
            return Err("The update failed its integrity check and was not installed.".into());
        }

        let script = r#"
pid="$1"; src="$2"; dst="$3"; tmp="$4"
i=0
while kill -0 "$pid" 2>/dev/null && [ "$i" -lt 300 ]; do sleep 0.1; i=$((i+1)); done
bak="$dst.previous"
rm -rf "$bak"
if mv "$dst" "$bak"; then
  if mv "$src" "$dst"; then
    rm -rf "$bak"
  else
    rm -rf "$dst"
    mv "$bak" "$dst"
  fi
fi
rm -rf "$tmp"
open "$dst"
"#;
        Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .arg("syll-update")
            .arg(std::process::id().to_string())
            .arg(&new_app)
            .arg(&target_app)
            .arg(&unpack_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start the installer: {e}"))?;
        Ok(())
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let exe = std::env::current_exe().map_err(|e| format!("Cannot find syll.exe: {e}"))?;
        let install_dir = exe
            .parent()
            .ok_or("Cannot find the folder Syll is installed in.")?
            .to_path_buf();
        if !dir_is_writable(&install_dir) {
            return Err(format!(
                "Syll can't write to {} – unpack the new version there yourself.",
                install_dir.display()
            ));
        }
        let unpack_dir = staging_dir().join(format!("unpack-{}", std::process::id()));
        let quote = |p: &Path| p.display().to_string().replace('\'', "''");
        let ps = format!(
            "$ErrorActionPreference = 'Stop'; \
             $deadline = (Get-Date).AddSeconds(30); \
             while ((Get-Process -Id {pid} -ErrorAction SilentlyContinue) -and ((Get-Date) -lt $deadline)) {{ Start-Sleep -Milliseconds 150 }}; \
             Remove-Item -LiteralPath '{tmp}' -Recurse -Force -ErrorAction SilentlyContinue; \
             Expand-Archive -LiteralPath '{arch}' -DestinationPath '{tmp}' -Force; \
             $src = '{tmp}'; if (-not (Test-Path (Join-Path $src 'syll.exe'))) {{ $inner = Get-ChildItem -LiteralPath $src -Directory | Select-Object -First 1; if ($inner) {{ $src = $inner.FullName }} }}; \
             if (Test-Path (Join-Path $src 'syll.exe')) {{ \
               for ($i = 0; $i -lt 40; $i++) {{ try {{ Copy-Item -Path (Join-Path $src '*') -Destination '{dst}' -Recurse -Force; break }} catch {{ Start-Sleep -Milliseconds 250 }} }} \
             }}; \
             Remove-Item -LiteralPath '{tmp}' -Recurse -Force -ErrorAction SilentlyContinue; \
             Start-Process -FilePath '{exe}'",
            pid = std::process::id(),
            arch = quote(archive),
            tmp = quote(&unpack_dir),
            dst = quote(&install_dir),
            exe = quote(&exe),
        );
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &ps,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start the installer: {e}"))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Err("Automatic updates are available on macOS and Windows.".into())
    }
}

/// Can Syll create files in `dir`? (Checked by really writing one.)
#[cfg(any(target_os = "macos", windows))]
fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".syll-write-test-{}", std::process::id()));
    match File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "macos")]
fn running_macos_app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    exe.ancestors()
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert!(is_newer("v2.1.0", "2.0.3"));
        assert!(is_newer("2.0.4", "2.0.3"));
        assert!(is_newer("v3.0.0", "2.9.9"));
        assert!(!is_newer("v2.0.3", "2.0.3"));
        assert!(!is_newer("v2.0.2", "2.0.3"));
        assert!(!is_newer("invalid", "2.0.3"));
        assert_eq!(parse_semver("v2.1.0-beta.1"), Some((2, 1, 0)));
    }

    #[test]
    fn picks_this_platforms_download() {
        let json = serde_json::json!({
            "tag_name": "v99.0.0",
            "assets": [
                { "name": "Syll-macOS-arm64.dmg", "browser_download_url": "https://example.com/a.dmg", "size": 10 },
                { "name": "Syll-macOS-arm64.zip", "browser_download_url": "https://example.com/mac.zip", "size": 1234 },
                { "name": "Syll-Windows-x64.zip", "browser_download_url": "https://example.com/win.zip", "size": 5678 }
            ]
        });
        let found = release_from_json(&json).unwrap();
        match expected_asset_name() {
            Some("Syll-macOS-arm64.zip") => {
                let info = found.unwrap();
                assert_eq!(info.version, "99.0.0");
                assert_eq!(info.download_url, "https://example.com/mac.zip");
                assert_eq!(info.size, 1234);
            }
            Some("Syll-Windows-x64.zip") => {
                let info = found.unwrap();
                assert_eq!(info.download_url, "https://example.com/win.zip");
                assert_eq!(info.size, 5678);
            }
            _ => assert!(found.is_none()),
        }
    }

    #[test]
    fn an_older_or_equal_release_is_not_offered() {
        let json = serde_json::json!({ "tag_name": format!("v{CURRENT_VERSION}"), "assets": [] });
        assert!(release_from_json(&json).unwrap().is_none());
        let json = serde_json::json!({ "tag_name": "v0.1.0", "assets": [] });
        assert!(release_from_json(&json).unwrap().is_none());
    }

    #[test]
    fn a_release_without_this_platforms_build_waits() {
        let json = serde_json::json!({ "tag_name": "v99.0.0", "assets": [] });
        let result = release_from_json(&json);
        if expected_asset_name().is_some() {
            assert!(result.is_err());
        } else {
            assert!(result.unwrap().is_none());
        }
    }
}
