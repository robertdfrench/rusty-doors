mod support;

use support::*;

static LAST_FD: AtomicI32 = AtomicI32::new(-1);
unsafe extern "C" fn serve(
    cookie: *mut libc::c_void,
    argp: *mut libc::c_char,
    arg_size: libc::size_t,
    _dp: *mut door_desc_t,
    _n_desc: libc::c_uint,
) {
    let data = unsafe { request(argp, arg_size) };
    if data == b"closed?" {
        failed(
            unsafe { libc::fcntl(LAST_FD.load(SeqCst), libc::F_GETFD) },
            libc::EBADF,
        );
        finish(b"closed", &mut []);
    }
    let mut descriptors = [descriptor(-1, true), descriptor(-1, true)];
    for desc in &mut descriptors {
        let fd = unsafe {
            libc::open(cookie.cast::<libc::c_char>(), libc::O_RDONLY)
        };
        assert!(fd >= 0);
        LAST_FD.store(fd, SeqCst);
        *desc = descriptor(fd, true);
    }
    finish(b"descriptors", &mut descriptors);
}

fn main() {
    let (root, name) = args();
    let file = root.join(format!("{name}.txt"));
    fs::write(&file, CONTENT).unwrap();
    let file = CString::new(file.as_os_str().as_bytes()).unwrap();
    let fd = create(serve, file.as_ptr().cast_mut().cast(), DOOR_NO_CANCEL);
    run_server(fd);
}
