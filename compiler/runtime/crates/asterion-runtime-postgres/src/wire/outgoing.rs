//! What the client says. All statements are without a name: the next one takes the place of the
//! last, so nothing is left on a connection that another program could get through a pooler.

use std::borrow::Cow;

use bytes::BytesMut;
use postgres_protocol::IsNull;
use postgres_protocol::message::frontend::{self, BindError, CopyData};

/// The most values of a statement.
pub(crate) const MOST_VALUES: usize = 65_535;

/// A value as it is sent.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Given<'value> {
    Null,
    /// In the text form of its type.
    Text(Cow<'value, str>),
    /// Bytes as they are.
    Bytes(&'value [u8]),
}

/// The steps of a statement. Each writes a message, or nothing of it.
pub(crate) struct Statement<'link> {
    pub(crate) out: &'link mut BytesMut,
}

impl Statement<'_> {
    /// Gives the server the text. It finds out the types of the values.
    pub(crate) fn parse(&mut self, text: &str) -> Result<(), Unwritable> {
        self.write(|out| frontend::parse("", text, [], out).is_ok())
    }

    /// Asks for the types of the values and the columns.
    pub(crate) fn describe(&mut self) -> Result<(), Unwritable> {
        self.write(|out| frontend::describe(b'S', "", out).is_ok())
    }

    /// Asks for what the server has to say so far. The statement goes on after it.
    pub(crate) fn flush(&mut self) {
        frontend::flush(self.out);
    }

    /// Gives the server the values, and says for each column whether it comes as text (0) or in its
    /// binary form (1). One number stands for all columns. `portal` is empty, or the name under
    /// which the rows wait.
    pub(crate) fn bind(
        &mut self,
        portal: &str,
        values: &[Given<'_>],
        forms: &[i16],
    ) -> Result<(), Unwritable> {
        if values.len() > MOST_VALUES {
            return Err(Unwritable);
        }
        let given = values.iter().map(|value| match value {
            Given::Null | Given::Text(_) => 0,
            Given::Bytes(_) => 1,
        });
        let write = |value: &Given<'_>, out: &mut BytesMut| {
            match value {
                Given::Null => return Ok(IsNull::Yes),
                Given::Text(text) => out.extend_from_slice(text.as_bytes()),
                Given::Bytes(bytes) => out.extend_from_slice(bytes),
            }
            Ok(IsNull::No)
        };
        self.write(|out| {
            let forms = forms.iter().copied();
            let bound: Result<(), BindError> =
                frontend::bind(portal, "", given, values, write, forms, out);
            bound.is_ok()
        })
    }

    /// Runs what was bound, up to this many rows, or all of them with 0.
    pub(crate) fn execute(&mut self, portal: &str, rows: i32) -> Result<(), Unwritable> {
        self.write(|out| frontend::execute(portal, rows, out).is_ok())
    }

    /// Lets go of the rows that wait under a name.
    pub(crate) fn close(&mut self, portal: &str) -> Result<(), Unwritable> {
        self.write(|out| frontend::close(b'P', portal, out).is_ok())
    }

    /// Sends rows of a `copy`.
    pub(crate) fn rows(&mut self, rows: &[u8]) -> Result<(), Unwritable> {
        CopyData::new(rows).map_err(|_| Unwritable)?.write(self.out);
        Ok(())
    }

    /// Says that there are no more rows.
    pub(crate) fn end_rows(&mut self) {
        frontend::copy_done(self.out);
    }

    /// Ends a `copy` for which there are no rows.
    pub(crate) fn fail(&mut self, why: &'static str) {
        // This text has no zero in it, which is all that can go wrong.
        frontend::copy_fail(why, self.out).ok();
    }

    /// Ends the statement. The server says that it is ready then, also after a failure.
    pub(crate) fn sync(&mut self) {
        frontend::sync(self.out);
    }

    /// Sends commands without values, which need no steps.
    pub(crate) fn command(&mut self, text: &str) -> Result<(), Unwritable> {
        self.write(|out| frontend::query(text, out).is_ok())
    }

    /// Writes a message, or nothing of it.
    fn write(&mut self, write: impl FnOnce(&mut BytesMut) -> bool) -> Result<(), Unwritable> {
        let before = self.out.len();
        if write(self.out) {
            Ok(())
        } else {
            self.out.truncate(before);
            Err(Unwritable)
        }
    }
}

/// A text has a zero in it, or something is longer than a message can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unwritable;

#[cfg(test)]
mod tests {
    use bytes::BytesMut;

    use super::{Given, Statement, Unwritable};

    // [PRG-125]
    #[test]
    fn a_message_that_cannot_be_written_leaves_nothing_behind() {
        let mut out = BytesMut::new();
        let mut statement = Statement { out: &mut out };
        assert_eq!(statement.parse("select 1"), Ok(()));
        assert_eq!(statement.command("select '\0'"), Err(Unwritable));
        let many: Vec<Given<'_>> = (0..65_536).map(|_| Given::Null).collect();
        assert_eq!(statement.bind("", &many, &[1]), Err(Unwritable));
        // The name of the statement is empty, and it says nothing about the types.
        assert_eq!(out.as_ref(), b"P\0\0\0\x10\0select 1\0\0\0");
    }
}
