mod support;

use support::*;

fn main() {
    let fd = connect();
    checked(unsafe { door_call(fd, ptr::null_mut()) });
    checked(unsafe { libc::close(fd) });
}
