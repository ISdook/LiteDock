//! Updates from GitHub releases.
//!
//! The release workflow uploads `LiteDock_<ver>_x64-setup.exe` and `SHA256SUMS.txt`.
//! We download the installer, verify its SHA-256, run it silently and restart.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;

pub const REPO: &str = "ISdook/LiteDock";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub notes: String,
    pub page: String,
    #[serde(skip)]
    installer_url: Option<String>,
    #[serde(skip)]
    sums_url: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn parse_ver(v: &str) -> Vec<u64> {
    v.trim_start_matches(['v', 'V']).split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    parse_ver(latest) > parse_ver(current)
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(60))
        .user_agent(&format!("LiteDock/{CURRENT}"))
        .build()
}

pub fn check() -> Result<UpdateInfo, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let rel: Release = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "No releases published yet.".to_string(),
            e => format!("Could not reach GitHub: {e}"),
        })?
        .into_json()
        .map_err(|e| e.to_string())?;
    if rel.draft || rel.prerelease {
        return Err("No stable release found.".into());
    }
    let installer = rel.assets.iter().find(|a| a.name.to_lowercase().ends_with("-setup.exe"));
    let sums = rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"));
    let latest = rel.tag_name.trim_start_matches('v').to_string();
    Ok(UpdateInfo {
        current: CURRENT.into(),
        available: is_newer(&latest, CURRENT) && installer.is_some(),
        latest,
        notes: rel.body.unwrap_or_default(),
        page: rel.html_url,
        installer_url: installer.map(|a| a.browser_download_url.clone()),
        sums_url: sums.map(|a| a.browser_download_url.clone()),
    })
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let resp = agent().get(url).call().map_err(|e| format!("Download failed: {e}"))?;
    let mut buf = Vec::new();
    resp.into_reader().take(300 * 1024 * 1024).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

/// Downloads + verifies the installer. Returns its path.
pub fn download_installer(info: &UpdateInfo) -> Result<PathBuf, String> {
    let url = info.installer_url.as_deref().ok_or("This release has no Windows installer.")?;
    let file_name = url.rsplit('/').next().unwrap_or("LiteDock-setup.exe").to_string();
    let bytes = download(url)?;
    let sums_url = info.sums_url.as_deref().ok_or("Release is missing SHA256SUMS.txt, refusing to install.")?;
    let sums = String::from_utf8_lossy(&download(sums_url)?).to_string();
    let expected = sums
        .lines()
        .find_map(|l| {
            let mut it = l.split_whitespace();
            let hash = it.next()?;
            let name = it.next()?.trim_start_matches('*');
            name.eq_ignore_ascii_case(&file_name).then(|| hash.to_lowercase())
        })
        .ok_or("Installer is not listed in SHA256SUMS.txt.")?;
    let actual: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected {
        return Err("Downloaded installer failed the checksum test.".into());
    }
    let path = std::env::temp_dir().join(file_name);
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Runs the installer silently after we exit, then starts the new version.
pub fn launch_installer(installer: &PathBuf, start_hidden: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let flag = if start_hidden { " --hidden" } else { "" };
        let script = format!(
            "ping -n 3 127.0.0.1 >nul & \"{}\" /S & start \"\" \"{}\"{}",
            installer.display(),
            exe.display(),
            flag
        );
        std::process::Command::new("cmd")
            .raw_arg(format!("/C \"{script}\""))
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (installer, start_hidden);
        Err("Updating is only supported on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() {
        assert!(super::is_newer("v0.2.0", "0.1.9"));
        assert!(super::is_newer("1.0.0", "0.9.9"));
        assert!(!super::is_newer("0.1.0", "0.1.0"));
        assert!(!super::is_newer("v0.1.0", "0.2.0"));
    }
}
