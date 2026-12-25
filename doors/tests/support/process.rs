//! Re-run the current test once per role. Only the parent supervises peers.
//! Passing the directory as the child's working directory keeps paths local
//! without ever changing the parallel test runner's working directory.

use std::env;
use std::ffi::CString;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(15);
const ROLE: &str = "DOORS_TEST_ROLE";
static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

pub struct Scenario {
    pub root: PathBuf,
}

impl Scenario {
    pub fn new() -> Self {
        loop {
            let number = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let root = env::temp_dir()
                .join(format!("rusty-doors-{}-{number}", std::process::id()));
            match fs::DirBuilder::new().mode(0o700).create(&root) {
                Ok(()) => return Self { root },
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{}: {e}", root.display()),
            }
        }
    }

    pub fn spawn(&self, role: &str) -> Peer {
        let current = thread::current();
        let test = current.name().expect("expected a named test thread");
        let log = self.root.join(format!("{role}.log"));
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture", "--format=terse"])
            .env(ROLE, role)
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(&log).unwrap())
            .spawn()
            .unwrap_or_else(|e| panic!("{role}: {e}"));
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Peer {
            child,
            lines,
            log,
            output: String::new(),
        }
    }

    pub fn server(&self, role: &str) -> Peer {
        let mut peer = self.spawn(role);
        peer.expect("READY");
        peer
    }
}

impl Drop for Scenario {
    fn drop(&mut self) {
        // A killed server may have left its door attached.
        if let Ok(entries) = fs::read_dir(&self.root) {
            for path in entries.flatten().map(|entry| entry.path()) {
                if path.extension().and_then(|ext| ext.to_str()) != Some("door")
                {
                    continue;
                }
                if let Ok(path) = CString::new(path.as_os_str().as_bytes()) {
                    unsafe {
                        doors::illumos::stropts_h::fdetach(path.as_ptr());
                    }
                }
            }
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub struct Peer {
    child: Child,
    lines: mpsc::Receiver<String>,
    log: PathBuf,
    output: String,
}

impl Peer {
    #[track_caller]
    fn expect(&mut self, event: &str) {
        let deadline = Instant::now() + TIMEOUT;
        let expected = format!("doors: {event}");
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_else(|| {
                    panic!(
                        "{} timed out waiting for {event}",
                        self.log.display()
                    )
                });
            let line = self.lines.recv_timeout(remaining).unwrap_or_else(|e| {
                panic!("{} waiting for {event}: {e}", self.log.display())
            });
            if line.starts_with("doors: ") {
                assert_eq!(line, expected, "{}", self.log.display());
                return;
            }
            self.output.push_str(&line);
            self.output.push('\n');
        }
    }

    pub fn finish(mut self) {
        // EOF shuts down a server. Require a positive acknowledgement since
        // libtest exits successfully even when --exact matches zero tests.
        drop(self.child.stdin.take());
        self.expect("DONE");
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "{}: {status}", self.log.display());
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{} timed out",
                self.log.display()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let status = self.child.wait();
        if thread::panicking() {
            let stderr = fs::read_to_string(&self.log).unwrap_or_default();
            eprintln!(
                "{} {status:?}\n{}{stderr}",
                self.log.display(),
                self.output
            );
        }
    }
}

fn notify(event: &str) {
    // Start a fresh line even if libtest printed a partial progress line.
    println!("\ndoors: {event}");
    io::stdout().flush().unwrap();
}

pub(super) fn wait_for_shutdown() {
    notify("READY");
    // The parent holds stdin open for the lifetime of the server.
    assert_eq!(io::stdin().read_line(&mut String::new()).unwrap(), 0);
}

pub fn scenario(parent: impl FnOnce(&Scenario), child: impl FnOnce(&str)) {
    if let Ok(role) = env::var(ROLE) {
        child(&role);
        notify("DONE");
    } else {
        parent(&Scenario::new());
    }
}

pub fn isolated(test: impl FnOnce()) {
    scenario(|s| s.spawn("worker").finish(), |_| test());
}
