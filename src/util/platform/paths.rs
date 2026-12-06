//! User directories with byte-preserving environment projections and native lookup.

use super::{Environment, Platform};
use std::ffi::OsStr;
use std::path::PathBuf;

fn nonempty_path(env: &Environment, key: &str) -> Option<PathBuf> {
    env.get(OsStr::new(key))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn unix_absolute_path(env: &Environment, key: &str) -> Option<PathBuf> {
    // OsStr's encoded representation preserves ASCII even for non-Unicode values.
    // Unix absolute paths start with '/', including when simulated on Windows.
    env.get(OsStr::new(key))
        .filter(|value| value.as_encoded_bytes().starts_with(b"/"))
        .map(PathBuf::from)
}

/// Projects nonempty HOME (Unix) or USERPROFILE (Windows) without OS fallback.
///
/// Returns the supplied spelling unchanged, including relative paths.
pub fn home_dir_from_env(env: &Environment, platform: Platform) -> Option<PathBuf> {
    let key = match platform {
        Platform::Linux | Platform::MacOs => "HOME",
        Platform::Windows => "USERPROFILE",
    };
    nonempty_path(env, key)
}

/// Projects the configuration directory without reading process or OS state.
///
/// Linux accepts absolute XDG_CONFIG_HOME, then HOME joined with `.config`.
/// macOS joins HOME with `Library/Application Support`; Windows uses APPDATA.
/// Missing or empty required values return `None`.
pub fn config_dir_from_env(env: &Environment, platform: Platform) -> Option<PathBuf> {
    match platform {
        Platform::Linux => unix_absolute_path(env, "XDG_CONFIG_HOME")
            .or_else(|| home_dir_from_env(env, platform).map(|home| home.join(".config"))),
        Platform::MacOs => {
            home_dir_from_env(env, platform).map(|home| home.join("Library/Application Support"))
        }
        Platform::Windows => nonempty_path(env, "APPDATA"),
    }
}

/// Projects the data directory without reading process or OS state.
///
/// Linux accepts absolute XDG_DATA_HOME, then HOME joined with `.local/share`.
/// macOS joins HOME with `Library/Application Support`; Windows uses APPDATA.
/// Missing or empty required values return `None`.
pub fn data_dir_from_env(env: &Environment, platform: Platform) -> Option<PathBuf> {
    match platform {
        Platform::Linux => unix_absolute_path(env, "XDG_DATA_HOME")
            .or_else(|| home_dir_from_env(env, platform).map(|home| home.join(".local/share"))),
        Platform::MacOs => {
            home_dir_from_env(env, platform).map(|home| home.join("Library/Application Support"))
        }
        Platform::Windows => nonempty_path(env, "APPDATA"),
    }
}

/// Projects local data, using LOCALAPPDATA on Windows and [`data_dir_from_env`]
/// on Unix. No home-derived Windows fallback is invented.
pub fn data_local_dir_from_env(env: &Environment, platform: Platform) -> Option<PathBuf> {
    match platform {
        Platform::Windows => nonempty_path(env, "LOCALAPPDATA"),
        Platform::Linux | Platform::MacOs => data_dir_from_env(env, platform),
    }
}

#[cfg(not(windows))]
fn live_environment() -> (Environment, Platform) {
    let mut env: Environment = std::env::vars_os().collect();
    #[cfg(unix)]
    if nonempty_path(&env, "HOME").is_none()
        && let Some(home) = std::env::home_dir().filter(|path| !path.as_os_str().is_empty())
    {
        env.insert("HOME".into(), home.into_os_string());
    }
    let platform = if cfg!(target_os = "macos") {
        Platform::MacOs
    } else {
        Platform::Linux
    };
    (env, platform)
}

/// Returns the native user's home, preserving nonempty Unix HOME and passwd
/// fallback. Windows uses Known Folder Profile; lookup failure returns `None`.
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        known_folder(windows_sys::Win32::UI::Shell::FOLDERID_Profile)
    }
    #[cfg(not(windows))]
    {
        let (env, platform) = live_environment();
        home_dir_from_env(&env, platform)
    }
}

/// Returns the native configuration directory, retaining Windows Known Folder
/// redirection and returning `None` on native lookup failure.
pub fn config_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        known_folder(windows_sys::Win32::UI::Shell::FOLDERID_RoamingAppData)
    }
    #[cfg(not(windows))]
    {
        let (env, platform) = live_environment();
        config_dir_from_env(&env, platform)
    }
}

/// Returns the native data directory, retaining Windows roaming Known Folder
/// redirection and returning `None` on native lookup failure.
pub fn data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        known_folder(windows_sys::Win32::UI::Shell::FOLDERID_RoamingAppData)
    }
    #[cfg(not(windows))]
    {
        let (env, platform) = live_environment();
        data_dir_from_env(&env, platform)
    }
}

/// Returns the native local data directory, retaining Windows local Known Folder
/// redirection and returning `None` on native lookup failure.
pub fn data_local_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        known_folder(windows_sys::Win32::UI::Shell::FOLDERID_LocalAppData)
    }
    #[cfg(not(windows))]
    {
        let (env, platform) = live_environment();
        data_local_dir_from_env(&env, platform)
    }
}

#[cfg(windows)]
fn known_folder(folder: windows_sys::core::GUID) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        Globalization::lstrlenW, System::Com::CoTaskMemFree, UI::Shell::SHGetKnownFolderPath,
    };

    let mut pointer = std::ptr::null_mut();
    // SAFETY: folder is a valid GUID, pointer is writable output storage, flags
    // are zero, and a null token requests the current user's known folder.
    let result = unsafe { SHGetKnownFolderPath(&folder, 0, std::ptr::null_mut(), &mut pointer) };
    let path = if result == 0 && !pointer.is_null() {
        // SAFETY: successful lookup supplies a live NUL-terminated UTF-16 buffer;
        // it remains allocated until CoTaskMemFree below.
        let length = unsafe { lstrlenW(pointer) };
        usize::try_from(length).ok().map(|length| {
            // SAFETY: length excludes the terminator and describes initialized
            // UTF-16 units in the successful API allocation, still owned here.
            let wide = unsafe { std::slice::from_raw_parts(pointer, length) };
            PathBuf::from(OsString::from_wide(wide))
        })
    } else {
        None
    };
    // SAFETY: the output is null or the COM allocation returned by this call.
    // The path has been copied; release it on both success and failure.
    unsafe { CoTaskMemFree(pointer.cast()) };
    path
}
