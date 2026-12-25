mod support;

use support::*;

fn main() {
    let fd = connect();
    let mut buffer = [0u8; 1024];
    let arg = call(fd, &[], &mut [], &mut buffer);
    let stats = decode(&arg);
    assert_eq!(stats[0], 1);
    checked(unsafe { libc::close(fd) });
}
