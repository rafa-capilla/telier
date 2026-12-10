//! The connections between the processes of telier on this machine (the
//! host with its panels, the CLI and the other windows), and the only crate
//! that knows what they are: Unix sockets, whose address is a path in the
//! runtime folder; Windows has them too. Another system is another implementation of
//! [`Connection`] and [`Listener`] here, and nothing else changes.

mod outbox;

pub use outbox::{Keep, Outbox};

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

/// The address of the window of process `process`, where its panels and the
/// CLI reach it.
pub fn window_address(process: u32) -> PathBuf {
    system_folders::runtime_folder().join(format!("telier-{process}.sock"))
}

/// A connection to another process, both ways.
#[derive(Debug)]
pub struct Connection(UnixStream);

impl Connection {
    /// Connects to whoever listens at `address`.
    pub fn connect(address: impl AsRef<Path>) -> io::Result<Self> {
        UnixStream::connect(address).map(Self)
    }

    /// Another handle to the same connection, to read on one side and write
    /// on the other.
    pub fn try_clone(&self) -> io::Result<Self> {
        self.0.try_clone().map(Self)
    }

    /// How long a read waits before failing; `None`, forever.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.set_read_timeout(timeout)
    }
}

impl Read for Connection {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

impl Write for Connection {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Where connections come in.
#[derive(Debug)]
pub struct Listener(UnixListener);

impl Listener {
    /// Listens at `address`, taking it from an earlier listener that did not
    /// release it.
    pub fn bind(address: impl AsRef<Path>) -> io::Result<Self> {
        let _ = std::fs::remove_file(&address);
        UnixListener::bind(address).map(Self)
    }

    /// The connections, as they come in.
    pub fn incoming(&self) -> impl Iterator<Item = io::Result<Connection>> + '_ {
        self.0.incoming().map(|stream| stream.map(Connection))
    }
}

/// Frees `address`, once nobody listens at it.
pub fn release(address: impl AsRef<Path>) {
    let _ = std::fs::remove_file(address);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    #[test]
    fn a_line_goes_both_ways() {
        let address = std::env::temp_dir().join(format!("local-sockets-test-{}.sock", std::process::id()));
        let listener = Listener::bind(&address).unwrap();
        let mut client = Connection::connect(&address).unwrap();
        let server = listener.incoming().next().unwrap().unwrap();
        client.write_all(b"hello\n").unwrap();
        let mut line = String::new();
        BufReader::new(server.try_clone().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line, "hello\n");
        let mut writer = server;
        writer.write_all(b"back\n").unwrap();
        line.clear();
        BufReader::new(client).read_line(&mut line).unwrap();
        assert_eq!(line, "back\n");
        release(&address);
        assert!(!address.exists());
    }
}
