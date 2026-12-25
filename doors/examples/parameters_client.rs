mod support;

use support::*;

fn main() {
    let fd = connect();
    let mut buffer = [0u8; 1024];
    let mut max = 0;
    checked(unsafe { door_getparam(fd, DOOR_PARAM_DATA_MAX, &mut max) });
    assert_eq!(max, 16);
    for size in [2, 16] {
        let request = [42u8; 16];
        let arg = call(fd, &request[..size], &mut [], &mut buffer);
        assert_eq!(bytes(&arg), &request[..size]);
    }
    for size in [1, 17] {
        let mut request = [42u8; 17];
        let mut arg = door_arg_t {
            data_ptr: request.as_mut_ptr().cast(),
            data_size: size,
            desc_ptr: ptr::null_mut(),
            desc_num: 0,
            rbuf: buffer.as_mut_ptr().cast(),
            rsize: buffer.len(),
        };
        failed(unsafe { door_call(fd, &mut arg) }, libc::ENOBUFS);
    }
    let mut request = [42u8; 2];
    let mut descriptors = [descriptor(fd, false), descriptor(fd, false)];
    let mut arg = door_arg_t {
        data_ptr: request.as_mut_ptr().cast(),
        data_size: request.len(),
        desc_ptr: descriptors.as_mut_ptr(),
        desc_num: 2,
        rbuf: buffer.as_mut_ptr().cast(),
        rsize: buffer.len(),
    };
    failed(unsafe { door_call(fd, &mut arg) }, libc::ENFILE);
    failed(
        unsafe { door_setparam(fd, DOOR_PARAM_DATA_MAX, 32) },
        libc::EPERM,
    );
    checked(unsafe { libc::close(fd) });
}
