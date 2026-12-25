mod support;

use support::*;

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
    finish(&[], &mut []);
}

fn main() {
    let fd = unsafe {
        door_create(Some(unreferenced), ptr::null_mut(), DOOR_UNREF_MULTI)
    };
    assert!(fd >= 0);
    for count in 1..=2 {
        let deadline = Instant::now() + Duration::from_secs(5);
        while UNREF_COUNT.load(SeqCst) < count {
            let copy = unsafe { libc::dup(fd) };
            assert!(copy >= 0);
            checked(unsafe { libc::close(copy) });
            assert!(Instant::now() < deadline, "unref notification {count}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    assert!(info(fd).di_attributes & DOOR_IS_UNREF != 0);
    checked(unsafe { door_revoke(fd) });
}
