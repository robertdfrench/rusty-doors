use super::empty;
use crate::support::*;
use doors::headers::door_h;
use std::mem;
use std::ptr;

#[test]
fn door_getparam_and_setparam() {
    let fd = unsafe {
        door_h::door_create(Some(empty), ptr::null_mut(), DOOR_REFUSE_DESC)
    };
    assert!(fd >= 0);
    assert_success!(unsafe { door_setparam(fd, DOOR_PARAM_DATA_MAX, 4096) });
    let mut result = 0;
    assert_success!(unsafe {
        door_getparam(fd, DOOR_PARAM_DATA_MAX, &mut result)
    });
    assert_eq!(result, 4096);

    // DOOR_REFUSE_DESC fixes the descriptor limit at zero.
    assert_success!(unsafe {
        door_getparam(fd, DOOR_PARAM_DESC_MAX, &mut result)
    });
    assert_eq!(result, 0);
    assert_failed!(
        unsafe { door_setparam(fd, DOOR_PARAM_DESC_MAX, 1) },
        libc::ENOTSUP,
    );
    assert_success!(unsafe { door_revoke(fd) });
}

#[test]
fn door_create_info_and_revoke() {
    // Other tests could reuse the descriptor during the EBADF checks.
    isolated(|| {
        let cookie = 0x12345678usize as *mut libc::c_void;
        let first =
            unsafe { door_h::door_create(Some(empty), cookie, DOOR_NO_CANCEL) };
        let second =
            unsafe { door_h::door_create(Some(empty), ptr::null_mut(), 0) };
        assert!(first >= 0 && second >= 0);
        let mut metadata = door_info_t::default();
        assert_success!(unsafe { door_h::door_info(first, &mut metadata) });
        let pid = metadata.di_target;
        let procedure = metadata.di_proc;
        let data = metadata.di_data;
        let attributes = metadata.di_attributes;
        let id = metadata.di_uniquifier;
        assert_eq!(pid, unsafe { libc::getpid() });
        assert_eq!(procedure, empty as *const () as u64);
        assert_eq!(data, cookie as u64);
        assert_eq!(
            attributes & (DOOR_LOCAL | DOOR_NO_CANCEL),
            DOOR_LOCAL | DOOR_NO_CANCEL
        );
        assert_success!(unsafe { door_h::door_info(second, &mut metadata) });
        let second_id = metadata.di_uniquifier;
        assert_ne!(id, second_id);
        let duplicate = unsafe { libc::dup(first) };
        assert!(duplicate >= 0);
        assert_success!(unsafe { door_revoke(first) });
        assert_success!(unsafe { door_h::door_info(duplicate, &mut metadata) });
        assert!(metadata.di_attributes & DOOR_REVOKED != 0);
        assert_failed!(
            unsafe { door_h::door_call(duplicate, ptr::null_mut()) },
            libc::EBADF,
        );
        assert_success!(unsafe { libc::close(duplicate) });
        assert_failed!(
            unsafe { door_h::door_info(first, &mut metadata) },
            libc::EBADF,
        );
        assert_failed!(
            unsafe { door_h::door_call(first, ptr::null_mut()) },
            libc::EBADF,
        );
        assert_success!(unsafe { door_revoke(second) });
    });
}

#[test]
fn door_bind_query_and_unbind() {
    unsafe extern "C" fn no_threads(_dip: *mut door_info_t) {}

    // door_server_create changes the creator for the entire process.
    isolated(|| {
        let previous = unsafe { door_server_create(Some(no_threads)) };
        let fd = unsafe {
            door_h::door_create(Some(empty), ptr::null_mut(), DOOR_PRIVATE)
        };
        assert!(fd >= 0);
        let mut metadata = door_info_t::default();
        assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
        let id = metadata.di_uniquifier;
        assert_success!(unsafe { door_bind(fd) });
        assert_success!(unsafe {
            door_h::door_info(DOOR_QUERY, &mut metadata)
        });
        let bound_id = metadata.di_uniquifier;
        assert_eq!(id, bound_id);
        assert_success!(unsafe { door_unbind() });
        assert_failed!(
            unsafe { door_h::door_info(DOOR_QUERY, &mut metadata) },
            libc::EBADF,
        );
        assert_success!(unsafe { door_revoke(fd) });
        unsafe { door_server_create(previous) };
    });
}

#[test]
fn native_errors_reach_the_caller() {
    assert_failed!(unsafe { door_revoke(DOOR_INVAL) }, libc::EBADF);
    assert_failed!(
        unsafe { door_h::door_create(Some(empty), ptr::null_mut(), u32::MAX) },
        libc::EINVAL,
    );
    assert_failed!(
        unsafe {
            door_xcreate(
                Some(empty),
                ptr::null_mut(),
                0,
                None,
                None,
                ptr::null_mut(),
                1,
            )
        },
        libc::EINVAL,
    );

    // Credential queries outside a server procedure must fail.
    let mut credential = ptr::null_mut();
    assert_failed!(unsafe { door_ucred(&mut credential) }, libc::EINVAL);
    assert!(credential.is_null());
    let mut old: door_cred_t = unsafe { mem::zeroed() };
    assert_failed!(unsafe { door_cred(&mut old) }, libc::EINVAL);
}
