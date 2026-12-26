// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Where Arke keeps its files: the one place that reads the variables naming the user's folders
//! for programs, and adds Arke's own folder to them.
//!
//! - **Roaming**: what the user would want on another PC: settings, saved workspaces, the shelf,
//!   folder views, search history, trusted host keys. `%APPDATA%\Arke` on Windows,
//!   `$XDG_CONFIG_HOME/arke` (`~/.config/arke`) elsewhere.
//! - **Local**: what belongs to this PC: the log, recycle bin usage records.
//!   `%LOCALAPPDATA%\Arke` on Windows, `$XDG_STATE_HOME/arke` (`~/.local/state/arke`) elsewhere.
//! - **Cache**: what Arke rebuilds: the search index, thumbnails, menu pictures, downloaded
//!   updates. The local folder on Windows, `$XDG_CACHE_HOME/arke` (`~/.cache/arke`) elsewhere.
//! - **Temp** (`%TEMP%\Arke`, `$TMPDIR/arke`): downloads from remote places.
//!
//! The variables are read on every call, never cached, so a process started with them pointing at
//! a temp profile (the live checks and the crash log test do this) keeps all of its files there.
//! Every function gives `None` when the variable isn't set (elsewhere than on Windows: when
//! neither it nor `$HOME` is, as the XDG spec falls back to `$HOME`), and does no file system
//! access after the first call (see below), so it is safe to call from any thread. Callers that
//! must stay out of the real profile in tests (`cfg!(test)`) check that themselves.
//!
//! **Portable mode, fork: always on** (#345): the fork keeps the roaming, local and cache
//! files above in a `data` folder next to Arke's executable, no marker file needed. Upstream
//! turns portable mode on only when a `data` folder or a `portable` marker file is already
//! there, so a fresh install would write its first settings into the profile and never make a
//! `data` folder; the fork writes them into `data/` from the first run instead.
//! [`portable_dir`] says where it is; what else portable mode turns off is the app's to
//! decide. The thumbnail disk cache, the menu caches and the recycle bin
//! usage records stay in the profile's local folder (see [`thumbs_dir`]): rebuildable caches
//! or records that belong to this PC.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder name under each root.
#[cfg(windows)]
pub const APP_DIR: &str = "Arke";
/// The folder name under each root.
#[cfg(not(windows))]
pub const APP_DIR: &str = "arke";

/// The roaming root itself (`%APPDATA%`, `$XDG_CONFIG_HOME`), for what lives outside Arke's
/// folder, like the Start menu shortcuts.
pub fn roaming_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        xdg_root("XDG_CONFIG_HOME", ".config")
    }
}

/// The local root itself (`%LOCALAPPDATA%`, `$XDG_STATE_HOME`), for what lives outside Arke's
/// folder, like other programs' install folders.
pub(crate) fn local_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        xdg_root("XDG_STATE_HOME", ".local/state")
    }
}

/// The cache root itself: the local root on Windows, `$XDG_CACHE_HOME` elsewhere.
fn cache_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        local_root()
    }
    #[cfg(not(windows))]
    {
        xdg_root("XDG_CACHE_HOME", ".cache")
    }
}

/// An XDG base directory: `$var`, or `fallback` in the home folder when it isn't set.
#[cfg(not(windows))]
fn xdg_root(var: &str, fallback: &str) -> Option<PathBuf> {
    xdg_root_of(std::env::var_os(var), std::env::var_os("HOME"), fallback)
}

/// [`xdg_root`] from the values read. A relative `value` counts as unset, as the spec says.
#[cfg(not(windows))]
fn xdg_root_of(
    value: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    fallback: &str,
) -> Option<PathBuf> {
    value
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| {
            home.filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(fallback))
        })
}

/// The user's home folder: `%USERPROFILE%` on Windows, `$HOME` elsewhere. The root of the system
/// drive (or of the file system) when the variable isn't set.
pub fn home() -> PathBuf {
    #[cfg(windows)]
    let (var, root) = ("USERPROFILE", "C:\\");
    #[cfg(not(windows))]
    let (var, root) = ("HOME", "/");
    std::env::var_os(var).map_or_else(|| PathBuf::from(root), PathBuf::from)
}

/// The real `%LOCALAPPDATA%\Arke` folder, for the caches that stay in the profile.
fn profile_local_dir() -> Option<PathBuf> {
    local_root().map(|root| root.join(APP_DIR))
}

/// This program's exe, for starting it again or naming it to the system: where it is now, when it
/// was renamed or moved on its drive while it runs (Windows, `windows/own_exe.rs`), else the path
/// it was started from. Elsewhere the system follows the move itself.
///
/// # Errors
/// As `std::env::current_exe`.
pub fn own_exe() -> std::io::Result<PathBuf> {
    #[cfg(windows)]
    {
        crate::windows::own_exe::path()
    }
    #[cfg(not(windows))]
    {
        std::env::current_exe()
    }
}

/// The folder next to `arke.exe` that holds everything in portable mode.
pub const PORTABLE_DATA_DIR: &str = "data";

/// Fork: `<exe dir>\data`, the portable data folder. Unconditional — the fork is always
/// portable, no marker file needed — so a fresh install makes its `data` folder on the
/// first save instead of writing its first settings into the profile. String work only,
/// no file system access, safe to call from any thread. `None` when the exe path can't
/// be read.
pub fn data_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(|dir| dir.join(PORTABLE_DATA_DIR))
}

/// The `data` folder next to `arke.exe`. Found on the first call.
pub fn portable_dir() -> Option<&'static Path> {
    static PORTABLE: OnceLock<Option<PathBuf>> = OnceLock::new();
    PORTABLE.get_or_init(data_dir).as_deref()
}

/// Whether this copy of Arke keeps its files next to its exe. Always true for the fork.
pub fn is_portable() -> bool {
    // Test-only override, below: a test can run as if it were not portable.
    if NON_PORTABLE_FOR_TEST.load(std::sync::atomic::Ordering::SeqCst) > 0 {
        return false;
    }
    portable_dir().is_some()
}

/// Test-only: a test can run this process as if it were not a portable copy, so it can
/// reach the UI a portable copy hides — the About page's uninstall card (#345). The fork
/// is always portable in production, so without this the uninstall dialog is unreachable
/// in tests. Always compiled, because the app crate's tests link this crate without
/// `cfg(test)`; only tests call it, and in production the count stays zero.
///
/// A count, not a flag: tests run side by side in one process, so one test dropping its
/// guard must not switch portable mode back on while another test still holds one.
static NON_PORTABLE_FOR_TEST: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Test-only: pretend this copy is not portable until the returned guard drops, so the
/// About page shows its uninstall card. Hold the guard for the whole test; dropping it
/// restores portable mode once the last guard is gone.
#[must_use]
pub fn non_portable_for_test() -> NonPortableGuard {
    NON_PORTABLE_FOR_TEST.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    NonPortableGuard
}

/// Test-only: restores portable mode when dropped.
pub struct NonPortableGuard;

impl Drop for NonPortableGuard {
    fn drop(&mut self) {
        NON_PORTABLE_FOR_TEST.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Fork: always `Some(exe_dir\data)`. Upstream's version only returned it when a `data`
/// folder or a `portable` marker file was already there; the fork never waits for one.
pub fn detect_portable(exe_dir: &Path) -> Option<PathBuf> {
    Some(exe_dir.join(PORTABLE_DATA_DIR))
}

/// Arke's roaming folder, or the portable `data` folder.
pub(crate) fn roaming_dir() -> Option<PathBuf> {
    roaming_dir_in(portable_dir())
}

/// Arke's local folder, or the portable `data` folder.
pub fn local_dir() -> Option<PathBuf> {
    local_dir_in(portable_dir())
}

/// Every folder Arke keeps its own files in (roaming, local, cache; one `data` folder when
/// portable), each once: what Arke writes there while it runs is left out of the search index.
pub fn own_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in [roaming_dir(), local_dir(), cache_dir()]
        .into_iter()
        .flatten()
    {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Arke's cache folder, or the portable `data` folder.
fn cache_dir() -> Option<PathBuf> {
    match portable_dir() {
        Some(data) => Some(data.to_path_buf()),
        None => cache_root().map(|root| root.join(APP_DIR)),
    }
}

fn roaming_dir_in(portable: Option<&Path>) -> Option<PathBuf> {
    match portable {
        Some(data) => Some(data.to_path_buf()),
        None => roaming_root().map(|root| root.join(APP_DIR)),
    }
}

fn local_dir_in(portable: Option<&Path>) -> Option<PathBuf> {
    match portable {
        Some(data) => Some(data.to_path_buf()),
        None => local_root().map(|root| root.join(APP_DIR)),
    }
}

/// `<name>` in the roaming folder: a file next to the settings.
pub fn roaming_file(name: &str) -> Option<PathBuf> {
    roaming_dir().map(|dir| dir.join(name))
}

/// `<name>` in the local folder.
pub(crate) fn local_file(name: &str) -> Option<PathBuf> {
    local_dir().map(|dir| dir.join(name))
}

/// `<name>` in the cache folder.
fn cache_file(name: &str) -> Option<PathBuf> {
    cache_dir().map(|dir| dir.join(name))
}

/// `settings.json` in the roaming folder.
pub fn settings_file() -> Option<PathBuf> {
    roaming_file("settings.json")
}

/// `known_hosts` in the roaming folder: the SFTP host keys the user trusted.
pub fn known_hosts_file() -> Option<PathBuf> {
    roaming_file("known_hosts")
}

/// `arke.log` in the local folder.
pub fn log_file() -> Option<PathBuf> {
    local_file("arke.log")
}

/// `index.bin` in the cache folder: the search index kept between runs.
pub fn index_cache_file() -> Option<PathBuf> {
    cache_file("index.bin")
}

/// `menu-icons.bin` in the profile's local folder: the pinned menu commands' pictures.
/// Fork: stays in the profile, a rebuildable cache, not Arke's own data.
pub fn menu_icons_file() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("menu-icons.bin"))
}

/// `menu-learned.json` in the profile's local folder: what the menu hosts learned of this
/// PC's menus. Fork: stays in the profile, a rebuildable cache, not Arke's own data.
pub fn menu_learned_file() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("menu-learned.json"))
}

/// `menu-rows.json` in the profile's local folder: what other programs' items in the
/// context menu were last. Fork: stays in the profile, a rebuildable cache.
pub fn menu_rows_file() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("menu-rows.json"))
}

/// `menu-warm` in the profile's local folder: the empty files a menu host warms up with,
/// there only while it does. Fork: stays in the profile, a rebuildable cache.
pub fn menu_warm_dir() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("menu-warm"))
}

/// `thumbs` in the profile's local folder: the thumbnail disk cache. Fork: stays in the
/// profile.
pub fn thumbs_dir() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("thumbs"))
}

/// `updates` in the cache folder: downloaded updates.
pub fn updates_dir() -> Option<PathBuf> {
    cache_file("updates")
}

/// `bin-usage` in the profile's local folder: the recycle bin usage records. Fork: stays
/// in the profile, a record that belongs to this PC.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "the usage records are Windows' Recycle Bin's")
)]
pub(crate) fn bin_usage_dir() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("bin-usage"))
}

/// `remote` in Arke's temp folder: where remote files are downloaded to. Always has a value (the
/// temp folder falls back to the Windows folder, or to `/tmp`).
pub fn remote_cache_dir() -> PathBuf {
    std::env::temp_dir().join(APP_DIR).join("remote")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files sit under the right root, with the names other code and the uninstaller know.
    /// Nothing is written, and the assertions hold for any value of the variables, so no test
    /// changes the process's environment.
    #[test]
    fn files_sit_under_their_roots() {
        // Fork: Arke's own data lives in the portable folder next to the exe.
        if let Some(dir) = roaming_dir() {
            assert_eq!(dir, data_dir().unwrap());
            assert_eq!(dir.file_name().and_then(|n| n.to_str()), Some("data"));
            assert_eq!(settings_file(), Some(dir.join("settings.json")));
            assert_eq!(known_hosts_file(), Some(dir.join("known_hosts")));
            assert_eq!(roaming_file("shelf.json"), Some(dir.join("shelf.json")));
        } else {
            assert_eq!(settings_file(), None);
        }
        if let Some(dir) = local_dir() {
            assert_eq!(dir, data_dir().unwrap());
            assert_eq!(log_file(), Some(dir.join("arke.log")));
        } else {
            assert_eq!(log_file(), None);
        }
        // Fork: the cache folder is the portable data folder too.
        if let Some(dir) = cache_dir() {
            assert_eq!(dir, data_dir().unwrap());
            assert_eq!(index_cache_file(), Some(dir.join("index.bin")));
            assert_eq!(updates_dir(), Some(dir.join("updates")));
        } else {
            assert_eq!(index_cache_file(), None);
        }
        // Fork: the thumbnail cache, the menu pictures and the usage records stay in the
        // real profile, whatever its root is.
        assert_eq!(
            menu_icons_file(),
            profile_local_dir().map(|dir| dir.join("menu-icons.bin"))
        );
        assert_eq!(
            menu_learned_file(),
            profile_local_dir().map(|dir| dir.join("menu-learned.json"))
        );
        assert_eq!(
            menu_rows_file(),
            profile_local_dir().map(|dir| dir.join("menu-rows.json"))
        );
        assert_eq!(
            menu_warm_dir(),
            profile_local_dir().map(|dir| dir.join("menu-warm"))
        );
        assert_eq!(
            thumbs_dir(),
            profile_local_dir().map(|dir| dir.join("thumbs"))
        );
        assert_eq!(
            bin_usage_dir(),
            profile_local_dir().map(|dir| dir.join("bin-usage"))
        );
    }

    /// Fork: portable mode needs no marker — any folder next to the exe gets a `data`
    /// folder, and asking creates nothing.
    #[test]
    fn portable_needs_no_marker() {
        let exe_dir = tempfile::tempdir().unwrap();
        let dir = exe_dir.path();
        assert_eq!(
            detect_portable(dir),
            Some(dir.join("data")),
            "a plain folder"
        );
        assert!(!dir.join("data").exists());
    }

    /// Both roots become the one `data` folder, whatever the variables say.
    #[test]
    fn portable_replaces_both_roots() {
        let data = Path::new(r"D:\tool\data");
        assert_eq!(roaming_dir_in(Some(data)), Some(data.to_path_buf()));
        assert_eq!(local_dir_in(Some(data)), Some(data.to_path_buf()));
        assert_eq!(
            roaming_dir_in(None),
            roaming_root().map(|r| r.join(APP_DIR))
        );
        assert_eq!(local_dir_in(None), local_root().map(|r| r.join(APP_DIR)));
    }

    #[test]
    fn remote_downloads_go_to_the_temp_folder() {
        assert!(remote_cache_dir().ends_with(Path::new(APP_DIR).join("remote")));
    }

    /// An XDG variable wins when it is an absolute path; otherwise the folder is in the home
    /// folder, and without one there is none.
    #[cfg(not(windows))]
    #[test]
    fn xdg_roots_fall_back_to_the_home_folder() {
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        assert_eq!(
            xdg_root_of(os("/srv/conf"), os("/home/me"), ".config"),
            Some(PathBuf::from("/srv/conf"))
        );
        assert_eq!(
            xdg_root_of(None, os("/home/me"), ".config"),
            Some(PathBuf::from("/home/me/.config"))
        );
        assert_eq!(
            xdg_root_of(os("conf"), os("/home/me"), ".local/state"),
            Some(PathBuf::from("/home/me/.local/state")),
            "a relative value is ignored"
        );
        assert_eq!(xdg_root_of(None, os(""), ".cache"), None);
        assert_eq!(xdg_root_of(None, None, ".cache"), None);
    }
}
