mod support;

use support::*;

unsafe extern "C" fn serve(
    _cookie: *mut libc::c_void,
    _argp: *mut libc::c_char,
    _arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    _n_desc: libc::c_uint,
) {
    let mut credential = ptr::null_mut();
    checked(unsafe { door_ucred(&mut credential) });
    assert!(!credential.is_null());
    let original = credential;
    checked(unsafe { door_ucred(&mut credential) });
    assert_eq!(credential, original);
    let mut old: door_cred_t = unsafe { mem::zeroed() };
    checked(unsafe { door_cred(&mut old) });
    let result = unsafe {
        [
            libc::ucred_getpid(credential) as u64,
            libc::ucred_geteuid(credential) as u64,
            libc::ucred_getruid(credential) as u64,
            libc::ucred_getegid(credential) as u64,
            libc::ucred_getrgid(credential) as u64,
            old.dc_pid as u64,
            old.dc_euid as u64,
            old.dc_ruid as u64,
            old.dc_egid as u64,
            old.dc_rgid as u64,
            libc::getpid() as u64,
        ]
    };
    unsafe { libc::ucred_free(credential) };
    words(&result);
}

fn main() {
    let fd = create(serve, ptr::null_mut(), DOOR_NO_CANCEL);
    run_server(fd);
}
