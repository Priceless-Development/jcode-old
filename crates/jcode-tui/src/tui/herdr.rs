//! Native agent-state reporting for the herdr terminal multiplexer.
//!
//! When jcode runs inside a herdr pane (`HERDR_ENV=1`), it reports its state
//! (`idle` / `working` / `blocked`), the command that resumes the current
//! session, and releases the pane when the user quits. `blocked` is reported
//! while a tool call waits on a permission decision. The TUI sets it from the
//! server's `permission_wait` / `permission_resolved` events. See
//! <https://herdr.dev/docs/add-herdr-support/>.
//!
//! Reports go through `"$HERDR_BIN_PATH" pane report-agent ...` on a single
//! background thread. Only the latest pending report is kept, every command
//! has a short timeout, and failures are ignored so herdr can never slow down
//! or break the TUI. Outside herdr every entry point is a no-op.

use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Stable integration id. Must not start with `herdr:`.
const SOURCE: &str = "jcode";
/// Agent name shown in herdr's sidebar and `herdr agent list`.
const AGENT: &str = "jcode";
/// Upper bound on a single herdr CLI call.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
/// herdr's resume argv limits.
const MAX_RESUME_ARGS: usize = 64;
const MAX_RESUME_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Idle,
    Working,
    /// Waiting on a user decision. Only reported once the server delivers a
    /// permission wait to this client.
    Blocked,
}

impl AgentState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Blocked => "blocked",
        }
    }
}

/// A state report plus, when known, the session that `resume_argv` reopens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateReport {
    pub state: AgentState,
    pub session_id: Option<String>,
    pub resume_argv: Option<Vec<String>>,
    /// Display label for the pane, already cut to [`MAX_LABEL_CELLS`].
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HerdrEnv {
    bin: String,
    pane_id: String,
}

impl HerdrEnv {
    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let non_empty = |key: &str| get(key).filter(|value| !value.trim().is_empty());
        if non_empty("HERDR_ENV").as_deref() != Some("1") {
            return None;
        }
        // The socket must exist for the CLI to reach herdr; require it as the
        // docs do, even though we talk to herdr through its binary.
        non_empty("HERDR_SOCKET_PATH")?;
        Some(Self {
            bin: non_empty("HERDR_BIN_PATH")?,
            pane_id: non_empty("HERDR_PANE_ID")?,
        })
    }
}

enum Job {
    Report(StateReport),
}

#[derive(Default)]
struct Slot {
    pending: Option<Job>,
    released: bool,
}

struct Reporter {
    env: HerdrEnv,
    slot: Arc<(Mutex<Slot>, Condvar)>,
    last_submitted: Mutex<Option<StateReport>>,
}

static REPORTER: OnceLock<Option<Reporter>> = OnceLock::new();
static LAST_SEQ: Mutex<u64> = Mutex::new(0);
/// Set once herdr rejects a report carrying a resume command. herdr older
/// than 0.9.2 fails the whole report with a usage error on the `--` resume
/// separator, so after that we keep reporting state without it.
static RESUME_UNSUPPORTED: AtomicBool = AtomicBool::new(false);
/// Set once `pane rename` fails with a usage error. Labels are then dropped
/// while state and session id keep flowing.
static LABEL_UNSUPPORTED: AtomicBool = AtomicBool::new(false);
/// Label most recently applied to the pane, so state-only reports do not
/// rename the pane again.
static LAST_LABEL: Mutex<Option<String>> = Mutex::new(None);
/// Pane labels are chrome: keep them within one compact sidebar row.
const MAX_LABEL_CELLS: usize = 30;

fn reporter() -> Option<&'static Reporter> {
    REPORTER
        .get_or_init(|| {
            let env = HerdrEnv::from_lookup(|key| jcode_env::var(key).ok())?;
            crate::logging::info(&format!(
                "herdr: reporting agent state for pane {}",
                env.pane_id
            ));
            let slot = Arc::new((Mutex::new(Slot::default()), Condvar::new()));
            let worker_slot = Arc::clone(&slot);
            let worker_env = env.clone();
            let spawned = std::thread::Builder::new()
                .name("herdr-reporter".into())
                .spawn(move || worker_loop(worker_env, worker_slot));
            if let Err(error) = spawned {
                crate::logging::warn(&format!("herdr: failed to start reporter: {error}"));
                return None;
            }
            Some(Reporter {
                env,
                slot,
                last_submitted: Mutex::new(None),
            })
        })
        .as_ref()
}

/// Report the current state and session. Cheap enough for every UI tick:
/// outside herdr it returns immediately, and unchanged state is dropped
/// without allocating. A newer report replaces one that has not been sent.
pub fn sync(state: AgentState, session_id: Option<&str>) {
    sync_labeled(state, session_id, None);
}

/// Like [`sync`], plus the pane label (session title or name). A changed
/// label triggers a report even when state and session are unchanged.
pub fn sync_labeled(state: AgentState, session_id: Option<&str>, label: Option<&str>) {
    let label = label
        .map(|label| jcode_session_types::fit_cells(label.trim(), MAX_LABEL_CELLS))
        .filter(|label| !label.is_empty());
    let Some(reporter) = reporter() else {
        return;
    };
    let report = {
        let mut last = lock(&reporter.last_submitted);
        if last.as_ref().is_some_and(|last| {
            last.state == state && last.session_id.as_deref() == session_id && last.label == label
        }) {
            return;
        }
        let report = StateReport {
            state,
            session_id: session_id.map(str::to_owned),
            resume_argv: session_id
                .and_then(|id| resume_argv_for_session(id, |key| jcode_env::var(key).ok())),
            label,
        };
        *last = Some(report.clone());
        report
    };
    let (slot, wake) = &*reporter.slot;
    let mut slot = lock(slot);
    if slot.released {
        return;
    }
    slot.pending = Some(Job::Report(report));
    wake.notify_one();
}

/// Release the pane because the user is quitting jcode. Blocks for at most
/// [`COMMAND_TIMEOUT`]. Do not call this when jcode is about to exec itself
/// (reload/update) since the same agent keeps running in the pane.
/// Does nothing when `[status] herdr_cli = false`, matching `sync`.
pub fn release() {
    if !crate::config::config().status.herdr_cli {
        return;
    }
    let Some(reporter) = reporter() else {
        return;
    };
    {
        let mut slot = lock(&reporter.slot.0);
        if slot.released {
            return;
        }
        slot.released = true;
        slot.pending = None;
    }
    let seq = next_seq();
    run_herdr(&reporter.env.bin, &release_args(&reporter.env.pane_id, seq));
}

fn worker_loop(env: HerdrEnv, slot: Arc<(Mutex<Slot>, Condvar)>) {
    let (lock_slot, wake) = &*slot;
    loop {
        let job = {
            let mut guard = lock(lock_slot);
            loop {
                if guard.released {
                    return;
                }
                if let Some(job) = guard.pending.take() {
                    break job;
                }
                guard = wake.wait(guard).unwrap_or_else(|e| e.into_inner());
            }
        };
        match job {
            Job::Report(report) => {
                send_report(&env, report);
            }
        }
    }
}

fn send_report(env: &HerdrEnv, mut report: StateReport) {
    if RESUME_UNSUPPORTED.load(Ordering::Relaxed) {
        report.resume_argv = None;
    }
    let label = report.label.take();
    let status = run_herdr(&env.bin, &report_args(&env.pane_id, &report, next_seq()));
    send_label(env, label);
    // Only a usage error on a report that carried a resume command means
    // "this herdr predates resume". Timeouts and other failures are retried
    // naturally by the next state change and must not disable resume.
    if !(is_usage_error(status) && resume_command(&report).is_some()) {
        return;
    }
    report.resume_argv = None;
    let retry = run_herdr(&env.bin, &report_args(&env.pane_id, &report, next_seq()));
    if retry.is_some_and(|status| status.success()) {
        RESUME_UNSUPPORTED.store(true, Ordering::Relaxed);
        crate::logging::info(
            "herdr: this herdr rejects resume commands (needs 0.9.2+), reporting state only",
        );
    }
}

/// Apply the session label to the pane, and to its tab when the pane is the
/// tab's only pane. `report-agent --message` only explains a block and does
/// not show as a label (probed on herdr 0.9.5), so the label goes through
/// `pane rename` / `tab rename`. Only a changed label is sent. A usage error
/// from an old herdr turns labels off for the process; state, session id and
/// resume keep flowing through `report-agent`.
fn send_label(env: &HerdrEnv, label: Option<String>) {
    let Some(label) = label else {
        return;
    };
    if LABEL_UNSUPPORTED.load(Ordering::Relaxed) {
        return;
    }
    {
        let last = lock(&LAST_LABEL);
        if last.as_deref() == Some(label.as_str()) {
            return;
        }
    }
    let status = run_herdr(&env.bin, &pane_rename_args(&env.pane_id, &label));
    if is_usage_error(status) {
        LABEL_UNSUPPORTED.store(true, Ordering::Relaxed);
        crate::logging::info("herdr: this herdr rejects pane rename, reporting without labels");
        return;
    }
    if !status.is_some_and(|status| status.success()) {
        return;
    }
    *lock(&LAST_LABEL) = Some(label.clone());
    let (_, pane_json) = run_herdr_capture(&env.bin, &pane_get_args(&env.pane_id), true);
    let Some(tab_id) = json_str(&pane_json, &["result", "pane", "tab_id"]) else {
        return;
    };
    let (_, tab_json) = run_herdr_capture(&env.bin, &tab_get_args(&tab_id), true);
    if json_u64(&tab_json, &["result", "tab", "pane_count"]) == Some(1) {
        run_herdr(&env.bin, &tab_rename_args(&tab_id, &label));
    }
}

fn pane_rename_args(pane_id: &str, label: &str) -> Vec<String> {
    vec!["pane".into(), "rename".into(), pane_id.into(), label.into()]
}

fn pane_get_args(pane_id: &str) -> Vec<String> {
    vec!["pane".into(), "get".into(), pane_id.into()]
}

fn tab_get_args(tab_id: &str) -> Vec<String> {
    vec!["tab".into(), "get".into(), tab_id.into()]
}

fn tab_rename_args(tab_id: &str, label: &str) -> Vec<String> {
    vec!["tab".into(), "rename".into(), tab_id.into(), label.into()]
}

fn json_path(json: &str, path: &[&str]) -> Option<serde_json::Value> {
    let mut value: serde_json::Value = serde_json::from_str(json).ok()?;
    for key in path {
        value = value.get_mut(*key)?.take();
    }
    Some(value)
}

fn json_str(json: &str, path: &[&str]) -> Option<String> {
    json_path(json, path)?.as_str().map(str::to_owned)
}

fn json_u64(json: &str, path: &[&str]) -> Option<u64> {
    json_path(json, path)?.as_u64()
}

/// Exit code clap-based CLIs such as herdr use for argument/usage errors.
const USAGE_ERROR_EXIT_CODE: i32 = 2;

fn is_usage_error(status: Option<ExitStatus>) -> bool {
    status.and_then(|status| status.code()) == Some(USAGE_ERROR_EXIT_CODE)
}

/// The resume command [`report_args`] sends after `--`, if any. herdr only
/// accepts one alongside a session id, and only when it passes its validation.
fn resume_command(report: &StateReport) -> Option<&Vec<String>> {
    report.session_id.as_ref()?;
    report
        .resume_argv
        .as_ref()
        .filter(|argv| valid_resume_argv(argv))
}

/// Strictly increasing across reports, sessions, and exec reloads: wall-clock
/// microseconds, bumped past the previous value if the clock stalls.
fn next_seq() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0);
    let mut last = lock(&LAST_SEQ);
    *last = now.max(last.saturating_add(1));
    *last
}

fn report_args(pane_id: &str, report: &StateReport, seq: u64) -> Vec<String> {
    let mut args: Vec<String> = [
        "pane",
        "report-agent",
        pane_id,
        "--source",
        SOURCE,
        "--agent",
        AGENT,
        "--state",
        report.state.as_str(),
        "--seq",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.push(seq.to_string());
    if let Some(session_id) = report.session_id.as_deref() {
        args.push("--agent-session-id".into());
        args.push(session_id.to_string());
        if let Some(argv) = resume_command(report) {
            args.push("--".into());
            args.extend(argv.iter().cloned());
        }
    }
    args
}

fn release_args(pane_id: &str, seq: u64) -> Vec<String> {
    vec![
        "pane".into(),
        "release-agent".into(),
        pane_id.into(),
        "--source".into(),
        SOURCE.into(),
        "--agent".into(),
        AGENT.into(),
        "--seq".into(),
        seq.to_string(),
    ]
}

/// herdr rejects resume commands whose first word is a path, that contain an
/// apostrophe or control character, or that exceed 64 args / 8 KiB.
pub fn valid_resume_argv(argv: &[String]) -> bool {
    let Some(program) = argv.first() else {
        return false;
    };
    if program.is_empty() || program.contains('/') || program.contains('\\') {
        return false;
    }
    if argv.len() > MAX_RESUME_ARGS {
        return false;
    }
    let total: usize = argv.iter().map(|arg| arg.len()).sum::<usize>() + argv.len();
    if total > MAX_RESUME_BYTES {
        return false;
    }
    argv.iter()
        .all(|arg| !arg.contains('\'') && !arg.chars().any(char::is_control))
}

/// Command that reopens `session_id` from the pane's working directory,
/// keeping SSH attach targets and self-dev mode so the resumed client
/// behaves like this one. The model and provider live with the session.
fn resume_argv_for_session(
    session_id: &str,
    get: impl Fn(&str) -> Option<String>,
) -> Option<Vec<String>> {
    let mut argv = vec!["jcode".to_string()];
    if let Some(host) = get("JCODE_SSH_REMOTE").filter(|h| !h.trim().is_empty()) {
        argv.extend(["--ssh".to_string(), host]);
        for (flag, variable) in [
            ("--ssh-binary", "JCODE_SSH_BINARY"),
            ("--ssh-server-socket", "JCODE_SSH_SERVER_SOCKET"),
            ("--remote-working-dir", "JCODE_SSH_WORKING_DIR"),
        ] {
            if let Some(value) = get(variable) {
                argv.extend([flag.to_string(), value]);
            }
        }
    }
    argv.extend(["--resume".to_string(), session_id.to_string()]);
    if get(jcode_selfdev_types::CLIENT_SELFDEV_ENV).is_some() {
        argv.push("self-dev".to_string());
    }
    valid_resume_argv(&argv).then_some(argv)
}

/// Run one herdr CLI call with a timeout. Returns its exit status, or `None`
/// when it could not be started or timed out.
fn run_herdr(bin: &str, args: &[String]) -> Option<ExitStatus> {
    run_herdr_capture(bin, args, false).0
}

/// [`run_herdr`] that can also return stdout (herdr's JSON replies are far
/// smaller than a pipe buffer, so reading after exit cannot block).
fn run_herdr_capture(bin: &str, args: &[String], capture: bool) -> (Option<ExitStatus>, String) {
    let child = jcode_env::command(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(if capture {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::null())
        .env("JCODE_HOOKS_DISABLED", "1")
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            crate::logging::warn(&format!("herdr: failed to run {bin}: {error}"));
            return (None, String::new());
        }
    };
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    crate::logging::info(&format!(
                        "herdr: `{} {}` exited with {status}",
                        bin,
                        args.get(1).map(String::as_str).unwrap_or("")
                    ));
                }
                let mut out = String::new();
                if capture && let Some(mut stdout) = child.stdout.take() {
                    use std::io::Read;
                    let _ = stdout.read_to_string(&mut out);
                }
                return (Some(status), out);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                crate::logging::warn("herdr: report timed out");
                return (None, String::new());
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Option<HerdrEnv> {
        let map: std::collections::HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        HerdrEnv::from_lookup(|key| map.get(key).cloned())
    }

    #[test]
    fn activates_only_inside_herdr_with_all_vars() {
        let full = [
            ("HERDR_ENV", "1"),
            ("HERDR_PANE_ID", "p1"),
            ("HERDR_BIN_PATH", "/usr/bin/herdr"),
            ("HERDR_SOCKET_PATH", "/tmp/herdr.sock"),
        ];
        assert_eq!(
            env(&full),
            Some(HerdrEnv {
                bin: "/usr/bin/herdr".into(),
                pane_id: "p1".into()
            })
        );
        assert_eq!(env(&[]), None);
        let mut not_one = full;
        not_one[0] = ("HERDR_ENV", "0");
        assert_eq!(env(&not_one), None);
        for skip in 1..full.len() {
            let partial: Vec<_> = full
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != skip)
                .map(|(_, kv)| *kv)
                .collect();
            assert_eq!(env(&partial), None, "missing {}", full[skip].0);
        }
    }

    /// A permission wait reports `--state blocked` through the same argv builder
    /// as working and idle. Without the `Blocked` mapping the argument is wrong.
    mod status_event {
        use super::super::*;

        #[test]
        fn blocked_report_args_state_blocked() {
            let report = StateReport {
                state: AgentState::Blocked,
                session_id: None,
                resume_argv: None,
                label: None,
            };
            let args = report_args("pane-blocked-1", &report, 9);
            let state_at = args
                .iter()
                .position(|a| a == "--state")
                .expect("--state flag present");
            assert_eq!(args[state_at + 1], "blocked");
            assert_eq!(args[2], "pane-blocked-1");
        }
    }

    #[test]
    fn report_args_include_resume_command_after_separator() {
        let report = StateReport {
            state: AgentState::Idle,
            session_id: Some("session_fox_123".into()),
            resume_argv: resume_argv_for_session("session_fox_123", |_| None),
            label: None,
        };
        assert_eq!(
            report_args("p1", &report, 42),
            [
                "pane",
                "report-agent",
                "p1",
                "--source",
                "jcode",
                "--agent",
                "jcode",
                "--state",
                "idle",
                "--seq",
                "42",
                "--agent-session-id",
                "session_fox_123",
                "--",
                "jcode",
                "--resume",
                "session_fox_123"
            ]
        );
    }

    #[test]
    fn report_args_without_session_omit_resume() {
        let report = StateReport {
            state: AgentState::Working,
            session_id: None,
            resume_argv: None,
            label: None,
        };
        let args = report_args("p1", &report, 7);
        assert_eq!(&args[7..], ["--state", "working", "--seq", "7"]);
    }

    #[test]
    fn release_args_match_herdr_cli() {
        assert_eq!(
            release_args("p1", 9),
            [
                "pane",
                "release-agent",
                "p1",
                "--source",
                "jcode",
                "--agent",
                "jcode",
                "--seq",
                "9"
            ]
        );
    }

    #[test]
    fn resume_argv_validation_follows_herdr_rules() {
        let ok =
            |v: &[&str]| valid_resume_argv(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(ok(&["jcode", "--resume", "session_a"]));
        assert!(!ok(&[]));
        assert!(!ok(&["/usr/bin/jcode"]));
        assert!(!ok(&["jcode", "it's"]));
        assert!(!ok(&["jcode", "a\nb"]));
        assert!(!ok(&vec!["x"; 65]));
        assert!(!ok(&["jcode", &"x".repeat(9000)]));
        assert_eq!(resume_argv_for_session("bad'id", |_| None), None);
    }

    #[test]
    fn resume_argv_keeps_ssh_target_and_selfdev() {
        let vars: std::collections::HashMap<&str, &str> = [
            ("JCODE_SSH_REMOTE", "devbox"),
            ("JCODE_SSH_WORKING_DIR", "/srv/repo"),
            (jcode_selfdev_types::CLIENT_SELFDEV_ENV, "1"),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            resume_argv_for_session("session_a", |k| vars.get(k).map(|v| v.to_string())).unwrap(),
            [
                "jcode",
                "--ssh",
                "devbox",
                "--remote-working-dir",
                "/srv/repo",
                "--resume",
                "session_a",
                "self-dev"
            ]
        );
    }

    #[test]
    fn seq_is_strictly_increasing() {
        let a = next_seq();
        let b = next_seq();
        let c = next_seq();
        assert!(a < b && b < c);
    }

    /// Fake herdr for `send_report` tests. Each call is logged; any call
    /// carrying the `--` resume separator exits with `resume_exit_code`.
    /// Holds the test lock and resets [`RESUME_UNSUPPORTED`] on drop, so a
    /// failing assertion cannot leak the global flag into other tests.
    #[cfg(unix)]
    struct FakeHerdr {
        dir: std::path::PathBuf,
        env: HerdrEnv,
        _serial: std::sync::MutexGuard<'static, ()>,
    }

    #[cfg(unix)]
    impl FakeHerdr {
        fn new(resume_exit_code: i32) -> Self {
            Self::with_rename(resume_exit_code, 0, 1)
        }

        /// `rename_exit_code` is what `pane rename` exits with; `tab_panes`
        /// is the pane count `tab get` reports.
        fn with_rename(resume_exit_code: i32, rename_exit_code: i32, tab_panes: u64) -> Self {
            use std::os::unix::fs::PermissionsExt;
            static SERIAL: Mutex<()> = Mutex::new(());
            let serial = lock(&SERIAL);
            Self::reset_flags();
            let dir = std::env::temp_dir().join(format!(
                "jcode-herdr-fake-{}-{}",
                std::process::id(),
                next_seq()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let bin = dir.join("herdr");
            // The script logs next to itself via `$0` rather than embedding
            // the temp path, so any `TMPDIR` (spaces, quotes) works.
            let script = "#!/bin/sh\n\
echo \"$*\" >> \"$(dirname \"$0\")/calls.log\"\n\
case \"$1 $2\" in\n\
  \"pane rename\") exit RENAME ;;\n\
  \"pane get\") echo '{\"result\":{\"pane\":{\"tab_id\":\"t1\"}}}'; exit 0 ;;\n\
  \"tab get\") echo '{\"result\":{\"tab\":{\"pane_count\":PANES}}}'; exit 0 ;;\n\
esac\n\
for a in \"$@\"; do [ \"$a\" = -- ] && exit RESUME; done\n\
exit 0\n"
                .replace("RENAME", &rename_exit_code.to_string())
                .replace("PANES", &tab_panes.to_string())
                .replace("RESUME", &resume_exit_code.to_string());
            std::fs::write(&bin, script).unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            let env = HerdrEnv {
                bin: bin.display().to_string(),
                pane_id: "p1".into(),
            };
            Self {
                dir,
                env,
                _serial: serial,
            }
        }

        fn reset_flags() {
            RESUME_UNSUPPORTED.store(false, Ordering::Relaxed);
            LABEL_UNSUPPORTED.store(false, Ordering::Relaxed);
            *lock(&LAST_LABEL) = None;
        }

        fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(self.dir.join("calls.log"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }
    }

    #[cfg(unix)]
    impl Drop for FakeHerdr {
        fn drop(&mut self) {
            Self::reset_flags();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[cfg(unix)]
    fn idle_report_with_resume() -> StateReport {
        StateReport {
            state: AgentState::Idle,
            session_id: Some("session_fox_1".into()),
            resume_argv: resume_argv_for_session("session_fox_1", |_| None),
            label: None,
        }
    }

    #[cfg(unix)]
    #[test]
    fn report_falls_back_to_state_only_when_herdr_rejects_resume() {
        // herdr < 0.9.2 treats the `--` resume separator as a usage error.
        let herdr = FakeHerdr::new(USAGE_ERROR_EXIT_CODE);
        send_report(&herdr.env, idle_report_with_resume());
        assert!(RESUME_UNSUPPORTED.load(Ordering::Relaxed));
        send_report(&herdr.env, idle_report_with_resume());

        let calls = herdr.calls();
        assert_eq!(calls.len(), 3, "{calls:?}");
        assert!(calls[0].contains(" -- jcode --resume session_fox_1"));
        assert!(!calls[1].contains(" -- "));
        assert!(calls[1].contains("--agent-session-id session_fox_1"));
        // Remembered: later reports skip the doomed first attempt.
        assert!(!calls[2].contains(" -- "));
    }

    #[cfg(unix)]
    #[test]
    fn report_keeps_resume_after_non_usage_failure() {
        // A transient failure (not a usage error) must not disable resume.
        let herdr = FakeHerdr::new(1);
        send_report(&herdr.env, idle_report_with_resume());
        assert!(!RESUME_UNSUPPORTED.load(Ordering::Relaxed));

        let calls = herdr.calls();
        assert_eq!(calls.len(), 1, "no state-only retry expected: {calls:?}");
        assert!(calls[0].contains(" -- jcode --resume session_fox_1"));
    }

    #[cfg(unix)]
    fn labeled_report(label: &str) -> StateReport {
        StateReport {
            label: Some(label.into()),
            ..idle_report_with_resume()
        }
    }

    #[cfg(unix)]
    #[test]
    fn label_renames_pane_and_single_pane_tab_and_keeps_session_id() {
        let herdr = FakeHerdr::new(0);
        send_report(&herdr.env, labeled_report("Fix login bug"));
        let calls = herdr.calls();
        assert!(calls[0].starts_with("pane report-agent p1 "), "{calls:?}");
        assert!(calls[0].contains("--agent-session-id session_fox_1"));
        assert!(
            !calls[0].contains("Fix login bug"),
            "label stays out of report-agent"
        );
        assert_eq!(calls[1], "pane rename p1 Fix login bug");
        assert_eq!(calls[2], "pane get p1");
        assert_eq!(calls[3], "tab get t1");
        assert_eq!(calls[4], "tab rename t1 Fix login bug");
        assert_eq!(calls.len(), 5, "{calls:?}");
    }

    #[cfg(unix)]
    #[test]
    fn label_leaves_shared_tab_alone_and_skips_repeat_renames() {
        let herdr = FakeHerdr::with_rename(0, 0, 2);
        send_report(&herdr.env, labeled_report("Fix login bug"));
        send_report(&herdr.env, labeled_report("Fix login bug"));
        let calls = herdr.calls();
        assert!(
            !calls.iter().any(|c| c.starts_with("tab rename")),
            "{calls:?}"
        );
        assert_eq!(
            calls
                .iter()
                .filter(|c| c.starts_with("pane rename"))
                .count(),
            1,
            "{calls:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn label_dropped_after_usage_error_keeps_session_id() {
        let herdr = FakeHerdr::with_rename(0, USAGE_ERROR_EXIT_CODE, 1);
        send_report(&herdr.env, labeled_report("one"));
        assert!(LABEL_UNSUPPORTED.load(Ordering::Relaxed));
        send_report(&herdr.env, labeled_report("two"));
        let calls = herdr.calls();
        assert_eq!(
            calls
                .iter()
                .filter(|c| c.starts_with("pane rename"))
                .count(),
            1,
            "no rename retry after usage error: {calls:?}"
        );
        let reports: Vec<_> = calls
            .iter()
            .filter(|c| c.starts_with("pane report-agent"))
            .collect();
        assert_eq!(reports.len(), 2, "{calls:?}");
        assert!(
            reports
                .iter()
                .all(|c| c.contains("--agent-session-id session_fox_1"))
        );
    }

    #[test]
    fn label_is_cut_to_cells() {
        let long = "漢".repeat(40);
        let cut = jcode_session_types::fit_cells(&long, MAX_LABEL_CELLS);
        assert_eq!(cut, format!("{}…", "漢".repeat(14)));
    }

    /// A `herdr` stub placed first on `PATH` that appends each call's argv to
    /// `calls.log` beside it. Holds the shared test-env lock for its lifetime,
    /// so tests that also take `lock_test_env()` run serially with it. Tests
    /// that read `PATH` without that lock can still see the stub, and restoring
    /// `PATH` on drop only undoes it once the lock is released.
    #[cfg(unix)]
    struct PathHerdrStub {
        dir: std::path::PathBuf,
        prev_path: Option<std::ffi::OsString>,
        _env_lock: std::sync::MutexGuard<'static, ()>,
    }

    #[cfg(unix)]
    impl PathHerdrStub {
        fn install() -> Self {
            use std::os::unix::fs::PermissionsExt;
            let env_lock = crate::storage::lock_test_env();
            let dir = std::env::temp_dir().join(format!(
                "jcode-herdr-path-stub-{}-{}",
                std::process::id(),
                next_seq()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            // The script is spawned by bare name through the overlay `PATH`,
            // so `$0` is not reliable for locating the log. Embed the log path
            // instead, with single quotes escaped for the shell.
            let log = dir.join("calls.log");
            let quoted_log = log.display().to_string().replace('\'', r"'\''");
            let bin = dir.join("herdr");
            std::fs::write(
                &bin,
                format!("#!/bin/sh\necho \"$*\" >> '{quoted_log}'\nexit 0\n"),
            )
            .unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

            let prev_path = jcode_env::var_os("PATH");
            let mut paths = vec![dir.clone()];
            paths.extend(std::env::split_paths(
                prev_path.as_deref().unwrap_or_default(),
            ));
            jcode_env::set_var("PATH", std::env::join_paths(paths).unwrap());
            Self {
                dir,
                prev_path,
                _env_lock: env_lock,
            }
        }

        fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(self.dir.join("calls.log"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }
    }

    #[cfg(unix)]
    impl Drop for PathHerdrStub {
        fn drop(&mut self) {
            match self.prev_path.take() {
                Some(prev) => jcode_env::set_var("PATH", prev),
                None => jcode_env::remove_var("PATH"),
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[cfg(unix)]
    #[test]
    fn working_idle_and_release_reach_path_herdr_with_pane_id() {
        let stub = PathHerdrStub::install();
        // `HERDR_BIN_PATH` is the bare name, so the spawn resolves through the
        // overlay `PATH` and hits the stub.
        let env = HerdrEnv::from_lookup(|key| match key {
            "HERDR_ENV" => Some("1".into()),
            "HERDR_SOCKET_PATH" => Some("/tmp/herdr-test.sock".into()),
            "HERDR_BIN_PATH" => Some("herdr".into()),
            "HERDR_PANE_ID" => Some("pane-test-7".into()),
            _ => None,
        })
        .expect("HERDR_* vars should activate the reporter");

        send_report(
            &env,
            StateReport {
                state: AgentState::Working,
                session_id: None,
                resume_argv: None,
                label: None,
            },
        );
        send_report(
            &env,
            StateReport {
                state: AgentState::Idle,
                session_id: None,
                resume_argv: None,
                label: None,
            },
        );
        // `release()` is one-shot on the process-global reporter (it sets
        // `released` for good), so calling it here would silence reporting for
        // every later test. Run the same argv it builds instead.
        run_herdr(&env.bin, &release_args(&env.pane_id, next_seq()));

        let calls = stub.calls();
        assert_eq!(calls.len(), 3, "unexpected herdr calls: {calls:?}");
        assert!(
            calls[0].starts_with(
                "pane report-agent pane-test-7 --source jcode --agent jcode --state working --seq "
            ),
            "working report: {}",
            calls[0]
        );
        assert!(
            calls[1].starts_with(
                "pane report-agent pane-test-7 --source jcode --agent jcode --state idle --seq "
            ),
            "idle report: {}",
            calls[1]
        );
        assert!(
            calls[2]
                .starts_with("pane release-agent pane-test-7 --source jcode --agent jcode --seq "),
            "release: {}",
            calls[2]
        );
    }

    /// Drives the public `sync()` entry point, which a turn calls on every
    /// tick. `REPORTER` is a process-global `OnceLock` that reads the env once,
    /// so the test body runs in a child process with a fresh reporter. The
    /// parent takes the env lock once and spawns the child with real `HERDR_*`
    /// and `PATH` values, since the child cannot see this process's overlay.
    #[cfg(unix)]
    #[test]
    fn sync_turn_transitions_reach_path_herdr_in_order() {
        const CHILD: &str = "JCODE_HERDR_SYNC_CHILD";
        const LOG: &str = "JCODE_HERDR_SYNC_LOG";
        if let Some(log) = std::env::var_os(LOG) {
            // Child: `sync()` only queues the report and the worker thread
            // sends it. The worker keeps only the latest pending report, so
            // back-to-back calls can drop one. Wait for each line before the
            // next transition, as a real turn does across UI ticks.
            let wait_for_lines = |count: usize| {
                let deadline = Instant::now() + Duration::from_secs(10);
                while Instant::now() < deadline {
                    let sent = std::fs::read_to_string(&log).unwrap_or_default();
                    if sent.lines().count() >= count {
                        return true;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                false
            };
            sync(AgentState::Working, None);
            assert!(wait_for_lines(1), "working report not sent");
            sync(AgentState::Idle, None);
            assert!(wait_for_lines(2), "idle report not sent");
        }
        if std::env::var_os(CHILD).is_some() {
            return;
        }

        use std::os::unix::fs::PermissionsExt;
        let _env_lock = crate::storage::lock_test_env();
        let dir = std::env::temp_dir().join(format!(
            "jcode-herdr-sync-{}-{}",
            std::process::id(),
            next_seq()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("calls.log");
        let bin = dir.join("herdr");
        let quoted_log = log.display().to_string().replace('\'', r"'\''");
        std::fs::write(
            &bin,
            format!("#!/bin/sh\necho \"$*\" >> '{quoted_log}'\nexit 0\n"),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::join_paths(std::iter::once(dir.clone()).chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )))
        .unwrap();

        let exe = std::env::current_exe().unwrap();
        let status = std::process::Command::new(exe)
            .args([
                "--exact",
                "tui::herdr::tests::sync_turn_transitions_reach_path_herdr_in_order",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env(LOG, &log)
            .env("HERDR_ENV", "1")
            .env("HERDR_SOCKET_PATH", "/tmp/herdr-test.sock")
            .env("HERDR_BIN_PATH", "herdr")
            .env("HERDR_PANE_ID", "pane-test-8")
            .env("PATH", path)
            .status()
            .expect("spawn child test process");
        let lines = std::fs::read_to_string(&log).unwrap_or_default();
        let calls: Vec<&str> = lines.lines().collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(status.success(), "child sync run failed: {status:?}");
        assert_eq!(calls.len(), 2, "expected working then idle: {calls:?}");
        assert!(
            calls[0].starts_with(
                "pane report-agent pane-test-8 --source jcode --agent jcode --state working --seq "
            ),
            "working report: {}",
            calls[0]
        );
        assert!(
            calls[1].starts_with(
                "pane report-agent pane-test-8 --source jcode --agent jcode --state idle --seq "
            ),
            "idle report: {}",
            calls[1]
        );
    }

    /// Drives the public `release()` entry point that `tui_launch` calls on
    /// quit. It is one-shot on the process-global reporter, so it runs in a
    /// child process, like the sync test above.
    #[cfg(unix)]
    #[test]
    fn release_on_quit_reaches_path_herdr_after_idle() {
        const LOG: &str = "JCODE_HERDR_RELEASE_LOG";
        if let Some(log) = std::env::var_os(LOG) {
            sync(AgentState::Idle, None);
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                let sent = std::fs::read_to_string(&log).unwrap_or_default();
                if sent.lines().count() >= 1 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            release();
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                let sent = std::fs::read_to_string(&log).unwrap_or_default();
                if sent.lines().count() >= 2 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("release report not sent");
        }
        use std::os::unix::fs::PermissionsExt;
        let _env_lock = crate::storage::lock_test_env();
        let dir = std::env::temp_dir().join(format!(
            "jcode-herdr-release-{}-{}",
            std::process::id(),
            next_seq()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("calls.log");
        let bin = dir.join("herdr");
        let quoted_log = log.display().to_string().replace('\'', r"'\''");
        std::fs::write(
            &bin,
            format!("#!/bin/sh\necho \"$*\" >> '{quoted_log}'\nexit 0\n"),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::join_paths(std::iter::once(dir.clone()).chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )))
        .unwrap();

        let exe = std::env::current_exe().unwrap();
        let status = std::process::Command::new(exe)
            .args([
                "--exact",
                "tui::herdr::tests::release_on_quit_reaches_path_herdr_after_idle",
                "--nocapture",
            ])
            .env(LOG, &log)
            .env("HERDR_ENV", "1")
            .env("HERDR_SOCKET_PATH", "/tmp/herdr-test.sock")
            .env("HERDR_BIN_PATH", "herdr")
            .env("HERDR_PANE_ID", "pane-test-9")
            .env("PATH", path)
            .status()
            .expect("spawn child test process");
        let lines = std::fs::read_to_string(&log).unwrap_or_default();
        let calls: Vec<&str> = lines.lines().collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(status.success(), "child release run failed: {status:?}");
        assert_eq!(calls.len(), 2, "expected idle then release: {calls:?}");
        assert!(
            calls[0].starts_with(
                "pane report-agent pane-test-9 --source jcode --agent jcode --state idle --seq "
            ),
            "idle report: {}",
            calls[0]
        );
        assert!(
            calls[1]
                .starts_with("pane release-agent pane-test-9 --source jcode --agent jcode --seq "),
            "release: {}",
            calls[1]
        );
    }
}
