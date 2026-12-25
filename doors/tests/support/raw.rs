//! Shared assertions and test data. Keep the actual Doors calls in the
//! test cases so their argument setup and return values are visible.

pub use doors::headers::{door_h::*, stropts_h::*};
use std::mem;

pub const BINARY: &[u8] = b"\0\x01\xffdoor\0";
pub const CONTENT: &[u8] = b"descriptor contents";

macro_rules! assert_success {
    ($call:expr $(,)?) => {{
        let rc: i32 = $call;
        assert_eq!(rc, 0, "{} failed with {}", stringify!($call), {
            // pthread functions return the error number directly.
            if rc > 0 {
                ::std::io::Error::from_raw_os_error(rc)
            } else {
                ::std::io::Error::last_os_error()
            }
        });
    }};
}

macro_rules! assert_failed {
    ($call:expr, $expected:expr $(,)?) => {{
        let rc: i32 = $call;
        // Capture errno before evaluating the expected value.
        let actual = ::doors::headers::errno_h::errno();
        assert_eq!(rc, -1, "{} should fail", stringify!($call));
        assert_eq!(
            actual,
            $expected,
            "{} should set errno to {}",
            stringify!($call),
            stringify!($expected),
        );
    }};
}

macro_rules! assert_created {
    ($metadata:expr, $procedure:expr, $cookie:expr, $flags:expr $(,)?) => {{
        let metadata: &::doors::headers::door_h::door_info_t = $metadata;
        let procedure: ::doors::headers::door_h::door_server_procedure_t =
            $procedure;
        let cookie: *mut ::libc::c_void = $cookie;
        let flags: ::doors::headers::door_h::door_attr_t = $flags;

        // Copy packed fields before assert_eq! borrows them.
        let data = metadata.di_data;
        let function = metadata.di_proc;
        assert_eq!(data, cookie as u64, "door cookie {}", stringify!($cookie));
        assert_eq!(
            function,
            procedure as *const () as u64,
            "door procedure {}",
            stringify!($procedure),
        );
        assert_eq!(
            metadata.di_attributes & flags,
            flags,
            "door flags {}",
            stringify!($flags),
        );
    }};
}

pub(crate) use {assert_created, assert_failed, assert_success};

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
