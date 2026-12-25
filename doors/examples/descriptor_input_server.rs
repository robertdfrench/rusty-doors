mod support;

use support::*;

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
    finish(b"received", &mut []);
}

fn main() {
    let fd = create(serve, ptr::null_mut(), DOOR_NO_CANCEL);
    run_server(fd);
}
