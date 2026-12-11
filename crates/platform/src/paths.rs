//! Where Arke keeps its files: the one place that reads `%APPDATA%`, `%LOCALAPPDATA%` and
//! `%TEMP%` and adds the `Arke` folder.
//!
//! - **Roaming** (`%APPDATA%\Arke`): what the user would want on another PC: settings, saved
//!   workspaces, the shelf, folder views, search history, trusted host keys.
//! - **Local** (`%LOCALAPPDATA%\Arke`): what Arke rebuilds or that belongs to this PC: the log,
//!   the search index cache, thumbnails, downloaded updates, recycle bin usage records.
//! - **Temp** (`%TEMP%\Arke`): downloads from remote places.
//!
//! The variables are read on every call, never cached, so a process started with `APPDATA` and
//! `LOCALAPPDATA` pointing at a temp profile (the live checks and the crash log test do this)
//! keeps all of its files there. Every function gives `None` when the variable isn't set, and
//! does no file system access after the first call (see below), so it is safe to call from any
//! thread. Callers that must stay out of the real profile in tests (`cfg!(test)`) check that
//! themselves.
//!
//! **Portable mode, fork: always on** (#345): the fork keeps every file above in a `data`
//! folder next to `arke.exe`, no marker file needed. Upstream turns portable mode on only
//! when a `data` folder or a `portable` marker file is already there, so a fresh install
//! would write its first settings into `%APPDATA%` and never make a `data` folder; the
//! fork writes them into `data/` from the first run instead. [`portable_dir`] says where
//! it is; what else portable mode turns off is the app's to decide. The thumbnail disk
//! cache, the pinned menu commands' pictures and the recycle bin usage records stay in
//! `%LOCALAPPDATA%\Arke` (see [`thumbs_dir`]): rebuildable caches or records that belong
//! to this PC.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder name under each root.
pub const APP_DIR: &str = "Arke";

/// `%APPDATA%` itself (the roaming profile), for what lives outside Arke's folder, like the
/// Start menu shortcuts.
pub fn roaming_root() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

/// `%LOCALAPPDATA%` itself, for what lives outside Arke's folder, like other programs'
/// install folders.
pub(crate) fn local_root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// The real `%LOCALAPPDATA%\Arke` folder, for the caches that stay in the profile.
fn profile_local_dir() -> Option<PathBuf> {
    local_root().map(|root| root.join(APP_DIR))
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

/// `%APPDATA%\Arke`, or the portable `data` folder.
pub(crate) fn roaming_dir() -> Option<PathBuf> {
    roaming_dir_in(portable_dir())
}

/// `%LOCALAPPDATA%\Arke`, or the portable `data` folder.
pub fn local_dir() -> Option<PathBuf> {
    local_dir_in(portable_dir())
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

/// `%APPDATA%\Arke\<name>`: a file next to the settings.
pub fn roaming_file(name: &str) -> Option<PathBuf> {
    roaming_dir().map(|dir| dir.join(name))
}

/// `%LOCALAPPDATA%\Arke\<name>`.
pub(crate) fn local_file(name: &str) -> Option<PathBuf> {
    local_dir().map(|dir| dir.join(name))
}

/// `%APPDATA%\Arke\settings.json`.
pub fn settings_file() -> Option<PathBuf> {
    roaming_file("settings.json")
}

/// `%APPDATA%\Arke\known_hosts`: the SFTP host keys the user trusted.
pub fn known_hosts_file() -> Option<PathBuf> {
    roaming_file("known_hosts")
}

/// `%LOCALAPPDATA%\Arke\arke.log`.
pub fn log_file() -> Option<PathBuf> {
    local_file("arke.log")
}

/// `%LOCALAPPDATA%\Arke\index.bin`: the search index kept between runs.
pub fn index_cache_file() -> Option<PathBuf> {
    local_file("index.bin")
}

/// `%LOCALAPPDATA%\Arke\menu-icons.bin`: the pinned menu commands' pictures. Fork: stays in
/// the profile, a rebuildable cache, not Arke's own data.
pub fn menu_icons_file() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("menu-icons.bin"))
}

/// `%LOCALAPPDATA%\Arke\thumbs`: the thumbnail disk cache. Fork: stays in the profile.
pub fn thumbs_dir() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("thumbs"))
}

/// `%LOCALAPPDATA%\Arke\updates`: downloaded updates.
pub fn updates_dir() -> Option<PathBuf> {
    local_file("updates")
}

/// `%LOCALAPPDATA%\Arke\bin-usage`: the recycle bin usage records. Fork: stays in the
/// profile, a record that belongs to this PC.
pub(crate) fn bin_usage_dir() -> Option<PathBuf> {
    profile_local_dir().map(|dir| dir.join("bin-usage"))
}

/// `%TEMP%\Arke\remote`: where remote files are downloaded to. Always has a value (the temp
/// folder falls back to the Windows folder).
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
            assert_eq!(log_file(), Some(dir.join("arke.log")));
            assert_eq!(index_cache_file(), Some(dir.join("index.bin")));
            assert_eq!(updates_dir(), Some(dir.join("updates")));
        } else {
            assert_eq!(log_file(), None);
        }
        // The caches stay in the real profile, whatever it is.
        if let Some(root) = std::env::var_os("LOCALAPPDATA") {
            let dir = PathBuf::from(root).join(APP_DIR);
            assert_eq!(menu_icons_file(), Some(dir.join("menu-icons.bin")));
            assert_eq!(thumbs_dir(), Some(dir.join("thumbs")));
            assert_eq!(bin_usage_dir(), Some(dir.join("bin-usage")));
        } else {
            assert_eq!(menu_icons_file(), None);
            assert_eq!(thumbs_dir(), None);
            assert_eq!(bin_usage_dir(), None);
        }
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
        assert!(remote_cache_dir().ends_with(r"Arke\remote"));
    }
}
