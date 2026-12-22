//! The service that `asterion dev` started (PKG-30).

use std::ffi::OsStr;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use crate::build::app::App;
use crate::build::record::File;
use crate::disk;
use crate::tools::watch::{self, Current, Keyboard, Loaded, Setting};

/// How long one look for the service waits.
const LOOK: Duration = Duration::from_millis(5);

/// How many looks the service may take to listen: ten seconds.
const PATIENCE: u32 = 2000;

/// How the start of a service went.
pub(crate) enum Start {
    /// It listens at this address.
    Listens(SocketAddr),
    /// It ended before it listened, or does not listen, for this reason.
    Failed(String),
}

/// Starts `program`, the service of `app`, at a free port as the program of `current`, and waits
/// until it listens there.
pub(crate) fn start(app: &App, program: File, current: &mut Current) -> io::Result<Start> {
    let root = disk::full_path(&app.root)?;
    let address = free_address()?;
    let shown = address.to_string();
    let page = disk::full_path(&app.page)?;
    let settings = [
        Setting {
            name: &app.address,
            value: OsStr::new(&shown),
        },
        Setting {
            name: &app.files,
            value: page.as_os_str(),
        },
    ];
    let start = watch::Start {
        arguments: &[],
        variables: &settings,
        folder: Some(&root),
        keyboard: Keyboard::Nobody,
    };
    current.start(Loaded::new(program.name, program.content)?, &start)?;
    for _ in 0..PATIENCE {
        if let Some(why) = ended(current)? {
            return Ok(Start::Failed(why));
        }
        if TcpStream::connect(address).is_ok() {
            return Ok(Start::Listens(address));
        }
        thread::sleep(LOOK);
    }
    current.stop()?;
    Ok(Start::Failed(format!(
        "the service does not listen at {address}, the address in `{}`",
        app.address
    )))
}

/// How the service ended, if it did since the last look.
pub(crate) fn ended(current: &Current) -> io::Result<Option<String>> {
    Ok(current.ended()?.map(|code| {
        format!(
            "the service ended with the exit code {code}: the terminal of `asterion dev` shows \
             what it wrote. It starts again after the next change of it"
        )
    }))
}

/// An address at a port that is free now.
fn free_address() -> io::Result<SocketAddr> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()
}
