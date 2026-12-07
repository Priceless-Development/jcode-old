//! Resolution of the per-tool scratch directory.
//!
//! Precedence, highest first:
//!
//! - non-empty `JCODE_SCRATCH_DIR`
//! - `$JCODE_HOME/scratch` when `JCODE_HOME` is set (keeps sandboxed runs isolated)
//! - `<cache_dir>/jcode/scratch`
//! - `~/.jcode/scratch` when no cache directory resolves

use std::ffi::OsString;
use std::path::PathBuf;

/// Pure resolver. Takes every input explicitly so tests need no process env.
fn resolve_scratch_dir(
    explicit: Option<OsString>,
    jcode_home: Option<OsString>,
    cache_dir: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(explicit) = non_empty(explicit) {
        return Some(PathBuf::from(explicit));
    }
    if let Some(jcode_home) = non_empty(jcode_home) {
        return Some(PathBuf::from(jcode_home).join("scratch"));
    }
    if let Some(cache) = cache_dir.filter(|dir| !dir.as_os_str().is_empty()) {
        return Some(cache.join("jcode").join("scratch"));
    }
    home.filter(|dir| !dir.as_os_str().is_empty())
        .map(|home| home.join(".jcode").join("scratch"))
}

fn non_empty(value: Option<OsString>) -> Option<OsString> {
    value.filter(|value| !value.to_string_lossy().trim().is_empty())
}

/// Scratch directory for tools, honoring `JCODE_SCRATCH_DIR` when set.
pub fn scratch_dir() -> Option<PathBuf> {
    resolve_scratch_dir(
        jcode_env::var_os("JCODE_SCRATCH_DIR"),
        jcode_env::var_os("JCODE_HOME"),
        jcode_env::cache_dir(),
        jcode_env::home_dir(),
    )
}

/// The default scratch directory, ignoring `JCODE_SCRATCH_DIR`.
///
/// Retention uses this to find the directory Jcode owns, even when a custom
/// override is in effect for the current process.
pub fn default_scratch_dir() -> Option<PathBuf> {
    resolve_scratch_dir(
        None,
        jcode_env::var_os("JCODE_HOME"),
        jcode_env::cache_dir(),
        jcode_env::home_dir(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn os(value: &str) -> Option<OsString> {
        Some(OsString::from(value))
    }

    #[test]
    fn scratch_dir_default_on_linux_uses_cache_jcode_scratch() {
        let dir = resolve_scratch_dir(
            None,
            None,
            Some(PathBuf::from("/c")),
            Some(PathBuf::from("/home/u")),
        );
        assert_eq!(dir, Some(PathBuf::from("/c/jcode/scratch")));
    }

    #[test]
    fn scratch_dir_explicit_override_wins() {
        let dir = resolve_scratch_dir(
            os("/x"),
            os("/h"),
            Some(PathBuf::from("/c")),
            Some(PathBuf::from("/home/u")),
        );
        assert_eq!(dir, Some(PathBuf::from("/x")));
    }

    #[test]
    fn scratch_dir_empty_override_is_ignored() {
        let cache = Some(PathBuf::from("/c"));
        let home = Some(PathBuf::from("/home/u"));
        assert_eq!(
            resolve_scratch_dir(os(""), None, cache.clone(), home.clone()),
            Some(PathBuf::from("/c/jcode/scratch"))
        );
        assert_eq!(
            resolve_scratch_dir(os("   "), None, cache, home),
            Some(PathBuf::from("/c/jcode/scratch"))
        );
    }

    #[test]
    fn scratch_dir_sandboxed_home_stays_isolated() {
        let dir = resolve_scratch_dir(
            None,
            os("/sandbox/home"),
            Some(PathBuf::from("/c")),
            Some(PathBuf::from("/home/u")),
        );
        assert_eq!(dir, Some(PathBuf::from("/sandbox/home/scratch")));
    }

    #[test]
    fn scratch_dir_no_cache_falls_back_to_home_jcode_scratch() {
        let dir = resolve_scratch_dir(None, None, None, Some(PathBuf::from("/home/u")));
        assert_eq!(dir, Some(PathBuf::from("/home/u/.jcode/scratch")));
    }

    #[test]
    fn scratch_dir_nothing_resolves_to_none() {
        assert_eq!(resolve_scratch_dir(None, None, None, None), None);
    }

    #[test]
    fn scratch_dir_result_is_under_expected_root() {
        let dir = resolve_scratch_dir(None, None, Some(PathBuf::from("/c")), None).unwrap();
        assert!(dir.starts_with(Path::new("/c/jcode")));
    }
}
