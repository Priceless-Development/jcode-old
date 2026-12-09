pub use jcode_session_types::fit_cells;

const LINUX_PROCESS_TITLE_LIMIT: usize = 15;
#[cfg(target_os = "linux")]
const KILLALL_PROCESS_NAME: &str = "jcode";

pub fn compact_process_title(prefix: &str, name: Option<&str>) -> String {
    let mut title = prefix.to_string();
    if let Some(name) = name.filter(|name| !name.is_empty()) {
        let remaining = LINUX_PROCESS_TITLE_LIMIT.saturating_sub(title.len());
        if remaining > 0 {
            title.push_str(&name.chars().take(remaining).collect::<String>());
        }
    }
    title
}

/// Single source of truth for a session's short display name.
///
/// A stored short name wins, otherwise the name is parsed from the session id.
/// A purely numeric segment is a legacy `session_<millis>_<n>` id with no
/// memorable name, so it yields `None`.
pub fn resolve_session_name<'a>(
    short_name: Option<&'a str>,
    session_id: &'a str,
) -> Option<&'a str> {
    short_name
        .into_iter()
        .chain(crate::id::extract_session_name(session_id))
        .find(|name| !name.is_empty() && !name.bytes().all(|b| b.is_ascii_digit()))
}

pub fn session_name(session_id: &str) -> String {
    resolve_session_name(None, session_id)
        .unwrap_or(session_id)
        .to_string()
}

fn normalized_display_title(title: &str) -> Option<String> {
    let normalized = title.split_whitespace().collect::<Vec<_>>().join(" ");
    (!normalized.is_empty()).then_some(normalized)
}

fn capitalize_ascii_label(label: &str) -> String {
    let mut chars = label.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn terminal_session_label(session_name: &str, display_title: Option<&str>) -> String {
    let fallback = capitalize_ascii_label(session_name);
    let Some(title) = display_title.and_then(normalized_display_title) else {
        return fallback;
    };
    if title.eq_ignore_ascii_case(session_name) || title.eq_ignore_ascii_case(&fallback) {
        return fallback;
    }
    format!("{} ({})", fit_cells(&title, 48), session_name)
}

/// Resolve the human-authored title used by terminal windows and `/resume`.
/// Explicit renames win over todo/goal-derived titles, which win over the
/// generated session title.
pub fn terminal_display_title_for_id(session_id: &str) -> Option<String> {
    crate::session::Session::load_startup_stub(session_id)
        .ok()
        .and_then(|session| {
            session
                .custom_title
                .filter(|title| !title.trim().is_empty())
                .or_else(|| crate::todo::load_session_title(session_id))
                .or(session.title)
        })
}

/// Build the deliberately minimal terminal window title. The emoji already
/// identifies the session/connection, so do not repeat `jcode` or the memorable
/// animal name in window chrome.
pub fn terminal_window_title(
    icon: &str,
    display_title: Option<&str>,
    fallback_label: Option<&str>,
    is_selfdev: bool,
) -> String {
    let display_title = display_title
        .and_then(normalized_display_title)
        .map(|title| fit_cells(&title, 48));
    let suffix = if is_selfdev { " [self-dev]" } else { "" };
    let title = match display_title {
        Some(title) => format!("{icon} {title}{suffix}"),
        None => match fallback_label.and_then(normalized_display_title) {
            Some(label) => format!("{icon} {label}{suffix}"),
            None => format!("{icon}{suffix}"),
        },
    };
    crate::output_style::terminal_text(&title).into_owned()
}

pub fn terminal_session_label_for_id(session_id: &str) -> String {
    let session_name = session_name(session_id);
    let display_title = terminal_display_title_for_id(session_id);
    match display_title.as_deref() {
        Some(title) => terminal_session_label(&session_name, Some(title)),
        None => session_name,
    }
}

pub fn set_title(title: impl AsRef<str>) {
    proctitle::set_title(title.as_ref());
    set_killall_process_name();
}

fn set_killall_process_name() {
    #[cfg(target_os = "linux")]
    jcode_sys::set_thread_name(KILLALL_PROCESS_NAME);
}

pub fn set_server_title(server_name: &str) {
    set_title(compact_process_title("jcode:s:", Some(server_name)));
}

pub fn set_client_generic_title(is_selfdev: bool) {
    let prefix = if is_selfdev {
        "jcode:selfdev"
    } else {
        "jcode:client"
    };
    set_title(compact_process_title(prefix, None));
}

pub fn set_client_session_title(session_id: &str, is_selfdev: bool) {
    set_client_display_title(&session_name(session_id), is_selfdev);
}

pub fn set_client_display_title(session_name: &str, is_selfdev: bool) {
    let prefix = if is_selfdev { "jcode:d:" } else { "jcode:c:" };
    set_title(compact_process_title(prefix, Some(session_name)));
}

pub fn set_client_remote_display_title(server_name: &str, session_name: &str, is_selfdev: bool) {
    if server_name.is_empty() || server_name.eq_ignore_ascii_case("jcode") {
        set_client_display_title(session_name, is_selfdev);
        return;
    }
    let prefix = if is_selfdev { "jcode:d:" } else { "jcode:c:" };
    set_title(format!("{prefix}{server_name}/{session_name}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::lock_test_env;

    #[test]
    fn session_name_short_name_wins() {
        assert_eq!(
            resolve_session_name(Some("otter"), "session_fox_1234567890"),
            Some("otter")
        );
    }

    #[test]
    fn session_name_parsed_from_id() {
        assert_eq!(
            resolve_session_name(None, "session_blue-whale_1234567890_deadbeefcafebabe"),
            Some("blue-whale")
        );
        assert_eq!(session_name("session_fox_1234567890"), "fox");
    }

    #[test]
    fn session_name_numeric_legacy_is_none() {
        assert_eq!(
            resolve_session_name(None, "session_1234567890_9876543210"),
            None
        );
        assert_eq!(resolve_session_name(Some(""), "session_1234567890_1"), None);
        assert_eq!(
            session_name("session_1234567890_9876543210"),
            "session_1234567890_9876543210"
        );
    }

    #[test]
    fn session_name_none_without_name() {
        assert_eq!(resolve_session_name(None, "invalid"), None);
        assert_eq!(resolve_session_name(None, "session_"), None);
        assert_eq!(session_name("invalid"), "invalid");
    }

    #[test]
    fn terminal_session_label_includes_custom_title_and_short_name() {
        assert_eq!(
            terminal_session_label("fox", Some("Release planning")),
            "Release planning (fox)"
        );
        assert_eq!(terminal_session_label("fox", Some("Fox")), "Fox");
        assert_eq!(terminal_session_label("fox", None), "Fox");
    }

    #[test]
    fn terminal_window_title_cuts_wide_titles_to_48_cells() {
        let title = "漢".repeat(40);
        let label = terminal_window_title("🐙", Some(&title), None, false);
        assert_eq!(label, format!("🐙 {}…", "漢".repeat(23)));
    }

    #[test]
    fn terminal_session_label_cuts_wide_titles_to_48_cells() {
        let title = "🚀".repeat(30);
        let label = terminal_session_label("fox", Some(&title));
        assert_eq!(label, format!("{}… (fox)", "🚀".repeat(23)));
    }

    #[test]
    fn terminal_window_title_omits_product_and_animal_names() {
        assert_eq!(
            terminal_window_title(
                "🐙",
                Some("resume window title"),
                Some("jcode Octopus"),
                false
            ),
            "🐙 resume window title"
        );
        assert_eq!(
            terminal_window_title("🐙", None, Some("jcode Octopus"), false),
            "🐙 jcode Octopus"
        );
        assert_eq!(
            terminal_window_title(
                "🐙",
                Some("resume window title"),
                Some("jcode Octopus"),
                true
            ),
            "🐙 resume window title [self-dev]"
        );
    }

    #[test]
    fn terminal_session_label_for_id_reads_custom_title_from_session() {
        let _guard = lock_test_env();
        let previous_home = jcode_env::var_os("JCODE_HOME");
        let temp = tempfile::tempdir().expect("temp dir");
        crate::env::set_var("JCODE_HOME", temp.path());

        let mut session = crate::session::Session::create_with_id(
            "session_fox_123".to_string(),
            None,
            Some("Generated title".to_string()),
        );
        session.rename_title(Some("Release planning".to_string()));
        session.save().expect("save session");

        assert_eq!(
            terminal_session_label_for_id("session_fox_123"),
            "Release planning (fox)"
        );

        if let Some(previous_home) = previous_home {
            crate::env::set_var("JCODE_HOME", previous_home);
        } else {
            crate::env::remove_var("JCODE_HOME");
        }
    }

    #[test]
    fn terminal_session_label_for_id_prefers_todo_title_over_generated_title() {
        let _guard = lock_test_env();
        let previous_home = jcode_env::var_os("JCODE_HOME");
        let temp = tempfile::tempdir().expect("temp dir");
        crate::env::set_var("JCODE_HOME", temp.path());

        let session_id = "session_fox_456";
        let mut session = crate::session::Session::create_with_id(
            session_id.to_string(),
            None,
            Some("Generated title".to_string()),
        );
        session.save().expect("save session");
        crate::todo::save_todos(
            session_id,
            &[crate::todo::TodoItem {
                content: "Synchronize terminal window names".to_string(),
                status: "in_progress".to_string(),
                priority: "high".to_string(),
                id: "window-title".to_string(),
                group: Some("resume title sync".to_string()),
                lane_after: None,
                lane_owner: None,
                confidence: Some(crate::todo::ConfidenceState::Plausible),
                completion_confidence: None,
                confidence_history: Vec::new(),
                blocked_by: Vec::new(),
                requires_user_auth: None,
                waiting_reason: None,
                waiting_on: Vec::new(),
                assigned_to: None,
                stage: None,
                details: None,
            }],
        )
        .expect("save todos");

        assert_eq!(
            terminal_session_label_for_id(session_id),
            "resume title sync (fox)"
        );

        if let Some(previous_home) = previous_home {
            crate::env::set_var("JCODE_HOME", previous_home);
        } else {
            crate::env::remove_var("JCODE_HOME");
        }
    }
}
