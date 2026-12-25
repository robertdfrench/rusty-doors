use super::empty;
use crate::support::*;
use doors::headers::door_h;
use std::mem::MaybeUninit;
use std::ptr;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering::SeqCst};
use std::sync::OnceLock;

struct State {
    fd: AtomicI32,
    created: AtomicUsize,
    setup: AtomicUsize,
    depletion: AtomicUsize,
    private: bool,
}

// Each server runs in a fresh process. Detached threads can use the
// callback cookie until process exit, even after the test thread returns.
static STATE: OnceLock<State> = OnceLock::new();

impl State {
    fn init(private: bool) -> &'static Self {
        STATE.get_or_init(|| Self {
            fd: AtomicI32::new(-1),
            created: AtomicUsize::new(0),
            setup: AtomicUsize::new(0),
            depletion: AtomicUsize::new(0),
            private,
        })
    }
}

struct Start {
    startf: unsafe extern "C" fn(*mut libc::c_void) -> *mut libc::c_void,
    arg: *mut libc::c_void,
}

extern "C" fn start_thread(arg: *mut libc::c_void) -> *mut libc::c_void {
    let (startf, arg) = {
        let start = unsafe { Box::from_raw(arg.cast::<Start>()) };
        (start.startf, start.arg)
    };
    unsafe { startf(arg) }
}

fn spawn_thread(
    startf: unsafe extern "C" fn(*mut libc::c_void) -> *mut libc::c_void,
    arg: *mut libc::c_void,
) -> i32 {
    let start = Box::into_raw(Box::new(Start { startf, arg }));
    let mut attr = MaybeUninit::<libc::pthread_attr_t>::uninit();
    assert_success!(unsafe { libc::pthread_attr_init(attr.as_mut_ptr()) });
    let mut attr = unsafe { attr.assume_init() };
    assert_success!(unsafe {
        libc::pthread_attr_setdetachstate(
            &mut attr,
            libc::PTHREAD_CREATE_DETACHED,
        )
    });
    let mut thread = MaybeUninit::<libc::pthread_t>::uninit();
    let rc = unsafe {
        libc::pthread_create(
            thread.as_mut_ptr(),
            &attr,
            start_thread,
            start.cast(),
        )
    };
    assert_success!(unsafe { libc::pthread_attr_destroy(&mut attr) });
    if rc != 0 {
        unsafe {
            drop(Box::from_raw(start));
        }
    }
    rc
}

unsafe extern "C" fn create_thread(
    dip: *mut door_info_t,
    startf: Option<
        unsafe extern "C" fn(*mut libc::c_void) -> *mut libc::c_void,
    >,
    startfarg: *mut libc::c_void,
    crcookie: *mut libc::c_void,
) -> i32 {
    let state = unsafe { &*crcookie.cast::<State>() };
    assert!(!dip.is_null());
    assert_eq!(unsafe { (*dip).di_data }, state as *const State as u64);
    if unsafe { (*dip).di_attributes } & DOOR_DEPLETION_CB != 0 {
        state.depletion.fetch_add(1, SeqCst);
        return 0;
    }
    state.created.fetch_add(1, SeqCst);
    if spawn_thread(startf.unwrap(), startfarg) == 0 {
        1
    } else {
        -1
    }
}

unsafe extern "C" fn setup_thread(crcookie: *mut libc::c_void) {
    let state = unsafe { &*crcookie.cast::<State>() };
    state.setup.fetch_add(1, SeqCst);
}

unsafe extern "C" fn legacy_start(
    cookie: *mut libc::c_void,
) -> *mut libc::c_void {
    let state = unsafe { &*cookie.cast::<State>() };
    if state.private {
        while state.fd.load(SeqCst) < 0 {
            std::thread::yield_now();
        }
        assert_success!(unsafe { door_bind(state.fd.load(SeqCst)) });
    }
    unsafe { door_h::door_return(ptr::null_mut(), 0, ptr::null_mut(), 0) };
    ptr::null_mut()
}

unsafe extern "C" fn legacy_create(dip: *mut door_info_t) {
    let state = STATE.get().unwrap();
    if state.created.load(SeqCst) != 0 {
        state.depletion.fetch_add(1, SeqCst);
        return;
    }
    if state.private {
        assert!(!dip.is_null());
        assert_eq!(unsafe { (*dip).di_data }, state as *const State as u64);
    } else {
        assert!(dip.is_null());
    }
    state.created.fetch_add(1, SeqCst);
    assert_success!(spawn_thread(
        legacy_start,
        state as *const State as *mut libc::c_void,
    ));
}

fn check_creator(flags: door_attr_t) {
    with_setup(
        || {
            let state = State::init(flags & DOOR_PRIVATE != 0);
            let previous = unsafe { door_server_create(Some(legacy_create)) };
            assert!(previous.is_some());
            let cookie = state as *const State as *mut libc::c_void;
            let fd = unsafe { door_h::door_create(Some(empty), cookie, flags) };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            let mut metadata = door_info_t::default();
            assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
            assert_created!(&metadata, empty, cookie, flags);
            state.fd.store(fd, SeqCst);
            serve(fd);
            assert_eq!(state.created.load(SeqCst), 1);
            let replaced = unsafe { door_server_create(previous) };
            assert_eq!(
                replaced.map(|f| f as *const () as usize),
                Some(legacy_create as *const () as usize)
            );
        },
        |fd| assert_success!(unsafe { door_h::door_call(fd, ptr::null_mut()) }),
    );
}

#[test]
fn door_server_create_installs_and_restores_the_creator() {
    check_creator(DOOR_NO_CANCEL);
}

#[test]
fn door_server_create_with_private_pool() {
    check_creator(DOOR_PRIVATE);
}

fn check_pool(flags: door_attr_t, setup: Option<door_xcreate_thrsetup_func_t>) {
    let setups = usize::from(setup.is_some());
    let depletions = usize::from(flags & DOOR_NO_DEPLETION_CB == 0);
    with_setup(
        || {
            let state = State::init(true);
            let cookie = state as *const State as *mut libc::c_void;
            let fd = unsafe {
                door_xcreate(
                    Some(empty),
                    cookie,
                    flags,
                    Some(create_thread),
                    setup,
                    cookie,
                    1,
                )
            };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            let mut metadata = door_info_t::default();
            assert_success!(unsafe { door_h::door_info(fd, &mut metadata) });
            assert_created!(
                &metadata,
                empty,
                cookie,
                flags | DOOR_PRIVATE | DOOR_PRIVCREATE,
            );
            serve(fd);
            assert_eq!(state.created.load(SeqCst), 1);
            assert_eq!(state.setup.load(SeqCst), setups);
            assert_eq!(state.depletion.load(SeqCst), depletions);
        },
        |fd| assert_success!(unsafe { door_h::door_call(fd, ptr::null_mut()) }),
    );
}

#[test]
fn door_xcreate_invokes_creation_setup_and_depletion_callbacks() {
    check_pool(0, Some(setup_thread));
}

#[test]
fn door_xcreate_accepts_a_null_setup_callback() {
    check_pool(0, None);
}

#[test]
fn door_no_depletion_cb_suppresses_further_creation() {
    check_pool(DOOR_NO_DEPLETION_CB, Some(setup_thread));
}
