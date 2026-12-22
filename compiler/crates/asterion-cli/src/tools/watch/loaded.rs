//! An executable that another process can start, and that no folder keeps.

use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use crate::build::native;
use crate::disk;

/// A program, ready to start.
pub(crate) struct Loaded {
    name: String,
    content: Vec<u8>,
    path: PathBuf,
    /// The file in memory, which the system keeps until this is closed, or `None` if this machine
    /// does not run such a file. The program is then a temporary file.
    in_memory: Option<OwnedFd>,
}

impl Loaded {
    /// Makes the content of an executable a program with the name `name`.
    pub(crate) fn new(name: String, content: Vec<u8>) -> io::Result<Self> {
        let in_memory = native::shared_in_memory(&name, &content);
        let (in_memory, path) = match in_memory.filter(|(file, _)| native::can_run(file)) {
            Some((file, path)) => (Some(file), path),
            None => (None, disk::temporary_executable("asterion-dev", &content)?),
        };
        Ok(Self {
            name,
            content,
            path,
            in_memory,
        })
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn content(&self) -> &[u8] {
        &self.content
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Whether somebody has to remove the file once the program runs.
    pub(super) fn is_temporary(&self) -> bool {
        self.in_memory.is_none()
    }
}
