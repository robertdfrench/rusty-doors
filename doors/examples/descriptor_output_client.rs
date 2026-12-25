mod support;

use support::*;

fn main() {
    let fd = connect();
    let mut buffer = [0u8; 1024];
    let arg = call(fd, &[], &mut [], &mut buffer);
    assert_eq!(bytes(&arg), b"descriptors");
    assert_eq!(arg.desc_num, 2);
    for index in 0..2 {
        let desc = unsafe { &*arg.desc_ptr.add(index) };
        assert!(desc.d_attributes & DOOR_DESCRIPTOR != 0);
        let received = unsafe { desc.d_data.d_desc.d_descriptor };
        let mut data = [0u8; 64];
        let size = unsafe {
            libc::read(received, data.as_mut_ptr().cast(), data.len())
        };
        assert_eq!(size as usize, CONTENT.len());
        assert_eq!(&data[..size as usize], CONTENT);
        checked(unsafe { libc::close(received) });
    }
    let arg = call(fd, b"closed?", &mut [], &mut buffer);
    assert_eq!(bytes(&arg), b"closed");
    checked(unsafe { libc::close(fd) });
}
