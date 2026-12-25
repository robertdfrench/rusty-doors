mod support;

use support::*;

#[path = "support/threads.rs"]
mod threads;

fn main() {
    let state = threads::State::new(true);
    let cookie = &state as *const threads::State as *mut libc::c_void;
    let fd = unsafe {
        door_xcreate(
            Some(threads::report),
            cookie,
            DOOR_NO_DEPLETION_CB,
            Some(threads::create_thread),
            Some(threads::setup_thread),
            cookie,
            1,
        )
    };
    validate_created(
        fd,
        threads::report,
        cookie,
        DOOR_NO_DEPLETION_CB | DOOR_PRIVATE | DOOR_PRIVCREATE,
    );
    assert_eq!(state.created.load(SeqCst), 1);
    assert_eq!(state.setup.load(SeqCst), 1);
    run_server(fd);
}
