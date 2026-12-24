use doors::illumos::{door_h::*, errno_h::errno, stropts_h::*};
use std::ffi::CString;
use std::fs;
use std::io::{self, Write};
use std::mem::{self, MaybeUninit};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

const BINARY: &[u8] = b"\0\x01\xffdoor\0";
const CONTENT: &[u8] = b"descriptor contents";

const PTHREAD_CANCEL_DISABLE: i32 = 0x01;
const PTHREAD_CANCEL_DEFERRED: i32 = 0x00;

extern "C" {
    fn pthread_setcancelstate(state: i32, oldstate: *mut i32) -> i32;
    fn pthread_setcanceltype(kind: i32, oldtype: *mut i32) -> i32;
}

struct State {
    mode: String,
    fd: AtomicI32,
    upstream: i32,
    file: CString,
    created: AtomicUsize,
    setup: AtomicUsize,
    depletion: AtomicUsize,
    last_fd: AtomicI32,
    key: libc::pthread_key_t,
}

fn checked(rc: i32) {
    assert_eq!(rc, 0, "{}", io::Error::last_os_error());
}

fn failed(rc: i32, expected: i32) {
    let actual = errno();
    assert_eq!(rc, -1);
    assert_eq!(actual, expected);
}

fn info(fd: i32) -> door_info_t {
    let mut result = door_info_t::default();
    checked(unsafe { door_info(fd, &mut result) });
    result
}

fn finish(data: &[u8], descriptors: &mut [door_desc_t]) -> ! {
    let rc = unsafe {
        door_return(
            data.as_ptr() as *mut libc::c_char,
            data.len(),
            descriptors.as_mut_ptr(),
            descriptors.len().try_into().unwrap(),
        )
    };
    panic!("door_return returned {rc}: {}", io::Error::last_os_error());
}

fn words(values: &[u64]) -> ! {
    let mut data = [0u8; 128];
    assert!(values.len() <= data.len() / 8);
    for (slot, value) in data.chunks_exact_mut(8).zip(values) {
        slot.copy_from_slice(&value.to_ne_bytes());
    }
    finish(&data[..values.len() * 8], &mut []);
}

fn descriptor(fd: i32, release: bool) -> door_desc_t {
    let mut result: door_desc_t = unsafe { mem::zeroed() };
    result.d_attributes =
        DOOR_DESCRIPTOR | if release { DOOR_RELEASE } else { 0 };
    result.d_data.d_desc = door_desc_t__d_data__d_desc {
        d_descriptor: fd,
        d_id: 0,
    };
    result
}

unsafe extern "C" fn serve(
    cookie: *mut libc::c_void,
    argp: *mut libc::c_char,
    arg_size: libc::size_t,
    dp: *mut door_desc_t,
    n_desc: libc::c_uint,
) {
    let state = unsafe { &*cookie.cast::<State>() };
    let data = if arg_size == 0 {
        &[][..]
    } else {
        assert!(!argp.is_null());
        unsafe { std::slice::from_raw_parts(argp.cast::<u8>(), arg_size) }
    };
    match state.mode.as_str() {
        "echo" | "limits" | "refuse" => {
            assert_eq!(n_desc, 0);
            finish(data, &mut []);
        }
        "large" => finish(&[0x5a; 16384], &mut []),
        "credentials" => {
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
        "return-error" => {
            let byte = 42u8;
            failed(
                unsafe {
                    door_return(
                        (&byte as *const u8).cast_mut().cast(),
                        1,
                        ptr::null_mut(),
                        0,
                    )
                },
                libc::E2BIG,
            );
            finish(&[], &mut []);
        }
        "input-descriptors" | "release-input" => {
            assert_eq!(n_desc, 2);
            assert!(!dp.is_null());
            for index in 0..n_desc as usize {
                let descriptor = unsafe { &*dp.add(index) };
                assert!(descriptor.d_attributes & DOOR_DESCRIPTOR != 0);
                let fd = unsafe { descriptor.d_data.d_desc.d_descriptor };
                let mut contents = [0u8; 64];
                let size = unsafe {
                    libc::pread(
                        fd,
                        contents.as_mut_ptr().cast(),
                        contents.len(),
                        0,
                    )
                };
                assert_eq!(size as usize, CONTENT.len());
                assert_eq!(&contents[..size as usize], CONTENT);
                checked(unsafe { libc::close(fd) });
            }
            finish(b"received", &mut []);
        }
        "output-descriptors" => {
            if data == b"closed?" {
                failed(
                    unsafe {
                        libc::fcntl(state.last_fd.load(SeqCst), libc::F_GETFD)
                    },
                    libc::EBADF,
                );
                finish(b"closed", &mut []);
            }
            let mut descriptors = [descriptor(-1, true), descriptor(-1, true)];
            for desc in &mut descriptors {
                let fd =
                    unsafe { libc::open(state.file.as_ptr(), libc::O_RDONLY) };
                assert!(fd >= 0);
                state.last_fd.store(fd, SeqCst);
                *desc = descriptor(fd, true);
            }
            finish(b"descriptors", &mut descriptors);
        }
        "forward-source" => {
            if data == b"descriptor" {
                let mut descriptors =
                    [descriptor(state.fd.load(SeqCst), false)];
                finish(&[], &mut descriptors);
            }
            finish(BINARY, &mut []);
        }
        "forward-broker" => {
            let mut buffer = [0u8; 512];
            let result =
                call(state.upstream, b"descriptor", &mut [], &mut buffer);
            assert_eq!(result.desc_num, 1);
            let fd = unsafe { (*result.desc_ptr).d_data.d_desc.d_descriptor };
            if result.rbuf != buffer.as_mut_ptr().cast() {
                checked(unsafe {
                    libc::munmap(result.rbuf.cast(), result.rsize)
                });
            }
            let mut descriptors = [descriptor(fd, true)];
            finish(&[], &mut descriptors);
        }
        "xcreate" | "xcreate-default" | "xcreate-fixed" | "legacy"
        | "legacy-private" => {
            let mut cancellation = -1;
            let mut cancellation_type = -1;
            checked(unsafe {
                pthread_setcancelstate(
                    PTHREAD_CANCEL_DISABLE,
                    &mut cancellation,
                )
            });
            checked(unsafe {
                pthread_setcanceltype(
                    PTHREAD_CANCEL_DEFERRED,
                    &mut cancellation_type,
                )
            });
            checked(unsafe {
                pthread_setcancelstate(cancellation, ptr::null_mut())
            });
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
        _ => panic!("unknown server mode {}", state.mode),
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

static LEGACY_STATE: AtomicUsize = AtomicUsize::new(0);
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

unsafe extern "C" fn legacy_start(
    cookie: *mut libc::c_void,
) -> *mut libc::c_void {
    let state = unsafe { &*cookie.cast::<State>() };
    if state.mode == "legacy-private" {
        while state.fd.load(SeqCst) < 0 {
            std::thread::yield_now();
        }
        checked(unsafe { door_bind(state.fd.load(SeqCst)) });
    }
    unsafe { door_return(ptr::null_mut(), 0, ptr::null_mut(), 0) };
    ptr::null_mut()
}

unsafe extern "C" fn legacy_create(dip: *mut door_info_t) {
    let state = unsafe { &*(LEGACY_STATE.load(SeqCst) as *const State) };
    if state.created.load(SeqCst) != 0 {
        state.depletion.fetch_add(1, SeqCst);
        return;
    }
    if state.mode == "legacy-private" {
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

unsafe extern "C" fn no_threads(_: *mut door_info_t) {}

fn path(root: &Path, name: &str) -> CString {
    CString::new(root.join(format!("{name}.door")).as_os_str().as_bytes())
        .unwrap()
}

fn open(root: &Path, name: &str) -> i32 {
    let path = path(root, name);
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR) };
    assert!(
        fd >= 0,
        "{}: {}",
        path.to_string_lossy(),
        io::Error::last_os_error()
    );
    fd
}

fn server(mode: &str, root: &Path, name: &str) {
    let file = root.join(format!("{name}.txt"));
    fs::write(&file, CONTENT).unwrap();
    let mut key = MaybeUninit::<libc::pthread_key_t>::uninit();
    checked(unsafe { libc::pthread_key_create(key.as_mut_ptr(), None) });
    let state = Box::new(State {
        mode: mode.into(),
        fd: AtomicI32::new(-1),
        upstream: if mode == "forward-broker" {
            open(root, "source")
        } else {
            -1
        },
        file: CString::new(file.as_os_str().as_bytes()).unwrap(),
        created: AtomicUsize::new(0),
        setup: AtomicUsize::new(0),
        depletion: AtomicUsize::new(0),
        last_fd: AtomicI32::new(-1),
        key: unsafe { key.assume_init() },
    });
    let cookie = &*state as *const State as *mut libc::c_void;
    let flags = match mode {
        "refuse" => DOOR_REFUSE_DESC,
        "legacy-private" => DOOR_PRIVATE,
        "xcreate" | "xcreate-default" => 0,
        "xcreate-fixed" => DOOR_NO_DEPLETION_CB,
        _ => DOOR_NO_CANCEL,
    };
    let previous = if mode.starts_with("legacy") {
        LEGACY_STATE.store(cookie as usize, SeqCst);
        let previous = unsafe { door_server_create(Some(legacy_create)) };
        assert!(previous.is_some());
        previous
    } else {
        None
    };
    let fd = unsafe {
        if mode.starts_with("xcreate") {
            door_xcreate(
                Some(serve),
                cookie,
                flags,
                Some(create_thread),
                if mode == "xcreate-default" {
                    None
                } else {
                    Some(setup_thread)
                },
                cookie,
                1,
            )
        } else {
            door_create(Some(serve), cookie, flags)
        }
    };
    assert!(fd >= 0, "door_create: {}", io::Error::last_os_error());
    state.fd.store(fd, SeqCst);
    if mode == "limits" {
        checked(unsafe { door_setparam(fd, DOOR_PARAM_DATA_MAX, 16) });
        checked(unsafe { door_setparam(fd, DOOR_PARAM_DATA_MIN, 2) });
        checked(unsafe { door_setparam(fd, DOOR_PARAM_DESC_MAX, 1) });
    }
    let metadata = info(fd);
    let cookie_value = metadata.di_data;
    let procedure = metadata.di_proc;
    assert_eq!(cookie_value, cookie as u64);
    assert_eq!(procedure, serve as *const () as u64);
    assert!(metadata.di_attributes & flags == flags);
    if mode.starts_with("xcreate") {
        assert!(
            metadata.di_attributes & (DOOR_PRIVATE | DOOR_PRIVCREATE)
                == DOOR_PRIVATE | DOOR_PRIVCREATE
        );
        assert_eq!(state.created.load(SeqCst), 1);
        assert_eq!(
            state.setup.load(SeqCst),
            usize::from(mode != "xcreate-default")
        );
    }
    let door_path = path(root, name);
    fs::File::create(root.join(format!("{name}.door"))).unwrap();
    checked(unsafe { fattach(fd, door_path.as_ptr()) });
    println!("READY");
    io::stdout().flush().unwrap();
    let mut command = String::new();
    let mut attached = true;
    loop {
        command.clear();
        io::stdin().read_line(&mut command).unwrap();
        match command.as_str() {
            "stop\n" => break,
            "detach\n" => {
                checked(unsafe { fdetach(door_path.as_ptr()) });
                attached = false;
                println!("DETACHED");
            }
            "attach\n" => {
                checked(unsafe { fattach(fd, door_path.as_ptr()) });
                attached = true;
                println!("ATTACHED");
            }
            _ => panic!("unknown server command {command:?}"),
        }
        io::stdout().flush().unwrap();
    }
    if attached {
        checked(unsafe { fdetach(door_path.as_ptr()) });
    }
    checked(unsafe { door_revoke(fd) });
    if previous.is_some() {
        let replaced = unsafe { door_server_create(previous) };
        assert_eq!(
            replaced.map(|f| f as *const () as usize),
            Some(legacy_create as *const () as usize)
        );
    }
    if state.upstream >= 0 {
        checked(unsafe { libc::close(state.upstream) });
    }
    io::stdout().flush().unwrap();
    std::process::exit(0);
}

fn call(
    fd: i32,
    data: &[u8],
    descriptors: &mut [door_desc_t],
    buffer: &mut [u8],
) -> door_arg_t {
    let mut arg = door_arg_t {
        data_ptr: data.as_ptr() as *mut libc::c_char,
        data_size: data.len(),
        desc_ptr: descriptors.as_mut_ptr(),
        desc_num: descriptors.len().try_into().unwrap(),
        rbuf: buffer.as_mut_ptr().cast(),
        rsize: buffer.len(),
    };
    checked(unsafe { door_call(fd, &mut arg) });
    arg
}

fn bytes(arg: &door_arg_t) -> &[u8] {
    if arg.data_size == 0 {
        &[]
    } else {
        assert!(!arg.data_ptr.is_null());
        unsafe {
            std::slice::from_raw_parts(arg.data_ptr.cast(), arg.data_size)
        }
    }
}

fn decode(arg: &door_arg_t) -> Vec<u64> {
    bytes(arg)
        .chunks_exact(8)
        .map(|word| u64::from_ne_bytes(word.try_into().unwrap()))
        .collect()
}

fn client(case: &str, root: &Path, name: &str) {
    let fd = open(root, name);
    if case == "detached-path" {
        let mut metadata = door_info_t::default();
        failed(unsafe { door_info(fd, &mut metadata) }, libc::EBADF);
        failed(unsafe { door_call(fd, ptr::null_mut()) }, libc::EBADF);
        checked(unsafe { libc::close(fd) });
        return;
    }
    let metadata = info(fd);
    assert_ne!(metadata.di_target, unsafe { libc::getpid() });
    assert_eq!(metadata.di_attributes & DOOR_LOCAL, 0);
    let mut buffer = [0u8; 1024];
    match case {
        "echo" | "held-descriptor" => {
            if case == "held-descriptor" {
                println!("OPEN");
                io::stdout().flush().unwrap();
                let mut command = String::new();
                io::stdin().read_line(&mut command).unwrap();
                assert_eq!(command, "call\n");
            }
            let arg = call(fd, BINARY, &mut [], &mut buffer);
            assert_eq!(bytes(&arg), BINARY);
            assert_eq!(arg.rbuf, buffer.as_mut_ptr().cast());
            assert!(arg.data_ptr as usize >= arg.rbuf as usize);
            assert!(
                arg.data_ptr as usize + arg.data_size
                    <= arg.rbuf as usize + arg.rsize
            );
            assert_eq!(arg.desc_num, 0);
        }
        "empty" => checked(unsafe { door_call(fd, ptr::null_mut()) }),
        "large" => {
            let arg = call(fd, &[], &mut [], &mut buffer);
            assert_ne!(arg.rbuf, buffer.as_mut_ptr().cast());
            assert!(arg.rsize >= 16384);
            assert_eq!(bytes(&arg), &[0x5a; 16384]);
            checked(unsafe { libc::munmap(arg.rbuf.cast(), arg.rsize) });
        }
        "credentials" => {
            let arg = call(fd, &[], &mut [], &mut buffer);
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
        }
        "return-error" => {
            checked(unsafe { door_call(fd, ptr::null_mut()) });
        }
        "input-descriptors" | "release-input" | "refuse" => {
            let file = CString::new(
                root.join(format!("{name}.txt")).as_os_str().as_bytes(),
            )
            .unwrap();
            let originals = [
                unsafe { libc::open(file.as_ptr(), libc::O_RDONLY) },
                unsafe { libc::open(file.as_ptr(), libc::O_RDONLY) },
            ];
            assert!(originals.iter().all(|fd| *fd >= 0));
            let mut descriptors =
                originals.map(|fd| descriptor(fd, case == "release-input"));
            if case == "refuse" {
                let mut arg = door_arg_t {
                    data_ptr: ptr::null_mut(),
                    data_size: 0,
                    desc_ptr: descriptors.as_mut_ptr(),
                    desc_num: 2,
                    rbuf: buffer.as_mut_ptr().cast(),
                    rsize: buffer.len(),
                };
                failed(unsafe { door_call(fd, &mut arg) }, libc::ENOTSUP);
            } else {
                let arg = call(fd, &[], &mut descriptors, &mut buffer);
                assert_eq!(bytes(&arg), b"received");
            }
            for original in originals {
                if case == "release-input" {
                    failed(
                        unsafe { libc::fcntl(original, libc::F_GETFD) },
                        libc::EBADF,
                    );
                } else {
                    checked(unsafe { libc::close(original) });
                }
            }
        }
        "output-descriptors" => {
            let arg = call(fd, &[], &mut [], &mut buffer);
            assert_eq!(bytes(&arg), b"descriptors");
            assert_eq!(arg.desc_num, 2);
            for index in 0..2 {
                let desc = unsafe { &*arg.desc_ptr.add(index) };
                assert!(desc.d_attributes & DOOR_DESCRIPTOR != 0);
                let received = unsafe { desc.d_data.d_desc.d_descriptor };
                let mut data = [0u8; 64];
                let size = unsafe {
                    libc::read(received, data.as_mut_ptr().cast(), data.len())
                };
                assert_eq!(size as usize, CONTENT.len());
                assert_eq!(&data[..size as usize], CONTENT);
                checked(unsafe { libc::close(received) });
            }
            let arg = call(fd, b"closed?", &mut [], &mut buffer);
            assert_eq!(bytes(&arg), b"closed");
        }
        "forward" => {
            let arg = call(fd, &[], &mut [], &mut buffer);
            assert_eq!(arg.desc_num, 1);
            let received =
                unsafe { (*arg.desc_ptr).d_data.d_desc.d_descriptor };
            let id = unsafe { (*arg.desc_ptr).d_data.d_desc.d_id };
            let received_id = info(received).di_uniquifier;
            assert_eq!(id, received_id);
            assert_ne!(info(received).di_target, metadata.di_target);
            let arg = call(received, b"echo", &mut [], &mut buffer);
            assert_eq!(bytes(&arg), BINARY);
            checked(unsafe { libc::close(received) });
        }
        "xcreate" | "xcreate-default" | "xcreate-fixed" | "legacy"
        | "legacy-private" => {
            let arg = call(fd, &[], &mut [], &mut buffer);
            let stats = decode(&arg);
            assert_eq!(stats[0], 1);
            if case.starts_with("xcreate") {
                assert_eq!(stats[1], u64::from(case != "xcreate-default"));
                assert_eq!(stats[2], u64::from(case != "xcreate-fixed"));
                assert_eq!(stats[3], u64::from(case != "xcreate-default"));
                assert_eq!(stats[4], PTHREAD_CANCEL_DISABLE as u64);
                assert_eq!(stats[5], PTHREAD_CANCEL_DEFERRED as u64);
            }
        }
        "limits" => {
            let mut max = 0;
            checked(unsafe {
                door_getparam(fd, DOOR_PARAM_DATA_MAX, &mut max)
            });
            assert_eq!(max, 16);
            for size in [2, 16] {
                let request = [42u8; 16];
                let arg = call(fd, &request[..size], &mut [], &mut buffer);
                assert_eq!(bytes(&arg), &request[..size]);
            }
            for size in [1, 17] {
                let mut request = [42u8; 17];
                let mut arg = door_arg_t {
                    data_ptr: request.as_mut_ptr().cast(),
                    data_size: size,
                    desc_ptr: ptr::null_mut(),
                    desc_num: 0,
                    rbuf: buffer.as_mut_ptr().cast(),
                    rsize: buffer.len(),
                };
                failed(unsafe { door_call(fd, &mut arg) }, libc::ENOBUFS);
            }
            let mut request = [42u8; 2];
            let mut descriptors =
                [descriptor(fd, false), descriptor(fd, false)];
            let mut arg = door_arg_t {
                data_ptr: request.as_mut_ptr().cast(),
                data_size: request.len(),
                desc_ptr: descriptors.as_mut_ptr(),
                desc_num: 2,
                rbuf: buffer.as_mut_ptr().cast(),
                rsize: buffer.len(),
            };
            failed(unsafe { door_call(fd, &mut arg) }, libc::ENFILE);
            failed(
                unsafe { door_setparam(fd, DOOR_PARAM_DATA_MAX, 32) },
                libc::EPERM,
            );
        }
        _ => panic!("unknown client {case}"),
    }
    checked(unsafe { libc::close(fd) });
}

fn worker(case: &str, root: &Path) {
    match case {
        "attachment-paths" => {
            let fd = unsafe { door_create(Some(serve), ptr::null_mut(), 0) };
            assert!(fd >= 0);
            let id = info(fd).di_uniquifier;
            for name in ["first", "second"] {
                fs::write(root.join(format!("{name}.door")), CONTENT).unwrap();
                checked(unsafe { fattach(fd, path(root, name).as_ptr()) });
            }
            for name in ["first", "second"] {
                let opened = open(root, name);
                let attached_id = info(opened).di_uniquifier;
                assert_eq!(attached_id, id);
                checked(unsafe { libc::close(opened) });
                checked(unsafe { fdetach(path(root, name).as_ptr()) });
                assert_eq!(
                    fs::read(root.join(format!("{name}.door"))).unwrap(),
                    CONTENT
                );
            }
            checked(unsafe { door_revoke(fd) });
        }
        "attachment-errors" => {
            let fd = unsafe { door_create(Some(serve), ptr::null_mut(), 0) };
            assert!(fd >= 0);
            let existing = root.join("existing.door");
            fs::write(&existing, CONTENT).unwrap();
            let existing = path(root, "existing");
            let missing = path(root, "missing");
            failed(
                unsafe { fattach(DOOR_INVAL, existing.as_ptr()) },
                libc::EBADF,
            );
            failed(unsafe { fattach(fd, missing.as_ptr()) }, libc::ENOENT);
            failed(unsafe { fdetach(missing.as_ptr()) }, libc::ENOENT);
            failed(unsafe { fdetach(existing.as_ptr()) }, libc::EINVAL);
            checked(unsafe { fattach(fd, existing.as_ptr()) });
            checked(unsafe { fdetach(existing.as_ptr()) });
            failed(unsafe { fdetach(existing.as_ptr()) }, libc::EINVAL);
            checked(unsafe { door_revoke(fd) });
        }
        "unref" | "unref-multi" => {
            let flags = if case == "unref" {
                DOOR_UNREF
            } else {
                DOOR_UNREF_MULTI
            };
            let fd = unsafe {
                door_create(Some(unreferenced), ptr::null_mut(), flags)
            };
            assert!(fd >= 0);
            for count in 1..=if case == "unref" { 1 } else { 2 } {
                let deadline = Instant::now() + Duration::from_secs(5);
                while UNREF_COUNT.load(SeqCst) < count {
                    let copy = unsafe { libc::dup(fd) };
                    assert!(copy >= 0);
                    checked(unsafe { libc::close(copy) });
                    assert!(
                        Instant::now() < deadline,
                        "unref notification {count}"
                    );
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            assert!(info(fd).di_attributes & DOOR_IS_UNREF != 0);
            checked(unsafe { door_revoke(fd) });
        }
        "info" => {
            let cookie = 0x12345678usize as *mut libc::c_void;
            let first =
                unsafe { door_create(Some(serve), cookie, DOOR_NO_CANCEL) };
            let second =
                unsafe { door_create(Some(serve), ptr::null_mut(), 0) };
            assert!(first >= 0 && second >= 0);
            let metadata = info(first);
            let pid = metadata.di_target;
            let procedure = metadata.di_proc;
            let data = metadata.di_data;
            let attributes = metadata.di_attributes;
            let id = metadata.di_uniquifier;
            assert_eq!(pid, unsafe { libc::getpid() });
            assert_eq!(procedure, serve as *const () as u64);
            assert_eq!(data, cookie as u64);
            assert_eq!(
                attributes & (DOOR_LOCAL | DOOR_NO_CANCEL),
                DOOR_LOCAL | DOOR_NO_CANCEL
            );
            let second_id = info(second).di_uniquifier;
            assert_ne!(id, second_id);
            let duplicate = unsafe { libc::dup(first) };
            assert!(duplicate >= 0);
            checked(unsafe { door_revoke(first) });
            assert!(info(duplicate).di_attributes & DOOR_REVOKED != 0);
            failed(
                unsafe { door_call(duplicate, ptr::null_mut()) },
                libc::EBADF,
            );
            checked(unsafe { libc::close(duplicate) });
            let mut metadata = door_info_t::default();
            failed(unsafe { door_info(first, &mut metadata) }, libc::EBADF);
            failed(unsafe { door_call(first, ptr::null_mut()) }, libc::EBADF);
            checked(unsafe { door_revoke(second) });
        }
        "binding" => {
            let previous = unsafe { door_server_create(Some(no_threads)) };
            let first = unsafe {
                door_create(Some(serve), ptr::null_mut(), DOOR_PRIVATE)
            };
            let second = unsafe {
                door_create(Some(serve), ptr::null_mut(), DOOR_PRIVATE)
            };
            let ordinary =
                unsafe { door_create(Some(serve), ptr::null_mut(), 0) };
            assert!(first >= 0 && second >= 0 && ordinary >= 0);
            checked(unsafe { door_bind(first) });
            let first_id = info(first).di_uniquifier;
            let binding_id = info(DOOR_QUERY).di_uniquifier;
            assert_eq!(first_id, binding_id);
            checked(unsafe { door_bind(second) });
            let second_id = info(second).di_uniquifier;
            let binding_id = info(DOOR_QUERY).di_uniquifier;
            assert_eq!(second_id, binding_id);
            checked(unsafe { door_unbind() });
            let mut metadata = door_info_t::default();
            failed(
                unsafe { door_info(DOOR_QUERY, &mut metadata) },
                libc::EBADF,
            );
            failed(unsafe { door_unbind() }, libc::EBADF);
            failed(unsafe { door_bind(ordinary) }, libc::EINVAL);
            for fd in [first, second, ordinary] {
                checked(unsafe { door_revoke(fd) });
            }
            let replaced = unsafe { door_server_create(previous) };
            assert_eq!(
                replaced.map(|f| f as *const () as usize),
                Some(no_threads as *const () as usize)
            );
        }
        "parameters" => {
            let fd = unsafe { door_create(Some(serve), ptr::null_mut(), 0) };
            assert!(fd >= 0);
            for (parameter, value) in [
                (DOOR_PARAM_DATA_MAX, 4096),
                (DOOR_PARAM_DATA_MIN, 8),
                (DOOR_PARAM_DESC_MAX, 2),
            ] {
                checked(unsafe { door_setparam(fd, parameter, value) });
                let mut result = 0;
                checked(unsafe { door_getparam(fd, parameter, &mut result) });
                assert_eq!(result, value);
            }
            let mut result = 0;
            failed(unsafe { door_getparam(fd, -1, &mut result) }, libc::EINVAL);
            failed(unsafe { door_setparam(fd, -1, 0) }, libc::EINVAL);
            failed(
                unsafe { door_setparam(fd, DOOR_PARAM_DATA_MIN, 4097) },
                libc::EINVAL,
            );
            checked(unsafe { door_revoke(fd) });
            let fd = unsafe {
                door_create(Some(serve), ptr::null_mut(), DOOR_REFUSE_DESC)
            };
            assert!(fd >= 0);
            checked(unsafe {
                door_getparam(fd, DOOR_PARAM_DESC_MAX, &mut result)
            });
            assert_eq!(result, 0);
            failed(
                unsafe { door_setparam(fd, DOOR_PARAM_DESC_MAX, 1) },
                libc::ENOTSUP,
            );
            checked(unsafe { door_revoke(fd) });
        }
        "errors" => {
            let mut metadata = door_info_t::default();
            let mut result = 0;
            let mut credential = ptr::null_mut();
            let mut old: door_cred_t = unsafe { mem::zeroed() };
            failed(
                unsafe { door_create(Some(serve), ptr::null_mut(), u32::MAX) },
                libc::EINVAL,
            );
            failed(
                unsafe { door_call(DOOR_INVAL, ptr::null_mut()) },
                libc::EBADF,
            );
            failed(
                unsafe { door_info(DOOR_INVAL, &mut metadata) },
                libc::EBADF,
            );
            failed(unsafe { door_revoke(DOOR_INVAL) }, libc::EBADF);
            failed(unsafe { door_bind(DOOR_INVAL) }, libc::EBADF);
            failed(unsafe { door_unbind() }, libc::EBADF);
            failed(
                unsafe {
                    door_getparam(DOOR_INVAL, DOOR_PARAM_DATA_MAX, &mut result)
                },
                libc::EBADF,
            );
            failed(
                unsafe { door_setparam(DOOR_INVAL, DOOR_PARAM_DATA_MAX, 0) },
                libc::EBADF,
            );
            failed(unsafe { door_ucred(&mut credential) }, libc::EINVAL);
            assert!(credential.is_null());
            failed(unsafe { door_cred(&mut old) }, libc::EINVAL);
            failed(
                unsafe {
                    door_xcreate(
                        Some(serve),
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
            failed(
                unsafe {
                    door_xcreate(
                        Some(serve),
                        ptr::null_mut(),
                        0,
                        Some(create_thread),
                        None,
                        ptr::null_mut(),
                        0,
                    )
                },
                libc::EINVAL,
            );
        }
        _ => panic!("unknown worker {case}"),
    }
}

pub fn run() {
    let role = std::env::var("DOORS_TEST_ROLE").unwrap();
    let case = std::env::var("DOORS_TEST_CASE").unwrap();
    let root = std::env::var_os("DOORS_TEST_ROOT").unwrap();
    let name = std::env::var("DOORS_TEST_NAME").unwrap();
    let root = Path::new(&root);
    match role.as_str() {
        "server" => server(&case, root, &name),
        "client" => client(&case, root, &name),
        "worker" => worker(&case, root),
        _ => panic!("unknown role {role}"),
    }
}
