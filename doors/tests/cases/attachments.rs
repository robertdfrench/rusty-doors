use super::{echo, empty};
use crate::support::*;
use doors::illumos::door_h;
use std::fs;
use std::io;
use std::path::Path;
use std::ptr;

#[test]
fn fattach_exposes_a_door_at_the_path() {
    with_server(echo, |fd| {
        let reopened = open(Path::new("."), "door");
        let mut original = door_info_t::default();
        checked(unsafe { door_h::door_info(fd, &mut original) });
        let first = original.di_uniquifier;
        let mut metadata = door_info_t::default();
        checked(unsafe { door_h::door_info(reopened, &mut metadata) });
        assert_ne!(metadata.di_target, unsafe { libc::getpid() });
        assert_eq!(metadata.di_attributes & DOOR_LOCAL, 0);
        let second = metadata.di_uniquifier;
        assert_eq!(first, second);
        let mut buffer = [0u8; 1024];
        let mut arg = door_arg_t {
            data_ptr: BINARY.as_ptr().cast_mut().cast(),
            data_size: BINARY.len(),
            desc_ptr: ptr::null_mut(),
            desc_num: 0,
            rbuf: buffer.as_mut_ptr().cast(),
            rsize: buffer.len(),
        };
        checked(unsafe { door_h::door_call(reopened, &mut arg) });
        assert_eq!(bytes(&arg), BINARY);
        assert_eq!(arg.rbuf, buffer.as_mut_ptr().cast());
        assert!(arg.data_ptr as usize >= arg.rbuf as usize);
        assert!(
            arg.data_ptr as usize + arg.data_size
                <= arg.rbuf as usize + arg.rsize
        );
        assert_eq!(arg.desc_num, 0);
        checked(unsafe { libc::close(reopened) });
    });
}

fn expect_command(expected: &str) {
    let mut command = String::new();
    io::stdin().read_line(&mut command).unwrap();
    assert_eq!(command.trim_end(), expected);
}

#[test]
fn fdetach_preserves_existing_descriptors_and_restores_the_path() {
    scenario(
        |s| {
            let mut server = s.server("server");
            let mut client = s.spawn("holder");
            client.expect("OPEN");
            server.send("detach");
            server.expect("DETACHED");
            // Probe the restored file in a process without a held door.
            s.spawn("detached").finish();
            client.send("call");
            client.finish();
            server.send("attach");
            server.expect("ATTACHED");
            s.spawn("reopened").finish();
            server.finish();
        },
        |role| match role {
            "server" => {
                let fd = unsafe {
                    door_h::door_create(
                        Some(echo),
                        ptr::null_mut(),
                        DOOR_NO_CANCEL,
                    )
                };
                assert!(fd >= 0, "{}", std::io::Error::last_os_error());
                let mut metadata = door_info_t::default();
                checked(unsafe { door_h::door_info(fd, &mut metadata) });
                validate_created(
                    &metadata,
                    echo,
                    ptr::null_mut(),
                    DOOR_NO_CANCEL,
                );
                let path = path(Path::new("."), "door");
                fs::File::create("door.door").unwrap();
                checked(unsafe { fattach(fd, path.as_ptr()) });
                notify("READY");
                expect_command("detach");
                checked(unsafe { fdetach(path.as_ptr()) });
                notify("DETACHED");
                expect_command("attach");
                checked(unsafe { fattach(fd, path.as_ptr()) });
                notify("ATTACHED");
                assert_eq!(
                    io::stdin().read_line(&mut String::new()).unwrap(),
                    0
                );
                checked(unsafe { fdetach(path.as_ptr()) });
                checked(unsafe { door_revoke(fd) });
            }
            "holder" | "reopened" => {
                let fd = open(Path::new("."), "door");
                let mut metadata = door_info_t::default();
                checked(unsafe { door_h::door_info(fd, &mut metadata) });
                assert_ne!(metadata.di_target, unsafe { libc::getpid() });
                assert_eq!(metadata.di_attributes & DOOR_LOCAL, 0);
                if role == "holder" {
                    notify("OPEN");
                    expect_command("call");
                }
                let mut buffer = [0u8; 1024];
                let mut arg = door_arg_t {
                    data_ptr: BINARY.as_ptr().cast_mut().cast(),
                    data_size: BINARY.len(),
                    desc_ptr: ptr::null_mut(),
                    desc_num: 0,
                    rbuf: buffer.as_mut_ptr().cast(),
                    rsize: buffer.len(),
                };
                checked(unsafe { door_h::door_call(fd, &mut arg) });
                assert_eq!(bytes(&arg), BINARY);
                assert_eq!(arg.rbuf, buffer.as_mut_ptr().cast());
                assert!(arg.data_ptr as usize >= arg.rbuf as usize);
                assert!(
                    arg.data_ptr as usize + arg.data_size
                        <= arg.rbuf as usize + arg.rsize
                );
                assert_eq!(arg.desc_num, 0);
                checked(unsafe { libc::close(fd) });
            }
            "detached" => {
                let fd = open(Path::new("."), "door");
                let mut metadata = door_info_t::default();
                failed(
                    unsafe { door_h::door_info(fd, &mut metadata) },
                    libc::EBADF,
                );
                failed(
                    unsafe { door_h::door_call(fd, ptr::null_mut()) },
                    libc::EBADF,
                );
                checked(unsafe { libc::close(fd) });
            }
            _ => panic!("unknown role {role}"),
        },
    );
}

#[test]
fn fattach_supports_multiple_paths_and_fdetach_restores_the_files() {
    let scenario = Scenario::new();
    let root = scenario.root.as_path();
    let fd = unsafe { door_h::door_create(Some(empty), ptr::null_mut(), 0) };
    assert!(fd >= 0);
    let mut metadata = door_info_t::default();
    checked(unsafe { door_h::door_info(fd, &mut metadata) });
    let id = metadata.di_uniquifier;
    for name in ["first", "second"] {
        fs::write(root.join(format!("{name}.door")), CONTENT).unwrap();
        checked(unsafe { fattach(fd, path(root, name).as_ptr()) });
    }
    for name in ["first", "second"] {
        let opened = open(root, name);
        checked(unsafe { door_h::door_info(opened, &mut metadata) });
        let attached_id = metadata.di_uniquifier;
        assert_eq!(attached_id, id);
        checked(unsafe { libc::close(opened) });
        checked(unsafe { fdetach(path(root, name).as_ptr()) });
        assert_eq!(
            fs::read(root.join(format!("{name}.door"))).unwrap(),
            CONTENT
        );
    }
    checked(unsafe { door_revoke(fd) });
}

#[test]
fn attachment_errors_reach_the_caller() {
    let scenario = Scenario::new();
    let root = scenario.root.as_path();
    let fd = unsafe { door_h::door_create(Some(empty), ptr::null_mut(), 0) };
    assert!(fd >= 0);
    let existing = root.join("existing.door");
    fs::write(&existing, CONTENT).unwrap();
    let existing = path(root, "existing");
    let missing = path(root, "missing");
    failed(
        unsafe { fattach(DOOR_INVAL, existing.as_ptr()) },
        libc::EBADF,
    );
    failed(unsafe { fattach(fd, missing.as_ptr()) }, libc::ENOENT);
    failed(unsafe { fdetach(missing.as_ptr()) }, libc::ENOENT);
    failed(unsafe { fdetach(existing.as_ptr()) }, libc::EINVAL);
    checked(unsafe { fattach(fd, existing.as_ptr()) });
    checked(unsafe { fdetach(existing.as_ptr()) });
    failed(unsafe { fdetach(existing.as_ptr()) }, libc::EINVAL);
    checked(unsafe { door_revoke(fd) });
}
