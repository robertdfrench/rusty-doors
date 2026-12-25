mod directory;
mod process;
mod raw;

pub use directory::TestDirectory;
use directory::ENDPOINT;
use doors::headers::door_h;
pub use process::isolated;
pub use raw::*;
use std::ffi::CString;
use std::fs;
use std::ptr;

pub fn with_server(
    procedure: door_server_procedure_t,
    client: impl FnOnce(i32),
) {
    with_setup(
        || {
            let fd = unsafe {
                door_h::door_create(
                    Some(procedure),
                    ptr::null_mut(),
                    DOOR_NO_CANCEL,
                )
            };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            let mut metadata = door_info_t::default();
            assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
            assert_created!(
                &metadata,
                procedure,
                ptr::null_mut(),
                DOOR_NO_CANCEL,
            );
            serve(fd);
        },
        client,
    );
}

pub fn with_setup(server: impl FnOnce(), client: impl FnOnce(i32)) {
    process::pair(server, || {
        let path = CString::new(ENDPOINT).unwrap();
        let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR) };
        assert!(fd >= 0, "{}", std::io::Error::last_os_error());
        let mut metadata = door_info_t::default();
        assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
        assert_ne!(metadata.di_target, unsafe { libc::getpid() });
        assert_eq!(metadata.di_attributes & DOOR_LOCAL, 0);
        client(fd);
        assert_success!(unsafe { libc::close(fd) });
    });
}

pub fn serve(fd: i32) {
    let door_path = CString::new(ENDPOINT).unwrap();
    fs::File::create(ENDPOINT).unwrap();
    assert_success!(unsafe { fattach(fd, door_path.as_ptr()) });
    process::wait_for_shutdown();
    assert_success!(unsafe { fdetach(door_path.as_ptr()) });
    assert_success!(unsafe { door_revoke(fd) });
}
