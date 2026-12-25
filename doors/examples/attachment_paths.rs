mod support;

use support::*;

fn main() {
    let (root, _) = args();
    let root = root.as_path();
    let fd = unsafe { door_create(Some(empty), ptr::null_mut(), 0) };
    assert!(fd >= 0);
    let id = info(fd).di_uniquifier;
    for name in ["first", "second"] {
        fs::write(root.join(format!("{name}.door")), CONTENT).unwrap();
        checked(unsafe { fattach(fd, path(root, name).as_ptr()) });
    }
    for name in ["first", "second"] {
        let opened = open(root, name);
        let attached_id = info(opened).di_uniquifier;
        assert_eq!(attached_id, id);
        checked(unsafe { libc::close(opened) });
        checked(unsafe { fdetach(path(root, name).as_ptr()) });
        assert_eq!(
            fs::read(root.join(format!("{name}.door"))).unwrap(),
            CONTENT
        );
    }
    checked(unsafe { door_revoke(fd) });
}
