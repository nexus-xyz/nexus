#![cfg(target_os = "macos")]

use nexus_workbench::local_acp::runtime_tests;

// The Desktop nextest job selects this crate on macOS. Keep the assertions in Workbench.
macro_rules! workbench_tests {
    ($($test:ident $(in $first:ident $(:: $rest:ident)*)?),* $(,)?) => {
        $(
            #[test]
            fn $test() {
                runtime_tests::$($first:: $($rest::)*)?$test();
            }
        )*
    };
}

workbench_tests! {
    runtime_streams_unpriced_turns_and_resumes_after_restart,
    runtime_cancels_pending_approval_then_runs_the_queued_turn,
    runtime_drains_a_stuck_turn_and_its_descendant,
    runtime_account_switch_during_startup_drains_before_the_next_claim,
    runtime_reopens_partial_text_after_stop_exit_or_oversized_input,
    runtime_prompt_admission_reports_saturation_without_losing_queued_turns,
    runtime_reports_startup_exit_without_child_stderr,
    runtime_reopens_expired_approvals_after_signout_or_shutdown,
    runtime_rejects_approval_when_stdout_closes_before_the_peer_exits,
    runtime_stops_when_late_output_meets_a_withdrawn_owner,
    runtime_keeps_genuine_store_failures_visible,
    runtime_keeps_final_unterminated_text_without_accepting_final_approvals,
    runtime_processes_prompts_and_decisions_while_peer_floods_output,
    runtime_revokes_an_admitted_allow_before_the_reply_is_complete,
    runtime_preserves_a_dispatched_allow_after_owner_withdrawal,
    runtime_drains_text_after_observed_exit_without_answering_buffered_permissions,
    runtime_drains_remaining_text_when_a_reply_gets_broken_pipe_before_exit,
    runtime_recovers_a_delivered_decision_only_when_shutdown_can_commit,
    runtime_withholds_committed_readiness_and_text_after_withdrawal,
    runtime_withholds_late_deltas_after_withdrawal_but_preserves_text,
    runtime_drains_final_text_when_allow_or_deny_hits_broken_pipe,
    runtime_keeps_the_remaining_events_when_an_approval_cancellation_hits_broken_pipe,
    runtime_drains_the_original_claim_before_moving_a_verified_scope,
    custom_peer_inherits_only_standard_descriptors in descriptors,
    runtime_ends_a_marked_descendant_in_a_separate_session in leftovers,
    runtime_force_stop_ends_detached_descendants_before_the_actor_can_clean_up in leftovers,
    runtime_reaps_detached_descendants_that_hold_stdout_open_on_peer_exit in leftovers,
    action_discovery_lists_only_the_current_session_read in memory::current_session,
    each_authenticated_peer_reads_its_own_session in memory::current_session,
    the_old_bearer_cannot_read_after_its_history_claim_is_replaced in memory::current_session,
    unrelated_queries_do_not_list_a_local_action in memory::current_session,
    null_query_lists_the_available_local_action in memory::current_session,
    non_text_query_returns_the_shared_input_error in memory::current_session,
    the_memory_grant_refuses_another_app_action in memory::current_session,
    current_session_refuses_a_caller_supplied_target in memory::current_session,
    approved_memory_can_save_a_note in memory,
    enabled_tools_require_the_memory_group in memory,
    a_second_tool_group_refuses_the_entire_launch in memory,
    withdrawn_memory_approval_refuses_a_selected_launch in memory,
    dispatch_refuses_a_token_after_the_reviewed_approval_is_replaced in memory,
    parallel_memory_requests_succeed_during_a_registry_write_transaction in memory,
    a_memory_token_cannot_start_a_subsession in memory,
    a_stopped_peer_loses_its_memory_token in memory,
    enabling_memory_after_launch_does_not_grant_store_access in memory,
    with_local_memory_off_the_tools_reach_only_the_project in memory,
    a_project_cannot_supply_the_memory_policy_for_another_checkout in memory,
    a_review_worktree_saves_memory_to_its_repository in memory,
    restart_recovers_the_original_claim_only_after_the_previous_owner_exits in recovery,
    restart_completes_a_pending_move_before_renaming_to_the_current_handle in recovery,
    rename_releases_the_reaped_claim_after_failed_exit_storage in recovery,
    queued_allow_yields_to_the_buffered_tool_withdrawal in timing,
    cancellation_replies_share_one_write_budget in timing,
    force_stop_kills_the_running_peer_and_its_descendant in timing,
    force_stop_kills_a_peer_that_registers_after_the_deadline in timing,
}
