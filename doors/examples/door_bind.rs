mod support;

use support::*;

unsafe extern "C" fn no_threads(_dip: *mut door_info_t) {}

fn main() {
    let previous = unsafe { door_server_create(Some(no_threads)) };
    let first =
        unsafe { door_create(Some(empty), ptr::null_mut(), DOOR_PRIVATE) };
    let second =
        unsafe { door_create(Some(empty), ptr::null_mut(), DOOR_PRIVATE) };
    let ordinary = unsafe { door_create(Some(empty), ptr::null_mut(), 0) };
    assert!(first >= 0 && second >= 0 && ordinary >= 0);
    checked(unsafe { door_bind(first) });
    let first_id = info(first).di_uniquifier;
    let binding_id = info(DOOR_QUERY).di_uniquifier;
    assert_eq!(first_id, binding_id);
    checked(unsafe { door_bind(second) });
    let second_id = info(second).di_uniquifier;
    let binding_id = info(DOOR_QUERY).di_uniquifier;
    assert_eq!(second_id, binding_id);
    checked(unsafe { door_unbind() });
    let mut metadata = door_info_t::default();
    failed(unsafe { door_info(DOOR_QUERY, &mut metadata) }, libc::EBADF);
    failed(unsafe { door_unbind() }, libc::EBADF);
    failed(unsafe { door_bind(ordinary) }, libc::EINVAL);
    for fd in [first, second, ordinary] {
        checked(unsafe { door_revoke(fd) });
    }
    let replaced = unsafe { door_server_create(previous) };
    assert_eq!(
        replaced.map(|f| f as *const () as usize),
        Some(no_threads as *const () as usize)
    );
}
