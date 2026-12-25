use super::echo;
use crate::support::*;
use doors::headers::door_h;
use std::ffi::CString;
use std::fs;
use std::os::fd::IntoRawFd;
use std::ptr;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};

#[test]
fn request_descriptors_are_retained_or_released_individually() {
    unsafe extern "C" fn serve(
        _cookie: *mut libc::c_void,
        _argp: *mut libc::c_char,
        _arg_size: libc::size_t,
        dp: *mut door_desc_t,
        n_desc: libc::c_uint,
    ) {
        assert_eq!(n_desc, 2);
        assert!(!dp.is_null());
        for index in 0..n_desc as usize {
            let descriptor = unsafe { &*dp.add(index) };
            assert!(descriptor.d_attributes & DOOR_DESCRIPTOR != 0);
            let fd = unsafe { descriptor.d_data.d_desc.d_descriptor };
            let mut contents = [0u8; 64];
            let size = unsafe {
                libc::pread(fd, contents.as_mut_ptr().cast(), contents.len(), 0)
            };
            assert_eq!(size as usize, CONTENT.len());
            assert_eq!(&contents[..size as usize], CONTENT);
            assert_success!(unsafe { libc::close(fd) });
        }
        let reply = b"received";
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
        fs::write("input.txt", CONTENT).unwrap();
        let retained = fs::File::open("input.txt").unwrap().into_raw_fd();
        let released = unsafe { libc::dup(retained) };
        assert!(released >= 0);
        let mut descriptors =
            [descriptor(retained, false), descriptor(released, true)];
        let mut arg = door_arg_t {
            data_ptr: ptr::null_mut(),
            data_size: 0,
            desc_ptr: descriptors.as_mut_ptr(),
            desc_num: descriptors.len().try_into().unwrap(),
            rbuf: buffer.as_mut_ptr().cast(),
            rsize: buffer.len(),
        };
        assert_success!(unsafe { door_h::door_call(fd, &mut arg) });
        assert_eq!(bytes(&arg), b"received");
        assert_failed!(
            unsafe { libc::fcntl(released, libc::F_GETFD) },
            libc::EBADF
        );
        assert_success!(unsafe { libc::close(retained) });
    });
}

#[test]
fn descriptor_arrays_and_release_work_in_responses() {
    static LAST_FD: AtomicI32 = AtomicI32::new(-1);
    unsafe extern "C" fn output(
        cookie: *mut libc::c_void,
        argp: *mut libc::c_char,
        arg_size: libc::size_t,
        _dp: *mut door_desc_t,
        _n_desc: libc::c_uint,
    ) {
        let data = unsafe { request(argp, arg_size) };
        if data == b"closed?" {
            assert_failed!(
                unsafe { libc::fcntl(LAST_FD.load(SeqCst), libc::F_GETFD) },
                libc::EBADF,
            );
            let reply = b"closed";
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
        let mut descriptors = [descriptor(-1, true), descriptor(-1, true)];
        for desc in &mut descriptors {
            let fd = unsafe {
                libc::open(cookie.cast::<libc::c_char>(), libc::O_RDONLY)
            };
            assert!(fd >= 0);
            LAST_FD.store(fd, SeqCst);
            *desc = descriptor(fd, true);
        }
        let reply = b"descriptors";
        let rc = unsafe {
            door_h::door_return(
                reply.as_ptr().cast_mut().cast(),
                reply.len(),
                descriptors.as_mut_ptr(),
                descriptors.len().try_into().unwrap(),
            )
        };
        panic!(
            "door_return returned {rc}: {}",
            std::io::Error::last_os_error()
        );
    }

    with_setup(
        || {
            fs::write("output.txt", CONTENT).unwrap();
            let file = CString::new("output.txt").unwrap();
            let cookie = file.as_ptr().cast_mut().cast();
            let fd = unsafe {
                door_h::door_create(Some(output), cookie, DOOR_NO_CANCEL)
            };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            let mut metadata = door_info_t::default();
            assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
            assert_created!(&metadata, output, cookie, DOOR_NO_CANCEL);
            serve(fd);
        },
        |fd| {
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
            assert_eq!(bytes(&arg), b"descriptors");
            assert_eq!(arg.desc_num, 2);
            assert!(!arg.desc_ptr.is_null());
            for index in 0..2 {
                let desc = unsafe { &*arg.desc_ptr.add(index) };
                assert!(desc.d_attributes & DOOR_DESCRIPTOR != 0);
                let received = unsafe { desc.d_data.d_desc.d_descriptor };
                let mut data = [0u8; 64];
                let size = unsafe {
                    libc::read(received, data.as_mut_ptr().cast(), data.len())
                };
                assert_eq!(size as usize, CONTENT.len());
                assert_eq!(&data[..size as usize], CONTENT);
                assert_success!(unsafe { libc::close(received) });
            }
            let request = b"closed?";
            let mut arg = door_arg_t {
                data_ptr: request.as_ptr().cast_mut().cast(),
                data_size: request.len(),
                desc_ptr: ptr::null_mut(),
                desc_num: 0,
                rbuf: buffer.as_mut_ptr().cast(),
                rsize: buffer.len(),
            };
            assert_success!(unsafe { door_h::door_call(fd, &mut arg) });
            assert_eq!(bytes(&arg), b"closed");
        },
    );
}

#[test]
fn returned_door_descriptor_identifies_a_callable_door() {
    unsafe extern "C" fn send_door(
        cookie: *mut libc::c_void,
        _argp: *mut libc::c_char,
        _arg_size: libc::size_t,
        _dp: *mut door_desc_t,
        _n_desc: libc::c_uint,
    ) {
        let mut desc = descriptor(cookie as usize as i32, false);
        let rc =
            unsafe { door_h::door_return(ptr::null_mut(), 0, &mut desc, 1) };
        panic!(
            "door_return returned {rc}: {}",
            std::io::Error::last_os_error()
        );
    }

    with_setup(
        || {
            // Only the sending door is attached to the filesystem.
            let target = unsafe {
                door_h::door_create(Some(echo), ptr::null_mut(), DOOR_NO_CANCEL)
            };
            assert!(target >= 0, "{}", std::io::Error::last_os_error());
            let cookie = target as usize as *mut libc::c_void;
            let fd = unsafe {
                door_h::door_create(Some(send_door), cookie, DOOR_NO_CANCEL)
            };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            serve(fd);
            assert_success!(unsafe { door_h::door_revoke(target) });
        },
        |fd| {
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
            assert_eq!(arg.desc_num, 1);
            assert!(!arg.desc_ptr.is_null());
            let desc = unsafe { &*arg.desc_ptr };
            assert_ne!(desc.d_attributes & DOOR_DESCRIPTOR, 0);
            let received = unsafe { desc.d_data.d_desc.d_descriptor };
            let id = unsafe { desc.d_data.d_desc.d_id };

            let mut sender = door_info_t::default();
            let mut target = door_info_t::default();
            assert_success!(unsafe { door_h::door_info(fd, &mut sender) });
            assert_success!(unsafe {
                door_h::door_info(received, &mut target)
            });
            let sender_id = sender.di_uniquifier;
            let target_id = target.di_uniquifier;
            assert_ne!(id, sender_id);
            assert_eq!(id, target_id);
            assert_eq!(target.di_target, sender.di_target);

            let mut arg = door_arg_t {
                data_ptr: BINARY.as_ptr().cast_mut().cast(),
                data_size: BINARY.len(),
                desc_ptr: ptr::null_mut(),
                desc_num: 0,
                rbuf: buffer.as_mut_ptr().cast(),
                rsize: buffer.len(),
            };
            assert_success!(unsafe { door_h::door_call(received, &mut arg) });
            assert_eq!(bytes(&arg), BINARY);
            assert_success!(unsafe { libc::close(received) });
        },
    );
}
