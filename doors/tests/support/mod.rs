mod process;
mod raw;

pub use process::{isolated, notify, scenario, Scenario};
pub use raw::*;
use std::fs;
use std::io;
use std::path::Path;
use std::ptr;

pub fn with_server(
    procedure: door_server_procedure_t,
    client: impl FnOnce(i32),
) {
    with_setup(
        || serve(create(procedure, ptr::null_mut(), DOOR_NO_CANCEL)),
        client,
    );
}

pub fn with_setup(server: impl FnOnce(), client: impl FnOnce(i32)) {
    scenario(
        |s| {
            let server = s.server("server");
            s.spawn("client").finish();
            server.finish();
        },
        |role| match role {
            "server" => server(),
            "client" => {
                let fd = connect("door");
                client(fd);
                checked(unsafe { libc::close(fd) });
            }
            _ => panic!("unknown role {role}"),
        },
    );
}

pub fn serve(fd: i32) {
    serve_at(fd, "door");
}

pub fn serve_at(fd: i32, name: &str) {
    let door_path = path(Path::new("."), name);
    fs::File::create(format!("{name}.door")).unwrap();
    checked(unsafe { fattach(fd, door_path.as_ptr()) });
    notify("READY");
    assert_eq!(io::stdin().read_line(&mut String::new()).unwrap(), 0);
    checked(unsafe { fdetach(door_path.as_ptr()) });
    checked(unsafe { door_revoke(fd) });
}
