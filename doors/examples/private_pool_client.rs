mod support;

use support::*;

fn main() {
    let fd = connect();
    let mut buffer = [0u8; 1024];
    let arg = call(fd, &[], &mut [], &mut buffer);
    let stats = decode(&arg);
    assert_eq!(stats[0], 1);
    assert_eq!(stats[1], 1);
    assert_eq!(stats[2], 1);
    assert_eq!(stats[3], 1);
    assert_eq!(stats[4], PTHREAD_CANCEL_DISABLE as u64);
    assert_eq!(stats[5], PTHREAD_CANCEL_DEFERRED as u64);

    checked(unsafe { libc::close(fd) });
}
