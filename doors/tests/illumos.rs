#![cfg(target_os = "illumos")]

mod support;

use support::Scenario;

#[test]
#[ignore = "subprocess entry point"]
fn peer_process() {
    if std::env::var_os("DOORS_TEST_ROLE").is_some() {
        support::peer::run();
    }
}

fn pair(server: &str, client: &str) {
    let mut scenario = Scenario::new();
    let server = scenario.server(server, "door");
    scenario.client(client, "door");
    scenario.peer(server).stop();
}

#[test]
fn server_procedure_accepts_an_empty_call() {
    pair("echo", "empty");
}

#[test]
fn door_call_and_return_preserve_binary_data() {
    pair("echo", "echo");
}

#[test]
fn door_call_reports_a_replacement_mapping() {
    pair("large", "large");
}

#[test]
fn door_create_info_and_revoke() {
    Scenario::new().worker("info");
}

#[test]
fn door_ucred_and_cred_identify_the_client() {
    pair("credentials", "credentials");
}

#[test]
fn door_bind_query_rebind_and_unbind() {
    Scenario::new().worker("binding");
}

#[test]
fn door_getparam_and_setparam() {
    Scenario::new().worker("parameters");
    pair("limits", "limits");
}

#[test]
fn native_errors_reach_the_caller() {
    Scenario::new().worker("errors");
}

#[test]
fn door_return_reports_failure_and_can_be_retried() {
    pair("return-error", "return-error");
}

#[test]
fn descriptor_arrays_reach_the_server() {
    pair("input-descriptors", "input-descriptors");
}

#[test]
fn door_release_closes_request_descriptors() {
    pair("release-input", "release-input");
}

#[test]
fn descriptor_arrays_and_release_work_in_responses() {
    pair("output-descriptors", "output-descriptors");
}

#[test]
fn door_descriptors_can_be_forwarded_to_multiple_processes() {
    let mut scenario = Scenario::new();
    let source = scenario.server("forward-source", "source");
    let broker = scenario.server("forward-broker", "broker");
    let first = scenario.spawn("client", "forward", "broker");
    let second = scenario.spawn("client", "forward", "broker");
    scenario.peer(first).success();
    scenario.peer(second).success();
    scenario.peer(broker).stop();
    scenario.peer(source).stop();
}

#[test]
fn door_refuse_desc_rejects_request_descriptors() {
    pair("refuse", "refuse");
}

#[test]
fn door_unref_delivers_the_sentinel() {
    Scenario::new().worker("unref");
}

#[test]
fn door_unref_multi_delivers_multiple_notifications() {
    Scenario::new().worker("unref-multi");
}

#[test]
fn door_server_create_installs_and_restores_the_creator() {
    pair("legacy", "legacy");
    pair("legacy-private", "legacy-private");
}

#[test]
fn door_xcreate_invokes_creation_setup_and_depletion_callbacks() {
    pair("xcreate", "xcreate");
}

#[test]
fn door_xcreate_accepts_a_null_setup_callback() {
    pair("xcreate-default", "xcreate-default");
}

#[test]
fn door_no_depletion_cb_suppresses_further_creation() {
    pair("xcreate-fixed", "xcreate-fixed");
}

#[test]
fn fattach_exposes_a_door_at_the_path() {
    pair("echo", "echo");
}

#[test]
fn fdetach_preserves_existing_descriptors_and_restores_the_path() {
    let mut scenario = Scenario::new();
    let server = scenario.server("echo", "door");
    let client = scenario.spawn("client", "held-descriptor", "door");
    scenario.peer(client).line("OPEN");
    scenario.peer(server).send("detach\n");
    scenario.peer(server).line("DETACHED");
    scenario.client("detached-path", "door");
    scenario.peer(client).send("call\n");
    scenario.peer(client).success();
    scenario.peer(server).send("attach\n");
    scenario.peer(server).line("ATTACHED");
    scenario.client("echo", "door");
    scenario.peer(server).stop();
}

#[test]
fn fattach_supports_multiple_paths_and_fdetach_restores_the_files() {
    Scenario::new().worker("attachment-paths");
}

#[test]
fn attachment_errors_reach_the_caller() {
    Scenario::new().worker("attachment-errors");
}
