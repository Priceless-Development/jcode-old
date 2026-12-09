#[tokio::test]
async fn deferred_bound_mcp_registration_registers_once_busy_target_frees() -> Result<()> {
    let provider: Arc<dyn Provider> = Arc::new(MockProvider);
    let bound_registry = Registry::new(provider.clone()).await;
    let bound_agent = Arc::new(Mutex::new(build_test_agent_with_id(
        provider.clone(),
        bound_registry.clone(),
        "session_deferred_bound",
        Vec::new(),
    )));
    let mcp_pool = Arc::new(crate::mcp::SharedMcpPool::from_default_config());
    let (event_tx, _event_rx) = mpsc::unbounded_channel::<ServerEvent>();

    // Hold the lock so the deferred task must wait for the busy target.
    let held = bound_agent.lock().await;
    crate::server::client_lifecycle::defer_bound_mcp_registration(
        Arc::clone(&bound_agent),
        event_tx,
        mcp_pool,
        "session_deferred_bound".to_string(),
        None,
    );
    tokio::task::yield_now().await;
    assert!(
        !bound_registry
            .tool_names()
            .await
            .iter()
            .any(|n| n == "mcp"),
        "deferred registration must wait while the target is busy"
    );

    drop(held);
    // The deferred task completes once the lock frees; poll briefly for it.
    let mut registered = false;
    for _ in 0..200 {
        if bound_registry
            .tool_names()
            .await
            .iter()
            .any(|n| n == "mcp")
        {
            registered = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(
        registered,
        "deferred registration must register mcp on the bound registry once the target frees"
    );
    Ok(())
}
