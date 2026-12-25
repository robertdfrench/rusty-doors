mod support;

use support::*;

fn main() {
    let fd = connect();
    let mut buffer = [0u8; 1024];
    let (root, name) = args();
    fs::write(root.join(format!("{name}.txt")), CONTENT).unwrap();
    let file =
        CString::new(root.join(format!("{name}.txt")).as_os_str().as_bytes())
            .unwrap();
    let originals = [
        unsafe { libc::open(file.as_ptr(), libc::O_RDONLY) },
        unsafe { libc::open(file.as_ptr(), libc::O_RDONLY) },
    ];
    assert!(originals.iter().all(|fd| *fd >= 0));
    let mut descriptors = originals.map(|fd| descriptor(fd, true));
    let arg = call(fd, &[], &mut descriptors, &mut buffer);
    assert_eq!(bytes(&arg), b"received");
    for original in originals {
        failed(unsafe { libc::fcntl(original, libc::F_GETFD) }, libc::EBADF);
    }

    checked(unsafe { libc::close(fd) });
}
