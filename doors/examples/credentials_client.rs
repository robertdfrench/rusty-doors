mod support;

use support::*;

fn main() {
    let fd = connect();
    let mut buffer = [0u8; 1024];
    let metadata = info(fd);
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
    checked(unsafe { libc::close(fd) });
}
