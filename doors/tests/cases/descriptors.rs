use super::echo;
use crate::support::*;
use doors::illumos::door_h;
use std::ffi::CString;
use std::fs;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};

fn input_files() -> [i32; 2] {
    fs::write("input.txt", CONTENT).unwrap();
    let file = CString::new("input.txt").unwrap();
    let originals = [
        unsafe { libc::open(file.as_ptr(), libc::O_RDONLY) },
        unsafe { libc::open(file.as_ptr(), libc::O_RDONLY) },
    ];
    assert!(originals.iter().all(|fd| *fd >= 0));
    originals
}

fn check_input(release: bool) {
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
            checked(unsafe { libc::close(fd) });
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
        let originals = input_files();
        let mut descriptors = originals.map(|fd| descriptor(fd, release));
        let mut arg = door_arg_t {
            data_ptr: ptr::null_mut(),
            data_size: 0,
            desc_ptr: descriptors.as_mut_ptr(),
            desc_num: descriptors.len().try_into().unwrap(),
            rbuf: buffer.as_mut_ptr().cast(),
            rsize: buffer.len(),
        };
        checked(unsafe { door_h::door_call(fd, &mut arg) });
        assert_eq!(bytes(&arg), b"received");
        for original in originals {
            if release {
                failed(
                    unsafe { libc::fcntl(original, libc::F_GETFD) },
                    libc::EBADF,
                );
            } else {
                checked(unsafe { libc::close(original) });
            }
        }
    });
}

#[test]
fn descriptor_arrays_reach_the_server() {
    check_input(false);
}

#[test]
fn door_release_closes_request_descriptors() {
    check_input(true);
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
            failed(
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
            checked(unsafe { door_h::door_info(fd, &mut metadata) });
            validate_created(&metadata, output, cookie, DOOR_NO_CANCEL);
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
            checked(unsafe { door_h::door_call(fd, &mut arg) });
            assert_eq!(bytes(&arg), b"descriptors");
            assert_eq!(arg.desc_num, 2);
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
                checked(unsafe { libc::close(received) });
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
            checked(unsafe { door_h::door_call(fd, &mut arg) });
            assert_eq!(bytes(&arg), b"closed");
        },
    );
}

#[test]
fn door_refuse_desc_rejects_request_descriptors() {
    with_setup(
        || {
            let fd = unsafe {
                door_h::door_create(
                    Some(echo),
                    ptr::null_mut(),
                    DOOR_REFUSE_DESC,
                )
            };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            let mut metadata = door_info_t::default();
            checked(unsafe { door_h::door_info(fd, &mut metadata) });
            validate_created(
                &metadata,
                echo,
                ptr::null_mut(),
                DOOR_REFUSE_DESC,
            );
            serve(fd);
        },
        |fd| {
            let mut buffer = [0u8; 1024];
            let originals = input_files();
            let mut descriptors = originals.map(|fd| descriptor(fd, false));
            let mut arg = door_arg_t {
                data_ptr: ptr::null_mut(),
                data_size: 0,
                desc_ptr: descriptors.as_mut_ptr(),
                desc_num: 2,
                rbuf: buffer.as_mut_ptr().cast(),
                rsize: buffer.len(),
            };
            failed(unsafe { door_h::door_call(fd, &mut arg) }, libc::ENOTSUP);
            for original in originals {
                checked(unsafe { libc::close(original) });
            }
        },
    );
}

#[test]
fn door_descriptors_can_be_forwarded_to_multiple_processes() {
    static SOURCE_FD: AtomicI32 = AtomicI32::new(-1);
    unsafe extern "C" fn source(
        _cookie: *mut libc::c_void,
        argp: *mut libc::c_char,
        arg_size: libc::size_t,
        _dp: *mut door_desc_t,
        _n_desc: libc::c_uint,
    ) {
        let data = unsafe { request(argp, arg_size) };
        if data == b"descriptor" {
            let mut descriptors = [descriptor(SOURCE_FD.load(SeqCst), false)];
            let rc = unsafe {
                door_h::door_return(
                    ptr::null_mut(),
                    0,
                    descriptors.as_mut_ptr(),
                    descriptors.len().try_into().unwrap(),
                )
            };
            panic!(
                "door_return returned {rc}: {}",
                std::io::Error::last_os_error()
            );
        }
        let rc = unsafe {
            door_h::door_return(
                BINARY.as_ptr().cast_mut().cast(),
                BINARY.len(),
                ptr::null_mut(),
                0,
            )
        };
        panic!(
            "door_return returned {rc}: {}",
            std::io::Error::last_os_error()
        );
    }

    unsafe extern "C" fn broker(
        cookie: *mut libc::c_void,
        _argp: *mut libc::c_char,
        _arg_size: libc::size_t,
        _dp: *mut door_desc_t,
        _n_desc: libc::c_uint,
    ) {
        let upstream = cookie as usize as i32;
        let mut buffer = [0u8; 512];
        let request = b"descriptor";
        let mut result = door_arg_t {
            data_ptr: request.as_ptr().cast_mut().cast(),
            data_size: request.len(),
            desc_ptr: ptr::null_mut(),
            desc_num: 0,
            rbuf: buffer.as_mut_ptr().cast(),
            rsize: buffer.len(),
        };
        checked(unsafe { door_h::door_call(upstream, &mut result) });
        assert_eq!(result.desc_num, 1);
        let fd = unsafe { (*result.desc_ptr).d_data.d_desc.d_descriptor };
        if result.rbuf != buffer.as_mut_ptr().cast() {
            checked(unsafe { libc::munmap(result.rbuf.cast(), result.rsize) });
        }
        let mut descriptors = [descriptor(fd, true)];
        let rc = unsafe {
            door_h::door_return(
                ptr::null_mut(),
                0,
                descriptors.as_mut_ptr(),
                descriptors.len().try_into().unwrap(),
            )
        };
        panic!(
            "door_return returned {rc}: {}",
            std::io::Error::last_os_error()
        );
    }

    scenario(
        |s| {
            let source = s.server("source");
            let broker = s.server("broker");
            let first = s.spawn("first");
            let second = s.spawn("second");
            first.finish();
            second.finish();
            broker.finish();
            source.finish();
        },
        |role| match role {
            "source" => {
                let fd = unsafe {
                    door_h::door_create(
                        Some(source),
                        ptr::null_mut(),
                        DOOR_NO_CANCEL,
                    )
                };
                assert!(fd >= 0, "{}", std::io::Error::last_os_error());
                let mut metadata = door_info_t::default();
                checked(unsafe { door_h::door_info(fd, &mut metadata) });
                validate_created(
                    &metadata,
                    source,
                    ptr::null_mut(),
                    DOOR_NO_CANCEL,
                );
                SOURCE_FD.store(fd, SeqCst);
                serve_at(fd, "source");
            }
            "broker" => {
                let upstream = open(Path::new("."), "source");
                let cookie = upstream as usize as *mut libc::c_void;
                let fd = unsafe {
                    door_h::door_create(Some(broker), cookie, DOOR_NO_CANCEL)
                };
                assert!(fd >= 0, "{}", std::io::Error::last_os_error());
                let mut metadata = door_info_t::default();
                checked(unsafe { door_h::door_info(fd, &mut metadata) });
                validate_created(&metadata, broker, cookie, DOOR_NO_CANCEL);
                serve_at(fd, "broker");
                checked(unsafe { libc::close(upstream) });
            }
            "first" | "second" => {
                let fd = open(Path::new("."), "broker");
                let mut buffer = [0u8; 1024];
                let mut metadata = door_info_t::default();
                checked(unsafe { door_h::door_info(fd, &mut metadata) });
                assert_ne!(metadata.di_target, unsafe { libc::getpid() });
                assert_eq!(metadata.di_attributes & DOOR_LOCAL, 0);
                let mut arg = door_arg_t {
                    data_ptr: ptr::null_mut(),
                    data_size: 0,
                    desc_ptr: ptr::null_mut(),
                    desc_num: 0,
                    rbuf: buffer.as_mut_ptr().cast(),
                    rsize: buffer.len(),
                };
                checked(unsafe { door_h::door_call(fd, &mut arg) });
                assert_eq!(arg.desc_num, 1);
                let received =
                    unsafe { (*arg.desc_ptr).d_data.d_desc.d_descriptor };
                let id = unsafe { (*arg.desc_ptr).d_data.d_desc.d_id };
                let mut received_info = door_info_t::default();
                checked(unsafe {
                    door_h::door_info(received, &mut received_info)
                });
                let received_id = received_info.di_uniquifier;
                assert_eq!(id, received_id);
                assert_ne!(received_info.di_target, metadata.di_target);
                let request = b"echo";
                let mut arg = door_arg_t {
                    data_ptr: request.as_ptr().cast_mut().cast(),
                    data_size: request.len(),
                    desc_ptr: ptr::null_mut(),
                    desc_num: 0,
                    rbuf: buffer.as_mut_ptr().cast(),
                    rsize: buffer.len(),
                };
                checked(unsafe { door_h::door_call(received, &mut arg) });
                assert_eq!(bytes(&arg), BINARY);
                checked(unsafe { libc::close(received) });
                checked(unsafe { libc::close(fd) });
            }
            _ => panic!("unknown role {role}"),
        },
    );
}
