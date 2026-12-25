#![allow(dead_code)]
use crate::support::*;

pub struct State {
    pub fd: AtomicI32,
    pub created: AtomicUsize,
    pub setup: AtomicUsize,
    pub depletion: AtomicUsize,
    pub key: libc::pthread_key_t,
    pub private: bool,
}

impl State {
    pub fn new(private: bool) -> Self {
        let mut key = MaybeUninit::<libc::pthread_key_t>::uninit();
        checked(unsafe { libc::pthread_key_create(key.as_mut_ptr(), None) });
        Self {
            fd: AtomicI32::new(-1),
            created: AtomicUsize::new(0),
            setup: AtomicUsize::new(0),
            depletion: AtomicUsize::new(0),
            key: unsafe { key.assume_init() },
            private,
        }
    }
}

pub fn select_legacy(state: &State) {
    LEGACY_STATE.store(state as *const State as usize, SeqCst);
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

pub unsafe extern "C" fn create_thread(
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

pub unsafe extern "C" fn setup_thread(crcookie: *mut libc::c_void) {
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

static LEGACY_STATE: AtomicUsize = AtomicUsize::new(0);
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
    unsafe { door_return(ptr::null_mut(), 0, ptr::null_mut(), 0) };
    ptr::null_mut()
}

pub unsafe extern "C" fn legacy_create(dip: *mut door_info_t) {
    let state = unsafe { &*(LEGACY_STATE.load(SeqCst) as *const State) };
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

pub unsafe extern "C" fn report(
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
    words(&[
        state.created.load(SeqCst) as u64,
        state.setup.load(SeqCst) as u64,
        state.depletion.load(SeqCst) as u64,
        thread_setup as u64,
        cancellation as u64,
        cancellation_type as u64,
    ]);
}
