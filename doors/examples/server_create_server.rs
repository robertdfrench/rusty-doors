mod support;

use support::*;

#[path = "support/threads.rs"]
mod threads;

fn main() {
    let state = threads::State::new(false);
    threads::select_legacy(&state);
    let previous = unsafe { door_server_create(Some(threads::legacy_create)) };
    assert!(previous.is_some());
    let cookie = &state as *const threads::State as *mut libc::c_void;
    let fd = create(threads::report, cookie, DOOR_NO_CANCEL);
    state.fd.store(fd, SeqCst);
    run_server_with_cleanup(fd, || {
        let replaced = unsafe { door_server_create(previous) };
        assert_eq!(
            replaced.map(|f| f as *const () as usize),
            Some(threads::legacy_create as *const () as usize)
        );
    });
}
