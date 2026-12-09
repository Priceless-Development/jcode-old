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
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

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
/// Most bytes read from one captured herdr reply. Replies we parse are tiny.
const MAX_CAPTURE_BYTES: u64 = 64 * 1024;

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
    /// `HERDR_TAB_ID` when herdr exported it. Fixed at spawn, so it goes stale
    /// after `herdr pane move`; used only when `pane get` cannot resolve the tab.
    tab_id: Option<String>,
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
            tab_id: non_empty("HERDR_TAB_ID"),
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
/// The `(tab id, label)` this process last applied. Only a successful rename
/// is recorded, so a failed one is retried on the next report. It also marks
/// that label as ours, but only on that tab: a label written to tab A says
/// nothing about tab B. A tab showing anything else was set by the user or
/// another tool and is left alone.
static LAST_TAB_LABEL: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Child processes that exercise the real reporter set this variable. Without
/// it the reporter never starts under `cfg(test)`, so in-process tests cannot
/// reach a real herdr when a developer runs them inside a herdr pane.
#[cfg(test)]
pub(crate) const TEST_REPORTER_OPT_IN: &str = "JCODE_TEST_HERDR_REPORTER";

#[cfg(test)]
fn test_opt_in() -> bool {
    // Raw process env on purpose: only a parent that sets it explicitly on a
    // child command enables the reporter, never the in-process env overlay.
    std::env::var_os(TEST_REPORTER_OPT_IN).is_some_and(|value| value == "1")
}

fn reporter() -> Option<&'static Reporter> {
    REPORTER
        .get_or_init(|| {
            #[cfg(test)]
            if !test_opt_in() {
                return None;
            }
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

/// True when this process runs in a herdr pane and the reporter is alive.
/// Callers use it to skip building a label (which allocates) on every frame
/// when jcode is not inside herdr.
pub fn active() -> bool {
    reporter().is_some()
}

/// Report the current state, session and display label. Outside herdr it
/// returns immediately, but the caller has already built `label`, so gate that
/// work with [`active`]. Inside herdr an unchanged report is dropped without
/// allocating. A newer report replaces one that has not been sent. A label
/// change alone is reported, so a rename while idle reaches herdr.
pub fn sync(state: AgentState, session_id: Option<&str>, label: Option<&str>) {
    let Some(reporter) = reporter() else {
        return;
    };
    submit(reporter, state, session_id, label);
}

fn submit(reporter: &Reporter, state: AgentState, session_id: Option<&str>, label: Option<&str>) {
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
    // The tab rename never uses `--message`, so keep the label for it before a
    // label downgrade clears it from the report.
    let tab_label = report.label.clone();
    if LABEL_UNSUPPORTED.load(Ordering::Relaxed) {
        report.label = None;
    }
    let mut status = run_herdr(&env.bin, &report_args(&env.pane_id, &report, next_seq()));
    // A usage error on a report that carried a label means "this herdr predates
    // the label flag". Retry without it; state, session id and resume stay.
    if is_usage_error(status) && report.label.is_some() {
        report.label = None;
        status = run_herdr(&env.bin, &report_args(&env.pane_id, &report, next_seq()));
        if status.is_some_and(|status| status.success()) {
            LABEL_UNSUPPORTED.store(true, Ordering::Relaxed);
            crate::logging::info(
                "herdr: this herdr rejects the session label, reporting state only",
            );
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
    if let Some(label) = tab_label {
        project_tab_label(env, &label);
    }
}

/// Rename the tab that owns this pane to `label`. Runs on the reporter thread,
/// never the UI thread.
///
/// The tab is renamed only when its current label is herdr's default numeric
/// label or the label this process applied last, so a label set by hand or by
/// another tool is never overwritten. When the current label cannot be read the
/// rename is skipped. Only a successful rename (or a tab that already shows
/// `label`) is remembered, so a failure is retried on the next report.
fn project_tab_label(env: &HerdrEnv, label: &str) {
    let Some(tab_id) = owning_tab_id(env) else {
        return;
    };
    let last_here = |tab_id: &str| {
        lock(&LAST_TAB_LABEL)
            .as_ref()
            .filter(|(last_tab, _)| last_tab == tab_id)
            .map(|(_, last_label)| last_label.clone())
    };
    if last_here(&tab_id).as_deref() == Some(label) {
        return;
    }
    let Some(current) = tab_label(env, &tab_id) else {
        return;
    };
    if current == label {
        *lock(&LAST_TAB_LABEL) = Some((tab_id, label.to_owned()));
        return;
    }
    let ours = last_here(&tab_id).as_deref() == Some(current.as_str());
    if !ours && !is_default_tab_label(&current) {
        return;
    }
    let renamed = run_herdr(
        &env.bin,
        &[
            "tab".into(),
            "rename".into(),
            tab_id.clone(),
            label.to_owned(),
        ],
    );
    if renamed.is_some_and(|status| status.success()) {
        *lock(&LAST_TAB_LABEL) = Some((tab_id, label.to_owned()));
    }
}

/// herdr names a new tab by its number, so an all-digit label was never chosen.
fn is_default_tab_label(label: &str) -> bool {
    !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit())
}

/// The current label of `tab_id`, from `herdr tab get`
/// (`{"result":{"tab":{"label":...}}}`). `None` when the call or parse fails.
fn tab_label(env: &HerdrEnv, tab_id: &str) -> Option<String> {
    let stdout = run_herdr_capture(&env.bin, &["tab".into(), "get".into(), tab_id.to_owned()])?;
    let value: serde_json::Value = serde_json::from_slice(&stdout).ok()?;
    value
        .pointer("/result/tab/label")?
        .as_str()
        .map(str::to_owned)
}

/// The tab that owns this pane. `herdr pane get` is asked first because it
/// follows `herdr pane move`; `HERDR_TAB_ID` is fixed at spawn and is only the
/// fallback when `pane get` fails or names no tab for this pane.
fn owning_tab_id(env: &HerdrEnv) -> Option<String> {
    let from_pane = run_herdr_capture(
        &env.bin,
        &["pane".into(), "get".into(), env.pane_id.clone()],
    )
    .and_then(|stdout| serde_json::from_slice::<serde_json::Value>(&stdout).ok())
    .and_then(|value| tab_id_from_pane_reply(&value, &env.pane_id));
    from_pane.or_else(|| env.tab_id.clone())
}

/// Read the tab id from a `pane get` reply. The pane object at `result.pane`
/// wins, and when it names a pane id it must be ours. Only a reply without that
/// object falls back to the first `tab_id` found anywhere in the document.
fn tab_id_from_pane_reply(value: &serde_json::Value, pane_id: &str) -> Option<String> {
    if let Some(pane) = value.pointer("/result/pane") {
        let named = ["pane_id", "id"]
            .iter()
            .find_map(|key| pane.get(key).and_then(serde_json::Value::as_str));
        if named.is_some_and(|named| named != pane_id) {
            return None;
        }
        if let Some(tab_id) = pane
            .get("tab_id")
            .and_then(serde_json::Value::as_str)
            .filter(|id| !id.is_empty())
        {
            return Some(tab_id.to_owned());
        }
    }
    find_tab_id(value)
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

/// Display form of a session name for herdr: control and invisible format
/// characters dropped and whitespace collapsed, then cut to [`MAX_LABEL_CELLS`]
/// display cells with a trailing ellipsis. Cuts fall between grapheme clusters
/// and each cluster counts its own display width, so emoji sequences and
/// combining marks are never split. A name with no visible grapheme yields none.
pub fn label_for_herdr(name: &str) -> Option<String> {
    let collapsed = name
        .chars()
        .filter(|c| !c.is_control() && !is_invisible_format(*c))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if !collapsed.graphemes(true).any(is_visible_grapheme) {
        return None;
    }
    Some(truncate_to_cells(&collapsed, MAX_LABEL_CELLS))
}

/// Cut `text` to at most `max_cells` display cells, ending in `\u{2026}` when
/// something was removed. Cells are summed per grapheme cluster.
pub(crate) fn truncate_to_cells(text: &str, max_cells: usize) -> String {
    if UnicodeWidthStr::width(text) <= max_cells {
        return text.to_owned();
    }
    let budget = max_cells.saturating_sub(1);
    let mut out = String::new();
    let mut cells = 0;
    for grapheme in text.graphemes(true) {
        let width = UnicodeWidthStr::width(grapheme);
        if cells + width > budget {
            break;
        }
        cells += width;
        out.push_str(grapheme);
    }
    if max_cells > 0 {
        out.push('\u{2026}');
    }
    out
}

/// Format (Cf) characters that draw nothing, except the zero-width joiners that
/// glue emoji and some scripts together.
fn is_invisible_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'
            | '\u{200E}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

fn is_visible_grapheme(grapheme: &str) -> bool {
    grapheme.chars().any(|c| {
        !c.is_whitespace()
            && c != '\u{2800}'
            && !is_invisible_format(c)
            && c != '\u{200C}'
            && c != '\u{200D}'
            && c.width().unwrap_or(0) > 0
    })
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

/// Like [`run_herdr`] but returns stdout on success. At most
/// [`MAX_CAPTURE_BYTES`] are kept, on a separate thread so a large reply cannot
/// fill the pipe and stall the child. The whole call, including the wait for the
/// reader, is bounded by [`COMMAND_TIMEOUT`].
fn run_herdr_capture(bin: &str, args: &[String]) -> Option<Vec<u8>> {
    run_herdr_capture_within(bin, args, COMMAND_TIMEOUT)
}

fn run_herdr_capture_within(bin: &str, args: &[String], timeout: Duration) -> Option<Vec<u8>> {
    let mut child = match jcode_env::command(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("JCODE_HOOKS_DISABLED", "1")
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            crate::logging::warn(&format!("herdr: failed to run {bin}: {error}"));
            return None;
        }
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        crate::logging::warn("herdr: capture has no stdout pipe");
        return None;
    };
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("herdr-capture".into())
        .spawn(move || {
            let mut buf = Vec::new();
            let mut stdout = stdout;
            let _ = (&mut stdout).take(MAX_CAPTURE_BYTES).read_to_end(&mut buf);
            let _ = sender.send(buf);
            // Keep draining past the cap so herdr is never killed by SIGPIPE
            // for talking too much. Nothing is stored.
            let _ = std::io::copy(&mut stdout, &mut std::io::sink());
        });
    if let Err(error) = spawned {
        let _ = child.kill();
        let _ = child.wait();
        crate::logging::warn(&format!("herdr: failed to start capture reader: {error}"));
        return None;
    }
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    crate::logging::info(&format!(
                        "herdr: `{} {}` exited with {status}",
                        bin,
                        args.get(1).map(String::as_str).unwrap_or("")
                    ));
                    return None;
                }
                // A process that inherited stdout can keep the pipe open after
                // herdr exits, so wait for the reader only until the deadline.
                let left = deadline.saturating_duration_since(Instant::now());
                return match receiver.recv_timeout(left) {
                    Ok(buf) => Some(buf),
                    Err(_) => {
                        crate::logging::warn("herdr: capture reader timed out");
                        None
                    }
                };
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                crate::logging::warn("herdr: capture timed out");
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

    /// Write an executable test stub and wait until it can be exec'd.
    ///
    /// Another test thread may `fork()` while this file's write fd is open; the
    /// child keeps that fd until its own `exec`, and exec'ing the stub in that
    /// window fails with ETXTBSY ("Text file busy"). One successful probe exec
    /// proves no forked child still holds a write fd on this inode, and none
    /// can appear later. The probe sets `JCODE_STUB_PROBE`, and the injected
    /// first line makes the script exit before doing anything else.
    #[cfg(unix)]
    fn install_stub(bin: &std::path::Path, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let guarded = match script.split_once('\n') {
            Some((shebang, rest)) => {
                format!("{shebang}\n[ -n \"$JCODE_STUB_PROBE\" ] && exit 0\n{rest}")
            }
            None => script.to_string(),
        };
        std::fs::write(bin, guarded).unwrap();
        std::fs::set_permissions(bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        for _ in 0..2000 {
            let probe = std::process::Command::new(bin)
                .env("JCODE_STUB_PROBE", "1")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            match probe {
                Ok(_) => return,
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(e) => panic!("probe stub {}: {e}", bin.display()),
            }
        }
        panic!("stub {} stayed busy", bin.display());
    }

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
                pane_id: "p1".into(),
                tab_id: None,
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

    /// One lock for every fake-herdr fixture. They all write the same
    /// process-global flags (`RESUME_UNSUPPORTED`, `LABEL_UNSUPPORTED`,
    /// `LAST_TAB_LABEL`), so separate locks would not exclude each other.
    #[cfg(unix)]
    static SERIAL: Mutex<()> = Mutex::new(());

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
            install_stub(
                &bin,
                &format!(
                    "#!/bin/sh\necho \"$*\" >> \"$(dirname \"$0\")/calls.log\"\nfor a in \"$@\"; do [ \"$a\" = -- ] && exit {resume_exit_code}; done\nexit 0\n"
                ),
            );
            let env = HerdrEnv {
                bin: bin.display().to_string(),
                pane_id: "p1".into(),
                tab_id: None,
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
    /// herdr predating the label flag. Other `report-agent` calls exit with the
    /// code in `report_exit` (default 0). `pane get` prints `pane.json` and
    /// `tab get` prints `tab.json`; a missing file makes that call fail. `tab
    /// rename` exits `tab_rename_exit` and, when it succeeds, rewrites
    /// `tab.json` with the new label. Every argv is logged.
    #[cfg(unix)]
    impl LabelHerdr {
        const PANE_JSON: &'static str = r#"{"result":{"pane":{"pane_id":"p1","tab_id":"tab-7"}}}"#;

        fn new(message_exit: i32, tab_rename_exit: i32) -> Self {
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
            let script = r#"#!/bin/sh
d="$(dirname "$0")"
echo "$*" >> "$d/calls.log"
case "$*" in
*--message*) exit MESSAGE_EXIT ;;
pane\ report-agent*) exit "$(cat "$d/report_exit" 2>/dev/null || echo 0)" ;;
pane\ get*) cat "$d/pane.json" 2>/dev/null || exit 1 ;;
tab\ get*) cat "$d/tab.json" 2>/dev/null || exit 1 ;;
tab\ rename*)
  if [ TAB_RENAME_EXIT -eq 0 ]; then
    shift 3
    printf '{"result":{"tab":{"label":"%s"}}}' "$*" > "$d/tab.json"
  fi
  exit TAB_RENAME_EXIT ;;
esac
exit 0
"#
            .replace("MESSAGE_EXIT", &message_exit.to_string())
            .replace("TAB_RENAME_EXIT", &tab_rename_exit.to_string());
            install_stub(&bin, &script);
            let herdr = Self {
                dir,
                env: HerdrEnv {
                    bin: bin.display().to_string(),
                    pane_id: "p1".into(),
                    tab_id: None,
                },
                _serial: serial,
            };
            herdr.write("pane.json", Self::PANE_JSON);
            // herdr's default tab label is its number.
            herdr.set_tab_label(Some("7"));
            herdr
        }

        fn write(&self, name: &str, content: &str) {
            std::fs::write(self.dir.join(name), content).unwrap();
        }

        /// The label `tab get` reports. `None` makes `tab get` fail.
        fn set_tab_label(&self, label: Option<&str>) {
            match label {
                Some(label) => self.write(
                    "tab.json",
                    &format!(r#"{{"result":{{"tab":{{"label":"{label}"}}}}}}"#),
                ),
                None => {
                    let _ = std::fs::remove_file(self.dir.join("tab.json"));
                }
            }
        }

        fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(self.dir.join("calls.log"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }

        fn count(&self, prefix: &str) -> usize {
            self.calls()
                .iter()
                .filter(|c| c.starts_with(prefix))
                .count()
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
        let report = StateReport {
            state: AgentState::Idle,
            session_id: Some("session_fox_1".into()),
            label: Some("otter notes".into()),
            resume_argv: resume_argv_for_session("session_fox_1", |_| None),
        };
        let args = report_args("p1", &report, 5);
        let at = args
            .iter()
            .position(|a| a == "--message")
            .expect("--message");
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
    fn label_is_sent_and_numeric_tab_is_renamed_to_session_name() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        let calls = herdr.calls();
        assert_eq!(calls.len(), 4, "{calls:?}");
        assert!(calls[0].contains("--message otter notes"), "{calls:?}");
        assert!(calls[1].starts_with("pane get p1"), "{calls:?}");
        assert_eq!(calls[2], "tab get tab-7");
        assert_eq!(calls[3], "tab rename tab-7 otter notes");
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
        assert!(
            calls[1].contains("--agent-session-id session_fox_1"),
            "{calls:?}"
        );
        assert!(
            calls[1].contains(" -- jcode --resume session_fox_1"),
            "{calls:?}"
        );
        // Remembered: later reports never send the label again.
        let before = herdr.calls().len();
        send_report(&herdr.env, labelled_report("otter notes"));
        assert!(!herdr.calls()[before].contains("--message"));
    }

    /// The tab rename does not use `--message`, so it keeps working after herdr
    /// rejected the flag once.
    #[cfg(unix)]
    #[test]
    fn tab_rename_survives_label_downgrade() {
        let herdr = LabelHerdr::new(USAGE_ERROR_EXIT_CODE, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        assert!(LABEL_UNSUPPORTED.load(Ordering::Relaxed));
        send_report(&herdr.env, labelled_report("otter renamed"));
        assert_eq!(herdr.count("tab rename"), 2, "{:?}", herdr.calls());
        assert_eq!(
            herdr.calls().last().map(String::as_str),
            Some("tab rename tab-7 otter renamed")
        );
    }

    /// A usage error on the label followed by an ordinary failure of the retry
    /// is not proof that the flag is unsupported.
    #[cfg(unix)]
    #[test]
    fn label_usage_error_then_other_failure_keeps_label_enabled() {
        let herdr = LabelHerdr::new(USAGE_ERROR_EXIT_CODE, 0);
        herdr.write("report_exit", "1");
        send_report(&herdr.env, labelled_report("otter notes"));
        assert!(!LABEL_UNSUPPORTED.load(Ordering::Relaxed));
        let calls = herdr.calls();
        assert!(calls[0].contains("--message"), "{calls:?}");
        assert!(!calls[1].contains("--message"), "{calls:?}");
        // Still tries the label on the next report.
        let before = herdr.calls().len();
        send_report(&herdr.env, labelled_report("otter notes"));
        assert!(herdr.calls()[before].contains("--message"));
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
        assert_eq!(
            herdr.count("tab rename"),
            2,
            "failure retried on the next report"
        );
    }

    #[cfg(unix)]
    #[test]
    fn unchanged_label_does_not_rename_tab_again() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("tab rename"), 1);
        assert_eq!(herdr.count("tab get"), 1, "no lookup once applied");
    }

    #[cfg(unix)]
    #[test]
    fn tab_with_own_previous_label_is_renamed() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        send_report(&herdr.env, labelled_report("otter renamed"));
        assert_eq!(herdr.count("tab rename"), 2, "{:?}", herdr.calls());
        assert_eq!(
            *lock(&LAST_TAB_LABEL),
            Some(("tab-7".into(), "otter renamed".into()))
        );
    }

    #[cfg(unix)]
    #[test]
    fn hand_set_tab_label_is_never_overwritten() {
        let herdr = LabelHerdr::new(0, 0);
        herdr.set_tab_label(Some("prod-deploy"));
        send_report(&herdr.env, labelled_report("otter notes"));
        send_report(&herdr.env, labelled_report("otter renamed"));
        assert_eq!(herdr.count("tab rename"), 0, "{:?}", herdr.calls());
        assert_eq!(*lock(&LAST_TAB_LABEL), None);
        // The pane report itself still carries the label.
        assert!(herdr.calls()[0].contains("--message otter notes"));
    }

    /// Another tool took over the tab after we labelled it: leave it alone.
    #[cfg(unix)]
    #[test]
    fn tab_relabelled_by_someone_else_after_ours_is_left_alone() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        herdr.set_tab_label(Some("prod-deploy"));
        send_report(&herdr.env, labelled_report("otter renamed"));
        assert_eq!(herdr.count("tab rename"), 1, "{:?}", herdr.calls());
    }

    #[cfg(unix)]
    #[test]
    fn tab_that_already_shows_the_label_is_not_renamed() {
        let herdr = LabelHerdr::new(0, 0);
        herdr.set_tab_label(Some("otter notes"));
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("tab rename"), 0);
        assert_eq!(
            *lock(&LAST_TAB_LABEL),
            Some(("tab-7".into(), "otter notes".into()))
        );
    }

    #[cfg(unix)]
    #[test]
    fn tab_get_failure_skips_the_rename_and_retries_later() {
        let herdr = LabelHerdr::new(0, 0);
        herdr.set_tab_label(None);
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("tab get"), 1);
        assert_eq!(herdr.count("tab rename"), 0, "{:?}", herdr.calls());
        assert_eq!(*lock(&LAST_TAB_LABEL), None);
        herdr.set_tab_label(Some("7"));
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("tab rename"), 1);
    }

    #[cfg(unix)]
    #[test]
    fn pane_get_failure_or_non_json_skips_the_rename() {
        let herdr = LabelHerdr::new(0, 0);
        let _ = std::fs::remove_file(herdr.dir.join("pane.json"));
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("pane get"), 1);
        assert_eq!(herdr.count("tab get"), 0);
        assert_eq!(herdr.count("tab rename"), 0);

        herdr.write("pane.json", "this is not json");
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("pane get"), 2);
        assert_eq!(herdr.count("tab get"), 0);
        assert_eq!(herdr.count("tab rename"), 0);

        herdr.write(
            "pane.json",
            r#"{"result":{"pane":{"pane_id":"other","tab_id":"tab-9"}}}"#,
        );
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(
            herdr.count("tab get"),
            0,
            "another pane's tab is never used"
        );
    }

    #[cfg(unix)]
    #[test]
    fn pane_get_wins_over_the_exported_tab_id() {
        // herdr exports HERDR_TAB_ID once at spawn; `pane move` makes it stale.
        let mut herdr = LabelHerdr::new(0, 0);
        herdr.env.tab_id = Some("tab-env".into());
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("pane get"), 1, "{:?}", herdr.calls());
        assert_eq!(herdr.count("tab get tab-7"), 1, "{:?}", herdr.calls());
        assert_eq!(herdr.count("tab get tab-env"), 0, "{:?}", herdr.calls());
        assert_eq!(
            herdr.calls().last().map(String::as_str),
            Some("tab rename tab-7 otter notes")
        );
    }

    #[cfg(unix)]
    #[test]
    fn exported_tab_id_is_the_fallback_when_pane_get_fails() {
        let mut herdr = LabelHerdr::new(0, 0);
        herdr.env.tab_id = Some("tab-env".into());
        let _ = std::fs::remove_file(herdr.dir.join("pane.json"));
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("pane get"), 1, "{:?}", herdr.calls());
        assert_eq!(herdr.count("tab get tab-env"), 1, "{:?}", herdr.calls());
        assert_eq!(
            herdr.calls().last().map(String::as_str),
            Some("tab rename tab-env otter notes")
        );
    }

    #[cfg(unix)]
    #[test]
    fn label_written_to_tab_a_is_not_ours_on_tab_b() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("tab rename"), 1, "{:?}", herdr.calls());
        assert_eq!(
            *lock(&LAST_TAB_LABEL),
            Some(("tab-7".into(), "otter notes".into()))
        );
        // The pane moves to tab B, which a user had named the same by hand.
        herdr.write(
            "pane.json",
            r#"{"result":{"pane":{"pane_id":"p1","tab_id":"tab-9"}}}"#,
        );
        herdr.set_tab_label(Some("otter notes"));
        send_report(&herdr.env, labelled_report("otter renamed"));
        assert_eq!(
            herdr.count("tab rename"),
            1,
            "another tab's label is never ours: {:?}",
            herdr.calls()
        );
        assert_eq!(
            *lock(&LAST_TAB_LABEL),
            Some(("tab-7".into(), "otter notes".into()))
        );
    }

    #[cfg(unix)]
    #[test]
    fn same_label_on_another_tab_is_still_applied_to_a_default_tab() {
        let herdr = LabelHerdr::new(0, 0);
        send_report(&herdr.env, labelled_report("otter notes"));
        herdr.write(
            "pane.json",
            r#"{"result":{"pane":{"pane_id":"p1","tab_id":"tab-9"}}}"#,
        );
        herdr.set_tab_label(Some("9"));
        send_report(&herdr.env, labelled_report("otter notes"));
        assert_eq!(herdr.count("tab rename tab-9 otter notes"), 1);
        assert_eq!(
            *lock(&LAST_TAB_LABEL),
            Some(("tab-9".into(), "otter notes".into()))
        );
    }

    /// A reporter without a worker thread, so a test drives each queued report
    /// by hand through the same dedup path `sync()` uses.
    #[cfg(unix)]
    fn manual_reporter(env: HerdrEnv) -> Reporter {
        Reporter {
            env,
            slot: Arc::new((Mutex::new(Slot::default()), Condvar::new())),
            last_submitted: Mutex::new(None),
        }
    }

    #[cfg(unix)]
    fn take_pending(reporter: &Reporter) -> Option<StateReport> {
        match lock(&reporter.slot.0).pending.take() {
            Some(Job::Report(report)) => Some(report),
            None => None,
        }
    }

    #[cfg(unix)]
    #[test]
    fn sync_drops_an_unchanged_report_and_sends_a_changed_label() {
        let herdr = LabelHerdr::new(0, 0);
        let reporter = manual_reporter(herdr.env.clone());
        submit(
            &reporter,
            AgentState::Idle,
            Some("session_fox_1"),
            Some("otter"),
        );
        assert!(take_pending(&reporter).is_some(), "first report is queued");
        submit(
            &reporter,
            AgentState::Idle,
            Some("session_fox_1"),
            Some("otter"),
        );
        assert!(
            take_pending(&reporter).is_none(),
            "same label sends 0 reports"
        );
        submit(
            &reporter,
            AgentState::Idle,
            Some("session_fox_1"),
            Some("otter notes"),
        );
        let report = take_pending(&reporter).expect("changed label sends 1 report");
        assert_eq!(report.label.as_deref(), Some("otter notes"));
        assert!(take_pending(&reporter).is_none());
        // Dropping the label is a change too.
        submit(&reporter, AgentState::Idle, Some("session_fox_1"), None);
        assert_eq!(take_pending(&reporter).map(|r| r.label), Some(None));
    }

    /// Only the latest pending report is kept when several arrive before the
    /// worker runs.
    #[cfg(unix)]
    #[test]
    fn sync_keeps_only_the_latest_pending_report() {
        let herdr = LabelHerdr::new(0, 0);
        let reporter = manual_reporter(herdr.env.clone());
        submit(
            &reporter,
            AgentState::Idle,
            Some("session_fox_1"),
            Some("a"),
        );
        submit(
            &reporter,
            AgentState::Idle,
            Some("session_fox_1"),
            Some("b"),
        );
        assert_eq!(
            take_pending(&reporter).and_then(|r| r.label),
            Some("b".into())
        );
    }

    /// Rename while idle: same state and session, new label. Going through the
    /// dedup path queues exactly one new report, which carries the new label,
    /// and the tab is renamed once per label.
    #[cfg(unix)]
    #[test]
    fn idle_rename_emits_one_report_with_new_label() {
        let herdr = LabelHerdr::new(0, 0);
        let reporter = manual_reporter(herdr.env.clone());
        let drive = |label: &str| {
            submit(
                &reporter,
                AgentState::Idle,
                Some("session_fox_1"),
                Some(label),
            );
            if let Some(report) = take_pending(&reporter) {
                send_report(&reporter.env, report);
            }
        };
        drive("otter notes");
        drive("otter notes");
        let before = herdr.calls().len();
        drive("otter renamed");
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
        assert_eq!(
            herdr.count("tab rename"),
            2,
            "tab renamed once per label: {calls:?}"
        );
    }

    fn cells(text: &str) -> usize {
        UnicodeWidthStr::width(text)
    }

    #[test]
    fn label_for_herdr_truncates_by_display_cells() {
        assert_eq!(
            label_for_herdr("  otter\n  notes "),
            Some("otter notes".into())
        );
        assert_eq!(label_for_herdr(" \t "), None);
        // Wide CJK glyphs are two cells each; the result must fit MAX_LABEL_CELLS.
        let wide = "漢".repeat(60);
        let cut = label_for_herdr(&wide).unwrap();
        assert!(
            cells(&cut) <= MAX_LABEL_CELLS,
            "{cut:?} is {} cells",
            cells(&cut)
        );
        assert!(cut.ends_with('\u{2026}'));
        // 19 wide glyphs = 38 cells + ellipsis = 39.
        assert_eq!(cut.chars().count(), 20);
    }

    #[test]
    fn label_for_herdr_short_names_pass_through_unchanged() {
        let exact = "a".repeat(MAX_LABEL_CELLS);
        assert_eq!(label_for_herdr(&exact), Some(exact));
        let over = "a".repeat(MAX_LABEL_CELLS + 1);
        let cut = label_for_herdr(&over).unwrap();
        assert_eq!(cells(&cut), MAX_LABEL_CELLS);
        assert!(cut.ends_with('\u{2026}'));
    }

    /// `❤️` is U+2764 U+FE0F: two cells as a cluster, but one plus zero when
    /// the chars are summed. The cut must use the cluster width.
    #[test]
    fn label_for_herdr_counts_vs16_emoji_by_cluster_width() {
        let hearts = "\u{2764}\u{FE0F}".repeat(60);
        let cut = label_for_herdr(&hearts).unwrap();
        assert!(
            cells(&cut) <= MAX_LABEL_CELLS,
            "{cut:?} is {} cells",
            cells(&cut)
        );
        assert!(cut.ends_with('\u{2026}'));
        let body = cut.trim_end_matches('\u{2026}');
        assert!(!body.is_empty());
        assert_eq!(body.chars().count() % 2, 0, "no heart lost its VS16");
        assert!(body.chars().all(|c| c == '\u{2764}' || c == '\u{FE0F}'));
    }

    #[test]
    fn label_for_herdr_never_cuts_inside_a_zwj_sequence() {
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
        let text = family.repeat(20);
        let cut = label_for_herdr(&text).unwrap();
        assert!(
            cells(&cut) <= MAX_LABEL_CELLS,
            "{cut:?} is {} cells",
            cells(&cut)
        );
        let body = cut.trim_end_matches('\u{2026}');
        assert!(!body.is_empty());
        assert!(
            !body.ends_with('\u{200D}'),
            "dangling joiner before the ellipsis"
        );
        assert_eq!(body.matches(family).count() * family.len(), body.len());
    }

    #[test]
    fn label_for_herdr_keeps_combining_marks_with_their_base() {
        // "e" + combining acute is one cluster of one cell.
        let text = "e\u{0301}".repeat(60);
        let cut = label_for_herdr(&text).unwrap();
        assert!(cells(&cut) <= MAX_LABEL_CELLS);
        let body = cut.trim_end_matches('\u{2026}');
        assert_eq!(
            body.chars().count() % 2,
            0,
            "a mark was split from its base"
        );
        assert!(body.starts_with("e\u{0301}"));
        // A name that fits keeps its marks untouched.
        assert_eq!(label_for_herdr("cafe\u{0301}"), Some("cafe\u{0301}".into()));
    }

    #[test]
    fn label_for_herdr_rejects_invisible_only_names() {
        for name in [
            "\u{200B}",
            "\u{200B}\u{200B} \u{FEFF}",
            "\u{202E}\u{2066}",
            "\u{2800}",
            "\u{200D}",
            "\u{0301}",
        ] {
            assert_eq!(label_for_herdr(name), None, "{name:?}");
        }
        // Invisible characters around real text are dropped, not the text.
        assert_eq!(
            label_for_herdr("\u{200B}ot\u{202E}ter\u{FEFF}"),
            Some("otter".into())
        );
    }

    #[test]
    fn truncate_to_cells_edge_widths() {
        assert_eq!(truncate_to_cells("abc", 0), "");
        assert_eq!(truncate_to_cells("abcdef", 1), "\u{2026}");
        assert_eq!(truncate_to_cells("abcdef", 4), "abc\u{2026}");
        assert_eq!(truncate_to_cells("abc", 3), "abc");
    }

    #[test]
    fn find_tab_id_reads_nested_pane_envelope() {
        let value: serde_json::Value =
            serde_json::from_str(r#"{"result":{"pane":{"tab_id":"tab-9"}}}"#).unwrap();
        assert_eq!(find_tab_id(&value), Some("tab-9".into()));
        assert_eq!(find_tab_id(&serde_json::json!({"result": {}})), None);
    }

    #[test]
    fn tab_id_comes_from_the_pane_object_not_a_sibling() {
        // `context` sorts before `pane`, so a depth-first search would pick it.
        let value = serde_json::json!({
            "result": {
                "context": {"tab_id": "wrong"},
                "pane": {"pane_id": "p1", "tab_id": "right"}
            }
        });
        assert_eq!(tab_id_from_pane_reply(&value, "p1"), Some("right".into()));
        assert_eq!(
            tab_id_from_pane_reply(&value, "p2"),
            None,
            "someone else's pane"
        );
        let real = serde_json::json!({"result": {"pane": {"id": "p1", "tab_id": "t"}}});
        assert_eq!(tab_id_from_pane_reply(&real, "p1"), Some("t".into()));
        // No pane id named: the pane object is still trusted.
        let unnamed = serde_json::json!({"result": {"pane": {"tab_id": "t2"}}});
        assert_eq!(tab_id_from_pane_reply(&unnamed, "p1"), Some("t2".into()));
        // No `result.pane` at all: recursive search is the last resort.
        let odd = serde_json::json!({"data": {"tab_id": "t3"}});
        assert_eq!(tab_id_from_pane_reply(&odd, "p1"), Some("t3".into()));
    }

    #[test]
    fn tab_id_is_read_from_the_environment_when_exported() {
        let map: std::collections::HashMap<&str, &str> = [
            ("HERDR_ENV", "1"),
            ("HERDR_PANE_ID", "p1"),
            ("HERDR_BIN_PATH", "/usr/bin/herdr"),
            ("HERDR_SOCKET_PATH", "/tmp/herdr.sock"),
            ("HERDR_TAB_ID", "wAN:t3"),
        ]
        .into_iter()
        .collect();
        let env = HerdrEnv::from_lookup(|key| map.get(key).map(|v| v.to_string())).unwrap();
        assert_eq!(env.tab_id.as_deref(), Some("wAN:t3"));
    }

    #[test]
    fn default_tab_labels_are_all_digits() {
        assert!(is_default_tab_label("4"));
        assert!(is_default_tab_label("51"));
        assert!(!is_default_tab_label(""));
        assert!(!is_default_tab_label("4a"));
        assert!(!is_default_tab_label("prod-deploy"));
    }

    /// A fake whose script is `body`, run with its own directory as `$d`.
    #[cfg(unix)]
    fn script_herdr(body: &str) -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!(
            "jcode-herdr-script-{}-{}",
            std::process::id(),
            next_seq()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("herdr");
        install_stub(
            &bin,
            &format!("#!/bin/sh\nd=\"$(dirname \"$0\")\"\n{body}\n"),
        );
        let bin = bin.display().to_string();
        (dir, bin)
    }

    #[cfg(unix)]
    #[test]
    fn capture_returns_stdout_of_a_successful_call() {
        let (dir, bin) = script_herdr("echo '{\"ok\":true}'");
        let out = run_herdr_capture(&bin, &["pane".into(), "get".into(), "p1".into()]);
        assert_eq!(out.as_deref(), Some(b"{\"ok\":true}\n".as_slice()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn capture_of_a_failing_call_is_none() {
        let (dir, bin) = script_herdr("echo partial; exit 1");
        assert_eq!(
            run_herdr_capture(&bin, &["pane".into(), "get".into()]),
            None
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn capture_reads_at_most_the_byte_cap() {
        let (dir, bin) = script_herdr("head -c 300000 /dev/zero");
        let out = run_herdr_capture(&bin, &["pane".into(), "get".into()]).expect("exits 0");
        assert_eq!(out.len() as u64, MAX_CAPTURE_BYTES);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A herdr that hangs is killed at the deadline and reaped, not left as a
    /// zombie or a running process.
    #[cfg(target_os = "linux")]
    #[test]
    fn capture_times_out_and_reaps_a_hanging_child() {
        let (dir, bin) = script_herdr("echo $$ > \"$d/pid\"\nexec sleep 30");
        let started = Instant::now();
        let out = run_herdr_capture_within(
            &bin,
            &["pane".into(), "get".into()],
            Duration::from_millis(300),
        );
        assert_eq!(out, None);
        assert!(started.elapsed() < Duration::from_secs(5), "bounded wait");
        let pid = std::fs::read_to_string(dir.join("pid")).unwrap();
        assert!(
            !std::path::Path::new(&format!("/proc/{}", pid.trim())).exists(),
            "child {} was killed and reaped",
            pid.trim()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// herdr exits but a process it forked keeps stdout open. The call must
    /// still return at the deadline instead of waiting for EOF forever.
    #[cfg(unix)]
    #[test]
    fn capture_does_not_hang_when_a_grandchild_holds_stdout() {
        let (dir, bin) = script_herdr("sleep 5 &\necho partial");
        let started = Instant::now();
        let out = run_herdr_capture_within(
            &bin,
            &["pane".into(), "get".into()],
            Duration::from_millis(400),
        );
        assert_eq!(out, None);
        assert!(started.elapsed() < Duration::from_secs(4), "bounded wait");
        let _ = std::fs::remove_dir_all(dir);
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
        _serial: std::sync::MutexGuard<'static, ()>,
    }

    #[cfg(unix)]
    impl PathHerdrStub {
        fn install() -> Self {
            // Same order as every SERIAL fixture: SERIAL first, then the env lock.
            let serial = lock(&SERIAL);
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
            install_stub(
                &bin,
                &format!("#!/bin/sh\necho \"$*\" >> '{quoted_log}'\nexit 0\n"),
            );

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
        install_stub(
            &bin,
            &format!("#!/bin/sh\necho \"$*\" >> '{quoted_log}'\nexit 0\n"),
        );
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
            .env(TEST_REPORTER_OPT_IN, "1")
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
        install_stub(
            &bin,
            &format!("#!/bin/sh\necho \"$*\" >> '{quoted_log}'\nexit 0\n"),
        );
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
            .env(TEST_REPORTER_OPT_IN, "1")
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
