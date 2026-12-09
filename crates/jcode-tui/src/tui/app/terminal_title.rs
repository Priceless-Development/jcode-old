//! Cheap, session-scoped metadata for the terminal's native tabs.
//!
//! Diff counts are cumulative edit-output lines, matching the transcript's diff
//! badges, not a repository-wide `git diff` (other sessions may share the repo).
//! Time is the current/last observed working episode (including continuations),
//! never the age of an open tab or a fabricated lifetime total.
use super::{App, DisplayMessage};
use crate::config::StatusConfig;
use std::io::{self, IsTerminal, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct TerminalTitleState {
    pub base: String,
    pub session_id: String,
    pub last_sent: String,
    pub last_refresh: Option<Instant>,
    pub last_work: Option<Duration>,
    /// Remote session id the stored `/rename` title belongs to. A remote
    /// client keeps one local `session`, so the title would otherwise outlive a
    /// switch to another remote session. Only the herdr label reads it.
    pub custom_title_session_id: Option<String>,
}

pub(super) fn edit_line_counts(message: &DisplayMessage) -> (usize, usize) {
    let Some(tool) = message.tool_data.as_ref().filter(|tool| {
        message.role == "tool"
            && crate::tui::ui::tools_ui::is_edit_tool_name(&tool.name)
            && jcode_tui_tool_display::concise_tool_error_summary(&message.content).is_none()
    }) else {
        return (0, 0);
    };
    crate::tui::ui_diff::diff_change_counts_for_tool(tool, &message.content)
}

fn work_label(duration: Duration) -> String {
    let secs = duration.as_secs();
    if secs >= 3600 {
        format!("{}h{:02}m", secs / 3600, secs / 60 % 60)
    } else if secs >= 60 {
        format!("{}m{:02}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    }
}

fn title_with_metrics(
    base: &str,
    counts: (usize, usize),
    work: Option<Duration>,
    active: bool,
) -> String {
    let mut title = base.to_owned();
    if counts != (0, 0) {
        title.push_str(&format!(" · +{} -{}", counts.0, counts.1));
    }
    if let Some(work) = work {
        title.push_str(&format!(
            " · {} ~{}",
            if active { "work" } else { "last" },
            work_label(work)
        ));
    } else if active {
        title.push_str(" · working");
    }
    title
}

/// A status transition sent to terminal sinks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SinkState {
    Working,
    Idle,
    // Produced once app-core emits `blocked` (openspec task 3.2). Until then only tests build it.
    #[cfg_attr(not(test), allow(dead_code))]
    Blocked,
}

impl SinkState {
    fn label(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Idle => "idle",
            Self::Blocked => "blocked",
        }
    }
}

/// Which sinks may write for one transition. Resolved from env and config, then
/// consumed by the pure writer so tests can assert exact bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SinkPolicy {
    osc7501: bool,
    bell: bool,
    osc777: bool,
}

/// `HERDR_ENV=1` matches the activation rule in `herdr.rs`.
fn herdr_env_from_lookup(get: impl Fn(&str) -> Option<String>) -> bool {
    get("HERDR_ENV").as_deref() == Some("1")
}

/// OSC 7501 is limited to Herdr panes. BEL and OSC 777 apply to any terminal.
fn sink_policy(herdr_env: bool, status: &StatusConfig) -> SinkPolicy {
    SinkPolicy {
        osc7501: herdr_env && status.osc7501,
        bell: status.bell,
        osc777: status.osc777,
    }
}

/// Pure byte writer. Writes nothing for a sink that is off. BEL and OSC 777 fire only
/// on idle and blocked transitions, never on working.
fn write_transition(out: &mut impl Write, policy: SinkPolicy, state: SinkState) -> io::Result<()> {
    if policy.osc7501 {
        write!(out, "\x1b]7501;state={}:app=jcode\x1b\\", state.label())?;
    }
    let body = match state {
        SinkState::Working => return Ok(()),
        SinkState::Idle => "agent idle",
        SinkState::Blocked => "agent blocked",
    };
    if policy.bell {
        out.write_all(b"\x07")?;
    }
    if policy.osc777 {
        write!(out, "\x1b]777;notify;jcode;{body}\x1b\\")?;
    }
    Ok(())
}

/// Whether the server, not the TUI, writes this JSON transition. The server owns
/// `blocked`, and the `working` that ends a wait, so each wait gives one line each.
fn permission_owned_by_server(state: SinkState, previous: Option<SinkState>) -> bool {
    state == SinkState::Blocked
        || (state == SinkState::Working && previous == Some(SinkState::Blocked))
}

/// Emits one transition to the terminal when the state changes. Bytes reach stdout only
/// when stdout is a TTY.
fn emit_status_transition(state: SinkState, session_id: Option<&str>) {
    static LAST: Mutex<Option<SinkState>> = Mutex::new(None);
    let previous = {
        let Ok(mut last) = LAST.lock() else { return };
        if *last == Some(state) {
            return;
        }
        let previous = *last;
        *last = Some(state);
        previous
    };
    let config = crate::config::config();
    let herdr_env = herdr_env_from_lookup(|key| jcode_env::var(key).ok());
    let policy = sink_policy(herdr_env, &config.status);
    // Generic JSON hook: fires once per change, independent of the TTY gate below.
    // The server writes `blocked` and the `working` that ends a wait, so the TUI
    // skips both: a `blocked` it sees, and the `working` right after one.
    let server_owned = permission_owned_by_server(state, previous);
    if let Some(session) = session_id
        && !server_owned
    {
        jcode_app_core::server::emit_status_state(&config.status, to_sink_kind(state), session);
    }
    let mut out = io::stdout();
    if !out.is_terminal() {
        return;
    }
    let _ = write_transition(&mut out, policy, state);
    let _ = out.flush();
}

/// Whether the Herdr CLI report runs. Off by `[status] herdr_cli = false`.
fn herdr_cli_enabled(status: &StatusConfig) -> bool {
    status.herdr_cli
}

fn to_sink_kind(state: SinkState) -> jcode_app_core::server::StatusSinkState {
    use jcode_app_core::server::StatusSinkState as K;
    match state {
        SinkState::Working => K::Working,
        SinkState::Idle => K::Idle,
        SinkState::Blocked => K::Blocked,
    }
}

impl App {
    /// The session id shown to the user and the name resolved for it. The
    /// stored short name applies only when it belongs to that id (a remote
    /// client's local `session` can be a placeholder). `None` without an id.
    /// The name is `None` for a legacy numeric id.
    pub(super) fn resolved_session_name(&self) -> Option<(&str, Option<&str>)> {
        let id = if self.is_remote {
            self.remote_session_id
                .as_deref()
                .or(self.resume_session_id.as_deref())?
        } else {
            self.session.id.as_str()
        };
        let short_name = (self.session.id == id)
            .then_some(self.session.short_name.as_deref())
            .flatten();
        Some((
            id,
            crate::process_title::resolve_session_name(short_name, id),
        ))
    }

    /// Display label for herdr: the `/rename` title, else the session's name from
    /// the shared resolver. A legacy id with no name yields no label, so herdr
    /// keeps its default instead of showing the numeric id segment.
    pub(super) fn herdr_session_label(&self) -> Option<String> {
        let (id, resolved) = self.resolved_session_name()?;
        // A remote client's rename belongs to the session it was applied to.
        let custom = self
            .session
            .custom_title
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .filter(|_| {
                !self.is_remote
                    || self
                        .terminal_title
                        .borrow()
                        .custom_title_session_id
                        .as_deref()
                        == Some(id)
            });
        let name = match custom {
            Some(custom) => Some(custom),
            None => resolved,
        };
        name.and_then(crate::tui::herdr::label_for_herdr)
    }

    /// Tell herdr (when running in a herdr pane) whether this client is
    /// working or idle and which session to resume. Tick-safe: unchanged
    /// state is a cheap comparison and reports are sent off-thread.
    pub(super) fn sync_herdr_agent_state(&self) {
        if self.suppress_terminal_title_updates || !self.is_remote_client() {
            return;
        }
        let processing = self.is_processing();
        let herdr_state = if self.permission_waiting {
            crate::tui::herdr::AgentState::Blocked
        } else if processing {
            crate::tui::herdr::AgentState::Working
        } else {
            crate::tui::herdr::AgentState::Idle
        };
        let status = &crate::config::config().status;
        // `active()` first: building the label allocates, and this runs every
        // frame, so outside herdr nothing may be built.
        if herdr_cli_enabled(status) && crate::tui::herdr::active() {
            let session_id = self.active_client_session_id();
            let label = self.herdr_session_label();
            crate::tui::herdr::sync(herdr_state, session_id, label.as_deref());
        }
        emit_status_transition(
            if self.permission_waiting {
                SinkState::Blocked
            } else if processing {
                SinkState::Working
            } else {
                SinkState::Idle
            },
            self.active_client_session_id(),
        );
    }

    pub(super) fn set_terminal_title_base(&self, session_id: &str, base: String) {
        let mut state = self.terminal_title.borrow_mut();
        if state.session_id != session_id {
            // The rename owner is compared by id on read, so it survives the reset.
            let custom_title_session_id = state.custom_title_session_id.take();
            *state = TerminalTitleState::default();
            state.session_id = session_id.to_owned();
            state.custom_title_session_id = custom_title_session_id;
        }
        state.base = base;
        state.last_refresh = None;
        drop(state);
        self.refresh_terminal_title_metrics();
    }

    /// Tick-safe: no filesystem access, transcript scans, or subprocesses.
    /// At most one OSC title update per second, and only if the text changed.
    pub(super) fn refresh_terminal_title_metrics(&self) {
        if self.suppress_terminal_title_updates {
            return;
        }
        let mut state = self.terminal_title.borrow_mut();
        if state.base.is_empty()
            || state
                .last_refresh
                .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        state.last_refresh = Some(Instant::now());
        let active = self.is_processing();
        let work = if active {
            self.display_turn_duration_secs()
                .filter(|secs| secs.is_finite() && *secs >= 0.0)
                .map(Duration::from_secs_f32)
        } else {
            state.last_work
        };
        if active && work.is_some() {
            state.last_work = work;
        }
        let title = title_with_metrics(&state.base, self.display_edit_line_counts, work, active);
        if state.last_sent != title
            && crossterm::execute!(std::io::stdout(), crossterm::terminal::SetTitle(&title)).is_ok()
        {
            state.last_sent = title;
        }
    }

    pub(super) fn remember_terminal_title_work(&self) {
        if let Some(secs) = self
            .display_turn_duration_secs()
            .filter(|secs| secs.is_finite() && *secs >= 0.0)
        {
            let mut state = self.terminal_title.borrow_mut();
            state.last_work = Some(Duration::from_secs_f32(secs));
            state.last_refresh = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::ToolCall;

    /// `/rename` title beats the short name, which beats the name parsed from
    /// the id. A legacy numeric id has no name, so no label (herdr keeps its own).
    #[test]
    fn herdr_session_label_precedence() {
        let mut app = crate::tui::app::tests::create_test_app();
        app.is_remote = false;
        app.session.id = "session_otter_1".into();
        app.session.short_name = Some("badger".into());
        app.session.custom_title = Some("  Release notes  ".into());
        assert_eq!(app.herdr_session_label().as_deref(), Some("Release notes"));

        app.session.custom_title = Some("   ".into());
        assert_eq!(app.herdr_session_label().as_deref(), Some("badger"));
        app.session.custom_title = None;
        assert_eq!(app.herdr_session_label().as_deref(), Some("badger"));

        app.session.short_name = None;
        assert_eq!(app.herdr_session_label().as_deref(), Some("otter"));

        // Legacy numeric id: no name, so no label.
        app.session.id = "session_1234567890_9876543210".into();
        assert_eq!(app.herdr_session_label(), None);
        // A rename still labels it.
        app.session.custom_title = Some("Mine".into());
        assert_eq!(app.herdr_session_label().as_deref(), Some("Mine"));
    }

    #[test]
    fn herdr_session_label_remote_uses_the_remote_session_id() {
        let mut app = crate::tui::app::tests::create_test_app();
        app.is_remote = true;
        app.session.id = "session_local_1".into();
        app.session.short_name = Some("local".into());
        app.remote_session_id = Some("session_otter_9".into());
        // The local session is a different id, so its short name is not ours.
        assert_eq!(app.herdr_session_label().as_deref(), Some("otter"));
        // Late id: nothing known yet means no label, not a panic.
        app.remote_session_id = None;
        app.resume_session_id = None;
        assert_eq!(app.herdr_session_label(), None);
        app.resume_session_id = Some("session_fox_2".into());
        assert_eq!(app.herdr_session_label().as_deref(), Some("fox"));
        app.remote_session_id = Some("session_1234567890_1".into());
        assert_eq!(app.herdr_session_label(), None);
    }

    mod status_event {
        use super::super::*;

        /// The JSON sink gets one line per permission transition. The server owns
        /// `blocked` and the `working` that ends a wait; the TUI owns ordinary
        /// `working` and `idle`. Without the helper all four states would be
        /// written by the TUI, duplicating the server's lines.
        #[test]
        fn blocked_json_ownership_splits_server_and_tui_writes() {
            assert!(permission_owned_by_server(SinkState::Blocked, None));
            assert!(permission_owned_by_server(
                SinkState::Working,
                Some(SinkState::Blocked)
            ));
            assert!(!permission_owned_by_server(
                SinkState::Working,
                Some(SinkState::Idle)
            ));
            assert!(!permission_owned_by_server(SinkState::Idle, None));
        }
    }

    #[test]
    fn terminal_title_counts_follow_append_remove_and_history_replace() {
        let mut app = super::super::tests::create_test_app();
        app.suppress_terminal_title_updates = true;
        let message = DisplayMessage::tool(
            "@@ -1 +1 @@\n-old\n+new\n+extra",
            ToolCall {
                id: "edit-1".into(),
                name: "edit".into(),
                input: serde_json::json!({"file_path": "example.rs"}),
                intent: None,
                thought_signature: None,
            },
        );
        app.push_display_message(message.clone());
        assert_eq!(app.display_edit_line_counts, (2, 1));
        app.push_display_message(DisplayMessage::user("continue"));
        assert_eq!(app.display_edit_line_counts, (2, 1));
        app.adjust_display_message_stats(&message, false);
        assert_eq!(app.display_edit_line_counts, (0, 0));
        app.replace_display_messages(vec![message.clone(), message]);
        assert_eq!(app.display_edit_line_counts, (4, 2));
        app.replace_display_messages(vec![]);
        assert_eq!(app.display_edit_line_counts, (0, 0));
    }

    #[test]
    fn terminal_title_work_freezes_and_resets_on_session_switch() {
        let mut app = super::super::tests::create_test_app();
        app.suppress_terminal_title_updates = true;
        app.set_terminal_title_base("first", "First task".into());
        app.visible_turn_started = Some(Instant::now() - Duration::from_secs(125));
        app.clear_visible_turn_started();
        let completed = app.terminal_title.borrow().last_work.unwrap();
        assert_eq!(completed.as_secs(), 125);
        app.remember_terminal_title_work();
        assert_eq!(app.terminal_title.borrow().last_work, Some(completed));
        app.set_terminal_title_base("first", "Renamed task".into());
        assert_eq!(app.terminal_title.borrow().last_work, Some(completed));
        app.set_terminal_title_base("second", "Second task".into());
        assert_eq!(app.terminal_title.borrow().last_work, None);
        assert!(app.terminal_title.borrow().last_sent.is_empty());
    }

    #[test]
    fn title_metrics_show_edits_and_current_or_last_turn() {
        let base = "🦊 Improve session tabs";
        assert_eq!(title_with_metrics(base, (0, 0), None, false), base);
        assert_eq!(
            title_with_metrics(base, (12, 3), Some(Duration::from_secs(125)), true),
            "🦊 Improve session tabs · +12 -3 · work ~2m05s"
        );
        assert_eq!(
            title_with_metrics(base, (0, 4), Some(Duration::from_secs(125)), false),
            "🦊 Improve session tabs · +0 -4 · last ~2m05s"
        );
        assert_eq!(
            title_with_metrics(base, (0, 0), None, true),
            "🦊 Improve session tabs · working"
        );
    }

    #[test]
    fn work_duration_boundaries_are_compact() {
        for (secs, expected) in [
            (0, "0s"),
            (59, "59s"),
            (60, "1m00s"),
            (3599, "59m59s"),
            (3600, "1h00m"),
            (90061, "25h01m"),
        ] {
            assert_eq!(work_label(Duration::from_secs(secs)), expected);
        }
    }

    #[test]
    fn edit_counts_ignore_failures_and_non_edit_output() {
        let mut message = DisplayMessage::tool(
            "@@ -1 +1 @@\n-old\n+new\n+extra",
            ToolCall {
                id: "edit-1".into(),
                name: "edit".into(),
                input: serde_json::json!({"file_path": "example.rs"}),
                intent: None,
                thought_signature: None,
            },
        );
        assert_eq!(edit_line_counts(&message), (2, 1));
        message.tool_data.as_mut().unwrap().name = "bash".into();
        assert_eq!(edit_line_counts(&message), (0, 0));
        message.tool_data.as_mut().unwrap().name = "edit".into();
        message.content = "Error: could not apply patch\n-old\n+new".into();
        assert_eq!(edit_line_counts(&message), (0, 0));
    }
}

#[cfg(test)]
mod sink_tests {
    use super::*;

    fn herdr(pairs: &[(&str, &str)]) -> bool {
        let map: std::collections::HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        herdr_env_from_lookup(|key| map.get(key).cloned())
    }

    fn bytes(policy: SinkPolicy, state: SinkState) -> Vec<u8> {
        let mut out = Vec::new();
        write_transition(&mut out, policy, state).unwrap();
        out
    }

    fn all_on() -> SinkPolicy {
        SinkPolicy {
            osc7501: true,
            bell: true,
            osc777: true,
        }
    }

    #[test]
    fn herdr_cli_guard_respects_config() {
        assert!(herdr_cli_enabled(&StatusConfig::default()));
        let off = StatusConfig {
            herdr_cli: false,
            ..StatusConfig::default()
        };
        assert!(!herdr_cli_enabled(&off));
    }

    #[test]
    fn sink_kind_maps_every_transition() {
        use jcode_app_core::server::StatusSinkState as K;
        assert_eq!(to_sink_kind(SinkState::Working), K::Working);
        assert_eq!(to_sink_kind(SinkState::Idle), K::Idle);
        assert_eq!(to_sink_kind(SinkState::Blocked), K::Blocked);
    }

    #[test]
    fn terminal_title_osc7501_zero_bytes_when_herdr_env_unset() {
        assert!(!herdr(&[]));
        assert!(!herdr(&[("HERDR_ENV", "0")]));
        let status = StatusConfig::default();
        let policy = sink_policy(herdr(&[]), &status);
        assert!(!policy.osc7501);
        assert!(bytes(policy, SinkState::Working).is_empty());
        assert!(bytes(policy, SinkState::Idle).is_empty());
    }

    #[test]
    fn terminal_title_osc7501_exact_bytes_when_herdr_env_set() {
        assert!(herdr(&[("HERDR_ENV", "1")]));
        let status = StatusConfig::default();
        let policy = sink_policy(herdr(&[("HERDR_ENV", "1")]), &status);
        assert_eq!(
            bytes(policy, SinkState::Working),
            b"\x1b]7501;state=working:app=jcode\x1b\\".to_vec()
        );
    }

    #[test]
    fn terminal_title_osc7501_off_when_config_disabled() {
        let status = StatusConfig {
            osc7501: false,
            ..StatusConfig::default()
        };
        let policy = sink_policy(true, &status);
        assert!(bytes(policy, SinkState::Working).is_empty());
    }

    #[test]
    fn terminal_title_default_config_writes_no_bel_or_osc777() {
        let status = StatusConfig::default();
        let policy = sink_policy(true, &status);
        for state in [SinkState::Blocked, SinkState::Idle] {
            let out = bytes(policy, state);
            assert!(!out.contains(&0x07), "BEL leaked on {state:?}");
            assert!(
                !out.windows(5).any(|w| w == b"\x1b]777"),
                "OSC 777 leaked on {state:?}"
            );
        }
    }

    #[test]
    fn terminal_title_bell_enabled_emits_exact_bel_on_idle() {
        let status = StatusConfig {
            bell: true,
            osc7501: false,
            ..StatusConfig::default()
        };
        let policy = sink_policy(false, &status);
        assert_eq!(bytes(policy, SinkState::Idle), b"\x07".to_vec());
    }

    #[test]
    fn terminal_title_bell_silent_on_working() {
        assert!(
            bytes(all_on(), SinkState::Working)
                .iter()
                .all(|b| *b != 0x07)
        );
    }

    #[test]
    fn terminal_title_osc777_emitted_only_when_enabled() {
        let on = SinkPolicy {
            osc7501: false,
            bell: false,
            osc777: true,
        };
        let out = bytes(on, SinkState::Blocked);
        assert_eq!(out, b"\x1b]777;notify;jcode;agent blocked\x1b\\".to_vec());
    }

    /// Env var that marks a child process run for one herdr CLI case.
    #[cfg(unix)]
    const HERDR_CLI_CHILD: &str = "JCODE_TT_HERDR_CLI_CHILD";
    /// Env var holding the path the child's `herdr` stub appends argv lines to.
    #[cfg(unix)]
    const HERDR_CLI_LOG: &str = "JCODE_TT_HERDR_CLI_LOG";

    /// Child body. Drives the public `sync_herdr_agent_state()` on a remote client
    /// through working then idle. Then it sends a marker straight to `herdr::sync`,
    /// a positive control the worker must flush. Any app-driven herdr call is
    /// therefore logged before the marker, and a silent guard leaves only the marker.
    #[cfg(unix)]
    fn herdr_cli_child_body(case: &str) {
        let log = std::path::PathBuf::from(jcode_env::var_os(HERDR_CLI_LOG).expect("log path"));
        // Count only state reports. A label-bearing report also logs the tab
        // projection (`pane get`, `tab rename`), which is not a state report.
        let logged_lines = || {
            std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .filter(|line| line.starts_with("pane report-agent"))
                .count()
        };
        let wait_for = |count: usize| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                if logged_lines() >= count {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        let herdr_cli_on = case == "on";

        let mut app = super::super::tests::create_test_app();
        app.runtime_mode = super::super::AppRuntimeMode::RemoteClient;
        app.suppress_terminal_title_updates = false;
        let mut expected = 0;
        for processing in [true, false] {
            app.is_processing = processing;
            app.sync_herdr_agent_state();
            if herdr_cli_on {
                expected += 1;
                assert!(wait_for(expected), "app transition not sent");
            } else {
                // Give the worker time to flush anything the guard let through.
                std::thread::sleep(Duration::from_millis(300));
            }
        }
        crate::tui::herdr::sync(crate::tui::herdr::AgentState::Working, None, None);
        assert!(wait_for(expected + 1), "control marker not sent");
    }

    /// Runs one case in a child process: fresh `JCODE_HOME` with optional
    /// `config.toml`, and a `herdr` stub first on `PATH`. Returns the stub's log lines.
    #[cfg(unix)]
    fn herdr_cli_run_child(case: &str, test_path: &str, config_toml: Option<&str>) -> Vec<String> {
        use std::os::unix::fs::PermissionsExt;
        // Key by test path too: tests that share a `case` run in parallel in
        // one process and would otherwise wipe each other's root mid-run.
        let root = std::env::temp_dir().join(format!(
            "jcode-tt-herdr-cli-{case}-{}-{}",
            test_path.replace("::", "-"),
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let bin_dir = root.join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin_dir).unwrap();
        if let Some(toml) = config_toml {
            std::fs::write(home.join("config.toml"), toml).unwrap();
        }
        let log = root.join("calls.log");
        let quoted_log = log.display().to_string().replace('\'', r"'\''");
        let bin = bin_dir.join("herdr");
        std::fs::write(
            &bin,
            format!("#!/bin/sh\necho \"$*\" >> '{quoted_log}'\nexit 0\n"),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::join_paths(std::iter::once(bin_dir.clone()).chain(
            std::env::split_paths(&jcode_env::var_os("PATH").unwrap_or_default()),
        ))
        .unwrap();

        let exe = std::env::current_exe().unwrap();
        let status = std::process::Command::new(exe)
            .args(["--exact", test_path, "--include-ignored", "--nocapture"])
            .env(HERDR_CLI_CHILD, case)
            .env(HERDR_CLI_LOG, &log)
            .env("JCODE_HOME", &home)
            .env(crate::tui::herdr::TEST_REPORTER_OPT_IN, "1")
            .env("HERDR_ENV", "1")
            .env("HERDR_SOCKET_PATH", "/tmp/herdr-test.sock")
            .env("HERDR_BIN_PATH", "herdr")
            .env("HERDR_PANE_ID", "pane-test-cli")
            .env("PATH", path)
            .status()
            .expect("spawn child test process");
        let calls: Vec<String> = std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        let _ = std::fs::remove_dir_all(&root);
        assert!(status.success(), "child {case} run failed: {status:?}");
        calls
    }

    #[cfg(unix)]
    #[test]
    fn herdr_cli_false_skips_herdr_cli_on_transitions() {
        if jcode_env::var(HERDR_CLI_CHILD).ok().as_deref() == Some("off") {
            herdr_cli_child_body("off");
            return;
        }
        let calls = herdr_cli_run_child(
            "off",
            "tui::app::terminal_title::sink_tests::herdr_cli_false_skips_herdr_cli_on_transitions",
            Some("[status]\nherdr_cli = false\n"),
        );
        assert_eq!(
            calls.len(),
            1,
            "herdr_cli = false must not call the herdr CLI on transitions; only the control marker is expected: {calls:?}"
        );
        assert!(
            calls[0].contains("--state working"),
            "control marker: {calls:?}"
        );
    }

    /// Child body for the `blocked` gate. Sets `permission_waiting` and drives
    /// `sync_herdr_agent_state()`, then the same positive control marker.
    #[cfg(unix)]
    fn herdr_cli_blocked_child_body(case: &str) {
        let log = std::path::PathBuf::from(jcode_env::var_os(HERDR_CLI_LOG).expect("log path"));
        let logged_lines = || {
            std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .count()
        };
        let wait_for = |count: usize| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                if logged_lines() >= count {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        let mut app = super::super::tests::create_test_app();
        app.runtime_mode = super::super::AppRuntimeMode::RemoteClient;
        app.suppress_terminal_title_updates = false;
        app.permission_waiting = true;
        app.sync_herdr_agent_state();
        if case == "on" {
            assert!(wait_for(1), "blocked transition not sent");
        } else {
            std::thread::sleep(Duration::from_millis(300));
        }
        crate::tui::herdr::sync(crate::tui::herdr::AgentState::Working, None, None);
        let marker = if case == "on" { 2 } else { 1 };
        assert!(wait_for(marker), "control marker not sent");
    }

    #[cfg(unix)]
    #[test]
    fn status_event_blocked_herdr_cli_false_sends_no_blocked_report() {
        if jcode_env::var(HERDR_CLI_CHILD).ok().as_deref() == Some("off") {
            herdr_cli_blocked_child_body("off");
            return;
        }
        let calls = herdr_cli_run_child(
            "off",
            "tui::app::terminal_title::sink_tests::status_event_blocked_herdr_cli_false_sends_no_blocked_report",
            Some("[status]\nherdr_cli = false\n"),
        );
        assert_eq!(
            calls.len(),
            1,
            "herdr_cli = false must not send a blocked report; only the control marker is expected: {calls:?}"
        );
        assert!(
            !calls.iter().any(|c| c.contains("--state blocked")),
            "{calls:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn status_event_blocked_herdr_cli_default_sends_blocked_report() {
        if jcode_env::var(HERDR_CLI_CHILD).ok().as_deref() == Some("on") {
            herdr_cli_blocked_child_body("on");
            return;
        }
        let calls = herdr_cli_run_child(
            "on",
            "tui::app::terminal_title::sink_tests::status_event_blocked_herdr_cli_default_sends_blocked_report",
            None,
        );
        assert!(
            calls.iter().any(|c| c.contains("--state blocked")),
            "default herdr_cli must report blocked on a permission wait: {calls:?}"
        );
    }

    /// Child body for the TUI JSON line test. Drives a real turn through the
    /// TUI sync path: working, then a permission wait, then its resolve, then idle.
    /// The TUI must write `working` and `idle`. The wait's `blocked` and the
    /// `working` that resolves it are server-owned, so the TUI writes neither.
    #[cfg(unix)]
    fn tui_json_child_body() {
        let mut app = crate::tui::app::tests::create_test_app();
        app.runtime_mode = crate::tui::app::AppRuntimeMode::RemoteClient;
        app.is_remote = true;
        app.remote_session_id = Some("ses_tui_json".to_string());
        app.suppress_terminal_title_updates = false;
        app.is_processing = true;
        app.sync_herdr_agent_state();
        app.permission_waiting = true;
        app.sync_herdr_agent_state();
        app.permission_waiting = false;
        app.sync_herdr_agent_state();
        app.is_processing = false;
        app.sync_herdr_agent_state();
        // The hook writes on a worker thread, and this child exits when the body
        // returns. Wait for the two expected lines first, or the parent reads a
        // partial file.
        if let Some(out) = jcode_env::var_os(TUI_JSON_OUT) {
            let out = std::path::PathBuf::from(out);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while std::time::Instant::now() < deadline {
                if std::fs::read_to_string(&out).is_ok_and(|t| t.lines().count() >= 2) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }

    /// Env var that marks the TUI JSON child process.
    #[cfg(unix)]
    const TUI_JSON_CHILD: &str = "JCODE_TT_TUI_JSON_CHILD";
    /// Env var holding the file the child's JSON hook appends to.
    #[cfg(unix)]
    const TUI_JSON_OUT: &str = "JCODE_TT_TUI_JSON_OUT";

    /// Runs the TUI JSON child with a real `json_hook` writing to a file, and
    /// returns the `state` values the hook wrote, in order.
    #[cfg(unix)]
    fn tui_json_run_child(test_path: &str) -> Vec<String> {
        let root = std::env::temp_dir().join(format!(
            "jcode-tt-tui-json-{}-{}",
            test_path.replace("::", "-"),
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let out = root.join("status.jsonl");
        let quoted = out.display().to_string().replace('\'', r"'\''");
        std::fs::write(
            home.join("config.toml"),
            format!("[status]\njson_hook = \"cat >> '{quoted}'\"\n"),
        )
        .unwrap();
        let exe = std::env::current_exe().unwrap();
        let status = std::process::Command::new(exe)
            .args(["--exact", test_path, "--include-ignored", "--nocapture"])
            .env(TUI_JSON_CHILD, "1")
            .env(TUI_JSON_OUT, &out)
            .env("JCODE_HOME", &home)
            .env("HERDR_ENV", "0")
            .status()
            .unwrap();
        assert!(status.success(), "tui json child failed: {status:?}");
        std::fs::read_to_string(&out)
            .unwrap_or_default()
            .lines()
            .map(|l| {
                let v: serde_json::Value = serde_json::from_str(l).expect("valid json line");
                v["state"].as_str().unwrap_or("").to_string()
            })
            .collect()
    }

    /// Requirement 4.4 on the TUI side: a permission wait adds no TUI line. The
    /// TUI writes `working` at turn start and `idle` at turn end. The wait's
    /// `blocked` and the `working` that resolves it are server-owned, so the
    /// TUI writes neither.
    #[cfg(unix)]
    #[test]
    fn status_event_blocked_tui_json_writes_no_line_for_wait() {
        if jcode_env::var(TUI_JSON_CHILD).ok().as_deref() == Some("1") {
            tui_json_child_body();
            return;
        }
        let states = tui_json_run_child(
            "tui::app::terminal_title::sink_tests::status_event_blocked_tui_json_writes_no_line_for_wait",
        );
        assert_eq!(
            states,
            vec!["working".to_string(), "idle".to_string()],
            "TUI must write working then idle, with no blocked and no resolve working"
        );
    }

    #[cfg(unix)]
    #[test]
    fn herdr_cli_default_calls_herdr_cli_on_transitions() {
        if jcode_env::var(HERDR_CLI_CHILD).ok().as_deref() == Some("on") {
            herdr_cli_child_body("on");
            return;
        }
        let calls = herdr_cli_run_child(
            "on",
            "tui::app::terminal_title::sink_tests::herdr_cli_default_calls_herdr_cli_on_transitions",
            None,
        );
        let reports: Vec<&String> = calls
            .iter()
            .filter(|c| c.starts_with("pane report-agent"))
            .collect();
        assert_eq!(
            reports.len(),
            3,
            "default herdr_cli must call the herdr CLI for working, idle, and the marker: {calls:?}"
        );
        assert!(
            reports[0].contains("--state working"),
            "transition 1: {calls:?}"
        );
        assert!(
            reports[1].contains("--state idle"),
            "transition 2: {calls:?}"
        );
    }

    /// Positive control for the release probe: with the default config the same
    /// child path must reach the herdr stub, so the ignored probe's empty-log
    /// assertion cannot pass vacuously.
    #[cfg(unix)]
    #[test]
    fn herdr_cli_default_release_reaches_stub() {
        if jcode_env::var(HERDR_CLI_CHILD).ok().as_deref() == Some("release") {
            crate::tui::herdr::release();
            return;
        }
        let calls = herdr_cli_run_child(
            "release",
            "tui::app::terminal_title::sink_tests::herdr_cli_default_release_reaches_stub",
            None,
        );
        assert_eq!(
            calls.len(),
            1,
            "default config must reach the herdr stub on release: {calls:?}"
        );
    }

    /// Quit-time `herdr::release()` must honor `herdr_cli`, like `sync`.
    #[cfg(unix)]
    #[test]
    fn herdr_cli_false_probe_release_on_quit() {
        if jcode_env::var(HERDR_CLI_CHILD).ok().as_deref() == Some("release") {
            crate::tui::herdr::release();
            return;
        }
        let calls = herdr_cli_run_child(
            "release",
            "tui::app::terminal_title::sink_tests::herdr_cli_false_probe_release_on_quit",
            Some("[status]\nherdr_cli = false\n"),
        );
        assert!(
            calls.is_empty(),
            "release() ran the herdr CLI with herdr_cli = false: {calls:?}"
        );
    }
}
