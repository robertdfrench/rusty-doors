mod support;

use support::*;

fn main() {
    let fd = connect();
    println!("OPEN");
    io::stdout().flush().unwrap();
    let mut command = String::new();
    io::stdin().read_line(&mut command).unwrap();
    assert_eq!(command, "call\n");
    check_echo(fd);
    checked(unsafe { libc::close(fd) });
}
