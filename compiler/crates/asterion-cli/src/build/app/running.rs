//! The service that `asterion dev` started (PKG-30).

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::thread;
use std::time::Duration;

use crate::build::app::App;
use crate::disk;
use crate::tools::watch::Kept;

/// How long one look for the service waits.
const LOOK: Duration = Duration::from_millis(20);

/// How many looks the service may take to listen: ten seconds.
const PATIENCE: u32 = 500;

/// A service that runs.
pub(crate) struct Running {
    service: Kept,
    /// Where the service listens.
    pub(crate) address: SocketAddr,
}

/// How the start of a service went.
pub(crate) enum Start {
    Listens(Running),
    /// It ended before it listened, or does not listen, for this reason.
    Failed(String),
}

impl Running {
    /// Starts `program`, the executable of the service of `app`, at a free port, and waits until it listens there.
    pub(crate) fn start(app: &App, program: &Path) -> io::Result<Start> {
        let root = disk::full_path(&app.root)?;
        let address = free_address()?;
        let mut command = Kept::command(disk::full_path(program)?.as_os_str())?;
        command
            .env(&app.address, address.to_string())
            .env(&app.files, disk::full_path(&app.page)?)
            .current_dir(root);
        let service = Kept::start(command)?;
        let mut running = Self { service, address };
        for _ in 0..PATIENCE {
            if let Some(ended) = running.ended()? {
                return Ok(Start::Failed(ended));
            }
            if TcpStream::connect_timeout(&address, LOOK).is_ok() {
                return Ok(Start::Listens(running));
            }
            thread::sleep(LOOK);
        }
        running.stop()?;
        Ok(Start::Failed(format!(
            "the service does not listen at {address}, the address in `{}`",
            app.address
        )))
    }

    /// How the service ended, if it did.
    pub(crate) fn ended(&mut self) -> io::Result<Option<String>> {
        let status = self.service.ended()?;
        Ok(status.map(|status| {
            format!(
                "the service ended with {status}: the terminal of `asterion dev` shows what it \
                 wrote. It starts again after the next change of it"
            )
        }))
    }

    /// Ends the service, and waits until it is gone.
    pub(crate) fn stop(self) -> io::Result<()> {
        self.service.stop()
    }
}

/// An address at a port that is free now.
fn free_address() -> io::Result<SocketAddr> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()
}
