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
    let mut descriptors = originals.map(|fd| descriptor(fd, false));
    let mut arg = door_arg_t {
        data_ptr: ptr::null_mut(),
        data_size: 0,
        desc_ptr: descriptors.as_mut_ptr(),
        desc_num: 2,
        rbuf: buffer.as_mut_ptr().cast(),
        rsize: buffer.len(),
    };
    failed(unsafe { door_call(fd, &mut arg) }, libc::ENOTSUP);
    for original in originals {
        checked(unsafe { libc::close(original) });
    }

    checked(unsafe { libc::close(fd) });
}
