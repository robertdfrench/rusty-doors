mod support;

use support::*;

unsafe extern "C" fn serve(
    _cookie: *mut libc::c_void,
    _argp: *mut libc::c_char,
    _arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    _n_desc: libc::c_uint,
) {
    finish(&[0x5a; 16384], &mut []);
}

fn main() {
    let fd = create(serve, ptr::null_mut(), DOOR_NO_CANCEL);
    run_server(fd);
}
