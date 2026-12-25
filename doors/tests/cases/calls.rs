use crate::support::*;
use std::ptr;

#[test]
fn server_procedure_accepts_an_empty_call() {
    with_server(echo, |fd| {
        checked(unsafe { door_call(fd, ptr::null_mut()) })
    });
}

#[test]
fn door_call_and_return_preserve_binary_data() {
    with_server(echo, check_echo);
}

#[test]
fn door_call_reports_a_replacement_mapping() {
    unsafe extern "C" fn serve(
        _cookie: *mut libc::c_void,
        _argp: *mut libc::c_char,
        _arg_size: libc::size_t,
        _dp: *mut door_desc_t,
        _n_desc: libc::c_uint,
    ) {
        finish(&[0x5a; 16384], &mut []);
    }

    with_server(serve, |fd| {
        let mut buffer = [0u8; 1024];
        let arg = call(fd, &[], &mut [], &mut buffer);
        assert_ne!(arg.rbuf, buffer.as_mut_ptr().cast());
        assert!(arg.rsize >= 16384);
        assert_eq!(bytes(&arg), &[0x5a; 16384]);
        checked(unsafe { libc::munmap(arg.rbuf.cast(), arg.rsize) });
    });
}

#[test]
fn door_return_reports_failure_and_can_be_retried() {
    unsafe extern "C" fn serve(
        _cookie: *mut libc::c_void,
        _argp: *mut libc::c_char,
        _arg_size: libc::size_t,
        _dp: *mut door_desc_t,
        _n_desc: libc::c_uint,
    ) {
        let byte = 42u8;
        failed(
            unsafe {
                door_return(
                    (&byte as *const u8).cast_mut().cast(),
                    1,
                    ptr::null_mut(),
                    0,
                )
            },
            libc::E2BIG,
        );
        finish(&[], &mut []);
    }

    with_server(serve, |fd| {
        checked(unsafe { door_call(fd, ptr::null_mut()) })
    });
}

#[test]
fn door_call_enforces_parameters() {
    with_setup(
        || {
            let fd = create(echo, ptr::null_mut(), DOOR_NO_CANCEL);
            checked(unsafe { door_setparam(fd, DOOR_PARAM_DATA_MAX, 16) });
            checked(unsafe { door_setparam(fd, DOOR_PARAM_DATA_MIN, 2) });
            checked(unsafe { door_setparam(fd, DOOR_PARAM_DESC_MAX, 1) });
            serve(fd);
        },
        |fd| {
            let mut buffer = [0u8; 1024];
            let mut max = 0;
            checked(unsafe {
                door_getparam(fd, DOOR_PARAM_DATA_MAX, &mut max)
            });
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
            let mut descriptors =
                [descriptor(fd, false), descriptor(fd, false)];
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
        },
    );
}
