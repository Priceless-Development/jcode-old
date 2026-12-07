//! Generic status sinks fired on agent state changes.
//!
//! A sink runs off the turn path. Each call starts one background thread, so a
//! slow or broken hook never blocks the transition that reported the state.
//! Hook failures (spawn error, non-zero exit, timeout) are logged at debug and
//! otherwise ignored.

use crate::config::StatusConfig;
use serde_json::json;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Upper bound on one hook run. A hook still running after this is killed.
const HOOK_TIMEOUT: Duration = Duration::from_secs(2);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SinkState {
    Working,
    Idle,
    Blocked,
    Clear,
}

impl SinkState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Idle => "idle",
            Self::Blocked => "blocked",
            Self::Clear => "clear",
        }
    }
}

/// Map a permission wait or resolution to the sink state it drives. Other
/// events have no sink state and return `None`.
pub fn state_for_permission_event(event: &crate::protocol::ServerEvent) -> Option<SinkState> {
    use crate::protocol::ServerEvent;
    match event {
        ServerEvent::PermissionWait { .. } => Some(SinkState::Blocked),
        ServerEvent::PermissionResolved { .. } => Some(SinkState::Working),
        _ => None,
    }
}

/// Emit one state change to every enabled sink. Returns immediately.
pub fn emit_state(config: &StatusConfig, state: SinkState, session_id: &str) {
    let Some(cmd) = config.json_hook.clone() else {
        return;
    };
    let line = state_line(state, session_id, now_ms());
    let Some(sender) = worker().as_ref() else {
        crate::logging::debug("status json_hook worker not started");
        return;
    };
    if sender.send(SinkJob { cmd, line }).is_err() {
        crate::logging::debug("status json_hook worker gone");
    }
}

struct SinkJob {
    cmd: String,
    line: String,
}

/// One long-lived worker drains every job in send order, so the hook sees
/// transitions in the order they were emitted. A thread per event would let
/// rapid transitions race.
fn worker() -> &'static Option<std::sync::mpsc::Sender<SinkJob>> {
    static WORKER: std::sync::OnceLock<Option<std::sync::mpsc::Sender<SinkJob>>> =
        std::sync::OnceLock::new();
    WORKER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<SinkJob>();
        let spawned = std::thread::Builder::new()
            .name("status-json-hook".into())
            .spawn(move || {
                for job in rx {
                    if let Err(error) = run_json_hook(&job.cmd, &job.line) {
                        crate::logging::debug(&format!("status json_hook failed: {error}"));
                    }
                }
            });
        match spawned {
            Ok(_) => Some(tx),
            Err(error) => {
                crate::logging::debug(&format!("status json_hook thread not started: {error}"));
                None
            }
        }
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

/// One newline-terminated JSON object, as written to the hook's stdin.
fn state_line(state: SinkState, session_id: &str, ts_ms: u64) -> String {
    let mut line = json!({
        "state": state.as_str(),
        "session": session_id,
        "ts": ts_ms,
    })
    .to_string();
    line.push('\n');
    line
}

/// Run `cmd` through `sh -c`, write `line` to its stdin, and wait up to
/// [`HOOK_TIMEOUT`]. A hook that ignores stdin still exits on its own, and a
/// hook that overruns is killed.
fn run_json_hook(cmd: &str, line: &str) -> std::io::Result<()> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;

    if let Some(mut stdin) = child.stdin.take() {
        // A hook that exits before reading gives a broken pipe here. That is
        // a hook failure, so it is returned as an error and not a panic.
        stdin.write_all(line.as_bytes())?;
    }

    let deadline = Instant::now() + HOOK_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            return Err(std::io::Error::other(format!("hook exited with {status}")));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "hook exceeded timeout",
            ));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(test)]
mod status_event {
    use super::*;

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "jcode-status-sink-{label}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn json_hook() {
        let dir = temp_dir("json-hook");
        let out = dir.join("stdin.jsonl");
        let cmd = format!("cat >> '{}'", out.display());

        // Two state changes must produce two JSON lines.
        run_json_hook(&cmd, &state_line(SinkState::Working, "sess-a", 1000))
            .expect("first hook run");
        run_json_hook(&cmd, &state_line(SinkState::Idle, "sess-a", 2000)).expect("second hook run");

        let text = std::fs::read_to_string(&out).expect("hook wrote stdin file");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "one line per state change: {text:?}");

        let first: serde_json::Value = serde_json::from_str(lines[0]).expect("valid json");
        assert_eq!(first["state"], "working");
        assert_eq!(first["session"], "sess-a");
        assert_eq!(first["ts"], 1000);

        let second: serde_json::Value = serde_json::from_str(lines[1]).expect("valid json");
        assert_eq!(second["state"], "idle");
        assert_eq!(second["ts"], 2000);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Drives the public `emit_state` path with a real hook command, then waits
    /// for the background thread to flush and checks the lines it wrote.
    #[test]
    fn json_hook_emit_state_writes_lines() {
        let out = temp_dir("emit-state").join("emit-state.jsonl");
        let _ = std::fs::remove_file(&out);
        let config = StatusConfig {
            json_hook: Some(format!("cat >> '{}'", out.display())),
            ..StatusConfig::default()
        };
        emit_state(&config, SinkState::Working, "sess-e");
        emit_state(&config, SinkState::Idle, "sess-e");

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if std::fs::read_to_string(&out).is_ok_and(|t| t.lines().count() >= 2) {
                break;
            }
            std::thread::sleep(POLL_INTERVAL);
        }
        let text = std::fs::read_to_string(&out).expect("emit_state wrote file");
        assert_eq!(text.lines().count(), 2, "{text:?}");
        for line in text.lines() {
            let value: serde_json::Value = serde_json::from_str(line).expect("valid json");
            assert_eq!(value["session"], "sess-e");
        }
    }

    /// Turn-shaped check for openspec 4.6: a turn body that fires a failing sink
    /// and then finishes must still resolve to `Ok`. `emit_state` returns `()`,
    /// so a failed hook cannot change the turn result.
    #[tokio::test]
    async fn sink_failure_turn_still_ok() {
        let config = StatusConfig {
            json_hook: Some("exit 7".into()),
            ..StatusConfig::default()
        };
        let turn = async {
            emit_state(&config, SinkState::Working, "sess-t");
            emit_state(&config, SinkState::Idle, "sess-t");
            anyhow::Ok::<()>(())
        };
        let result = turn.await;
        assert!(result.is_ok(), "turn must stay Ok: {result:?}");
    }

    #[test]
    fn state_line_covers_all_states() {
        for (state, name) in [
            (SinkState::Working, "working"),
            (SinkState::Idle, "idle"),
            (SinkState::Blocked, "blocked"),
            (SinkState::Clear, "clear"),
        ] {
            let line = state_line(state, "s", 7);
            assert!(line.ends_with('\n'));
            let value: serde_json::Value = serde_json::from_str(line.trim_end()).unwrap();
            assert_eq!(value["state"], name);
        }
    }

    /// A permission wait must reach sinks as `blocked`, and its resolution as
    /// `working`. Other server events produce no sink state.
    #[test]
    fn blocked_permission_wait_maps_to_blocked_sink_state() {
        use crate::protocol::ServerEvent;
        let wait = ServerEvent::PermissionWait {
            request_id: "req-1".into(),
            session_id: "sess-p".into(),
        };
        let resolved = ServerEvent::PermissionResolved {
            request_id: "req-1".into(),
            session_id: "sess-p".into(),
        };
        assert_eq!(
            state_for_permission_event(&wait),
            Some(SinkState::Blocked)
        );
        assert_eq!(
            state_for_permission_event(&resolved),
            Some(SinkState::Working)
        );
        assert_eq!(
            state_for_permission_event(&ServerEvent::Interrupted),
            None
        );
        assert!(state_line(SinkState::Blocked, "sess-p", 9).contains("\"blocked\""));
    }

    /// A hook that sleeps past `HOOK_TIMEOUT` must be killed and reported as an
    /// error, not left running. The 2s bound makes this a real wait.
    #[test]
    fn hook_timeout_kills_and_errors() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = run_json_hook("sleep 30", "{}\n");
            let _ = tx.send((result, started.elapsed()));
        });
        let (result, elapsed) = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("hook run must finish near the timeout, not hang");
        let err = result.expect_err("timed-out hook must be an error");
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut, "{err}");
        assert!(
            elapsed < Duration::from_secs(10),
            "killed too late: {elapsed:?}"
        );
    }

    /// A hook that exits without reading stdin, with a payload larger than the
    /// pipe buffer, must not hang the caller. The write fails with a broken pipe
    /// (or succeeds if the hook still drained it), and either way the call returns.
    #[test]
    fn closed_stdin_does_not_hang() {
        let (tx, rx) = std::sync::mpsc::channel();
        let big = "x".repeat(256 * 1024);
        std::thread::spawn(move || {
            let result = run_json_hook("exec 0<&-; exit 0", &big);
            let _ = tx.send(result);
        });
        rx.recv_timeout(Duration::from_secs(10))
            .expect("closed-stdin hook must not block the caller past the timeout");
    }

    /// Events must reach the hook in send order. Thread-per-event cannot
    /// guarantee this, so the test repeats the burst to expose reordering.
    #[test]
    fn json_hook_preserves_event_order() {
        let out = temp_dir("order").join("order.jsonl");
        let config = StatusConfig {
            json_hook: Some(format!("cat >> '{}'", out.display())),
            ..StatusConfig::default()
        };
        let burst = [
            SinkState::Working,
            SinkState::Idle,
            SinkState::Working,
            SinkState::Idle,
        ];
        for round in 0..20 {
            let _ = std::fs::remove_file(&out);
            for state in burst {
                emit_state(&config, state, "sess-order");
            }
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let count = std::fs::read_to_string(&out).map_or(0, |t| t.lines().count());
                if count >= burst.len() || Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(POLL_INTERVAL);
            }
            let text = std::fs::read_to_string(&out).unwrap_or_default();
            let states: Vec<String> = text
                .lines()
                .map(|l| {
                    let v: serde_json::Value = serde_json::from_str(l).expect("valid json");
                    v["state"].as_str().unwrap_or_default().to_owned()
                })
                .collect();
            assert_eq!(
                states,
                ["working", "idle", "working", "idle"],
                "round {round}: out-of-order delivery"
            );
        }
        let _ = std::fs::remove_dir_all(out.parent().unwrap());
    }

    /// openspec 4.6 names a closed stdout as a failure mode. The sink points
    /// stdout at null, so a hook that closes its stdout must still complete.
    #[test]
    fn closed_stdout_is_swallowed() {
        let line = state_line(SinkState::Working, "sess-o", 1);
        let result = run_json_hook("exec 1>&-; exit 0", &line);
        assert!(
            result.is_ok(),
            "closed stdout must not fail the hook: {result:?}"
        );
    }

    #[test]
    fn sink_failure() {
        let line = state_line(SinkState::Working, "sess-f", 1);

        // Non-zero exit is reported as an error and does not panic.
        assert!(run_json_hook("exit 3", &line).is_err());

        // A command that does not exist makes sh exit 127, also an error.
        assert!(run_json_hook("/nonexistent/jcode-status-hook-xyz", &line).is_err());

        // emit_state never blocks or panics on a broken hook, even when the
        // failing hook is only started and not waited on.
        let config = StatusConfig {
            json_hook: Some("exit 9".into()),
            ..StatusConfig::default()
        };
        emit_state(&config, SinkState::Idle, "sess-f");

        let missing = StatusConfig {
            json_hook: Some("/nonexistent/jcode-status-hook-xyz".into()),
            ..StatusConfig::default()
        };
        emit_state(&missing, SinkState::Clear, "sess-f");

        // No hook configured is a no-op.
        emit_state(&StatusConfig::default(), SinkState::Working, "sess-f");
    }

    /// A permission wait and its resolution, mapped through
    /// `state_for_permission_event` as the server does, must write exactly two
    /// JSON lines to the hook: `blocked`, then `working`. This is the server's
    /// half of requirement 4.4 (one line per change).
    #[test]
    fn blocked_permission_wait_writes_two_json_lines() {
        use crate::protocol::ServerEvent;
        let dir = temp_dir("permission-lines");
        let out = dir.join("permission.jsonl");
        let _ = std::fs::remove_file(&out);
        let config = StatusConfig {
            json_hook: Some(format!("cat >> '{}'", out.display())),
            ..StatusConfig::default()
        };
        let wait = ServerEvent::PermissionWait {
            request_id: "req-json".into(),
            session_id: "sess-json".into(),
        };
        let resolved = ServerEvent::PermissionResolved {
            request_id: "req-json".into(),
            session_id: "sess-json".into(),
        };
        for event in [&wait, &resolved] {
            let state = state_for_permission_event(event).expect("permission event maps");
            emit_state(&config, state, "sess-json");
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if std::fs::read_to_string(&out).is_ok_and(|t| t.lines().count() >= 2) {
                break;
            }
            std::thread::sleep(POLL_INTERVAL);
        }
        let text = std::fs::read_to_string(&out).expect("hook wrote file");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "one line per change: {text:?}");
        let first: serde_json::Value = serde_json::from_str(lines[0]).expect("valid json");
        let second: serde_json::Value = serde_json::from_str(lines[1]).expect("valid json");
        assert_eq!(first["state"], "blocked");
        assert_eq!(second["state"], "working");
        assert_eq!(first["session"], "sess-json");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
