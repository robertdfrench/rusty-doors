mod support;

use support::*;

unsafe extern "C" fn serve(
    cookie: *mut libc::c_void,
    _argp: *mut libc::c_char,
    _arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    _n_desc: libc::c_uint,
) {
    let upstream = cookie as usize as i32;
    let mut buffer = [0u8; 512];
    let result = call(upstream, b"descriptor", &mut [], &mut buffer);
    assert_eq!(result.desc_num, 1);
    let fd = unsafe { (*result.desc_ptr).d_data.d_desc.d_descriptor };
    if result.rbuf != buffer.as_mut_ptr().cast() {
        checked(unsafe { libc::munmap(result.rbuf.cast(), result.rsize) });
    }
    let mut descriptors = [descriptor(fd, true)];
    finish(&[], &mut descriptors);
}

fn main() {
    let (root, _) = args();
    let upstream = open(&root, "source");
    let fd = create(
        serve,
        upstream as usize as *mut libc::c_void,
        DOOR_NO_CANCEL,
    );
    run_server_with_cleanup(fd, || checked(unsafe { libc::close(upstream) }));
}
