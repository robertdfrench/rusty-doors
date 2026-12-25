use crate::support::*;
use doors::headers::door_h;
use std::mem;
use std::ptr;

#[test]
fn door_ucred_and_cred_identify_the_client() {
    unsafe extern "C" fn serve(
        _cookie: *mut libc::c_void,
        _argp: *mut libc::c_char,
        _arg_size: libc::size_t,
        _dp: *mut door_desc_t,
        _n_desc: libc::c_uint,
    ) {
        let mut credential = ptr::null_mut();
        assert_success!(unsafe { door_ucred(&mut credential) });
        assert!(!credential.is_null());
        let original = credential;
        assert_success!(unsafe { door_ucred(&mut credential) });
        assert_eq!(credential, original);
        let mut old: door_cred_t = unsafe { mem::zeroed() };
        assert_success!(unsafe { door_cred(&mut old) });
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
        let rc = unsafe {
            door_h::door_return(
                result.as_ptr().cast_mut().cast(),
                std::mem::size_of_val(&result),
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
        let mut metadata = door_info_t::default();
        assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
        let mut arg = door_arg_t {
            data_ptr: ptr::null_mut(),
            data_size: 0,
            desc_ptr: ptr::null_mut(),
            desc_num: 0,
            rbuf: buffer.as_mut_ptr().cast(),
            rsize: buffer.len(),
        };
        assert_success!(unsafe { door_h::door_call(fd, &mut arg) });
        let actual = decode(&arg);
        let expected = unsafe {
            [
                libc::getpid() as u64,
                libc::geteuid() as u64,
                libc::getuid() as u64,
                libc::getegid() as u64,
                libc::getgid() as u64,
            ]
        };
        assert_eq!(&actual[..5], &expected);
        assert_eq!(&actual[5..10], &expected);
        assert_eq!(actual[10], metadata.di_target as u64);
    });
}
