mod support;

use support::*;

fn main() {
    let (root, name) = args();
    let fd = open(&root, &name);
    let mut metadata = door_info_t::default();
    failed(unsafe { door_info(fd, &mut metadata) }, libc::EBADF);
    failed(unsafe { door_call(fd, ptr::null_mut()) }, libc::EBADF);
    checked(unsafe { libc::close(fd) });
}
