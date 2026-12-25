mod support;

use support::*;

fn main() {
    let fd = connect();
    let mut buffer = [0u8; 1024];
    let metadata = info(fd);
    let arg = call(fd, &[], &mut [], &mut buffer);
    assert_eq!(arg.desc_num, 1);
    let received = unsafe { (*arg.desc_ptr).d_data.d_desc.d_descriptor };
    let id = unsafe { (*arg.desc_ptr).d_data.d_desc.d_id };
    let received_id = info(received).di_uniquifier;
    assert_eq!(id, received_id);
    assert_ne!(info(received).di_target, metadata.di_target);
    let arg = call(received, b"echo", &mut [], &mut buffer);
    assert_eq!(bytes(&arg), BINARY);
    checked(unsafe { libc::close(received) });
    checked(unsafe { libc::close(fd) });
}
