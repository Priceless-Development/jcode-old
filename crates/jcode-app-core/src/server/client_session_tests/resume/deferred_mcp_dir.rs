#[test]
fn deferred_mcp_dir_ignores_home_report_when_session_is_pinned_elsewhere() {
    let home = std::path::Path::new("/home/tester");
    let resolved = crate::server::client_lifecycle::resolve_deferred_mcp_dir(
        Some("/work/project"),
        Some("/home/tester"),
        Some(home),
    );
    assert_eq!(
        resolved,
        Some(std::path::PathBuf::from("/work/project")),
        "a home-dir report must not re-pin deferred MCP config to home (issue #481)"
    );
}

#[test]
fn deferred_mcp_dir_accepts_a_normal_report() {
    let home = std::path::Path::new("/home/tester");
    let resolved = crate::server::client_lifecycle::resolve_deferred_mcp_dir(
        Some("/work/project"),
        Some("/work/other"),
        Some(home),
    );
    assert_eq!(resolved, Some(std::path::PathBuf::from("/work/other")));
}

#[test]
fn deferred_mcp_dir_falls_back_to_current_without_a_report() {
    let resolved = crate::server::client_lifecycle::resolve_deferred_mcp_dir(
        Some("/work/project"),
        None,
        None,
    );
    assert_eq!(resolved, Some(std::path::PathBuf::from("/work/project")));
}
