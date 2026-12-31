use std::io;
use std::net::{SocketAddr, TcpListener};
use std::time::{Duration, Instant};

// A released port can briefly be busy again on a parallel test runner.
// Retry only the independent, positive rebind check, never KoR's opener.
pub fn rebind(address: SocketAddr) -> io::Result<TcpListener> {
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        match TcpListener::bind(address) {
            Err(e) if e.kind() == io::ErrorKind::AddrInUse && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(1));
            }
            result => return result,
        }
    }
}
