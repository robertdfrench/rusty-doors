#![cfg(target_os = "illumos")]

mod support;

use support::Scenario;

fn pair(server: &str, client: &str) {
    let mut scenario = Scenario::new();
    let server = scenario.server(server, "door");
    scenario.client(client, "door");
    scenario.peer(server).stop();
}

#[test]
fn server_procedure_accepts_an_empty_call() {
    pair("echo_server", "empty_client");
}

#[test]
fn door_call_and_return_preserve_binary_data() {
    pair("echo_server", "echo_client");
}

#[test]
fn door_call_reports_a_replacement_mapping() {
    pair("large_response_server", "large_response_client");
}

#[test]
fn door_create_info_and_revoke() {
    Scenario::new().worker("door_info");
}

#[test]
fn door_ucred_and_cred_identify_the_client() {
    pair("credentials_server", "credentials_client");
}

#[test]
fn door_bind_query_rebind_and_unbind() {
    Scenario::new().worker("door_bind");
}

#[test]
fn door_getparam_and_setparam() {
    Scenario::new().worker("door_parameters");
    pair("parameters_server", "parameters_client");
}

#[test]
fn native_errors_reach_the_caller() {
    Scenario::new().worker("door_errors");
}

#[test]
fn door_return_reports_failure_and_can_be_retried() {
    pair("return_error_server", "empty_client");
}

#[test]
fn descriptor_arrays_reach_the_server() {
    pair("descriptor_input_server", "descriptor_input_client");
}

#[test]
fn door_release_closes_request_descriptors() {
    pair("descriptor_input_server", "descriptor_release_client");
}

#[test]
fn descriptor_arrays_and_release_work_in_responses() {
    pair("descriptor_output_server", "descriptor_output_client");
}

#[test]
fn door_descriptors_can_be_forwarded_to_multiple_processes() {
    let mut scenario = Scenario::new();
    let source = scenario.server("descriptor_source_server", "source");
    let broker = scenario.server("descriptor_broker_server", "broker");
    let first = scenario.spawn("descriptor_forward_client", "broker");
    let second = scenario.spawn("descriptor_forward_client", "broker");
    scenario.peer(first).success();
    scenario.peer(second).success();
    scenario.peer(broker).stop();
    scenario.peer(source).stop();
}

#[test]
fn door_refuse_desc_rejects_request_descriptors() {
    pair("refuse_descriptors_server", "refuse_descriptors_client");
}

#[test]
fn door_unref_delivers_the_sentinel() {
    Scenario::new().worker("door_unref");
}

#[test]
fn door_unref_multi_delivers_multiple_notifications() {
    Scenario::new().worker("door_unref_multi");
}

#[test]
fn door_server_create_installs_and_restores_the_creator() {
    pair("server_create_server", "server_create_client");
    pair("server_create_private_server", "server_create_client");
}

#[test]
fn door_xcreate_invokes_creation_setup_and_depletion_callbacks() {
    pair("private_pool_server", "private_pool_client");
}

#[test]
fn door_xcreate_accepts_a_null_setup_callback() {
    pair(
        "private_pool_default_setup_server",
        "private_pool_default_setup_client",
    );
}

#[test]
fn door_no_depletion_cb_suppresses_further_creation() {
    pair("private_pool_fixed_server", "private_pool_fixed_client");
}

#[test]
fn fattach_exposes_a_door_at_the_path() {
    pair("echo_server", "echo_client");
}

#[test]
fn fdetach_preserves_existing_descriptors_and_restores_the_path() {
    let mut scenario = Scenario::new();
    let server = scenario.server("echo_server", "door");
    let client = scenario.spawn("held_descriptor_client", "door");
    scenario.peer(client).line("OPEN");
    scenario.peer(server).send("detach\n");
    scenario.peer(server).line("DETACHED");
    scenario.client("detached_path_client", "door");
    scenario.peer(client).send("call\n");
    scenario.peer(client).success();
    scenario.peer(server).send("attach\n");
    scenario.peer(server).line("ATTACHED");
    scenario.client("echo_client", "door");
    scenario.peer(server).stop();
}

#[test]
fn fattach_supports_multiple_paths_and_fdetach_restores_the_files() {
    Scenario::new().worker("attachment_paths");
}

#[test]
fn attachment_errors_reach_the_caller() {
    Scenario::new().worker("attachment_errors");
}
