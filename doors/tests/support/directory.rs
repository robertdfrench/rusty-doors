use doors::illumos::stropts_h::fdetach;
use std::env;
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) const ENDPOINT: &str = "test.door";

pub struct TestDirectory(PathBuf);

impl TestDirectory {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = env::temp_dir()
                .join(format!("rusty-doors-{}-{number}", std::process::id()));
            match fs::DirBuilder::new().mode(0o700).create(&root) {
                Ok(()) => return Self(root),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{}: {e}", root.display()),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        // A killed server may have left the door attached.
        let path = self.0.join(ENDPOINT);
        if let Ok(path) = CString::new(path.as_os_str().as_bytes()) {
            unsafe { fdetach(path.as_ptr()) };
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}
