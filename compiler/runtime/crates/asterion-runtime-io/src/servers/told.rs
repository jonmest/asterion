//! What a program tells the system that started it: that its first server listens, and that it stops (PRG-191). systemd
//! gives a unit with `Type=notify` a socket for that in `NOTIFY_SOCKET`, and starts what comes after the unit only then.

use std::env;
use std::ffi::OsStr;
use std::io;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{SocketAddr, UnixDatagram};
use std::sync::Once;

/// The variable with the socket.
const SOCKET: &str = "NOTIFY_SOCKET";

/// Says that the program is ready, when its first server listens.
pub fn ready() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| tell("READY=1"));
}

/// Says that the program stops.
pub fn stopping() {
    tell("STOPPING=1");
}

/// Nobody hears of a failure: the system says itself that it heard nothing.
fn tell(state: &str) {
    if let Some(socket) = env::var_os(SOCKET) {
        drop(send(&socket, state));
    }
}

/// Sends `state` to the socket with this path, or with this name after an `@`, which is in no folder.
fn send(socket: &OsStr, state: &str) -> io::Result<usize> {
    let address = match socket.as_bytes().strip_prefix(b"@") {
        Some(name) => SocketAddr::from_abstract_name(name)?,
        None => SocketAddr::from_pathname(socket)?,
    };
    let own = UnixDatagram::unbound()?;
    own.set_nonblocking(true)?;
    own.send_to_addr(state.as_bytes(), &address)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::io;
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixDatagram};
    use std::process;

    use super::send;

    // [PRG-191]
    #[test]
    fn a_state_goes_to_a_socket_with_a_name() -> io::Result<()> {
        let name = format!("asterion-told-{}", process::id());
        let socket = UnixDatagram::bind_addr(&SocketAddr::from_abstract_name(&name)?)?;
        send(OsStr::new(&format!("@{name}")), "READY=1")?;
        let mut state = [0; 32];
        let count = socket.recv(&mut state)?;
        assert_eq!(state.get(..count), Some(&b"READY=1"[..]));
        assert!(send(OsStr::new("/nowhere/socket"), "READY=1").is_err());
        Ok(())
    }
}
