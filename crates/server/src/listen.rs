//! The server's listening socket, bound before anything is told its port.
//!
//! `BIND_PORT=0` asks the system for a free port, and the QR, the logged URL
//! and the firewall check all have to carry the one it gave. Binding first
//! also leaves no gap between choosing a port and holding it, which the e2e
//! harness relies on.

use std::io;
use std::net::{SocketAddr, TcpListener};

/// Bind `asked`. Returns the address to tell everyone (the bound one, or
/// `asked` when the bind failed) beside the socket or the reason there is
/// none, so the caller can put the failure on screen rather than exit.
pub fn listen(asked: SocketAddr) -> (SocketAddr, io::Result<TcpListener>) {
    let bound = TcpListener::bind(asked).and_then(|socket| {
        // Tokio takes over the socket and needs it non-blocking.
        socket.set_nonblocking(true)?;
        Ok((socket.local_addr()?, socket))
    });
    match bound {
        Ok((addr, socket)) => (addr, Ok(socket)),
        Err(e) => (asked, Err(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpStream};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn port_zero_reports_the_port_it_got_and_holds_it() {
        let (addr, socket) = listen((Ipv4Addr::LOCALHOST, 0).into());
        let socket = socket.expect("bind");
        assert_ne!(addr.port(), 0);
        assert_eq!(addr, socket.local_addr().unwrap());
        TcpStream::connect(addr).expect("something is listening there");
        // Non-blocking: an accept with nobody waiting returns at once. On a
        // thread, so a blocking socket fails the test rather than hanging it.
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _first = socket.accept();
            let _ = tx.send(socket.accept().map(|_| ()).map_err(|e| e.kind()));
        });
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5))
                .expect("the accept blocked"),
            Err(io::ErrorKind::WouldBlock)
        );
    }

    #[test]
    fn a_taken_port_is_an_error_that_keeps_the_address_asked_for() {
        let (held, _holder) = listen((Ipv4Addr::LOCALHOST, 0).into());
        let (addr, socket) = listen(held);
        assert_eq!(addr, held);
        assert_eq!(socket.unwrap_err().kind(), io::ErrorKind::AddrInUse);
    }
}
