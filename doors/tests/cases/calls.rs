use super::echo;
use crate::support::*;
use doors::headers::door_h;
use std::ptr;

#[test]
fn door_call_and_return_preserve_binary_data() {
    with_server(echo, |fd| {
        let mut buffer = [0u8; 1024];
        let mut arg = door_arg_t {
            data_ptr: BINARY.as_ptr().cast_mut().cast(),
            data_size: BINARY.len(),
            desc_ptr: ptr::null_mut(),
            desc_num: 0,
            rbuf: buffer.as_mut_ptr().cast(),
            rsize: buffer.len(),
        };
        assert_success!(unsafe { door_h::door_call(fd, &mut arg) });
        assert_eq!(bytes(&arg), BINARY);
        assert_eq!(arg.rbuf, buffer.as_mut_ptr().cast());
        assert!(arg.data_ptr as usize >= arg.rbuf as usize);
        assert!(
            arg.data_ptr as usize + arg.data_size
                <= arg.rbuf as usize + arg.rsize
        );
        assert_eq!(arg.desc_num, 0);
    });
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
        let reply = [0x5au8; 16384];
        let rc = unsafe {
            door_h::door_return(
                reply.as_ptr().cast_mut().cast(),
                reply.len(),
                ptr::null_mut(),
                0,
            )
        };
        panic!(
            "door_return returned {rc}: {}",
            std::io::Error::last_os_error()
        );
    }

    with_server(serve, |fd| {
        let mut buffer = [0u8; 1024];
        let mut arg = door_arg_t {
            data_ptr: ptr::null_mut(),
            data_size: 0,
            desc_ptr: ptr::null_mut(),
            desc_num: 0,
            rbuf: buffer.as_mut_ptr().cast(),
            rsize: buffer.len(),
        };
        assert_success!(unsafe { door_h::door_call(fd, &mut arg) });
        assert_ne!(arg.rbuf, buffer.as_mut_ptr().cast());
        assert!(arg.rsize >= 16384);
        assert_eq!(bytes(&arg), &[0x5a; 16384]);
        assert_success!(unsafe { libc::munmap(arg.rbuf.cast(), arg.rsize) });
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
        assert_failed!(
            unsafe {
                door_h::door_return(
                    (&byte as *const u8).cast_mut().cast(),
                    1,
                    ptr::null_mut(),
                    0,
                )
            },
            libc::E2BIG,
        );
        let rc = unsafe {
            door_h::door_return(ptr::null_mut(), 0, ptr::null_mut(), 0)
        };
        panic!(
            "door_return returned {rc}: {}",
            std::io::Error::last_os_error()
        );
    }

    with_server(serve, |fd| {
        assert_success!(unsafe { door_h::door_call(fd, ptr::null_mut()) })
    });
}

#[test]
fn door_call_enforces_parameters() {
    with_setup(
        || {
            let fd = unsafe {
                door_h::door_create(Some(echo), ptr::null_mut(), DOOR_NO_CANCEL)
            };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            let mut metadata = door_info_t::default();
            assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
            assert_created!(&metadata, echo, ptr::null_mut(), DOOR_NO_CANCEL);
            assert_success!(unsafe {
                door_setparam(fd, DOOR_PARAM_DATA_MAX, 16)
            });
            assert_success!(unsafe {
                door_setparam(fd, DOOR_PARAM_DATA_MIN, 2)
            });
            assert_success!(unsafe {
                door_setparam(fd, DOOR_PARAM_DESC_MAX, 1)
            });
            serve(fd);
        },
        |fd| {
            let mut buffer = [0u8; 1024];
            // Exercise the meaning of each parameter independently of getparam.
            let mut request = [42u8; 17];
            for size in [1, 2, 16, 17] {
                let mut arg = door_arg_t {
                    data_ptr: request.as_mut_ptr().cast(),
                    data_size: size,
                    desc_ptr: ptr::null_mut(),
                    desc_num: 0,
                    rbuf: buffer.as_mut_ptr().cast(),
                    rsize: buffer.len(),
                };
                if (2..=16).contains(&size) {
                    assert_success!(unsafe { door_h::door_call(fd, &mut arg) });
                    assert_eq!(bytes(&arg), &request[..size]);
                } else {
                    assert_failed!(
                        unsafe { door_h::door_call(fd, &mut arg) },
                        libc::ENOBUFS
                    );
                }
            }
            let mut descriptors =
                [descriptor(fd, false), descriptor(fd, false)];
            let mut arg = door_arg_t {
                data_ptr: request.as_mut_ptr().cast(),
                data_size: 2,
                desc_ptr: descriptors.as_mut_ptr(),
                desc_num: 2,
                rbuf: buffer.as_mut_ptr().cast(),
                rsize: buffer.len(),
            };
            assert_failed!(
                unsafe { door_h::door_call(fd, &mut arg) },
                libc::ENFILE
            );
        },
    );
}
