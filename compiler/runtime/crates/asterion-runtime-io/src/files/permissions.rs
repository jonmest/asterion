//! Who may use a file (PRG-13): the permissions of new files, and those of private ones.

use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::sync::OnceLock;

/// The bits of the permissions that a program reads and changes.
pub(super) const PERMISSIONS: u32 = 0o777;

/// What a program asks for when it creates a file. The system takes the umask away from it.
pub(super) const NEW_FILE: u32 = 0o666;

/// Only the user of the file reads and writes it.
pub(super) const PRIVATE: u32 = 0o600;

/// Who may use a file that is opened for writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    /// Those who could before, or those who can use every new file.
    Usual,
    /// Only its user.
    Private,
    /// Those who could before, or else those who can use another file with these permissions, as far
    /// as the umask lets them.
    Like(u32),
}

/// Gives an open file these permissions, unless it has them.
pub(super) fn set(file: &File, permissions: u32) -> io::Result<()> {
    if file.metadata()?.permissions().mode() & PERMISSIONS == permissions {
        return Ok(());
    }
    file.set_permissions(Permissions::from_mode(permissions))
}

/// The permissions that the system gives a new file. The call `umask` can only read the umask by
/// changing it, which other threads would notice, so it comes from `/proc`. If it is not there, a
/// new file stays private. No program can change it while it runs, so it is read once.
///
/// `wanted` is what the program asks for.
pub(super) fn of_new_file(wanted: u32) -> u32 {
    static UMASK: OnceLock<Option<u32>> = OnceLock::new();
    let umask = *UMASK.get_or_init(|| umask_in(&fs::read("/proc/self/status").ok()?));
    match umask {
        Some(umask) => wanted & !umask,
        None => wanted & 0o700,
    }
}

/// The umask in the file `/proc/self/status`, which may have a name in it that is not UTF-8.
fn umask_in(status: &[u8]) -> Option<u32> {
    let status = String::from_utf8_lossy(status);
    let umask = status
        .lines()
        .find_map(|line| line.strip_prefix("Umask:"))?;
    u32::from_str_radix(umask.trim(), 8).ok()
}

#[cfg(test)]
mod tests {
    use super::umask_in;

    // [PRG-13]
    #[test]
    fn the_umask_is_read_whatever_the_name_of_the_program_is() {
        let status = b"Name:\tr\xc3\nUmask:\t0027\nState:\tR (running)\n";
        assert_eq!(umask_in(status), Some(0o027));
        assert_eq!(umask_in(b"Name:\tumask\nState:\tR (running)\n"), None);
        assert_eq!(umask_in(b"Umask:\tnone\n"), None);
    }
}
