mod support;

use support::*;

fn main() {
    let cookie = 0x12345678usize as *mut libc::c_void;
    let first = unsafe { door_create(Some(empty), cookie, DOOR_NO_CANCEL) };
    let second = unsafe { door_create(Some(empty), ptr::null_mut(), 0) };
    assert!(first >= 0 && second >= 0);
    let metadata = info(first);
    let pid = metadata.di_target;
    let procedure = metadata.di_proc;
    let data = metadata.di_data;
    let attributes = metadata.di_attributes;
    let id = metadata.di_uniquifier;
    assert_eq!(pid, unsafe { libc::getpid() });
    assert_eq!(procedure, empty as *const () as u64);
    assert_eq!(data, cookie as u64);
    assert_eq!(
        attributes & (DOOR_LOCAL | DOOR_NO_CANCEL),
        DOOR_LOCAL | DOOR_NO_CANCEL
    );
    let second_id = info(second).di_uniquifier;
    assert_ne!(id, second_id);
    let duplicate = unsafe { libc::dup(first) };
    assert!(duplicate >= 0);
    checked(unsafe { door_revoke(first) });
    assert!(info(duplicate).di_attributes & DOOR_REVOKED != 0);
    failed(
        unsafe { door_call(duplicate, ptr::null_mut()) },
        libc::EBADF,
    );
    checked(unsafe { libc::close(duplicate) });
    let mut metadata = door_info_t::default();
    failed(unsafe { door_info(first, &mut metadata) }, libc::EBADF);
    failed(unsafe { door_call(first, ptr::null_mut()) }, libc::EBADF);
    checked(unsafe { door_revoke(second) });
}
