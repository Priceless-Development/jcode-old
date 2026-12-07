use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

use crate::storage;

/// Hook invoked to deliver a permission-request notification.
///
/// Args: `(action, description, request_id)`.
type PermissionNotifier = fn(&str, &str, &str);

static PERMISSION_NOTIFIER: OnceLock<PermissionNotifier> = OnceLock::new();

/// A permission request started waiting (`true`) or was resolved (`false`).
/// Args: `(session_id, request_id, waiting)`. The session id comes from the
/// request context; a request without one is not reported.
type PermissionStatusHook = fn(&str, &str, bool);

static PERMISSION_STATUS_HOOK: OnceLock<PermissionStatusHook> = OnceLock::new();

/// Register the hook that turns permission waits into status events.
///
/// Registered at startup, like [`register_permission_notifier`], so `safety`
/// does not depend on the server event bus.
pub fn register_permission_status_hook(hook: PermissionStatusHook) {
    let _ = PERMISSION_STATUS_HOOK.set(hook);
}

/// Test-only record of every status report, so tests can assert the raise and
/// resolve points without fighting the process-wide `OnceLock` hook.
#[cfg(test)]
pub(crate) fn test_status_log() -> &'static Mutex<Vec<(String, String, bool)>> {
    static LOG: OnceLock<Mutex<Vec<(String, String, bool)>>> = OnceLock::new();
    LOG.get_or_init(|| Mutex::new(Vec::new()))
}

fn report_permission_status(session_id: Option<&str>, request_id: &str, waiting: bool) {
    #[cfg(test)]
    if let Some(session_id) = session_id {
        test_status_log()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((session_id.to_string(), request_id.to_string(), waiting));
    }
    if let (Some(hook), Some(session_id)) = (PERMISSION_STATUS_HOOK.get(), session_id) {
        hook(session_id, request_id, waiting);
    }
    if let Some(session_id) = session_id {
        crate::bus::Bus::global().publish(crate::bus::BusEvent::PermissionStatus {
            session_id: session_id.to_string(),
            request_id: request_id.to_string(),
            waiting,
        });
    }
}

fn session_id_of(request: &PermissionRequest) -> Option<String> {
    request
        .context
        .as_ref()
        .and_then(|ctx| ctx.get("session_id"))
        .and_then(|v| v.as_str())
        .map(str::to_owned)
}

/// Register the permission-request notification dispatcher.
///
/// This inverts the historical `safety -> notifications` dependency: the
/// `notifications` layer (which already depends on `safety` types like
/// [`AmbientTranscript`]) registers its dispatcher here at startup, so
/// `safety` no longer needs to construct a `NotificationDispatcher`.
pub fn register_permission_notifier(notifier: PermissionNotifier) {
    let _ = PERMISSION_NOTIFIER.set(notifier);
}

fn dispatch_permission_notification(action: &str, description: &str, request_id: &str) {
    if let Some(notifier) = PERMISSION_NOTIFIER.get() {
        notifier(action, description, request_id);
    }
}

// ---------------------------------------------------------------------------
// Action classification
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionTier {
    AutoAllowed,
    RequiresPermission,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    Low,
    Normal,
    High,
}

// ---------------------------------------------------------------------------
// Permission request / result / decision
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionRequest {
    pub id: String,
    pub action: String,
    pub description: String,
    pub rationale: String,
    pub urgency: Urgency,
    pub wait: bool,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PermissionResult {
    Approved { message: Option<String> },
    Denied { reason: Option<String> },
    Queued { request_id: String },
    Timeout,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Decision {
    pub request_id: String,
    pub approved: bool,
    pub decided_at: DateTime<Utc>,
    pub decided_via: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

// ---------------------------------------------------------------------------
// Action log / transcript
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionLog {
    pub action_type: String,
    pub description: String,
    pub tier: ActionTier,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptStatus {
    Complete,
    Interrupted,
    Incomplete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmbientTranscript {
    pub session_id: String,
    pub started_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<DateTime<Utc>>,
    pub status: TranscriptStatus,
    pub provider: String,
    pub model: String,
    pub actions: Vec<ActionLog>,
    pub pending_permissions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub compactions: u32,
    pub memories_modified: u32,
    /// Full conversation transcript (markdown) for email notifications
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
}

// ---------------------------------------------------------------------------
// Tier-1 (auto-allowed) action names
// ---------------------------------------------------------------------------

const AUTO_ALLOWED: &[&str] = &[
    "read",
    "glob",
    "grep",
    "ls",
    "memory",
    "todo",
    "todowrite",
    "todoread",
    "conversation_search",
    "session_search",
    "codesearch",
];

// ---------------------------------------------------------------------------
// SafetySystem
// ---------------------------------------------------------------------------

pub struct SafetySystem {
    queue: Mutex<Vec<PermissionRequest>>,
    history: Mutex<Vec<Decision>>,
    actions: Mutex<Vec<ActionLog>>,
}

impl SafetySystem {
    /// Create a new SafetySystem, loading persisted queue/history from disk.
    pub fn new() -> Self {
        let queue: Vec<PermissionRequest> = queue_path()
            .ok()
            .and_then(|p| storage::read_json(&p).ok())
            .unwrap_or_default();

        let history: Vec<Decision> = history_path()
            .ok()
            .and_then(|p| storage::read_json(&p).ok())
            .unwrap_or_default();

        SafetySystem {
            queue: Mutex::new(queue),
            history: Mutex::new(history),
            actions: Mutex::new(Vec::new()),
        }
    }

    /// Classify an action name into a tier.
    pub fn classify(&self, action: &str) -> ActionTier {
        let lower = action.to_lowercase();
        if AUTO_ALLOWED.iter().any(|&a| a == lower) {
            ActionTier::AutoAllowed
        } else {
            ActionTier::RequiresPermission
        }
    }

    /// Submit a permission request. Returns `Queued` with the request id.
    pub fn request_permission(&self, request: PermissionRequest) -> PermissionResult {
        let request_id = request.id.clone();
        let action = request.action.clone();
        let description = request.description.clone();
        let session_id = session_id_of(&request);
        if let Ok(mut q) = self.queue.lock() {
            q.push(request);
            let _ = persist_queue(&q);
        }
        // Send high-priority notification for permission request via the
        // registered dispatcher (inverts the safety -> notifications edge).
        dispatch_permission_notification(&action, &description, &request_id);
        report_permission_status(session_id.as_deref(), &request_id, true);
        PermissionResult::Queued { request_id }
    }

    /// Expire pending permission requests that can no longer be serviced
    /// because their originating session is no longer active.
    pub fn expire_dead_session_requests(&self, via: &str) -> Result<Vec<String>> {
        let mut expired: Vec<(String, String)> = Vec::new();

        if let Ok(mut q) = self.queue.lock() {
            let mut retained: Vec<PermissionRequest> = Vec::with_capacity(q.len());
            for req in q.drain(..) {
                if let Some(reason) = stale_request_reason(&req) {
                    expired.push((req.id.clone(), reason));
                } else {
                    retained.push(req);
                }
            }
            *q = retained;
            let _ = persist_queue(&q);
        }

        if expired.is_empty() {
            return Ok(Vec::new());
        }

        if let Ok(mut h) = self.history.lock() {
            for (request_id, reason) in &expired {
                h.push(Decision {
                    request_id: request_id.clone(),
                    approved: false,
                    decided_at: Utc::now(),
                    decided_via: via.to_string(),
                    message: Some(format!(
                        "Expired automatically: {}. Original agent is no longer active.",
                        reason
                    )),
                });
            }
            let _ = persist_history(&h);
        }

        Ok(expired.into_iter().map(|(id, _)| id).collect())
    }

    /// Record a user decision (approve / deny) for a pending request.
    pub fn record_decision(
        &self,
        request_id: &str,
        approved: bool,
        via: &str,
        message: Option<String>,
    ) -> Result<()> {
        // Remove from queue
        let mut resolved_session = None;
        if let Ok(mut q) = self.queue.lock() {
            resolved_session = q.iter().find(|r| r.id == request_id).and_then(session_id_of);
            q.retain(|r| r.id != request_id);
            let _ = persist_queue(&q);
        }
        report_permission_status(resolved_session.as_deref(), request_id, false);

        let decision = Decision {
            request_id: request_id.to_string(),
            approved,
            decided_at: Utc::now(),
            decided_via: via.to_string(),
            message,
        };

        if let Ok(mut h) = self.history.lock() {
            h.push(decision);
            let _ = persist_history(&h);
        }

        Ok(())
    }

    /// Return all pending permission requests.
    pub fn pending_requests(&self) -> Vec<PermissionRequest> {
        self.queue.lock().map(|q| q.clone()).unwrap_or_default()
    }

    /// Append an action to the in-memory log.
    pub fn log_action(&self, log: ActionLog) {
        if let Ok(mut actions) = self.actions.lock() {
            actions.push(log);
        }
    }

    /// Generate a human-readable summary of logged actions.
    pub fn generate_summary(&self) -> String {
        let actions = self.actions.lock().map(|a| a.clone()).unwrap_or_default();
        let pending = self.pending_requests();

        let mut lines: Vec<String> = Vec::new();

        if actions.is_empty() && pending.is_empty() {
            return "No actions recorded.".to_string();
        }

        // Separate auto vs permission-required
        let auto: Vec<&ActionLog> = actions
            .iter()
            .filter(|a| a.tier == ActionTier::AutoAllowed)
            .collect();
        let perm: Vec<&ActionLog> = actions
            .iter()
            .filter(|a| a.tier == ActionTier::RequiresPermission)
            .collect();

        if !auto.is_empty() {
            lines.push("Done (auto-allowed):".to_string());
            for a in &auto {
                lines.push(format!("- {} — {}", a.action_type, a.description));
            }
        }

        if !perm.is_empty() {
            lines.push(String::new());
            lines.push("Done (with permission):".to_string());
            for a in &perm {
                lines.push(format!("- {} — {}", a.action_type, a.description));
            }
        }

        if !pending.is_empty() {
            lines.push(String::new());
            lines.push("Needs your review:".to_string());
            for r in &pending {
                lines.push(format!(
                    "- [{:?}] {} — {}",
                    r.urgency, r.action, r.description
                ));
            }
        }

        lines.join("\n")
    }

    /// Persist a transcript to ~/.jcode/ambient/transcripts/{timestamp}.json
    pub fn save_transcript(&self, transcript: &AmbientTranscript) -> Result<()> {
        let dir = storage::jcode_dir()?.join("ambient").join("transcripts");
        storage::ensure_dir(&dir)?;

        let filename = transcript.started_at.format("%Y-%m-%d-%H%M%S").to_string();
        let path = dir.join(format!("{}.json", filename));
        storage::write_json(&path, transcript)
    }
}

impl Default for SafetySystem {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Persistence helpers
// ---------------------------------------------------------------------------

fn queue_path() -> Result<std::path::PathBuf> {
    Ok(storage::jcode_dir()?.join("safety").join("queue.json"))
}

fn history_path() -> Result<std::path::PathBuf> {
    Ok(storage::jcode_dir()?.join("safety").join("history.json"))
}

fn persist_queue(queue: &[PermissionRequest]) -> Result<()> {
    let path = queue_path()?;
    storage::write_json(&path, queue)
}

fn persist_history(history: &[Decision]) -> Result<()> {
    let path = history_path()?;
    storage::write_json(&path, history)
}

// ---------------------------------------------------------------------------
// File-based permission decision (for IMAP poller / external callers)
// ---------------------------------------------------------------------------

/// Record a permission decision by directly manipulating the queue/history JSON files.
/// Used by the IMAP reply poller which doesn't have access to the live SafetySystem instance.
pub fn record_permission_via_file(
    request_id: &str,
    approved: bool,
    via: &str,
    message: Option<String>,
) -> Result<()> {
    let qp = queue_path()?;
    if let Some(parent) = qp.parent() {
        storage::ensure_dir(parent)?;
    }
    let mut queue: Vec<PermissionRequest> = if qp.exists() {
        storage::read_json(&qp).unwrap_or_default()
    } else {
        Vec::new()
    };
    let resolved_session = queue
        .iter()
        .find(|r| r.id == request_id)
        .and_then(session_id_of);
    queue.retain(|r| r.id != request_id);
    persist_queue(&queue)?;
    report_permission_status(resolved_session.as_deref(), request_id, false);

    let hp = history_path()?;
    if let Some(parent) = hp.parent() {
        storage::ensure_dir(parent)?;
    }
    let mut history: Vec<Decision> = if hp.exists() {
        storage::read_json(&hp).unwrap_or_default()
    } else {
        Vec::new()
    };
    history.push(Decision {
        request_id: request_id.to_string(),
        approved,
        decided_at: Utc::now(),
        decided_via: via.to_string(),
        message,
    });
    persist_history(&history)?;

    Ok(())
}

/// Expire stale permission requests directly via queue/history files.
/// Used by processes that don't hold the live SafetySystem instance.
pub fn expire_stale_permissions_via_file(via: &str) -> Result<Vec<String>> {
    let qp = queue_path()?;
    if let Some(parent) = qp.parent() {
        storage::ensure_dir(parent)?;
    }
    let mut queue: Vec<PermissionRequest> = if qp.exists() {
        storage::read_json(&qp).unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut expired: Vec<(String, String)> = Vec::new();
    queue.retain(|req| {
        if let Some(reason) = stale_request_reason(req) {
            expired.push((req.id.clone(), reason));
            false
        } else {
            true
        }
    });
    persist_queue(&queue)?;

    if expired.is_empty() {
        return Ok(Vec::new());
    }

    let hp = history_path()?;
    if let Some(parent) = hp.parent() {
        storage::ensure_dir(parent)?;
    }
    let mut history: Vec<Decision> = if hp.exists() {
        storage::read_json(&hp).unwrap_or_default()
    } else {
        Vec::new()
    };
    for (request_id, reason) in &expired {
        history.push(Decision {
            request_id: request_id.clone(),
            approved: false,
            decided_at: Utc::now(),
            decided_via: via.to_string(),
            message: Some(format!(
                "Expired automatically: {}. Original agent is no longer active.",
                reason
            )),
        });
    }
    persist_history(&history)?;

    Ok(expired.into_iter().map(|(id, _)| id).collect())
}

fn stale_request_reason(request: &PermissionRequest) -> Option<String> {
    let session_id = request_session_id(request)?;
    let mut session = match crate::session::Session::load(&session_id) {
        Ok(s) => s,
        Err(_) => return Some(format!("owner session '{}' was not found", session_id)),
    };

    // Refresh crash status based on PID if needed.
    if session.detect_crash() {
        let _ = session.save();
    }

    if session.status == crate::session::SessionStatus::Active {
        None
    } else {
        Some(format!(
            "owner session '{}' is {}",
            session_id,
            session.status.display()
        ))
    }
}

fn request_session_id(request: &PermissionRequest) -> Option<String> {
    let context = request.context.as_ref()?;

    context
        .get("session_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            context
                .get("requester")
                .and_then(|r| r.get("session_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
}

// ---------------------------------------------------------------------------
// ID generation helper
// ---------------------------------------------------------------------------

/// Generate a unique permission request id: `req_{timestamp}_{random}`
pub fn new_request_id() -> String {
    crate::id::new_id("req")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn with_temp_home<F, T>(f: F) -> T
    where
        F: FnOnce() -> T,
    {
        let _guard = crate::storage::lock_test_env();
        let prev_home = jcode_env::var_os("JCODE_HOME");
        let temp = tempfile::TempDir::new().expect("create temp dir");
        crate::env::set_var("JCODE_HOME", temp.path());

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));

        match prev_home {
            Some(value) => crate::env::set_var("JCODE_HOME", value),
            None => crate::env::remove_var("JCODE_HOME"),
        }

        result.unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    }

    #[test]
    fn test_classify_auto_allowed() {
        with_temp_home(|| {
            let sys = SafetySystem::new();
            assert_eq!(sys.classify("read"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("glob"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("grep"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("ls"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("memory"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("todo"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("todowrite"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("todoread"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("conversation_search"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("session_search"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("codesearch"), ActionTier::AutoAllowed);
        });
    }

    #[test]
    fn test_classify_requires_permission() {
        with_temp_home(|| {
            let sys = SafetySystem::new();
            assert_eq!(sys.classify("bash"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("write"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("edit"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("multiedit"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("patch"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("apply_patch"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("communicate"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("open"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("launch"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("webfetch"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("websearch"), ActionTier::RequiresPermission);
            assert_eq!(sys.classify("unknown_tool"), ActionTier::RequiresPermission);
        });
    }

    #[test]
    fn test_classify_case_insensitive() {
        with_temp_home(|| {
            let sys = SafetySystem::new();
            assert_eq!(sys.classify("Read"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("GLOB"), ActionTier::AutoAllowed);
            assert_eq!(sys.classify("Bash"), ActionTier::RequiresPermission);
        });
    }

    #[test]
    fn test_request_permission_returns_queued() {
        with_temp_home(|| {
            let sys = SafetySystem::new();
            let baseline = sys.pending_requests().len();
            let req = PermissionRequest {
                id: "req_test_1".to_string(),
                action: "create_pull_request".to_string(),
                description: "Create PR for test fixes".to_string(),
                rationale: "Found failing tests".to_string(),
                urgency: Urgency::Normal,
                wait: false,
                created_at: Utc::now(),
                context: None,
            };

            let result = sys.request_permission(req);
            match result {
                PermissionResult::Queued { request_id } => {
                    assert_eq!(request_id, "req_test_1");
                }
                _ => panic!("Expected Queued result"),
            }

            assert_eq!(sys.pending_requests().len(), baseline + 1);
        });
    }

    #[test]
    fn test_record_decision_removes_from_queue() {
        with_temp_home(|| {
            let sys = SafetySystem::new();
            let baseline = sys.pending_requests().len();
            let req = PermissionRequest {
                id: "req_test_2".to_string(),
                action: "push".to_string(),
                description: "Push to origin".to_string(),
                rationale: "Ready for review".to_string(),
                urgency: Urgency::Low,
                wait: false,
                created_at: Utc::now(),
                context: None,
            };

            sys.request_permission(req);
            assert_eq!(sys.pending_requests().len(), baseline + 1);

            sys.record_decision("req_test_2", true, "tui", Some("looks good".to_string()))
                .unwrap();
            assert_eq!(sys.pending_requests().len(), baseline);
        });
    }

    #[test]
    fn test_log_action_and_summary() {
        with_temp_home(|| {
            let sys = SafetySystem::new();
            sys.log_action(ActionLog {
                action_type: "memory_consolidation".to_string(),
                description: "Merged 2 duplicate memories".to_string(),
                tier: ActionTier::AutoAllowed,
                details: None,
                timestamp: Utc::now(),
            });
            sys.log_action(ActionLog {
                action_type: "edit".to_string(),
                description: "Fixed typo in README".to_string(),
                tier: ActionTier::RequiresPermission,
                details: None,
                timestamp: Utc::now(),
            });

            let summary = sys.generate_summary();
            assert!(summary.contains("memory_consolidation"));
            assert!(summary.contains("edit"));
            assert!(summary.contains("Done (auto-allowed)"));
            assert!(summary.contains("Done (with permission)"));
        });
    }

    #[test]
    fn test_empty_summary() {
        with_temp_home(|| {
            let sys = SafetySystem::new();
            let summary = sys.generate_summary();
            assert_eq!(summary, "No actions recorded.");
        });
    }

    #[test]
    fn test_new_request_id_format() {
        with_temp_home(|| {
            let id = new_request_id();
            assert!(id.starts_with("req_"));
        });
    }

    #[test]
    fn test_record_permission_via_file() {
        with_temp_home(|| {
            let sys = SafetySystem::new();
            let baseline = sys.pending_requests().len();
            let req = PermissionRequest {
                id: "req_file_test".to_string(),
                action: "push".to_string(),
                description: "Push to origin".to_string(),
                rationale: "Ready for review".to_string(),
                urgency: Urgency::Low,
                wait: false,
                created_at: Utc::now(),
                context: None,
            };
            sys.request_permission(req);
            assert_eq!(sys.pending_requests().len(), baseline + 1);

            record_permission_via_file("req_file_test", true, "email_reply", None).unwrap();

            let sys2 = SafetySystem::new();
            let still_pending = sys2
                .pending_requests()
                .iter()
                .any(|r| r.id == "req_file_test");
            assert!(
                !still_pending,
                "request should have been removed from queue"
            );
        });
    }

    mod status_event {
        use super::*;

        fn request_for(session: &str, id: &str) -> PermissionRequest {
            PermissionRequest {
                id: id.to_string(),
                action: "email_send".to_string(),
                description: "send mail".to_string(),
                rationale: "test".to_string(),
                urgency: Urgency::Normal,
                wait: false,
                created_at: Utc::now(),
                context: Some(serde_json::json!({ "session_id": session })),
            }
        }

        fn fired_for(session: &str) -> Vec<(String, bool)> {
            test_status_log()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .filter(|(s, _, _)| s == session)
                .map(|(_, rid, waiting)| (rid.clone(), *waiting))
                .collect()
        }

        /// A permission request raises a wait, and a decision resolves it, for the
        /// session in the request context. Without the raise and resolve points
        /// this records nothing and the assertions fail.
        #[test]
        fn blocked_request_raises_wait_then_resolves() {
            with_temp_home(|| {
                let sys = SafetySystem::new();
                let session = "sess-blocked-raise";
                let id = "req-blocked-raise-1";
                sys.request_permission(request_for(session, id));
                assert_eq!(fired_for(session), vec![(id.to_string(), true)]);

                sys.record_decision(id, true, "tui", None).unwrap();
                assert_eq!(
                    fired_for(session),
                    vec![(id.to_string(), true), (id.to_string(), false)]
                );
            });
        }

        /// The file writer used by other processes resolves a wait too.
        #[test]
        fn blocked_file_decision_resolves_wait() {
            with_temp_home(|| {
                let session = "sess-blocked-file";
                let id = "req-blocked-file-1";
                let sys = SafetySystem::new();
                sys.request_permission(request_for(session, id));
                record_permission_via_file(id, false, "permissions_tui", None).unwrap();
                assert_eq!(
                    fired_for(session),
                    vec![(id.to_string(), true), (id.to_string(), false)]
                );
            });
        }

        /// A permission wait is published to the global bus for its session, so
        /// client connections can forward it. Without the publish call no matching
        /// event is found and the assertion fails.
        #[test]
        fn blocked_request_publishes_bus_status_for_session() {
            with_temp_home(|| {
                let mut rx = crate::bus::Bus::global().subscribe();
                let session = "sess-blocked-bus";
                let id = "req-blocked-bus-1";
                let sys = SafetySystem::new();
                sys.request_permission(request_for(session, id));

                let mut seen = None;
                while let Ok(event) = rx.try_recv() {
                    if let crate::bus::BusEvent::PermissionStatus {
                        session_id,
                        request_id,
                        waiting,
                    } = event
                    {
                        if session_id == session {
                            seen = Some((request_id, waiting));
                        }
                    }
                }
                assert_eq!(seen, Some((id.to_string(), true)));
            });
        }

        /// A request without a session id reports nothing, so no sink can be
        /// driven for an unknown session.
        #[test]
        fn blocked_request_without_session_reports_nothing() {
            with_temp_home(|| {
                let sys = SafetySystem::new();
                let mut req = request_for("unused", "req-blocked-nosess");
                req.context = None;
                sys.request_permission(req);
                assert!(fired_for("unused").is_empty());
            });
        }
    }
}
