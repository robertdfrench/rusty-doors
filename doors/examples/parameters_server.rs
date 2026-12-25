mod support;

use support::*;

unsafe extern "C" fn serve(
    _cookie: *mut libc::c_void,
    argp: *mut libc::c_char,
    arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    n_desc: libc::c_uint,
) {
    let data = unsafe { request(argp, arg_size) };
    assert_eq!(n_desc, 0);
    finish(data, &mut []);
}

fn main() {
    let fd = create(serve, ptr::null_mut(), DOOR_NO_CANCEL);
    checked(unsafe { door_setparam(fd, DOOR_PARAM_DATA_MAX, 16) });
    checked(unsafe { door_setparam(fd, DOOR_PARAM_DATA_MIN, 2) });
    checked(unsafe { door_setparam(fd, DOOR_PARAM_DESC_MAX, 1) });
    run_server(fd);
}
