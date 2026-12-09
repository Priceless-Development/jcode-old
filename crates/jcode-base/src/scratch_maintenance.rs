//! Background cleanup for the tool scratch directory.
//!
//! The bash tool points `TMPDIR` and `JCODE_SCRATCH_DIR` at this directory and
//! tells agents to put large temporary files there. Agents routinely clone
//! repositories or set `CARGO_TARGET_DIR` under it for isolated builds, and a
//! single cold Rust `target/` directory can be tens of gigabytes. Nothing ever
//! removed those, so long-lived installs accumulated hundreds of gigabytes.
//!
//! This module removes top-level scratch entries whose newest modification
//! (searched recursively) is older than a retention window, skipping anything
//! that a live process is currently using as its working directory.
//!
//! Targets are the resolved default scratch directory (see
//! `storage::default_scratch_dir`) and the legacy `<jcode home>/scratch` when
//! it is a real directory, so content from older releases ages out without a
//! migration step. A custom `JCODE_SCRATCH_DIR` is never pruned. "Custom"
//! means its canonical path differs from the default and legacy directories:
//! the bash tool exports the resolved default to child processes, so an
//! inherited value equal to a Jcode-owned location does not disable pruning.

use crate::storage;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Entries with no file modified within this many days are removed.
pub const DEFAULT_SCRATCH_RETENTION_DAYS: u64 = 7;

/// Override the retention window. `0` disables scratch cleanup entirely.
pub const SCRATCH_RETENTION_ENV: &str = "JCODE_SCRATCH_RETENTION_DAYS";

/// Minimum interval between prune passes across all jcode processes.
const PRUNE_INTERVAL_SECS: u64 = 24 * 60 * 60;

const PRUNE_MARKER: &str = "scratch-prune.stamp";

/// Summary of a prune pass, mostly for logging and tests.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScratchPruneReport {
    pub removed: Vec<PathBuf>,
    pub kept: usize,
}

fn retention_from_env() -> Option<Duration> {
    let days = jcode_env::var(SCRATCH_RETENTION_ENV)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_SCRATCH_RETENTION_DAYS);
    (days > 0).then(|| Duration::from_secs(days * 24 * 60 * 60))
}

/// Remove stale entries from the default scratch directory and the legacy
/// `<jcode home>/scratch` directory.
///
/// Best-effort and rate limited to one pass per day per machine, so it is safe
/// to call from a background thread on every startup. A custom
/// `JCODE_SCRATCH_DIR` (one that is not the default or legacy location) is
/// never touched, even when nested inside a prune target.
pub fn prune_stale_scratch() {
    let Some(retention) = retention_from_env() else {
        return;
    };
    let Ok(base) = storage::jcode_dir() else {
        return;
    };
    // An empty JCODE_HOME yields a relative base; never resolve the stamp or
    // legacy dir against the daemon's working directory.
    if !base.is_absolute() {
        return;
    }
    if !prune_due(&base) {
        return;
    }
    let explicit = jcode_env::var_os("JCODE_SCRATCH_DIR")
        .filter(|value| !value.to_string_lossy().trim().is_empty())
        .map(PathBuf::from);
    let legacy = Some(base.join("scratch"));
    let (targets, custom) = scratch_prune_plan(
        storage::default_scratch_dir(),
        legacy,
        explicit,
        jcode_env::home_dir(),
    );
    if targets.is_empty() {
        return;
    }
    let busy = protected_dirs(custom, busy_process_dirs());
    for scratch in &targets {
        let report = prune_stale_scratch_in(scratch, SystemTime::now(), retention, &busy);
        if !report.removed.is_empty() {
            crate::logging::info(&format!(
                "scratch cleanup removed {} stale entr{} from {} (kept {})",
                report.removed.len(),
                if report.removed.len() == 1 {
                    "y"
                } else {
                    "ies"
                },
                scratch.display(),
                report.kept
            ));
        }
    }
    mark_pruned(&base);
}

/// Directories a prune pass should walk, canonicalized and deduplicated.
///
/// See [`scratch_prune_plan`] for the rules.
#[cfg(test)]
fn scratch_prune_targets(
    default: Option<PathBuf>,
    legacy: Option<PathBuf>,
    explicit: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Vec<PathBuf> {
    scratch_prune_plan(default, legacy, explicit, home).0
}

/// Returns `(targets, custom)`: the directories a prune pass should walk
/// (canonicalized, deduplicated) and the custom scratch directory to protect.
///
/// - `default` is included when it is an existing directory.
/// - `legacy` is included only when it is a real directory, not a symlink, and
///   resolves to a different location than `default`. A symlink is skipped so
///   its target is never walked twice.
/// - `explicit` (`JCODE_SCRATCH_DIR`) is "custom" only when its canonical path
///   differs from both the canonical default and canonical legacy directories.
///   The bash tool exports the resolved default to every child, so an explicit
///   value equal to a Jcode-owned location is not a user choice: that location
///   is still pruned and `custom` is `None`.
/// - A custom directory is never pruned: any target equal to or beneath it is
///   dropped, and it is returned as `custom` so the caller can protect it when
///   it is nested inside a target (see [`protected_dirs`]).
/// - `default` and `legacy` must be absolute paths before canonicalization. A
///   relative path would resolve against the process working directory, so it
///   is dropped.
/// - Safety floor: a candidate whose canonical path is `/`, equals `home`, or
///   is an ancestor of `home` is dropped, so a symlinked default pointing at
///   the home directory or the filesystem root is never walked.
/// - If `explicit` exists (even as a dangling symlink) but cannot be
///   canonicalized, its real location is unknown, so nothing is pruned.
fn scratch_prune_plan(
    default: Option<PathBuf>,
    legacy: Option<PathBuf>,
    explicit: Option<PathBuf>,
    home: Option<PathBuf>,
) -> (Vec<PathBuf>, Option<PathBuf>) {
    let explicit = match explicit {
        Some(dir) => match std::fs::canonicalize(&dir) {
            Ok(canonical) => Some(canonical),
            Err(_) if std::fs::symlink_metadata(&dir).is_ok() => {
                return (Vec::new(), Some(dir));
            }
            Err(_) => Some(dir),
        },
        None => None,
    };
    let home = home.map(|dir| std::fs::canonicalize(&dir).unwrap_or(dir));
    let default = default
        .filter(|dir| dir.is_absolute() && dir.is_dir())
        .and_then(|dir| std::fs::canonicalize(dir).ok());
    let legacy = legacy
        .filter(|dir| {
            dir.is_absolute()
                && std::fs::symlink_metadata(dir).is_ok_and(|meta| meta.file_type().is_dir())
        })
        .and_then(|dir| std::fs::canonicalize(dir).ok());
    let custom =
        explicit.filter(|dir| Some(dir) != default.as_ref() && Some(dir) != legacy.as_ref());
    let mut targets: Vec<PathBuf> = Vec::new();
    for candidate in [default, legacy].into_iter().flatten() {
        if candidate.parent().is_none() || home.as_ref().is_some_and(|h| h.starts_with(&candidate))
        {
            continue;
        }
        if let Some(custom) = &custom
            && candidate.starts_with(custom)
        {
            continue;
        }
        if !targets.contains(&candidate) {
            targets.push(candidate);
        }
    }
    (targets, custom)
}

/// Directories whose containing scratch entries must be kept: live process
/// directories plus the custom scratch directory, so a custom directory nested
/// inside a prune target is not removed as a stale top-level entry.
fn protected_dirs(custom: Option<PathBuf>, mut busy: Vec<PathBuf>) -> Vec<PathBuf> {
    busy.extend(custom);
    busy
}

/// True when the last completed pass is older than the interval. The marker
/// is only written after a pass finishes (see [`mark_pruned`]), so a process
/// killed mid-walk (for example by an exec reload) does not suppress the next
/// attempt for a whole day.
fn prune_due(dir: &Path) -> bool {
    let marker = dir.join(PRUNE_MARKER);
    match std::fs::metadata(&marker).and_then(|meta| meta.modified()) {
        Ok(modified) => SystemTime::now()
            .duration_since(modified)
            .map(|age| age.as_secs() >= PRUNE_INTERVAL_SECS)
            .unwrap_or(true),
        Err(_) => true,
    }
}

fn mark_pruned(dir: &Path) {
    let _ = jcode_storage::touch_stamp(&dir.join(PRUNE_MARKER));
}

/// Core of [`prune_stale_scratch`], parameterized for unit testing.
///
/// `busy` lists directories that live processes are using (for example their
/// current working directory). Any scratch entry containing one is kept.
pub fn prune_stale_scratch_in(
    scratch: &Path,
    now: SystemTime,
    retention: Duration,
    busy: &[PathBuf],
) -> ScratchPruneReport {
    let mut report = ScratchPruneReport::default();
    let Ok(entries) = std::fs::read_dir(scratch) else {
        return report;
    };
    let Some(cutoff) = now.checked_sub(retention) else {
        return report;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let in_use = busy.iter().any(|dir| dir.starts_with(&path));
        if in_use || modified_since(&path, cutoff) {
            report.kept += 1;
            continue;
        }
        let removed = match entry.file_type() {
            Ok(kind) if kind.is_dir() => remove_dir_tree(&path),
            Ok(_) => std::fs::remove_file(&path),
            Err(err) => Err(err),
        };
        match removed {
            Ok(()) => report.removed.push(path),
            Err(err) => {
                crate::logging::warn(&format!(
                    "scratch cleanup could not remove {}: {err}",
                    path.display()
                ));
                report.kept += 1;
            }
        }
    }
    report
}

/// True if `path` or anything beneath it was modified at or after `cutoff`.
/// Symlinks are inspected but never followed. Stops at the first recent hit.
///
/// Unreadable directories are skipped for mtime: their children cannot be
/// listed, so they neither keep the entry alive nor abort the walk. The entry
/// stays removable, and [`remove_dir_tree`] restores access before deleting.
/// This walk never changes permissions, so kept entries are left untouched.
fn modified_since(path: &Path, cutoff: SystemTime) -> bool {
    let mut stack = vec![path.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(metadata) = std::fs::symlink_metadata(&current) else {
            continue;
        };
        match metadata.modified() {
            Ok(modified) if modified >= cutoff => return true,
            Ok(_) => {}
            // Unknown mtime: be conservative and keep the entry.
            Err(_) => return true,
        }
        if metadata.is_dir()
            && let Ok(children) = std::fs::read_dir(&current)
        {
            stack.extend(children.flatten().map(|child| child.path()));
        }
    }
    false
}
/// Remove a stale scratch entry. On unix, owner rwx is first granted on every
/// real directory beneath it, so read-only or `mode 000` trees can be deleted.
/// Symlinks are never followed. Errors are returned for the caller to log.
fn remove_dir_tree(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    unlock_tree(path);
    std::fs::remove_dir_all(path)
}
/// Grant the owner rwx on every real directory under `root`, inclusive.
/// Nothing outside `root` is touched, and symlinks are not followed.
#[cfg(unix)]
fn unlock_tree(root: &Path) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Err(err) = unlock_dir(&dir) {
            crate::logging::warn(&format!(
                "scratch cleanup could not unlock {}: {err}",
                dir.display()
            ));
            continue;
        }
        let Ok(children) = std::fs::read_dir(&dir) else {
            continue;
        };
        for child in children.flatten() {
            if child.file_type().is_ok_and(|kind| kind.is_dir()) {
                stack.push(child.path());
            }
        }
    }
}
/// Add owner rwx to a real directory. Symlinks and non-directories are refused.
#[cfg(unix)]
fn unlock_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.is_dir() {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let mut perms = meta.permissions();
    perms.set_mode(perms.mode() | 0o700);
    std::fs::set_permissions(dir, perms)
}
/// Working directories of live processes, so an in-progress build or shell
/// sitting inside a scratch entry is never deleted out from under it.
#[cfg(target_os = "linux")]
fn busy_process_dirs() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.bytes().all(|b| b.is_ascii_digit()))
        })
        .filter_map(|entry| std::fs::read_link(entry.path().join("cwd")).ok())
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn busy_process_dirs() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn age(path: &Path, by: Duration) {
        let when = SystemTime::now() - by;
        File::options()
            .read(true)
            .open(path)
            .and_then(|file| file.set_modified(when))
            .expect("set mtime");
    }

    #[test]
    fn removes_only_entries_with_no_recent_files() {
        let temp = tempfile::tempdir().expect("tempdir");
        let scratch = temp.path();

        // Old build tree: every file and directory is old.
        let old = scratch.join("old-target/debug/deps");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("libfoo.rlib"), b"x").unwrap();
        age(&old.join("libfoo.rlib"), 30 * DAY);
        age(&old, 30 * DAY);
        age(&scratch.join("old-target/debug"), 30 * DAY);
        age(&scratch.join("old-target"), 30 * DAY);

        // Old top-level dir but a recently touched file deep inside.
        let active = scratch.join("active/deep");
        fs::create_dir_all(&active).unwrap();
        fs::write(active.join("fresh.log"), b"x").unwrap();
        age(&active, 30 * DAY);
        age(&scratch.join("active"), 30 * DAY);

        // Old loose file and a fresh loose file.
        fs::write(scratch.join("old.txt"), b"x").unwrap();
        age(&scratch.join("old.txt"), 30 * DAY);
        fs::write(scratch.join("new.txt"), b"x").unwrap();

        let report = prune_stale_scratch_in(scratch, SystemTime::now(), 7 * DAY, &[]);

        assert!(!scratch.join("old-target").exists());
        assert!(!scratch.join("old.txt").exists());
        assert!(scratch.join("active/deep/fresh.log").exists());
        assert!(scratch.join("new.txt").exists());
        assert_eq!(report.removed.len(), 2);
        assert_eq!(report.kept, 2);
    }

    #[test]
    fn keeps_entries_used_by_live_processes() {
        let temp = tempfile::tempdir().expect("tempdir");
        let scratch = temp.path();
        let busy_dir = scratch.join("busy/sub");
        fs::create_dir_all(&busy_dir).unwrap();
        age(&busy_dir, 30 * DAY);
        age(&scratch.join("busy"), 30 * DAY);

        let report = prune_stale_scratch_in(
            scratch,
            SystemTime::now(),
            7 * DAY,
            std::slice::from_ref(&busy_dir),
        );

        assert!(busy_dir.exists());
        assert!(report.removed.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_symlinks_out_of_scratch() {
        let temp = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("outside");
        fs::write(outside.path().join("precious"), b"x").unwrap();
        age(&outside.path().join("precious"), 30 * DAY);

        let scratch = temp.path().join("scratch");
        fs::create_dir_all(&scratch).unwrap();
        let entry = scratch.join("linkdir");
        fs::create_dir_all(&entry).unwrap();
        std::os::unix::fs::symlink(outside.path(), entry.join("link")).unwrap();

        // Evaluate from a year in the future so everything in scratch is
        // stale, then confirm removal did not reach through the symlink.
        let report = prune_stale_scratch_in(&scratch, SystemTime::now() + 365 * DAY, 7 * DAY, &[]);
        assert_eq!(report.removed.len(), 1);
        assert!(!entry.exists());
        assert!(outside.path().join("precious").exists());
    }

    #[cfg(unix)]
    #[test]
    fn scratch_prune_legacy_content_ages_out() {
        let home = tempfile::tempdir().expect("home");
        let default = tempfile::tempdir().expect("default");
        let legacy = home.path().join("scratch");
        fs::create_dir_all(&legacy).unwrap();
        let stale = legacy.join("old-clone");
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join("f"), b"x").unwrap();
        age(&stale.join("f"), 30 * DAY);
        age(&stale, 30 * DAY);
        let fresh = legacy.join("fresh");
        fs::write(&fresh, b"y").unwrap();

        let targets = scratch_prune_targets(
            Some(default.path().to_path_buf()),
            Some(legacy.clone()),
            None,
            None,
        );
        let legacy_canon = fs::canonicalize(&legacy).unwrap();
        assert_eq!(targets.len(), 2);
        assert!(targets.contains(&legacy_canon));

        let report = prune_stale_scratch_in(&legacy_canon, SystemTime::now(), 7 * DAY, &[]);
        assert_eq!(report.removed.len(), 1);
        assert!(!stale.exists());
        assert!(fresh.exists());
    }

    #[test]
    fn scratch_prune_custom_scratch_is_never_a_target() {
        let home = tempfile::tempdir().expect("home");
        let custom = tempfile::tempdir().expect("custom");
        let legacy = home.path().join("scratch");
        fs::create_dir_all(&legacy).unwrap();

        // Explicit equal to the default is Jcode-owned, not custom: the
        // default is still pruned and nothing extra is protected.
        let (targets, custom_dir) = scratch_prune_plan(
            Some(custom.path().to_path_buf()),
            None,
            Some(custom.path().to_path_buf()),
            None,
        );
        assert_eq!(targets, vec![fs::canonicalize(custom.path()).unwrap()]);
        assert_eq!(custom_dir, None);

        // A default nested under a different custom dir is protected. The
        // legacy dir sits outside the override, so it may still be a target.
        let nested = custom.path().join("inner");
        fs::create_dir_all(&nested).unwrap();
        let (targets, custom_dir) = scratch_prune_plan(
            Some(nested),
            Some(legacy.clone()),
            Some(custom.path().to_path_buf()),
            None,
        );
        let custom_canon = fs::canonicalize(custom.path()).unwrap();
        assert_eq!(custom_dir, Some(custom_canon.clone()));
        assert!(
            targets.iter().all(|t| !t.starts_with(&custom_canon)),
            "custom override must not be pruned: {targets:?}"
        );
        assert_eq!(targets, vec![fs::canonicalize(&legacy).unwrap()]);
    }

    #[test]
    fn scratch_prune_explicit_equal_to_legacy_is_not_custom() {
        let home = tempfile::tempdir().expect("home");
        let default = tempfile::tempdir().expect("default");
        let legacy = home.path().join("scratch");
        fs::create_dir_all(&legacy).unwrap();
        let (targets, custom) = scratch_prune_plan(
            Some(default.path().to_path_buf()),
            Some(legacy.clone()),
            Some(legacy.clone()),
            None,
        );
        assert_eq!(custom, None);
        assert_eq!(targets.len(), 2);
    }

    #[test]
    fn scratch_prune_custom_nested_in_default_is_kept() {
        let default = tempfile::tempdir().expect("default");
        let mine = default.path().join("mine");
        fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("f"), b"x").unwrap();
        age(&mine.join("f"), 30 * DAY);
        age(&mine, 30 * DAY);
        let stale = default.path().join("stale");
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join("f"), b"x").unwrap();
        age(&stale.join("f"), 30 * DAY);
        age(&stale, 30 * DAY);

        let (targets, custom) = scratch_prune_plan(
            Some(default.path().to_path_buf()),
            None,
            Some(mine.clone()),
            None,
        );
        assert_eq!(targets, vec![fs::canonicalize(default.path()).unwrap()]);
        assert_eq!(custom, Some(fs::canonicalize(&mine).unwrap()));

        let protected = protected_dirs(custom, Vec::new());
        let report = prune_stale_scratch_in(&targets[0], SystemTime::now(), 7 * DAY, &protected);
        assert_eq!(report.removed.len(), 1);
        assert!(mine.join("f").exists(), "custom dir must be kept");
        assert!(!stale.exists());
    }

    #[cfg(unix)]
    #[test]
    fn scratch_prune_legacy_symlink_to_default_is_walked_once() {
        let home = tempfile::tempdir().expect("home");
        let default = tempfile::tempdir().expect("default");
        let legacy = home.path().join("scratch");
        std::os::unix::fs::symlink(default.path(), &legacy).unwrap();

        let targets =
            scratch_prune_targets(Some(default.path().to_path_buf()), Some(legacy), None, None);
        let default_canon = fs::canonicalize(default.path()).unwrap();
        assert_eq!(targets, vec![default_canon]);
    }

    #[test]
    fn scratch_prune_relative_candidates_are_rejected() {
        let tmp = tempfile::tempdir().expect("tmp");
        // A real `scratch` dir exists, but the relative input must be dropped
        // before canonicalize can resolve it against the working directory.
        fs::create_dir_all(tmp.path().join("scratch")).unwrap();
        let (targets, custom) = scratch_prune_plan(
            Some(PathBuf::from("scratch")),
            Some(PathBuf::from("scratch")),
            None,
            None,
        );
        assert!(targets.is_empty(), "relative input must not be a target");
        assert_eq!(custom, None);
    }

    #[cfg(unix)]
    #[test]
    fn scratch_prune_safety_floor_rejects_home_root_and_ancestors() {
        let outer = tempfile::tempdir().expect("outer");
        let home = outer.path().join("home");
        fs::create_dir_all(home.join("cache/scratch")).unwrap();

        // Symlinked default pointing at home is dropped.
        let link = outer.path().join("link");
        std::os::unix::fs::symlink(&home, &link).unwrap();
        let targets = scratch_prune_targets(Some(link), None, None, Some(home.clone()));
        assert!(targets.is_empty(), "home must not be a target: {targets:?}");

        // An ancestor of home is dropped too, as is the filesystem root.
        let targets = scratch_prune_targets(
            Some(outer.path().to_path_buf()),
            None,
            None,
            Some(home.clone()),
        );
        assert!(targets.is_empty());
        let targets = scratch_prune_targets(Some(PathBuf::from("/")), None, None, None);
        assert!(targets.is_empty(), "root must not be a target");

        // A real directory under home is still a target.
        let real = home.join("cache/scratch");
        let targets = scratch_prune_targets(Some(real.clone()), None, None, Some(home));
        assert_eq!(targets, vec![fs::canonicalize(real).unwrap()]);
    }

    #[cfg(unix)]
    #[test]
    fn removes_stale_entries_with_unreadable_subdirs() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().expect("tmp");
        let scratch = tmp.path();

        // Stale entry whose subdirs are unreadable (mode 000) or read-only (0o500).
        let stale = scratch.join("stale");
        let locked = stale.join("backups");
        let locked_file = locked.join("state.bin");
        let readonly = stale.join("pkg/inner");
        let readonly_file = readonly.join("f");
        fs::create_dir_all(&locked).unwrap();
        fs::write(&locked_file, b"x").unwrap();
        fs::create_dir_all(&readonly).unwrap();
        fs::write(&readonly_file, b"x").unwrap();
        // Age while still readable: children first, then their directories.
        for path in [
            &locked_file,
            &locked,
            &readonly_file,
            &readonly,
            &stale.join("pkg"),
            &stale,
        ] {
            age(path, 30 * DAY);
        }
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        fs::set_permissions(&readonly, fs::Permissions::from_mode(0o500)).unwrap();

        // Fresh neighbour: recent mtime, so it must be kept.
        let fresh = scratch.join("fresh");
        fs::create_dir_all(fresh.join("ro")).unwrap();
        fs::write(fresh.join("ro/f"), b"x").unwrap();

        let report = prune_stale_scratch_in(scratch, SystemTime::now(), 7 * DAY, &[]);

        assert!(!stale.exists(), "stale tree with unreadable subdirs must be removed");
        assert_eq!(report.removed, vec![stale]);
        assert!(fresh.join("ro/f").exists(), "fresh entry must be kept");
        assert_eq!(report.kept, 1);
    }

    #[cfg(unix)]
    #[test]
    fn scratch_prune_unresolvable_explicit_prunes_nothing() {
        let tmp = tempfile::tempdir().expect("tmp");
        let default = tmp.path().join("default");
        fs::create_dir_all(&default).unwrap();
        // A self-referential symlink exists but cannot be canonicalized.
        let explicit = tmp.path().join("loop");
        std::os::unix::fs::symlink(&explicit, &explicit).unwrap();
        let (targets, _) = scratch_prune_plan(Some(default), None, Some(explicit), None);
        assert!(targets.is_empty());
    }
}
