use super::empty;
use crate::support::*;
use doors::illumos::door_h;
use std::fs;
use std::ptr;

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
