mod support;

use support::*;

fn main() {
    let fd = connect();
    let mut buffer = [0u8; 1024];
    let arg = call(fd, &[], &mut [], &mut buffer);
    assert_ne!(arg.rbuf, buffer.as_mut_ptr().cast());
    assert!(arg.rsize >= 16384);
    assert_eq!(bytes(&arg), &[0x5a; 16384]);
    checked(unsafe { libc::munmap(arg.rbuf.cast(), arg.rsize) });
    checked(unsafe { libc::close(fd) });
}
