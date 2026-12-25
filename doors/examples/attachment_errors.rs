mod support;

use support::*;

fn main() {
    let (root, _) = args();
    let root = root.as_path();
    let fd = unsafe { door_create(Some(empty), ptr::null_mut(), 0) };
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
