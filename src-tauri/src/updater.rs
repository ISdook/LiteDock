//! Updates from GitHub releases.
//!
//! Every release has `LiteDock_<ver>_x64-setup.exe`, `LiteDock_<ver>_x64-portable.zip`
//! and `SHA256SUMS.txt`. Installed copies run the installer silently; portable copies
//! swap their own exe. Downloads are checked against SHA256SUMS.txt first.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const REPO: &str = "ISdook/LiteDock";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// A file with this name next to LiteDock.exe switches on portable mode.
pub const PORTABLE_MARKER: &str = "LiteDock.portable";

/// Folder of the running exe if this is a portable copy.
pub fn portable_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join(PORTABLE_MARKER).is_file().then_some(dir)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub notes: String,
    pub page: String,
    pub portable: bool,
    #[serde(skip)]
    download_url: Option<String>,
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
            ureq::Error::Status(403 | 429, _) => "GitHub is busy right now — LiteDock will try again later.".to_string(),
            ureq::Error::Status(code, _) => format!("GitHub answered {code}."),
            ureq::Error::Transport(_) => "Couldn't reach GitHub — check your internet connection.".to_string(),
        })?
        .into_json()
        .map_err(|e| e.to_string())?;
    if rel.draft || rel.prerelease {
        return Err("No stable release found.".into());
    }
    let portable = portable_dir().is_some();
    let suffix = if portable { "-portable.zip" } else { "-setup.exe" };
    let download = rel.assets.iter().find(|a| a.name.to_lowercase().ends_with(suffix));
    let sums = rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"));
    let latest = rel.tag_name.trim_start_matches('v').to_string();
    Ok(UpdateInfo {
        current: CURRENT.into(),
        available: is_newer(&latest, CURRENT) && download.is_some(),
        latest,
        notes: rel.body.unwrap_or_default(),
        page: rel.html_url,
        portable,
        download_url: download.map(|a| a.browser_download_url.clone()),
        sums_url: sums.map(|a| a.browser_download_url.clone()),
    })
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    download_with(url, &mut |_, _| {})
}

/// Download, reporting (bytes so far, total if known).
fn download_with(url: &str, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<Vec<u8>, String> {
    let resp = agent().get(url).call().map_err(|e| format!("Download failed: {e}"))?;
    let total = resp.header("Content-Length").and_then(|l| l.parse::<u64>().ok());
    let mut reader = resp.into_reader().take(300 * 1024 * 1024);
    let mut buf = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut chunk = vec![0u8; 64 * 1024];
    let mut last = std::time::Instant::now();
    loop {
        let n = reader.read(&mut chunk).map_err(|e| format!("Download failed: {e}"))?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if last.elapsed().as_millis() >= 150 {
            progress(buf.len() as u64, total);
            last = std::time::Instant::now();
        }
    }
    progress(buf.len() as u64, total);
    Ok(buf)
}

/// Downloads + verifies the update (reporting progress). Returns the installer (installed copy)
/// or the new LiteDock.exe (portable copy).
pub fn download_update_with(info: &UpdateInfo, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<PathBuf, String> {
    let url = info.download_url.as_deref().ok_or("This release has no download for this kind of install.")?;
    let file_name = url.rsplit('/').next().unwrap_or("LiteDock-update").to_string();
    let bytes = download_with(url, progress)?;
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
        .ok_or("The download is not listed in SHA256SUMS.txt.")?;
    let actual: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected {
        return Err("The download failed the checksum test.".into());
    }
    let tmp = std::env::temp_dir().join(format!("litedock-update-{}", info.latest));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    if !info.portable {
        let path = tmp.join(file_name);
        std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        return Ok(path);
    }
    // Portable: pull LiteDock.exe out of the zip.
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().rsplit('/').next().unwrap_or("").to_string();
        if name.eq_ignore_ascii_case("LiteDock.exe") {
            let mut exe = Vec::new();
            f.read_to_end(&mut exe).map_err(|e| e.to_string())?;
            let path = tmp.join("LiteDock.exe");
            std::fs::write(&path, exe).map_err(|e| e.to_string())?;
            return Ok(path);
        }
    }
    Err("LiteDock.exe was not found in the portable zip.".into())
}

/// Puts the new program `new` in the place of `exe`, which may be running: Windows lets a running program be
/// renamed, so the old one steps aside as LiteDock.old (removed at the next start).
fn swap_exe(new: &Path, exe: &Path) -> Result<(), String> {
    let old = exe.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("LiteDock.exe can't be replaced: {e}"))?;
    if let Err(e) = std::fs::copy(new, exe) {
        let _ = std::fs::remove_file(exe);
        let _ = std::fs::rename(&old, exe);
        return Err(format!("LiteDock.exe can't be replaced: {e}"));
    }
    let _ = std::fs::remove_file(new);
    Ok(())
}

/// Removes what a portable update left behind.
pub fn clean_up() {
    if let (Some(_), Ok(exe)) = (portable_dir(), std::env::current_exe()) {
        let _ = std::fs::remove_file(exe.with_extension("old"));
    }
}

/// Applies the update; the caller quits right after. The new version starts with `--updated`,
/// which opens its window (with What's new) even when LiteDock normally starts minimized.
pub fn launch_update(update: &Path) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("Updating is only supported on Windows.".into());
    }
    if portable_dir().is_some() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        swap_exe(update, &exe)?;
        std::process::Command::new(&exe)
            .args(["--updated", crate::os::WAIT_ARG, &std::process::id().to_string()])
            .spawn()
            .map_err(|e| e.to_string())?;
    } else {
        // The installer closes a LiteDock that is still running, and /R starts the new one with what follows /ARGS.
        std::process::Command::new(update).args(["/S", "/R", "/ARGS", "--updated"]).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn portable_update_swaps_the_program() {
        let dir = std::env::temp_dir().join(format!("litedock-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (new, exe) = (dir.join("new.exe"), dir.join("LiteDock.exe"));
        std::fs::write(&exe, "old").unwrap();
        assert!(super::swap_exe(&new, &exe).is_err()); // nothing to put there: the old program stays
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
        std::fs::write(&new, "new").unwrap();
        super::swap_exe(&new, &exe).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(dir.join("LiteDock.old")).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn versions() {
        assert!(super::is_newer("v0.2.0", "0.1.9"));
        assert!(super::is_newer("1.0.0", "0.9.9"));
        assert!(!super::is_newer("0.1.0", "0.1.0"));
        assert!(!super::is_newer("v0.1.0", "0.2.0"));
    }
}
