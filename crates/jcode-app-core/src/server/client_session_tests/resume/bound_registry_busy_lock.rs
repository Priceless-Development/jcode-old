#[tokio::test]
async fn bound_subscribe_registry_defers_mcp_when_agent_lock_is_busy() -> Result<()> {
    let provider: Arc<dyn Provider> = Arc::new(MockProvider);
    let bound_registry = Registry::new(provider.clone()).await;
    let connection_registry = Registry::new(provider.clone()).await;
    let bound_agent = Arc::new(Mutex::new(build_test_agent_with_id(
        provider.clone(),
        bound_registry.clone(),
        "session_busy_bound",
        Vec::new(),
    )));

    // Hold the agent lock to model a target that is mid-turn.
    let held = bound_agent.lock().await;
    let (_chosen, register_now, busy) = crate::server::client_lifecycle::bound_subscribe_registry(
        &bound_agent,
        &connection_registry,
    )
    .await;
    drop(held);

    // A busy target must not register MCP now, on either registry: the
    // connection registry is the wrong one, and the bound one is locked.
    assert!(busy, "a held agent lock must report the target as busy");
    assert!(
        !register_now,
        "a busy target must defer MCP registration instead of registering it now"
    );
    let on_connection = connection_registry.tool_names().await;
    let on_bound = bound_registry.tool_names().await;
    assert!(
        !on_connection.iter().any(|n| n == "mcp"),
        "a busy target must not register mcp on the connection registry, got {on_connection:?}"
    );
    assert!(
        !on_bound.iter().any(|n| n == "mcp"),
        "a busy target's bound registry is untouched until the deferred task runs"
    );
    Ok(())
}
