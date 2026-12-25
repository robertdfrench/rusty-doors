mod support;

use support::*;

static SOURCE_FD: AtomicI32 = AtomicI32::new(-1);
unsafe extern "C" fn serve(
    _cookie: *mut libc::c_void,
    argp: *mut libc::c_char,
    arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    _n_desc: libc::c_uint,
) {
    let data = unsafe { request(argp, arg_size) };
    if data == b"descriptor" {
        let mut descriptors = [descriptor(SOURCE_FD.load(SeqCst), false)];
        finish(&[], &mut descriptors);
    }
    finish(BINARY, &mut []);
}

fn main() {
    let fd = create(serve, ptr::null_mut(), DOOR_NO_CANCEL);
    SOURCE_FD.store(fd, SeqCst);
    run_server(fd);
}
