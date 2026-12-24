use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(15);
static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

pub struct Peer {
    child: Child,
    lines: mpsc::Receiver<String>,
    pending: VecDeque<String>,
    output: Arc<Mutex<String>>,
    readers: Vec<thread::JoinHandle<()>>,
    name: String,
}

impl Peer {
    fn spawn(mut command: Command, name: String) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let output = Arc::new(Mutex::new(String::new()));
        let (sender, lines) = mpsc::channel();
        let mut readers = Vec::new();
        for stream in [
            Box::new(child.stdout.take().unwrap())
                as Box<dyn std::io::Read + Send>,
            Box::new(child.stderr.take().unwrap()),
        ] {
            let output = Arc::clone(&output);
            let sender = sender.clone();
            readers.push(thread::spawn(move || {
                for line in BufReader::new(stream).lines() {
                    match line {
                        Ok(line) => {
                            output
                                .lock()
                                .unwrap()
                                .push_str(&format!("{line}\n"));
                            let _ = sender.send(line);
                        }
                        Err(error) => {
                            output.lock().unwrap().push_str(&error.to_string());
                            break;
                        }
                    }
                }
            }));
        }
        Self {
            child,
            lines,
            pending: VecDeque::new(),
            output,
            readers,
            name,
        }
    }

    pub fn line(&mut self, expected: &str) {
        if let Some(index) =
            self.pending.iter().position(|line| line == expected)
        {
            self.pending.remove(index);
            return;
        }
        let deadline = Instant::now() + TIMEOUT;
        loop {
            assert!(
                Instant::now() < deadline,
                "{}: waiting for {expected:?}\n{}",
                self.name,
                self.output.lock().unwrap()
            );
            match self.lines.recv_timeout(
                deadline.saturating_duration_since(Instant::now()),
            ) {
                Ok(line) if line == expected => return,
                Ok(line) => self.pending.push_back(line),
                Err(error) => panic!(
                    "{}: waiting for {expected:?}: {error}\n{}",
                    self.name,
                    self.output.lock().unwrap()
                ),
            }
        }
    }

    fn status(&mut self) -> ExitStatus {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                while self.readers.iter().any(|reader| !reader.is_finished()) {
                    assert!(
                        Instant::now() < deadline,
                        "{}: output pipes stayed open",
                        self.name
                    );
                    thread::sleep(Duration::from_millis(10));
                }
                for reader in self.readers.drain(..) {
                    reader.join().unwrap();
                }
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "{}: timed out\n{}",
                self.name,
                self.output.lock().unwrap()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn success(&mut self) -> String {
        let status = self.status();
        let output = self.output.lock().unwrap().clone();
        assert!(status.success(), "{}: {status}\n{output}", self.name);
        output
    }

    pub fn stop(&mut self) {
        if let Some(mut input) = self.child.stdin.take() {
            let _ = input.write_all(b"stop\n");
        }
        self.success();
    }

    pub fn send(&mut self, command: &str) {
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(command.as_bytes())
            .unwrap();
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        for reader in self.readers.drain(..) {
            if reader.is_finished() {
                let _ = reader.join();
            }
        }
    }
}

pub struct Scenario {
    pub root: PathBuf,
    peers: Vec<Peer>,
}

impl Scenario {
    pub fn new() -> Self {
        loop {
            let number = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("rusty-doors-{}-{number}", std::process::id()));
            match fs::create_dir(&root) {
                Ok(()) => {
                    return Self {
                        root,
                        peers: Vec::new(),
                    }
                }
                Err(error)
                    if error.kind() == std::io::ErrorKind::AlreadyExists =>
                {
                    continue
                }
                Err(error) => panic!("{}: {error}", root.display()),
            }
        }
    }

    pub fn spawn(&mut self, role: &str, case: &str, name: &str) -> usize {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args([
            "--exact",
            "peer_process",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
            "--format=terse",
        ]);
        command
            .env("DOORS_TEST_ROLE", role)
            .env("DOORS_TEST_CASE", case)
            .env("DOORS_TEST_ROOT", &self.root)
            .env("DOORS_TEST_NAME", name);
        self.spawn_command(command, format!("{role}/{case}/{name}"))
    }

    pub fn spawn_command(&mut self, command: Command, name: String) -> usize {
        let index = self.peers.len();
        self.peers.push(Peer::spawn(command, name));
        index
    }

    pub fn peer(&mut self, index: usize) -> &mut Peer {
        &mut self.peers[index]
    }

    pub fn server(&mut self, case: &str, name: &str) -> usize {
        let index = self.spawn("server", case, name);
        self.peer(index).line("READY");
        index
    }

    pub fn client(&mut self, case: &str, name: &str) -> String {
        let index = self.spawn("client", case, name);
        self.peer(index).success()
    }

    pub fn worker(&mut self, case: &str) {
        let index = self.spawn("worker", case, "unused");
        self.peer(index).success();
    }

    pub fn compile_c(&mut self) -> PathBuf {
        let destination = self.root.join("c-peer");
        let compiler = c_compiler();
        let mut command = Command::new(compiler);
        command.args([
            "-std=gnu11",
            "-D_REENTRANT",
            "-Wall",
            "-Wextra",
            "-Werror",
        ]);
        command.arg(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/abi.c"),
        );
        command.arg("-o").arg(&destination);
        let index = self.spawn_command(command, "C compiler".into());
        self.peer(index).success();
        destination
    }
}

impl Drop for Scenario {
    fn drop(&mut self) {
        self.peers.clear();
        if let Ok(entries) = fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                if let Ok(path) = std::ffi::CString::new(
                    std::os::unix::ffi::OsStrExt::as_bytes(
                        entry.path().as_os_str(),
                    ),
                ) {
                    unsafe {
                        doors::illumos::stropts_h::fdetach(path.as_ptr());
                    }
                }
            }
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn c_compiler() -> PathBuf {
    if let Some(compiler) = std::env::var_os("CC") {
        return compiler.into();
    }
    let mut candidates: Vec<PathBuf> =
        ["cc", "gcc", "clang"].map(PathBuf::from).into();
    for parent in ["/opt", "/opt/ooce"] {
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                for compiler in ["gcc", "clang"] {
                    candidates.push(entry.path().join("bin").join(compiler));
                }
            }
        }
    }
    candidates.into_iter().find(|compiler| {
        Command::new(compiler).arg("--version")
            .stdout(Stdio::null()).stderr(Stdio::null())
            .status().is_ok_and(|status| status.success())
    }).expect("C compiler required to validate the installed illumos headers; set CC")
}
pub mod peer;
