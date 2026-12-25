use crate::support::*;
use doors::illumos::door_h;
use std::mem::MaybeUninit;
use std::ptr;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering::SeqCst};
use std::sync::OnceLock;

const PTHREAD_CANCEL_DISABLE: i32 = 0x01;
const PTHREAD_CANCEL_DEFERRED: i32 = 0x00;

extern "C" {
    fn pthread_setcancelstate(state: i32, oldstate: *mut i32) -> i32;
    fn pthread_setcanceltype(kind: i32, oldtype: *mut i32) -> i32;
}

struct State {
    fd: AtomicI32,
    created: AtomicUsize,
    setup: AtomicUsize,
    depletion: AtomicUsize,
    key: libc::pthread_key_t,
    private: bool,
}

// Each server runs in a fresh process. Detached threads can use the
// callback cookie until process exit, even after the test thread returns.
static STATE: OnceLock<State> = OnceLock::new();

impl State {
    fn init(private: bool) -> &'static Self {
        let mut key = MaybeUninit::<libc::pthread_key_t>::uninit();
        checked(unsafe { libc::pthread_key_create(key.as_mut_ptr(), None) });
        STATE.get_or_init(|| Self {
            fd: AtomicI32::new(-1),
            created: AtomicUsize::new(0),
            setup: AtomicUsize::new(0),
            depletion: AtomicUsize::new(0),
            key: unsafe { key.assume_init() },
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
    checked(unsafe { libc::pthread_attr_init(attr.as_mut_ptr()) });
    let mut attr = unsafe { attr.assume_init() };
    checked(unsafe {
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
    checked(unsafe { libc::pthread_attr_destroy(&mut attr) });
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
    checked(unsafe {
        pthread_setcancelstate(PTHREAD_CANCEL_DISABLE, ptr::null_mut())
    });
    checked(unsafe {
        pthread_setcanceltype(PTHREAD_CANCEL_DEFERRED, ptr::null_mut())
    });
    checked(unsafe { libc::pthread_setspecific(state.key, crcookie) });
}

unsafe extern "C" fn legacy_start(
    cookie: *mut libc::c_void,
) -> *mut libc::c_void {
    let state = unsafe { &*cookie.cast::<State>() };
    if state.private {
        while state.fd.load(SeqCst) < 0 {
            std::thread::yield_now();
        }
        checked(unsafe { door_bind(state.fd.load(SeqCst)) });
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
    checked(spawn_thread(
        legacy_start,
        state as *const State as *mut libc::c_void,
    ));
}

unsafe extern "C" fn report(
    cookie: *mut libc::c_void,
    _argp: *mut libc::c_char,
    _arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    _n_desc: libc::c_uint,
) {
    let state = unsafe { &*cookie.cast::<State>() };
    let mut cancellation = -1;
    let mut cancellation_type = -1;
    checked(unsafe {
        pthread_setcancelstate(PTHREAD_CANCEL_DISABLE, &mut cancellation)
    });
    checked(unsafe {
        pthread_setcanceltype(PTHREAD_CANCEL_DEFERRED, &mut cancellation_type)
    });
    checked(unsafe { pthread_setcancelstate(cancellation, ptr::null_mut()) });
    checked(unsafe {
        pthread_setcanceltype(cancellation_type, ptr::null_mut())
    });
    let thread_setup =
        unsafe { libc::pthread_getspecific(state.key) } == cookie;
    let stats = [
        state.created.load(SeqCst) as u64,
        state.setup.load(SeqCst) as u64,
        state.depletion.load(SeqCst) as u64,
        thread_setup as u64,
        cancellation as u64,
        cancellation_type as u64,
    ];
    let rc = unsafe {
        door_h::door_return(
            stats.as_ptr().cast_mut().cast(),
            std::mem::size_of_val(&stats),
            ptr::null_mut(),
            0,
        )
    };
    panic!(
        "door_return returned {rc}: {}",
        std::io::Error::last_os_error()
    );
}

fn check_creator(flags: door_attr_t) {
    with_setup(
        || {
            let state = State::init(flags & DOOR_PRIVATE != 0);
            let previous = unsafe { door_server_create(Some(legacy_create)) };
            assert!(previous.is_some());
            let cookie = state as *const State as *mut libc::c_void;
            let fd =
                unsafe { door_h::door_create(Some(report), cookie, flags) };
            assert!(fd >= 0, "{}", std::io::Error::last_os_error());
            let mut metadata = door_info_t::default();
            checked(unsafe { door_h::door_info(fd, &mut metadata) });
            validate_created(&metadata, report, cookie, flags);
            state.fd.store(fd, SeqCst);
            serve(fd);
            let replaced = unsafe { door_server_create(previous) };
            assert_eq!(
                replaced.map(|f| f as *const () as usize),
                Some(legacy_create as *const () as usize)
            );
        },
        |fd| {
            let mut buffer = [0u8; 1024];
            let mut arg = door_arg_t {
                data_ptr: ptr::null_mut(),
                data_size: 0,
                desc_ptr: ptr::null_mut(),
                desc_num: 0,
                rbuf: buffer.as_mut_ptr().cast(),
                rsize: buffer.len(),
            };
            checked(unsafe { door_h::door_call(fd, &mut arg) });
            let stats = decode(&arg);
            assert_eq!(stats[0], 1);
        },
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
    let setups = u64::from(setup.is_some());
    let depletions = u64::from(flags & DOOR_NO_DEPLETION_CB == 0);
    with_setup(
        || {
            let state = State::init(true);
            let cookie = state as *const State as *mut libc::c_void;
            let fd = unsafe {
                door_xcreate(
                    Some(report),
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
            checked(unsafe { door_h::door_info(fd, &mut metadata) });
            validate_created(
                &metadata,
                report,
                cookie,
                flags | DOOR_PRIVATE | DOOR_PRIVCREATE,
            );
            assert_eq!(state.created.load(SeqCst), 1);
            assert_eq!(state.setup.load(SeqCst), setups as usize);
            serve(fd);
        },
        |fd| {
            let mut buffer = [0u8; 1024];
            let mut arg = door_arg_t {
                data_ptr: ptr::null_mut(),
                data_size: 0,
                desc_ptr: ptr::null_mut(),
                desc_num: 0,
                rbuf: buffer.as_mut_ptr().cast(),
                rsize: buffer.len(),
            };
            checked(unsafe { door_h::door_call(fd, &mut arg) });
            let stats = decode(&arg);
            assert_eq!(stats[0], 1);
            assert_eq!(stats[1], setups);
            assert_eq!(stats[2], depletions);
            assert_eq!(stats[3], setups);
            assert_eq!(stats[4], PTHREAD_CANCEL_DISABLE as u64);
            assert_eq!(stats[5], PTHREAD_CANCEL_DEFERRED as u64);
        },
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
