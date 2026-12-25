mod support;

use support::*;

fn main() {
    let fd = connect();
    check_echo(fd);
    checked(unsafe { libc::close(fd) });
}
