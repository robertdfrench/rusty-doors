use crate::support::*;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;

#[test]
fn attachment_errors_reach_the_caller() {
    let dir = TestDirectory::new();
    let file = dir.path().join("ordinary");
    fs::File::create(&file).unwrap();
    let path = CString::new(file.as_os_str().as_bytes()).unwrap();
    failed(unsafe { fattach(DOOR_INVAL, path.as_ptr()) }, libc::EBADF);
    failed(unsafe { fdetach(path.as_ptr()) }, libc::EINVAL);
}
