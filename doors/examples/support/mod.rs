#![allow(dead_code, unused_imports)]

pub use doors::illumos::{door_h::*, errno_h::errno, stropts_h::*};
pub use std::ffi::CString;
pub use std::fs;
pub use std::io::{self, Write};
pub use std::mem::{self, MaybeUninit};
pub use std::os::unix::ffi::OsStrExt;
pub use std::path::{Path, PathBuf};
pub use std::ptr;
pub use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering::SeqCst};
pub use std::time::{Duration, Instant};

pub const BINARY: &[u8] = b"\0\x01\xffdoor\0";
pub const CONTENT: &[u8] = b"descriptor contents";
pub const PTHREAD_CANCEL_DISABLE: i32 = 0x01;
pub const PTHREAD_CANCEL_DEFERRED: i32 = 0x00;

extern "C" {
    pub fn pthread_setcancelstate(state: i32, oldstate: *mut i32) -> i32;
    pub fn pthread_setcanceltype(kind: i32, oldtype: *mut i32) -> i32;
}

pub fn args() -> (PathBuf, String) {
    let mut args = std::env::args_os().skip(1);
    let root = args.next().expect("expected a directory and endpoint name");
    let name = args.next().expect("expected an endpoint name");
    assert!(args.next().is_none());
    (root.into(), name.into_string().unwrap())
}

pub fn checked(rc: i32) {
    assert_eq!(rc, 0, "{}", io::Error::last_os_error());
}

pub fn failed(rc: i32, expected: i32) {
    let actual = errno();
    assert_eq!(rc, -1);
    assert_eq!(actual, expected);
}

pub fn info(fd: i32) -> door_info_t {
    let mut result = door_info_t::default();
    checked(unsafe { door_info(fd, &mut result) });
    result
}

pub fn finish(data: &[u8], descriptors: &mut [door_desc_t]) -> ! {
    let rc = unsafe {
        door_return(
            data.as_ptr() as *mut libc::c_char,
            data.len(),
            descriptors.as_mut_ptr(),
            descriptors.len().try_into().unwrap(),
        )
    };
    panic!("door_return returned {rc}: {}", io::Error::last_os_error());
}

pub fn words(values: &[u64]) -> ! {
    let mut data = [0u8; 128];
    assert!(values.len() <= data.len() / 8);
    for (slot, value) in data.chunks_exact_mut(8).zip(values) {
        slot.copy_from_slice(&value.to_ne_bytes());
    }
    finish(&data[..values.len() * 8], &mut []);
}

pub fn descriptor(fd: i32, release: bool) -> door_desc_t {
    let mut result: door_desc_t = unsafe { mem::zeroed() };
    result.d_attributes =
        DOOR_DESCRIPTOR | if release { DOOR_RELEASE } else { 0 };
    result.d_data.d_desc = door_desc_t__d_data__d_desc {
        d_descriptor: fd,
        d_id: 0,
    };
    result
}

pub unsafe fn request<'a>(argp: *mut libc::c_char, size: usize) -> &'a [u8] {
    if size == 0 {
        &[]
    } else {
        assert!(!argp.is_null());
        unsafe { std::slice::from_raw_parts(argp.cast(), size) }
    }
}

pub unsafe extern "C" fn empty(
    _cookie: *mut libc::c_void,
    _argp: *mut libc::c_char,
    _arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    _n_desc: libc::c_uint,
) {
    finish(&[], &mut []);
}

pub fn validate_created(
    fd: i32,
    procedure: door_server_procedure_t,
    cookie: *mut libc::c_void,
    flags: door_attr_t,
) {
    assert!(fd >= 0, "door_create: {}", io::Error::last_os_error());
    let metadata = info(fd);
    let cookie_value = metadata.di_data;
    let function = metadata.di_proc;
    assert_eq!(cookie_value, cookie as u64);
    assert_eq!(function, procedure as *const () as u64);
    assert_eq!(metadata.di_attributes & flags, flags);
}

pub fn create(
    procedure: door_server_procedure_t,
    cookie: *mut libc::c_void,
    flags: door_attr_t,
) -> i32 {
    let fd = unsafe { door_create(Some(procedure), cookie, flags) };
    validate_created(fd, procedure, cookie, flags);
    fd
}

pub fn path(root: &Path, name: &str) -> CString {
    CString::new(root.join(format!("{name}.door")).as_os_str().as_bytes())
        .unwrap()
}

pub fn open(root: &Path, name: &str) -> i32 {
    let path = path(root, name);
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR) };
    assert!(
        fd >= 0,
        "{}: {}",
        path.to_string_lossy(),
        io::Error::last_os_error()
    );
    fd
}

pub fn connect() -> i32 {
    let (root, name) = args();
    let fd = open(&root, &name);
    let metadata = info(fd);
    assert_ne!(metadata.di_target, unsafe { libc::getpid() });
    assert_eq!(metadata.di_attributes & DOOR_LOCAL, 0);
    fd
}

pub fn run_server(fd: i32) -> ! {
    run_server_with_cleanup(fd, || {});
}

pub fn run_server_with_cleanup(fd: i32, cleanup: impl FnOnce()) -> ! {
    let (root, name) = args();
    let door_path = path(&root, &name);
    fs::File::create(root.join(format!("{name}.door"))).unwrap();
    checked(unsafe { fattach(fd, door_path.as_ptr()) });
    println!("READY");
    io::stdout().flush().unwrap();
    let mut command = String::new();
    let mut attached = true;
    loop {
        command.clear();
        if io::stdin().read_line(&mut command).unwrap() == 0 {
            break;
        }
        match command.as_str() {
            "stop\n" => break,
            "detach\n" => {
                checked(unsafe { fdetach(door_path.as_ptr()) });
                attached = false;
                println!("DETACHED");
            }
            "attach\n" => {
                checked(unsafe { fattach(fd, door_path.as_ptr()) });
                attached = true;
                println!("ATTACHED");
            }
            _ => panic!("unknown command {command:?}"),
        }
        io::stdout().flush().unwrap();
    }
    if attached {
        checked(unsafe { fdetach(door_path.as_ptr()) });
    }
    checked(unsafe { door_revoke(fd) });
    cleanup();
    io::stdout().flush().unwrap();
    std::process::exit(0);
}

pub fn call(
    fd: i32,
    data: &[u8],
    descriptors: &mut [door_desc_t],
    buffer: &mut [u8],
) -> door_arg_t {
    let mut arg = door_arg_t {
        data_ptr: data.as_ptr() as *mut libc::c_char,
        data_size: data.len(),
        desc_ptr: descriptors.as_mut_ptr(),
        desc_num: descriptors.len().try_into().unwrap(),
        rbuf: buffer.as_mut_ptr().cast(),
        rsize: buffer.len(),
    };
    checked(unsafe { door_call(fd, &mut arg) });
    arg
}

pub fn bytes(arg: &door_arg_t) -> &[u8] {
    if arg.data_size == 0 {
        &[]
    } else {
        assert!(!arg.data_ptr.is_null());
        unsafe {
            std::slice::from_raw_parts(arg.data_ptr.cast(), arg.data_size)
        }
    }
}

pub fn decode(arg: &door_arg_t) -> Vec<u64> {
    bytes(arg)
        .chunks_exact(8)
        .map(|word| u64::from_ne_bytes(word.try_into().unwrap()))
        .collect()
}

pub fn check_echo(fd: i32) {
    let mut buffer = [0u8; 1024];
    let arg = call(fd, BINARY, &mut [], &mut buffer);
    assert_eq!(bytes(&arg), BINARY);
    assert_eq!(arg.rbuf, buffer.as_mut_ptr().cast());
    assert!(arg.data_ptr as usize >= arg.rbuf as usize);
    assert!(
        arg.data_ptr as usize + arg.data_size <= arg.rbuf as usize + arg.rsize
    );
    assert_eq!(arg.desc_num, 0);
}
