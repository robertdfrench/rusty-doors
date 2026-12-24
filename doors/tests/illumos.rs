#![cfg(target_os = "illumos")]

mod support;

use doors::illumos::door_h::*;
use std::collections::BTreeMap;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;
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
fn c_header_layouts_and_constants() {
    let mut scenario = Scenario::new();
    let executable = scenario.compile_c();
    let mut command = Command::new(executable);
    command.arg("abi");
    let peer = scenario.spawn_command(command, "C header ABI".into());
    let output = scenario.peer(peer).success();
    let actual: BTreeMap<String, i128> = output
        .lines()
        .map(|line| {
            let (key, value) = line.split_once('=').unwrap();
            (key.into(), value.parse().unwrap())
        })
        .collect();
    let mut expected = BTreeMap::new();
    macro_rules! layout {
        ($type:ty, $name:expr) => {{
            expected
                .insert(format!("size/{}", $name), size_of::<$type>() as i128);
            expected.insert(
                format!("align/{}", $name),
                align_of::<$type>() as i128,
            );
        }};
    }
    macro_rules! layouts {
        ($($type:ty),* $(,)?) => { $(layout!($type, stringify!($type));)* };
    }
    layouts!(
        door_arg_t,
        door_desc_t,
        door_info_t,
        door_cred_t,
        door_attr_t,
        door_id_t,
        door_ptr_t,
        door_desc_t__d_data,
        door_desc_t__d_data__d_desc
    );
    layout!(Option<door_server_procedure_t>, "door_server_procedure_t");
    layout!(Option<door_server_func_t>, "door_server_func_t");
    layout!(
        Option<door_xcreate_server_func_t>,
        "door_xcreate_server_func_t"
    );
    layout!(
        Option<door_xcreate_thrsetup_func_t>,
        "door_xcreate_thrsetup_func_t"
    );
    macro_rules! fields {
        ($type:ty, $($($field:ident).+),* $(,)?) => { $(
            expected.insert(
                format!("offset/{}/{}", stringify!($type), stringify!($($field).+).replace(' ', "")),
                offset_of!($type, $($field).+) as i128,
            );
        )* };
    }
    fields!(door_arg_t, data_ptr, data_size, desc_ptr, desc_num, rbuf, rsize);
    fields!(
        door_desc_t,
        d_attributes,
        d_data,
        d_data.d_desc.d_descriptor,
        d_data.d_desc.d_id,
        d_data.d_resv
    );
    fields!(
        door_info_t,
        di_target,
        di_proc,
        di_data,
        di_attributes,
        di_uniquifier,
        di_resv
    );
    fields!(
        door_cred_t,
        dc_euid,
        dc_egid,
        dc_ruid,
        dc_rgid,
        dc_pid,
        dc_resv
    );
    macro_rules! constants {
        ($($name:ident),* $(,)?) => { $(
            expected.insert(concat!("constant/", stringify!($name)).into(), $name as i128);
        )* };
    }
    constants!(
        DOOR_DESCRIPTOR,
        DOOR_RELEASE,
        DOOR_UNREF,
        DOOR_PRIVATE,
        DOOR_UNREF_MULTI,
        DOOR_REFUSE_DESC,
        DOOR_NO_CANCEL,
        DOOR_NO_DEPLETION_CB,
        DOOR_LOCAL,
        DOOR_REVOKED,
        DOOR_IS_UNREF,
        DOOR_PRIVCREATE,
        DOOR_DEPLETION_CB,
        DOOR_INVAL,
        DOOR_QUERY,
        DOOR_CREATE_MASK,
        DOOR_KI_CREATE_MASK,
        DOOR_ATTR_MASK,
        DOOR_DELAY,
        DOOR_UNREF_ACTIVE,
        DOOR_PARAM_DESC_MAX,
        DOOR_PARAM_DATA_MAX,
        DOOR_PARAM_DATA_MIN,
        DOOR_CREATE,
        DOOR_REVOKE,
        DOOR_INFO,
        DOOR_CALL,
        DOOR_BIND,
        DOOR_UNBIND,
        DOOR_UNREFSYS,
        DOOR_UCRED,
        DOOR_RETURN,
        DOOR_GETPARAM,
        DOOR_SETPARAM
    );
    expected.insert(
        "constant/DOOR_UNREF_DATA".into(),
        DOOR_UNREF_DATA as usize as i128,
    );
    for (key, value) in &expected {
        assert_eq!(
            actual.get(key),
            Some(value),
            "{key}: C header versus Rust binding"
        );
    }
    assert_eq!(actual.len(), expected.len());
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
fn rust_server_accepts_a_c_client() {
    let mut scenario = Scenario::new();
    let executable = scenario.compile_c();
    let server = scenario.server("echo", "door");
    let mut command = Command::new(executable);
    command.arg("client").arg(&scenario.root).arg("door");
    let client = scenario.spawn_command(command, "C client".into());
    scenario.peer(client).success();
    scenario.peer(server).stop();
}

#[test]
fn c_server_accepts_a_rust_client() {
    let mut scenario = Scenario::new();
    let executable = scenario.compile_c();
    let mut command = Command::new(executable);
    command.arg("server").arg(&scenario.root).arg("door");
    let server = scenario.spawn_command(command, "C server".into());
    scenario.peer(server).line("READY");
    scenario.client("echo", "door");
    scenario.peer(server).stop();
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
