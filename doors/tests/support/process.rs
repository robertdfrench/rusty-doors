//! Re-run the current test once per role. Only the parent supervises peers.
//! Passing the directory as the child's working directory keeps paths local
//! without ever changing the parallel test runner's working directory.

use super::TestDirectory;
use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(15);
const ROLE: &str = "DOORS_TEST_ROLE";

enum Role {
    Server,
    Client,
    Worker,
}

impl Role {
    fn name(&self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Client => "client",
            Self::Worker => "worker",
        }
    }
}

struct Peer {
    child: Child,
    lines: mpsc::Receiver<String>,
    log: PathBuf,
    output: String,
}

impl Peer {
    fn spawn(dir: &TestDirectory, role: Role) -> Self {
        let role = role.name();
        let current = thread::current();
        let test = current.name().expect("expected a named test thread");
        let log = dir.path().join(format!("{role}.log"));
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture", "--format=terse"])
            .env(ROLE, role)
            .current_dir(dir.path())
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

    fn finish(mut self) {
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

pub(super) fn pair(server: impl FnOnce(), client: impl FnOnce()) {
    match env::var(ROLE).as_deref() {
        Ok(role) if role == Role::Server.name() => server(),
        Ok(role) if role == Role::Client.name() => client(),
        Err(env::VarError::NotPresent) => {
            let dir = TestDirectory::new();
            let mut server = Peer::spawn(&dir, Role::Server);
            server.expect("READY");
            Peer::spawn(&dir, Role::Client).finish();
            server.finish();
            return;
        }
        other => panic!("unexpected {ROLE}: {other:?}"),
    }
    notify("DONE");
}

pub fn isolated(test: impl FnOnce()) {
    match env::var(ROLE).as_deref() {
        Ok(role) if role == Role::Worker.name() => {
            test();
            notify("DONE");
        }
        Err(env::VarError::NotPresent) => {
            let dir = TestDirectory::new();
            Peer::spawn(&dir, Role::Worker).finish();
        }
        other => panic!("unexpected {ROLE}: {other:?}"),
    }
}
