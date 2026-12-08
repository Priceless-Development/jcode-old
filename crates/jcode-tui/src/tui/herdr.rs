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

use std::io::Read;
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use unicode_width::UnicodeWidthChar;

/// Stable integration id. Must not start with `herdr:`.
const SOURCE: &str = "jcode";
/// Agent name shown in herdr's sidebar and `herdr agent list`.
const AGENT: &str = "jcode";
/// Upper bound on a single herdr CLI call.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
/// herdr's resume argv limits.
const MAX_RESUME_ARGS: usize = 64;
const MAX_RESUME_BYTES: usize = 8 * 1024;
/// Longest session label in display cells, for the pane report and the tab.
const MAX_LABEL_CELLS: usize = 40;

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
    /// Display label for the pane (`--message`) and its tab. Display only:
    /// it never changes the session id, ownership or resume command.
    pub label: Option<String>,
    pub resume_argv: Option<Vec<String>>,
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
/// Set once herdr rejects a report carrying a label. The label is then
/// dropped from later reports; state, session id and resume still go out.
static LABEL_UNSUPPORTED: AtomicBool = AtomicBool::new(false);
/// The label last applied to the owning tab. Only a successful rename is
/// recorded, so a failed one is retried on the next report.
static LAST_TAB_LABEL: Mutex<Option<String>> = Mutex::new(None);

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

/// Report the current state, session and display label. Cheap enough for every
/// UI tick: outside herdr it returns immediately, and unchanged state is dropped
/// without allocating. A newer report replaces one that has not been sent. A
/// label change alone is reported, so a rename while idle reaches herdr.
pub fn sync(state: AgentState, session_id: Option<&str>, label: Option<&str>) {
    let Some(reporter) = reporter() else {
        return;
    };
    let report = {
        let mut last = lock(&reporter.last_submitted);
        if last.as_ref().is_some_and(|last| {
            last.state == state
                && last.session_id.as_deref() == session_id
                && last.label.as_deref() == label
        }) {
            return;
        }
        let report = StateReport {
            state,
            session_id: session_id.map(str::to_owned),
            label: label.map(str::to_owned),
            resume_argv: session_id
                .and_then(|id| resume_argv_for_session(id, |key| jcode_env::var(key).ok())),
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
    if LABEL_UNSUPPORTED.load(Ordering::Relaxed) {
        report.label = None;
    }
    let label = report.label.clone();
    let mut status = run_herdr(&env.bin, &report_args(&env.pane_id, &report, next_seq()));
    // A usage error on a report that carried a label means "this herdr predates
    // the label flag". Retry without it; state, session id and resume stay.
    if is_usage_error(status) && report.label.is_some() {
        report.label = None;
        status = run_herdr(&env.bin, &report_args(&env.pane_id, &report, next_seq()));
        if status.is_some_and(|status| status.success()) {
            LABEL_UNSUPPORTED.store(true, Ordering::Relaxed);
            crate::logging::info("herdr: this herdr rejects the session label, reporting state only");
        }
    }
    // Only a usage error on a report that carried a resume command means
    // "this herdr predates resume". Timeouts and other failures are retried
    // naturally by the next state change and must not disable resume.
    if is_usage_error(status) && resume_command(&report).is_some() {
        report.resume_argv = None;
        let retry = run_herdr(&env.bin, &report_args(&env.pane_id, &report, next_seq()));
        if retry.is_some_and(|status| status.success()) {
            RESUME_UNSUPPORTED.store(true, Ordering::Relaxed);
            crate::logging::info(
                "herdr: this herdr rejects resume commands (needs 0.9.2+), reporting state only",
            );
        }
    }
    if let Some(label) = label {
        project_tab_label(env, &label);
    }
}

/// Rename the tab that owns this pane to `label`. Runs on the reporter thread,
/// never the UI thread. Only a successful rename is remembered, so a failure
/// (old herdr, pane gone, timeout) is retried on the next report with a label.
fn project_tab_label(env: &HerdrEnv, label: &str) {
    if lock(&LAST_TAB_LABEL).as_deref() == Some(label) {
        return;
    }
    let Some(tab_id) = pane_tab_id(env) else {
        return;
    };
    let renamed = run_herdr(
        &env.bin,
        &["tab".into(), "rename".into(), tab_id, label.to_owned()],
    );
    if renamed.is_some_and(|status| status.success()) {
        *lock(&LAST_TAB_LABEL) = Some(label.to_owned());
    }
}

/// The tab id of this pane, read from `herdr pane get`. Any field named
/// `tab_id` that holds a string counts, so the lookup does not depend on the
/// envelope herdr wraps the pane in.
fn pane_tab_id(env: &HerdrEnv) -> Option<String> {
    let stdout = run_herdr_capture(
        &env.bin,
        &["pane".into(), "get".into(), env.pane_id.clone()],
    )?;
    let value: serde_json::Value = serde_json::from_slice(&stdout).ok()?;
    find_tab_id(&value)
}

fn find_tab_id(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Object(map) => match map.get("tab_id") {
            Some(serde_json::Value::String(id)) if !id.is_empty() => Some(id.clone()),
            _ => map.values().find_map(find_tab_id),
        },
        serde_json::Value::Array(items) => items.iter().find_map(find_tab_id),
        _ => None,
    }
}

/// Display form of a session name for herdr: control characters dropped and
/// whitespace collapsed, then cut to [`MAX_LABEL_CELLS`] display cells with a
/// trailing ellipsis. Counts Unicode display width, so wide glyphs cannot overflow.
pub fn label_for_herdr(name: &str) -> Option<String> {
    let collapsed = name
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() {
        return None;
    }
    if unicode_width::UnicodeWidthStr::width(collapsed.as_str()) <= MAX_LABEL_CELLS {
        return Some(collapsed);
    }
    let mut out = String::new();
    let mut cells = 0;
    for c in collapsed.chars() {
        let width = c.width().unwrap_or(0);
        if cells + width > MAX_LABEL_CELLS - 1 {
            break;
        }
        cells += width;
        out.push(c);
    }
    out.push('\u{2026}');
    Some(out)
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
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(label) = report.label.as_deref() {
        args.push("--message".into());
        args.push(label.to_owned());
    }
    args.push("--seq".into());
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
    let child = jcode_env::command(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env("JCODE_HOOKS_DISABLED", "1")
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            crate::logging::warn(&format!("herdr: failed to run {bin}: {error}"));
            return None;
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
                return Some(status);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                crate::logging::warn("herdr: report timed out");
                return None;
            }
        }
    }
}

/// Like [`run_herdr`] but returns stdout on success. stdout is drained on a
/// separate thread so a large reply cannot fill the pipe and stall the child.
fn run_herdr_capture(bin: &str, args: &[String]) -> Option<Vec<u8>> {
    let mut child = jcode_env::command(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("JCODE_HOOKS_DISABLED", "1")
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let buf = reader.join().unwrap_or_default();
                return status.success().then_some(buf);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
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
                label: None,
                resume_argv: None,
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
            label: None,
            resume_argv: resume_argv_for_session("session_fox_123", |_| None),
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
            label: None,
            resume_argv: None,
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
            use std::os::unix::fs::PermissionsExt;
            static SERIAL: Mutex<()> = Mutex::new(());
            let serial = lock(&SERIAL);
            RESUME_UNSUPPORTED.store(false, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "jcode-herdr-fake-{}-{}",
                std::process::id(),
                next_seq()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let bin = dir.join("herdr");
            // The script logs next to itself via `$0` rather than embedding
            // the temp path, so any `TMPDIR` (spaces, quotes) works.
            std::fs::write(
                &bin,
                format!(
                    "#!/bin/sh\necho \"$*\" >> \"$(dirname \"$0\")/calls.log\"\nfor a in \"$@\"; do [ \"$a\" = -- ] && exit {resume_exit_code}; done\nexit 0\n"
                ),
            )
            .unwrap();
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
            RESUME_UNSUPPORTED.store(false, Ordering::Relaxed);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[cfg(unix)]
    struct LabelHerdr {
        dir: std::path::PathBuf,
        env: HerdrEnv,
        _serial: std::sync::MutexGuard<'static, ()>,
    }

    /// Fake herdr for label tests. `--message` exits `message_exit`, so 2 mimics
    /// herdr predating the label flag. `pane get` prints a tab id, and
    /// `tab rename` exits `tab_rename_exit`. Every argv is logged.
    #[cfg(unix)]
    impl LabelHerdr {
        fn new(message_exit: i32, tab_rename_exit: i32) -> Self {
            use std::os::unix::fs::PermissionsExt;
            static SERIAL: Mutex<()> = Mutex::new(());
            let serial = lock(&SERIAL);
            RESUME_UNSUPPORTED.store(false, Ordering::Relaxed);
            LABEL_UNSUPPORTED.store(false, Ordering::Relaxed);
            *lock(&LAST_TAB_LABEL) = None;
            let dir = std::env::temp_dir().join(format!(
                "jcode-herdr-label-{}-{}",
                std::process::id(),
                next_seq()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let bin = dir.join("herdr");
            std::fs::write(
                &bin,
                format!(
                    "#!/bin/sh\necho \"$*\" >> \"$(dirname \"$0\")/calls.log\"\n\
                     case \"$*\" in\n\
                     *--message*) exit {message_exit} ;;\n\
                     pane\\ get*) echo '{{\"result\":{{\"pane\":{{\"tab_id\":\"tab-7\"}}}}}}' ;;\n\
                     tab\\ rename*) exit {tab_rename_exit} ;;\n\
                     esac\nexit 0\n"
                ),
            )
            .unwrap();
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

        fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(self.dir.join("calls.log"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }
    }

    #[cfg(unix)]
    impl Drop for LabelHerdr {
        fn drop(&mut self) {
            RESUME_UNSUPPORTED.store(false, Ordering::Relaxed);
            LABEL_UNSUPPORTED.store(false, Ordering::Relaxed);
            *lock(&LAST_TAB_LABEL) = None;
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[cfg(unix)]
    fn labelled_report(label: &str) -> StateReport {
        StateReport {
            state: AgentState::Idle,
            session_id: Some("session_fox_1".into()),
            label: Some(label.into()),
            resume_argv: resume_argv_for_session("session_fox_1", |_| None),
        }
    }

    #[test]
    fn report_args_carry_label_as_message_before_seq() {
        let report = labelled_report("otter notes");
        let args = report_args("p1", &report, 5);
        let at = args.iter().position(|a| a == "--message").expect("--message");
        assert_eq!(args[at + 1], "otter notes");
        assert!(at < args.iter().position(|a| a == "--seq").unwrap());
        assert!(args.contains(&"session_fox_1".to_string()));
    }

    #[test]
    fn report_args_omit_message_without_label() {
        let report = StateReport {
            state: AgentState::Working,
            session_id: None,
            label: None,
            resume_argv: None,
        };
        assert!(!report_args("p1", &report, 7).contains(&"--message".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn label_is_sent_and_tab_is_renamed_to_session_name() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        let calls = herdr.calls();
        assert_eq!(calls.len(), 3, "{calls:?}");
        assert!(calls[0].contains("--message otter notes"), "{calls:?}");
        assert!(calls[1].starts_with("pane get p1"), "{calls:?}");
        assert_eq!(calls[2], "tab rename tab-7 otter notes");
    }

    #[cfg(unix)]
    #[test]
    fn label_dropped_after_usage_error_keeps_session_id_and_resume() {
        let herdr = LabelHerdr::new(USAGE_ERROR_EXIT_CODE, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        assert!(LABEL_UNSUPPORTED.load(Ordering::Relaxed));
        let calls = herdr.calls();
        // Attempt with label, retry without it, then tab projection.
        assert!(calls[0].contains("--message"), "{calls:?}");
        assert!(!calls[1].contains("--message"), "{calls:?}");
        assert!(calls[1].contains("--agent-session-id session_fox_1"), "{calls:?}");
        assert!(calls[1].contains(" -- jcode --resume session_fox_1"), "{calls:?}");
        // Remembered: later reports never send the label again.
        send_report(&herdr.env, labelled_report("otter notes"));
        assert!(!herdr.calls()[3].contains("--message"));
    }

    #[cfg(unix)]
    #[test]
    fn failed_tab_rename_is_ignored_and_retried_next_report() {
        let herdr = LabelHerdr::new(0, 1);
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(
            *lock(&LAST_TAB_LABEL),
            None,
            "failed rename must not be remembered"
        );
        assert!(!LABEL_UNSUPPORTED.load(Ordering::Relaxed));
        send_report(&herdr.env, labelled_report("otter notes"));
        let renames = herdr
            .calls()
            .iter()
            .filter(|c| c.starts_with("tab rename"))
            .count();
        assert_eq!(renames, 2, "failure retried on the next report");
    }

    #[cfg(unix)]
    #[test]
    fn unchanged_label_does_not_rename_tab_again() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        send_report(&herdr.env, labelled_report("otter notes"));
        let renames = herdr
            .calls()
            .iter()
            .filter(|c| c.starts_with("tab rename"))
            .count();
        assert_eq!(renames, 1);
    }

    /// Rename while idle: same state and session, new label. Exactly one new
    /// report carries the new label, and the tab is renamed once more.
    #[cfg(unix)]
    #[test]
    fn idle_rename_emits_one_report_with_new_label() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        let before = herdr.calls().len();
        send_report(&herdr.env, labelled_report("otter renamed"));
        let calls = herdr.calls();
        let new_reports: Vec<&String> = calls[before..]
            .iter()
            .filter(|c| c.starts_with("pane report-agent"))
            .collect();
        assert_eq!(new_reports.len(), 1, "one report for the rename: {calls:?}");
        assert!(
            new_reports[0].contains("--message otter renamed"),
            "report carries the new label: {calls:?}"
        );
        let renames: Vec<&String> = calls
            .iter()
            .filter(|c| c.starts_with("tab rename"))
            .collect();
        assert_eq!(renames.len(), 2, "tab renamed once per label: {calls:?}");
    }

    #[test]
    fn label_for_herdr_truncates_by_display_cells() {
        assert_eq!(label_for_herdr("  otter\n  notes "), Some("otter notes".into()));
        assert_eq!(label_for_herdr(" \t "), None);
        // Wide CJK glyphs are two cells each; the result must fit MAX_LABEL_CELLS.
        let wide = "漢".repeat(60);
        let cut = label_for_herdr(&wide).unwrap();
        assert!(unicode_width::UnicodeWidthStr::width(cut.as_str()) <= MAX_LABEL_CELLS);
        assert!(cut.ends_with('\u{2026}'));
    }

    #[test]
    fn find_tab_id_reads_nested_pane_envelope() {
        let value: serde_json::Value =
            serde_json::from_str(r#"{"result":{"pane":{"tab_id":"tab-9"}}}"#).unwrap();
        assert_eq!(find_tab_id(&value), Some("tab-9".into()));
        assert_eq!(find_tab_id(&serde_json::json!({"result": {}})), None);
    }

    #[cfg(unix)]
    fn idle_report_with_resume() -> StateReport {
        StateReport {
            state: AgentState::Idle,
            session_id: Some("session_fox_1".into()),
            label: None,
            resume_argv: resume_argv_for_session("session_fox_1", |_| None),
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
                label: None,
                resume_argv: None,
            },
        );
        send_report(
            &env,
            StateReport {
                state: AgentState::Idle,
                session_id: None,
                label: None,
                resume_argv: None,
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
            sync(AgentState::Working, None, None);
            assert!(wait_for_lines(1), "working report not sent");
            sync(AgentState::Idle, None, None);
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
            sync(AgentState::Idle, None, None);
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
