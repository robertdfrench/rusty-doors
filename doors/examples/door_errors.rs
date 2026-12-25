mod support;

use support::*;

unsafe extern "C" fn create_thread(
    _dip: *mut door_info_t,
    _startf: Option<
        unsafe extern "C" fn(*mut libc::c_void) -> *mut libc::c_void,
    >,
    _startfarg: *mut libc::c_void,
    _crcookie: *mut libc::c_void,
) -> i32 {
    panic!("unexpected thread creation");
}

fn main() {
    let mut metadata = door_info_t::default();
    let mut result = 0;
    let mut credential = ptr::null_mut();
    let mut old: door_cred_t = unsafe { mem::zeroed() };
    failed(
        unsafe { door_create(Some(empty), ptr::null_mut(), u32::MAX) },
        libc::EINVAL,
    );
    failed(
        unsafe { door_call(DOOR_INVAL, ptr::null_mut()) },
        libc::EBADF,
    );
    failed(unsafe { door_info(DOOR_INVAL, &mut metadata) }, libc::EBADF);
    failed(unsafe { door_revoke(DOOR_INVAL) }, libc::EBADF);
    failed(unsafe { door_bind(DOOR_INVAL) }, libc::EBADF);
    failed(unsafe { door_unbind() }, libc::EBADF);
    failed(
        unsafe { door_getparam(DOOR_INVAL, DOOR_PARAM_DATA_MAX, &mut result) },
        libc::EBADF,
    );
    failed(
        unsafe { door_setparam(DOOR_INVAL, DOOR_PARAM_DATA_MAX, 0) },
        libc::EBADF,
    );
    failed(unsafe { door_ucred(&mut credential) }, libc::EINVAL);
    assert!(credential.is_null());
    failed(unsafe { door_cred(&mut old) }, libc::EINVAL);
    failed(
        unsafe {
            door_xcreate(
                Some(empty),
                ptr::null_mut(),
                0,
                None,
                None,
                ptr::null_mut(),
                1,
            )
        },
        libc::EINVAL,
    );
    failed(
        unsafe {
            door_xcreate(
                Some(empty),
                ptr::null_mut(),
                0,
                Some(create_thread),
                None,
                ptr::null_mut(),
                0,
            )
        },
        libc::EINVAL,
    );
}
