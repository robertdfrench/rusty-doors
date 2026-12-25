mod support;

use support::*;

fn main() {
    let fd = unsafe { door_create(Some(empty), ptr::null_mut(), 0) };
    assert!(fd >= 0);
    for (parameter, value) in [
        (DOOR_PARAM_DATA_MAX, 4096),
        (DOOR_PARAM_DATA_MIN, 8),
        (DOOR_PARAM_DESC_MAX, 2),
    ] {
        checked(unsafe { door_setparam(fd, parameter, value) });
        let mut result = 0;
        checked(unsafe { door_getparam(fd, parameter, &mut result) });
        assert_eq!(result, value);
    }
    let mut result = 0;
    failed(unsafe { door_getparam(fd, -1, &mut result) }, libc::EINVAL);
    failed(unsafe { door_setparam(fd, -1, 0) }, libc::EINVAL);
    failed(
        unsafe { door_setparam(fd, DOOR_PARAM_DATA_MIN, 4097) },
        libc::EINVAL,
    );
    checked(unsafe { door_revoke(fd) });
    let fd =
        unsafe { door_create(Some(empty), ptr::null_mut(), DOOR_REFUSE_DESC) };
    assert!(fd >= 0);
    checked(unsafe { door_getparam(fd, DOOR_PARAM_DESC_MAX, &mut result) });
    assert_eq!(result, 0);
    failed(
        unsafe { door_setparam(fd, DOOR_PARAM_DESC_MAX, 1) },
        libc::ENOTSUP,
    );
    checked(unsafe { door_revoke(fd) });
}
