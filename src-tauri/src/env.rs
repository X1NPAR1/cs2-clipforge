//! Detects Steam, CS2 and the capture/encode tools.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentStatus {
    pub cs2_path: Option<String>,
    pub steam_path: Option<String>,
    pub hlae_path: Option<String>,
    pub ffmpeg_path: Option<String>,
    pub cs2_running: bool,
    pub disk_free_bytes: Option<u64>,
}

pub fn steam_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").ok();
        if let Some(p) = hkcu.and_then(|k| k.get_value::<String, _>("SteamPath").ok()) {
            return Some(PathBuf::from(p));
        }
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\WOW6432Node\\Valve\\Steam").ok();
        hklm.and_then(|k| k.get_value::<String, _>("InstallPath").ok()).map(PathBuf::from)
    }
    #[cfg(not(windows))]
    None
}

/// Extracts library roots from `libraryfolders.vdf` (`"path"  "D:\\SteamLibrary"` lines).
pub fn library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|l| {
            let mut parts = l.split('"').filter(|s| !s.trim().is_empty());
            match (parts.next(), parts.next()) {
                (Some("path"), Some(v)) => Some(PathBuf::from(v.replace("\\\\", "\\"))),
                _ => None,
            }
        })
        .collect()
}

pub fn cs2_dir() -> Option<PathBuf> {
    let steam = steam_path()?;
    let vdf = std::fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    std::iter::once(steam)
        .chain(library_paths(&vdf))
        .map(|lib| lib.join("steamapps/common/Counter-Strike Global Offensive"))
        .find(|dir| dir.join("game/bin/win64/cs2.exe").is_file())
}

pub fn cs2_exe() -> Option<PathBuf> {
    cs2_dir().map(|d| d.join("game/bin/win64/cs2.exe"))
}

/// Tool lookup order: `CLIPFORGE_TOOLS` env (dev), app-local tools dir, bundled resources.
pub fn tool_roots(app_data: &Path, resources: Option<&Path>) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(p) = std::env::var("CLIPFORGE_TOOLS") {
        v.push(PathBuf::from(p));
    }
    v.push(app_data.join("tools"));
    if let Some(r) = resources {
        v.push(r.join("tools"));
    }
    v
}

pub fn find_hlae(roots: &[PathBuf]) -> Option<PathBuf> {
    roots.iter().map(|r| r.join("hlae/HLAE.exe")).find(|p| p.is_file())
}

pub fn find_ffmpeg(roots: &[PathBuf]) -> Option<PathBuf> {
    roots.iter().map(|r| r.join("ffmpeg/bin/ffmpeg.exe")).find(|p| p.is_file())
}

pub fn cs2_running() -> bool {
    use sysinfo::{ProcessRefreshKind, RefreshKind, System};
    let sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()));
    sys.processes().values().any(|p| p.name().eq_ignore_ascii_case("cs2.exe"))
}

pub fn disk_free(path: &Path) -> Option<u64> {
    use sysinfo::Disks;
    let disks = Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_library_folders() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"F:\\\\steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(library_paths(vdf), vec![PathBuf::from("F:\\steam"), PathBuf::from("D:\\SteamLibrary")]);
    }
}
