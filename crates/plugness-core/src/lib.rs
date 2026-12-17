//! Effectful core services. Pure configuration logic lives in plugness-ir.
pub mod active_reference;
pub mod agent_auth;
pub mod applied_verify;
pub mod apply_backup;
pub mod apply_dependencies;
pub mod apply_evidence;
pub mod apply_files;
pub mod apply_lock;
pub mod apply_transaction;
pub mod approval_lifecycle;
#[cfg(test)]
mod approval_operator_tests;
pub mod approval_store;
pub mod artifact_store;
pub mod atomic_file;
pub mod attempt_store;
pub mod backend;
pub mod backend_admission;
pub mod backend_artifact;
pub mod backend_callback;
pub mod backend_conformance;
pub mod backend_fault;
pub mod backend_live;
pub mod backend_live_suite;
pub mod backend_notifier;
pub mod backend_process;
pub mod backend_sqlite;
pub mod backend_storage_suite;
pub mod backend_suite;
pub mod external_backend;
pub mod external_suite;
pub mod external_sync;
pub mod backend_trail;
pub mod brief_runtime;
pub mod budget_gate_store;
pub mod budget_wait_store;
pub mod callback_registry;
pub mod claude_hook_binding;
pub mod claude_hook_edit;
pub mod claude_hook_events;
pub mod claude_hook_runtime;
pub mod claude_mcp_drift;
pub mod claude_permission_edit;
pub mod claude_settings_drift;
pub mod claude_settings_file;
pub mod cli_arguments;
pub mod cli_failure;
pub mod cli_operation;
pub mod cli_output;
pub mod cli_service;
pub mod clock;
pub mod codex_approval_decision;
pub mod codex_approval_evidence;
pub mod codex_approval_transport;
#[cfg(all(test, feature = "test-fixtures"))]
mod codex_approval_transport_tests;
pub mod codex_config_file;
pub mod codex_handshake;
pub mod codex_process;
pub mod codex_session_bridge;
#[cfg(all(test, feature = "test-fixtures"))]
mod codex_session_transport_tests;
pub mod codex_stdio;
pub mod config_applied_store;
pub mod config_apply;
pub mod config_convert;
pub mod config_diagnostics;
pub mod config_drift;
pub mod config_explain;
pub mod config_golden;
pub mod config_host;
pub mod config_host_diagnostics;
pub mod config_inspection;
pub mod config_load;
pub mod config_plan;
pub mod config_prepare;
pub mod config_publish;
pub mod config_tools;
pub mod conformance_api;
mod conformance_live;
pub mod copy_baseline;
pub mod copy_manifest;
pub mod decision_entry;
pub mod decision_execute;
pub mod decision_record;
pub mod decision_runtime;
pub mod development_ops;
pub mod drift_inspection;
pub mod egress_runtime;
pub mod extension_code;
pub mod extension_runtime;
pub mod fence_host_inputs;
pub mod frontend_bundle;
pub mod frontend_compile_params;
pub mod frontend_diagnostic;
pub mod frontend_discovery;
pub mod frontend_doctor;
pub mod frontend_files;
pub mod frontend_handshake;
pub mod frontend_inspect;
pub mod frontend_launch;
pub mod frontend_lock;
pub mod frontend_paths;
pub mod frontend_process;
pub mod frontend_publish;
pub mod frontend_reproduce;
pub mod frontend_result;
pub mod frontend_session;
pub mod frontend_stderr;
pub mod frontend_wire;
pub mod git_process;
pub mod golden_image;
pub mod host_executable;
pub mod host_manifest;
pub mod input_gate_store;
pub mod input_wait_store;
pub mod instruction_file;
pub mod ipc_approval;
pub mod ipc_client;
mod ipc_hook_client;
pub mod ipc_connection;
pub mod ipc_daemon;
pub mod ipc_framing;
pub mod ipc_handshake;
pub mod ipc_hello;
pub mod ipc_runtime;
pub mod ledger_read;
pub mod ledger_transition;
pub mod live_capture;
pub mod live_inspection;
pub mod live_preparation;
pub mod live_runtime;
pub mod live_yaml;
pub mod manifest_document;
pub mod manifest_evidence;
pub mod manifest_load;
pub mod manifest_plan;
pub mod manifest_yaml;
pub mod mcp_file;
pub mod mcp_server;
pub mod multiagent;
#[cfg(feature = "test-support")]
pub mod native_fake_driver;
pub mod operator_auth;
pub mod operator_home;
#[cfg(all(test, windows))]
mod operator_publication_tests;
pub mod output_check;
pub mod output_check_command;
pub mod pack_lock;
pub mod pinned_decision;
pub mod policy_host_inputs;
pub mod policy_path_context;
pub mod policy_paths;
mod private_state;
pub mod serve_operation;
mod service_agent_gate;
pub mod service_api;
pub mod service_config_extra;
pub mod session_checkpoint_git;
pub mod session_cleanup;
pub mod session_context;
pub mod session_copy_git;
pub mod session_delivery;
pub mod session_driver;
pub mod session_finish;
pub mod session_handoff;
pub mod session_headless;
mod session_knowledge_pin;
pub mod session_lifecycle;
pub mod session_loop;
pub mod session_network;
pub mod session_preflight;
pub mod session_record;
pub mod session_resume;
pub mod session_resume_start;
mod session_startup_cleanup;
pub mod session_step;
pub mod session_store;
pub mod session_volume;
mod shared_area;
pub mod shell_environment;
pub mod snapshot_publication;
pub mod snapshot_store;
pub mod source_reader;
pub mod source_stats;
pub mod sqlite_store;
pub mod startup_default;
pub mod startup_recovery;
pub mod tool_port_check;
pub mod trail_replay;
pub mod trail_store;
mod trail_text;
pub mod trail_verify;
pub mod turn_count_store;
pub mod usage_store;
pub mod usage_totals;
pub mod workcell_copy;
pub mod workcell_diff;
pub mod workcell_git;
pub mod workcell_paths;
pub mod workcell_plan;
pub mod working_context;
pub mod context_directive;

pub mod backend_ledger;

pub mod host_doctor;
pub mod host_launcher;
pub mod host_probe;

pub mod config_ready;

pub mod codex_driver;
pub mod codex_dynamic_call;
pub mod codex_inventory_wire;
pub mod codex_request_gate;
pub mod codex_native_gateway;
pub mod codex_file_tools;
pub mod codex_service_tools;
pub mod codex_native_runtime;
pub mod codex_native_home;

pub mod config_run;
pub mod library_backend;

pub mod knowledge_index;

pub mod credential_broker;
pub mod shield_runtime;
pub mod watch;

pub mod backend_boundary;
pub mod connector_gateway;
pub mod connector_http;
pub mod connector_service;
pub mod failpoints;
pub mod knowledge_watch_suite;
pub mod reconcile_sweep;
pub mod trail_health;
pub mod watch_otlp;
pub mod watch_runtime;

mod file_lock;

pub mod reader_metrics;
pub mod reader_sources;

pub mod startup_host_recovery;

pub mod conformance_store;

pub mod codex_recovery;

pub mod codex_doctor_probe;

pub mod config_launcher;
pub mod claude_headless;
pub mod hook_invocation;

pub mod check_executor;
mod claude_api_relay;
mod claude_container;
mod claude_container_stream;
mod claude_file_guard;
pub(crate) mod claude_credentials;
pub(crate) mod claude_file_tool;
pub(crate) mod codex_tools;
pub(crate) mod codex_conversation;
pub mod claude_inventory;
mod claude_launch;
mod claude_native_gateway;

#[cfg(feature="test-support")]
pub mod fault_postconditions;

pub mod eval_runtime;
pub mod eval_native;
mod native_builtin;
pub mod codex_native_factory;
mod eval_native_baseline;
mod eval_native_claude;
mod eval_native_source;
mod eval_artifacts;
pub mod eval_controls;
pub mod claude_driver;
mod claude_stream_fields;

pub mod native_launcher;
pub mod host_select;
pub mod model_choice;
pub mod task_routing;
pub mod task_work;
pub mod task_turns;
pub mod turn_messages;
pub mod session_launch;
pub mod worker_pool;


pub mod session_snapshot;

mod hook_invocation_ipc;

pub mod hook_invocation_native;

pub mod native_web_broker;

#[cfg(test)]
mod ecosystem_case_031_043_tests;
