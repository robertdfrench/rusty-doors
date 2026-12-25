use crate::support::*;
use doors::headers::door_h;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

static UNREF_COUNT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn unreferenced(
    _cookie: *mut libc::c_void,
    argp: *mut libc::c_char,
    arg_size: libc::size_t,
    dp: *mut door_desc_t,
    n_desc: libc::c_uint,
) {
    assert_eq!(argp.cast::<libc::c_void>(), DOOR_UNREF_DATA);
    assert_eq!(arg_size, 0);
    assert!(dp.is_null());
    assert_eq!(n_desc, 0);
    UNREF_COUNT.fetch_add(1, SeqCst);
    let rc =
        unsafe { door_h::door_return(ptr::null_mut(), 0, ptr::null_mut(), 0) };
    panic!(
        "door_return returned {rc}: {}",
        std::io::Error::last_os_error()
    );
}

fn check_unref(flags: door_attr_t, expected: usize) {
    isolated(|| {
        let fd = unsafe {
            door_h::door_create(Some(unreferenced), ptr::null_mut(), flags)
        };
        assert!(fd >= 0);
        for count in 1..=expected {
            let deadline = Instant::now() + Duration::from_secs(5);
            while UNREF_COUNT.load(SeqCst) < count {
                let copy = unsafe { libc::dup(fd) };
                assert!(copy >= 0);
                assert_success!(unsafe { libc::close(copy) });
                assert!(
                    Instant::now() < deadline,
                    "unref notification {count}"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let mut metadata = door_info_t::default();
        assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
        assert!(metadata.di_attributes & DOOR_IS_UNREF != 0);
        assert_success!(unsafe { door_revoke(fd) });
    });
}

#[test]
fn door_unref_delivers_the_sentinel() {
    check_unref(DOOR_UNREF, 1);
}

#[test]
fn door_unref_multi_delivers_multiple_notifications() {
    check_unref(DOOR_UNREF_MULTI, 2);
}
