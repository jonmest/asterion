//! What the server says, read from the bytes that came. The bytes can be anything: a length that no
//! message has, or a message that ends too early, is a failure, and nothing is kept for a message
//! before its bytes are there.

use std::io;

use bytes::{Bytes, BytesMut};
use fallible_iterator::FallibleIterator;
use postgres_protocol::message::backend::{DataRowBody, Message};

use super::server_error::ServerError;

/// The most bytes of a row, and of a whole answer.
pub(crate) const MOST_BYTES: usize = 256 * 1024 * 1024;

/// The most bytes of any other message. The longest ones are failures that a program raised.
const MOST_OTHER: usize = 16 * 1024 * 1024;

/// A message of the server.
pub(crate) enum Incoming {
    /// A step of the login.
    Asks(Asks),
    /// What tells the server later which statement to stop.
    Key { process: i32, secret: i32 },
    /// A setting that the client knows about.
    Setting { name: String, value: String },
    /// The types of the values of a statement, by their numbers.
    Places(Vec<u32>),
    /// The columns of an answer.
    Columns(Vec<Field>),
    /// The statement has no answer with columns.
    NoColumns,
    /// A row of an answer.
    Row(DataRowBody),
    /// The part of the answer that was asked for has ended, and there may be more.
    Paused,
    /// A statement has ended, with its name and how many rows it changed.
    Completed(String),
    /// The server refused something, or the connection ends.
    Failed(Box<ServerError>),
    /// Another program sent this text to a channel.
    Notified(String),
    /// The server waits for the next statement.
    Ready(Status),
    /// The server waits for the rows of `copy .. from stdin`.
    WantsRows,
    /// Nothing that the client has to know.
    Nothing,
}

/// What the server wants during the login.
pub(crate) enum Asks {
    /// Nothing more.
    Nothing,
    /// The password as it is.
    Password,
    /// The password in the old form, mixed with these bytes.
    Md5([u8; 4]),
    /// SCRAM in one of these ways.
    Scram(Vec<String>),
    /// The next step of SCRAM.
    ScramNext(Bytes),
    /// The proof of the server that it knows the password too.
    ScramLast(Bytes),
    /// A way that this client does not have.
    Other(&'static str),
}

/// A column of an answer, as the server describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) name: String,
    /// The number of its type.
    pub(crate) kind: u32,
}

/// Whether a transaction is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Idle,
    Open,
    /// It is open, and a statement of it failed.
    Failed,
}

/// Why bytes are not a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unreadable {
    /// They are not one of the protocol.
    Foreign,
    /// It is a row with more bytes than a program can have.
    TooLarge,
}

impl From<io::Error> for Unreadable {
    fn from(_: io::Error) -> Unreadable {
        Unreadable::Foreign
    }
}

/// Takes the next message out of the bytes that came, or `None` if it is not whole yet.
pub(crate) fn next(input: &mut BytesMut) -> Result<Option<Incoming>, Unreadable> {
    let Some((&[kind, a, b, c, d], _)) = input.split_first_chunk() else {
        return Ok(None);
    };
    let is_row = matches!(kind, b'D' | b'd');
    let most = if is_row { MOST_BYTES } else { MOST_OTHER };
    let length = usize::try_from(u32::from_be_bytes([a, b, c, d])).unwrap_or(usize::MAX);
    if length > most {
        let is_ours = is_row && i32::from_be_bytes([a, b, c, d]) > 0;
        return Err(if is_ours {
            Unreadable::TooLarge
        } else {
            Unreadable::Foreign
        });
    }
    // The library would make room for the whole message as soon as it has seen its length.
    if input.len() <= length {
        return Ok(None);
    }
    let Some(message) = Message::parse(input)? else {
        return Err(Unreadable::Foreign);
    };
    read(message).map(Some)
}

fn read(message: Message) -> Result<Incoming, Unreadable> {
    Ok(match message {
        Message::DataRow(row) => Incoming::Row(row),
        Message::RowDescription(body) => {
            let fields = body.fields().map(|field| {
                Ok(Field {
                    name: field.name().to_owned(),
                    kind: field.type_oid(),
                })
            });
            Incoming::Columns(fields.collect()?)
        }
        Message::ParameterDescription(body) => Incoming::Places(body.parameters().collect()?),
        Message::CommandComplete(body) => Incoming::Completed(body.tag()?.to_owned()),
        Message::ErrorResponse(body) => {
            Incoming::Failed(Box::new(ServerError::new(body.fields())?))
        }
        Message::ReadyForQuery(body) => Incoming::Ready(match body.status() {
            b'I' => Status::Idle,
            b'T' => Status::Open,
            b'E' => Status::Failed,
            _ => return Err(Unreadable::Foreign),
        }),
        Message::NoData => Incoming::NoColumns,
        Message::PortalSuspended => Incoming::Paused,
        Message::CopyInResponse(_) => Incoming::WantsRows,
        Message::NotificationResponse(body) => Incoming::Notified(body.message()?.to_owned()),
        Message::ParameterStatus(body) => Incoming::Setting {
            name: body.name()?.to_owned(),
            value: body.value()?.to_owned(),
        },
        Message::BackendKeyData(body) => Incoming::Key {
            process: body.process_id(),
            secret: body.secret_key(),
        },
        Message::BindComplete
        | Message::CloseComplete
        | Message::CopyData(_)
        | Message::CopyDone
        | Message::CopyOutResponse(_)
        | Message::EmptyQueryResponse
        | Message::NoticeResponse(_)
        | Message::ParseComplete => Incoming::Nothing,
        Message::AuthenticationCleartextPassword
        | Message::AuthenticationGss
        | Message::AuthenticationKerberosV5
        | Message::AuthenticationMd5Password(_)
        | Message::AuthenticationOk
        | Message::AuthenticationScmCredential
        | Message::AuthenticationSspi
        | Message::AuthenticationGssContinue(_)
        | Message::AuthenticationSasl(_)
        | Message::AuthenticationSaslContinue(_)
        | Message::AuthenticationSaslFinal(_)
        | _ => Incoming::Asks(asks(message)?),
    })
}

/// A step of the login.
fn asks(message: Message) -> Result<Asks, Unreadable> {
    Ok(match message {
        Message::AuthenticationOk => Asks::Nothing,
        Message::AuthenticationCleartextPassword => Asks::Password,
        Message::AuthenticationMd5Password(body) => Asks::Md5(body.salt()),
        Message::AuthenticationSasl(body) => Asks::Scram(
            body.mechanisms()
                .map(|name| Ok(name.to_owned()))
                .collect()?,
        ),
        Message::AuthenticationSaslContinue(body) => {
            Asks::ScramNext(Bytes::copy_from_slice(body.data()))
        }
        Message::AuthenticationSaslFinal(body) => {
            Asks::ScramLast(Bytes::copy_from_slice(body.data()))
        }
        Message::AuthenticationGss | Message::AuthenticationGssContinue(_) => Asks::Other("GSS"),
        Message::AuthenticationKerberosV5 => Asks::Other("Kerberos"),
        Message::AuthenticationSspi => Asks::Other("SSPI"),
        Message::AuthenticationScmCredential => Asks::Other("SCM"),
        Message::BackendKeyData(_)
        | Message::BindComplete
        | Message::CloseComplete
        | Message::CommandComplete(_)
        | Message::CopyData(_)
        | Message::CopyDone
        | Message::CopyInResponse(_)
        | Message::CopyOutResponse(_)
        | Message::DataRow(_)
        | Message::EmptyQueryResponse
        | Message::ErrorResponse(_)
        | Message::NoData
        | Message::NoticeResponse(_)
        | Message::NotificationResponse(_)
        | Message::ParameterDescription(_)
        | Message::ParameterStatus(_)
        | Message::ParseComplete
        | Message::PortalSuspended
        | Message::ReadyForQuery(_)
        | Message::RowDescription(_)
        | _ => return Err(Unreadable::Foreign),
    })
}

#[cfg(test)]
mod tests {
    use bytes::{BufMut, BytesMut};

    use super::{Incoming, MOST_BYTES, Status, Unreadable, next};

    /// The bytes of a message.
    fn message(kind: u8, content: &[u8]) -> BytesMut {
        let mut bytes = BytesMut::new();
        bytes.put_u8(kind);
        bytes.put_u32(u32::try_from(content.len()).unwrap() + 4);
        bytes.put_slice(content);
        bytes
    }

    fn is_foreign(mut bytes: BytesMut) -> bool {
        matches!(next(&mut bytes), Err(Unreadable::Foreign))
    }

    // [PRG-125]
    #[test]
    fn a_message_is_read_when_all_of_it_is_there() {
        let whole = message(b'C', b"INSERT 0 1\0");
        for length in 0..whole.len() {
            let mut part = BytesMut::from(&whole[..length]);
            assert!(matches!(next(&mut part), Ok(None)), "{length}");
            assert_eq!(part.len(), length);
        }
        let mut two = whole;
        two.extend_from_slice(&message(b'Z', b"T"));
        assert!(
            matches!(next(&mut two), Ok(Some(Incoming::Completed(text))) if text == "INSERT 0 1")
        );
        let ready = next(&mut two);
        assert!(matches!(ready, Ok(Some(Incoming::Ready(Status::Open)))));
        assert!(two.is_empty());
    }

    // [PRG-125]
    #[test]
    fn a_length_that_no_message_has_is_a_failure_and_takes_no_memory() {
        for length in [0_u32, 3, u32::MAX, 0x8000_0000] {
            let mut bytes = BytesMut::new();
            bytes.put_u8(b'C');
            bytes.put_u32(length);
            assert!(is_foreign(bytes), "{length}");
        }
        let mut large = BytesMut::new();
        large.put_u8(b'D');
        large.put_u32(u32::try_from(MOST_BYTES).unwrap());
        assert!(matches!(next(&mut large), Ok(None)));
        assert!(large.capacity() < 1000);
        let mut larger = BytesMut::new();
        larger.put_u8(b'D');
        larger.put_u32(u32::try_from(MOST_BYTES).unwrap() + 1);
        assert_eq!(next(&mut larger).err(), Some(Unreadable::TooLarge));
    }

    // [PRG-125]
    #[test]
    fn a_message_whose_inside_is_wrong_is_a_failure() {
        assert!(is_foreign(message(b'C', b"INSERT")));
        assert!(is_foreign(message(b'Z', b"X")));
        assert!(is_foreign(message(b'Z', b"")));
        assert!(is_foreign(message(b'T', &[0, 2, b'a', 0])));
        assert!(is_foreign(message(b't', &[0, 1, 0, 0])));
        assert!(is_foreign(message(b'E', b"SERROR")));
        assert!(is_foreign(message(b'E', b"")));
        assert!(is_foreign(message(b'R', &[0, 0, 0, 99])));
        assert!(is_foreign(message(b'?', b"")));
        assert!(is_foreign(message(b'S', b"name\0\xff\0")));
    }
}
