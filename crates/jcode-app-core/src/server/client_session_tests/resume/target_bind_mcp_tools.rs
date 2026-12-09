#[tokio::test]
async fn target_aware_bind_registers_mcp_tools_on_bound_session_registry() -> Result<()> {
    let _guard = crate::storage::lock_test_env();
    let (_runtime, prev_runtime) = setup_runtime_dir()?;

    let target_session_id = "session_target_bind_mcp";
    let temp_session_id = "session_temp_bind_mcp";

    let provider: Arc<dyn Provider> = Arc::new(MockProvider);
    // The bound agent's registry has no `mcp` tool yet, matching a session
    // rebuilt without MCP discovery after a daemon restart.
    let bound_registry = Registry::new(provider.clone()).await;
    let bound_agent = Arc::new(Mutex::new(build_test_agent_with_id(
        provider.clone(),
        bound_registry.clone(),
        target_session_id,
        Vec::new(),
    )));
    assert!(
        !bound_registry.tool_names().await.iter().any(|n| n == "mcp"),
        "precondition: bound registry must start without the mcp tool"
    );

    // The connection's own registry is a separate instance, as in
    // client_lifecycle.rs where `registry` belongs to the connection.
    let connection_registry = Registry::new(provider.clone()).await;
    let temp_agent = Arc::new(Mutex::new(build_test_agent_with_id(
        provider.clone(),
        connection_registry.clone(),
        temp_session_id,
        Vec::new(),
    )));

    let sessions = Arc::new(crate::server::session_manager::SessionManager::from_agents(
        HashMap::from([
            (target_session_id.to_string(), Arc::clone(&bound_agent)),
            (temp_session_id.to_string(), Arc::clone(&temp_agent)),
        ]),
    ));
    let soft_interrupt_queues: SessionInterruptQueues = Arc::new(RwLock::new(HashMap::new()));
    let (client_event_tx, _client_event_rx) = mpsc::unbounded_channel();
    let swarm_members = Arc::new(RwLock::new(HashMap::<String, SwarmMember>::new()));
    let swarms_by_id = Arc::new(RwLock::new(HashMap::<String, HashSet<String>>::new()));
    let channel_subscriptions = Arc::new(RwLock::new(HashMap::<
        String,
        HashMap<String, HashSet<String>>,
    >::new()));
    let channel_subscriptions_by_session = Arc::new(RwLock::new(HashMap::<
        String,
        HashMap<String, HashSet<String>>,
    >::new()));
    let swarm_plans = Arc::new(RwLock::new(HashMap::new()));
    let swarm_coordinators = Arc::new(RwLock::new(HashMap::new()));
    let mcp_pool = Arc::new(crate::mcp::SharedMcpPool::from_default_config());
    let event_history = Arc::new(RwLock::new(std::collections::VecDeque::new()));
    let event_counter = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (swarm_event_tx, _swarm_event_rx) = broadcast::channel(16);
    let mut client_selfdev = false;

    // Mirrors client_lifecycle.rs: the target-aware branch resolves the bound
    // registry and MCP flag through the same helper the production call uses.
    let (bound_subscribe_reg, register_mcp_tools, _busy) =
        crate::server::client_lifecycle::bound_subscribe_registry(&bound_agent, &connection_registry)
            .await;
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        handle_subscribe(
            78,
            None,
            None,
            register_mcp_tools,
            &mut client_selfdev,
            target_session_id,
            "conn_bind",
            &None,
            &bound_agent,
            &bound_subscribe_reg,
            true,
            &swarm_members,
            &swarms_by_id,
            &channel_subscriptions,
            &channel_subscriptions_by_session,
            &swarm_plans,
            &swarm_coordinators,
            &client_event_tx,
            &mcp_pool,
            &event_history,
            &event_counter,
            &swarm_event_tx,
            &sessions,
            &soft_interrupt_queues,
        ),
    )
    .await?;

    let bound_names = bound_registry.tool_names().await;
    assert!(
        bound_names.iter().any(|n| n == "mcp"),
        "a target-aware bind must leave the bound session with the mcp tool, got {bound_names:?}"
    );

    restore_runtime_dir(prev_runtime);
    Ok(())
}
