mod attachments;
mod calls;
mod credentials;
mod descriptors;
mod metadata;
mod threads;
mod unref;

use doors::illumos::door_h::{self, door_desc_t};
use std::ptr;

unsafe extern "C" fn empty(
    _cookie: *mut libc::c_void,
    _argp: *mut libc::c_char,
    _arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    _n_desc: libc::c_uint,
) {
    let rc =
        unsafe { door_h::door_return(ptr::null_mut(), 0, ptr::null_mut(), 0) };
    panic!(
        "door_return returned {rc}: {}",
        std::io::Error::last_os_error()
    );
}

unsafe extern "C" fn echo(
    _cookie: *mut libc::c_void,
    argp: *mut libc::c_char,
    arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    n_desc: libc::c_uint,
) {
    assert!(arg_size == 0 || !argp.is_null());
    assert_eq!(n_desc, 0);
    let rc = unsafe { door_h::door_return(argp, arg_size, ptr::null_mut(), 0) };
    panic!(
        "door_return returned {rc}: {}",
        std::io::Error::last_os_error()
    );
}
