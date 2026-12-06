//! Locale discovery using environment policy or the Windows regional locale.

use super::Environment;

/// Resolves a locale from `LC_ALL`, `LC_MESSAGES`, then `LANG` in a snapshot.
///
/// Missing, empty, non-Unicode, `C`, and `POSIX` candidates are skipped, including
/// candidates that become empty or special after removing encoding and modifier
/// suffixes. Underscores become hyphens; casing and other characters are retained.
/// `LANGUAGE` is intentionally ignored. This function never reads process state.
pub fn locale_from_env(env: &Environment) -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| {
            let value = env.get(std::ffi::OsStr::new(key))?.to_str()?;
            let locale = value.split(['.', '@']).next()?;
            if matches!(locale, "" | "C" | "POSIX") {
                return None;
            }
            Some(locale.replace('_', "-"))
        })
}

/// Resolves the locale from a process environment snapshot on Unix and macOS.
///
/// Uses the same precedence and normalization as [`locale_from_env`], rather
/// than macOS preferred-language settings. Returns `None` without a candidate.
#[cfg(not(windows))]
pub fn get_locale() -> Option<String> {
    locale_from_env(&std::env::vars_os().collect())
}

/// Returns the Windows user's regional locale, such as `ru-RU`.
///
/// Uses `GetUserDefaultLocaleName`, independently of environment variables and
/// preferred UI languages. Returns `None` on API failure or malformed output.
#[cfg(windows)]
pub fn get_locale() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    use windows_sys::Win32::System::SystemServices::LOCALE_NAME_MAX_LENGTH;

    let mut buffer = [0_u16; LOCALE_NAME_MAX_LENGTH as usize];
    let capacity = i32::try_from(buffer.len()).ok()?;
    // SAFETY: The writable, initialized UTF-16 buffer holds exactly `capacity`
    // elements and remains alive for the call. The API retains no pointer and
    // writes at most the supplied number of elements, including its final NUL.
    let count = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), capacity) };
    let count = usize::try_from(count).ok()?;
    let (terminator, name) = buffer.get(..count)?.split_last()?;
    if *terminator != 0 || name.is_empty() || name.contains(&0) {
        return None;
    }
    String::from_utf16(name).ok()
}
