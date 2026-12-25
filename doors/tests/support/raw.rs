//! Shared assertions and test data. Keep the actual Doors calls in the
//! test cases so their argument setup and return values are visible.

pub use doors::illumos::{door_h::*, errno_h::errno, stropts_h::*};
use std::ffi::CString;
use std::io;
use std::mem;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub const BINARY: &[u8] = b"\0\x01\xffdoor\0";
pub const CONTENT: &[u8] = b"descriptor contents";

#[track_caller]
pub fn checked(rc: i32) {
    assert_eq!(rc, 0, "{}", io::Error::last_os_error());
}

#[track_caller]
pub fn failed(rc: i32, expected: i32) {
    let actual = errno();
    assert_eq!(rc, -1);
    assert_eq!(actual, expected);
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

#[track_caller]
pub fn validate_created(
    metadata: &door_info_t,
    procedure: door_server_procedure_t,
    cookie: *mut libc::c_void,
    flags: door_attr_t,
) {
    let cookie_value = metadata.di_data;
    let function = metadata.di_proc;
    assert_eq!(cookie_value, cookie as u64);
    assert_eq!(function, procedure as *const () as u64);
    assert_eq!(metadata.di_attributes & flags, flags);
}

pub fn path(root: &Path, name: &str) -> CString {
    CString::new(root.join(format!("{name}.door")).as_os_str().as_bytes())
        .unwrap()
}

#[track_caller]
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
