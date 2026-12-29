//! A server that a test plays: it takes connections and answers as the test says. It writes the
//! messages of the protocol by itself, so that it can also write wrong ones.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use asterion_runtime_database::{Answer, Database, Problem, Statement, Value};
use asterion_runtime_io::reactor;

use crate::address::Target;
use crate::pool::{Care, Pool, Settings};

/// The start of a message that wants a statement to be stopped.
const STOP: [u8; 4] = 80_877_102_u32.to_be_bytes();

/// The bytes of a connection, encrypted or not.
pub(super) trait Bytes: Read + Write + Send {}

impl<T: Read + Write + Send> Bytes for T {}

/// A server of a test.
pub(super) struct Actor {
    pub(super) address: SocketAddr,
    /// What it was asked, by all connections.
    pub(super) heard: Arc<Mutex<Vec<String>>>,
}

/// One connection of it, after the login.
pub(super) struct Client {
    pub(super) stream: Box<dyn Bytes>,
    /// Whether a transaction is open, as the client is told.
    status: u8,
    heard: Arc<Mutex<Vec<String>>>,
    /// Which connection it is, from 0.
    pub(super) number: usize,
}

/// What a server does with a connection, one after the other.
struct Play<S, L, A> {
    start: S,
    login: L,
    act: A,
}

impl<S, L, A> Play<S, L, A>
where
    S: Fn(&mut Client) -> io::Result<Option<()>>,
    L: Fn(&mut Client) -> io::Result<()>,
    A: Fn(&mut Client) -> io::Result<()>,
{
    fn all(&self, client: &mut Client) -> io::Result<()> {
        if (self.start)(client)?.is_some() && client.is_welcome()? {
            (self.login)(client)?;
            (self.act)(client)?;
        }
        Ok(())
    }
}

impl Actor {
    /// A server that does `act` with each connection after its login.
    pub(super) fn new(
        act: impl Fn(&mut Client) -> io::Result<()> + Send + Sync + 'static,
    ) -> Actor {
        Actor::with_login(Client::welcome, act)
    }

    /// The same with a login of its own.
    pub(super) fn with_login(
        login: impl Fn(&mut Client) -> io::Result<()> + Send + Sync + 'static,
        act: impl Fn(&mut Client) -> io::Result<()> + Send + Sync + 'static,
    ) -> Actor {
        Actor::with_start(|_| Ok(Some(())), login, act)
    }

    /// The same with what happens before, such as encryption. `None` ends the connection.
    pub(super) fn with_start(
        start: impl Fn(&mut Client) -> io::Result<Option<()>> + Send + Sync + 'static,
        login: impl Fn(&mut Client) -> io::Result<()> + Send + Sync + 'static,
        act: impl Fn(&mut Client) -> io::Result<()> + Send + Sync + 'static,
    ) -> Actor {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let actor = Actor {
            address,
            heard: Arc::clone(&heard),
        };
        let play = Arc::new(Play { start, login, act });
        thread::spawn(move || {
            for (number, stream) in listener.incoming().enumerate() {
                let stream = stream.unwrap();
                stream.set_nodelay(true).unwrap();
                let mut client = Client {
                    stream: Box::new(stream),
                    status: b'I',
                    heard: Arc::clone(&heard),
                    number,
                };
                let play = Arc::clone(&play);
                // A client that goes away ends this with an error.
                thread::spawn(move || play.all(&mut client));
            }
        });
        actor
    }

    /// The address with these words at its end.
    pub(super) fn target(&self, end: &str) -> Target {
        let address = format!(
            "postgres://ada:secret@{}/shop?sslmode=disable{end}",
            self.address
        );
        Target::read(&address).unwrap()
    }

    pub(super) fn heard(&self) -> Vec<String> {
        self.heard.lock().unwrap().clone()
    }

    /// How often it heard this.
    pub(super) fn count(&self, text: &str) -> usize {
        self.heard().iter().filter(|heard| *heard == text).count()
    }

    /// A pool with these limits in milliseconds.
    pub(super) fn pool(
        &self,
        connections: u64,
        wait: u64,
        limit: u64,
    ) -> Result<Arc<Pool>, Problem> {
        pool(settings(self.target(""), connections, wait, limit))
    }
}

/// Settings with limits in milliseconds, and a server that has only a tenth of a second to answer.
pub(super) fn settings(target: Target, connections: u64, wait: u64, limit: u64) -> Settings {
    let millis = Duration::from_millis;
    let settings = Settings::new(target, connections, millis(wait), millis(limit));
    Settings {
        care: Care {
            answer: millis(300),
            ..Care::default()
        },
        ..settings
    }
}

pub(super) fn pool(settings: Settings) -> Result<Arc<Pool>, Problem> {
    reactor::tokio().block_on(Pool::open(settings))
}

/// Runs a statement on its own.
pub(super) fn run(pool: &Arc<Pool>, text: &str, values: Vec<Value>) -> Result<Answer, Problem> {
    let mut pieces: Vec<&str> = vec![text];
    // The places stand at the end of the text, which is enough here.
    pieces.extend(values.iter().skip(1).map(|_| ", "));
    if !values.is_empty() {
        pieces.push("");
    }
    let statement = Statement::new(&pieces, values);
    reactor::tokio().block_on(Arc::clone(pool).run(statement))
}

/// A message of the server.
pub(super) fn message(kind: u8, content: &[u8]) -> Vec<u8> {
    let length = u32::try_from(content.len() + 4).unwrap();
    [&[kind], &length.to_be_bytes()[..], content].concat()
}

/// The description of columns, each with a name and the number of its type.
pub(super) fn columns(all: &[(&str, u32)]) -> Vec<u8> {
    let mut content = u16::try_from(all.len()).unwrap().to_be_bytes().to_vec();
    for (name, kind) in all {
        content.extend(name.as_bytes());
        content.extend([0; 7]);
        content.extend(kind.to_be_bytes());
        content.extend([0; 8]);
    }
    message(b'T', &content)
}

/// A row.
pub(super) fn row(values: &[Option<&[u8]>]) -> Vec<u8> {
    let mut content = u16::try_from(values.len()).unwrap().to_be_bytes().to_vec();
    for value in values {
        let length = value.map_or(-1, |value| i32::try_from(value.len()).unwrap());
        content.extend(length.to_be_bytes());
        content.extend(value.unwrap_or(&[]));
    }
    message(b'D', &content)
}

/// A failure with this code.
pub(super) fn failure(severity: &str, code: &str, text: &str) -> Vec<u8> {
    let fields = format!("S{severity}\0V{severity}\0C{code}\0M{text}\0\0");
    message(b'E', fields.as_bytes())
}

/// Says that the server waits for the next statement.
pub(super) fn ready() -> Vec<u8> {
    message(b'Z', b"I")
}

/// The whole answer to `select 7 as id` that comes with all its steps.
pub(super) fn seven() -> Vec<u8> {
    [
        message(b'1', &[]),
        message(b't', &[0, 0]),
        columns(&[("id", 23)]),
        message(b'2', &[]),
        row(&[Some(&7_i32.to_be_bytes())]),
        message(b'C', b"SELECT 1\0"),
        ready(),
    ]
    .concat()
}

impl Client {
    fn note(&self, text: &str) {
        self.heard.lock().unwrap().push(text.to_owned());
    }

    /// How often the server heard this, on all connections.
    pub(super) fn count(&self, text: &str) -> usize {
        let heard = self.heard.lock().unwrap();
        heard.iter().filter(|heard| *heard == text).count()
    }

    /// Whether the client wants a connection, and not only that a statement is stopped.
    fn is_welcome(&mut self) -> io::Result<bool> {
        let is_stop = self.content()?.starts_with(&STOP);
        self.note(if is_stop { "stop" } else { "connection" });
        Ok(!is_stop)
    }

    /// Lets the client in without a password, and does what every client asks for first: that the server notices
    /// when it is gone.
    pub(super) fn welcome(&mut self) -> io::Result<()> {
        self.say(&message(b'R', &[0; 4]))?;
        self.say(&message(b'S', b"in_hot_standby\0off\0"))?;
        self.say(&message(b'K', &[0, 0, 0, 7, 0, 0, 0, 2]))?;
        self.say(&ready())?;
        self.answer().map(drop)
    }

    pub(super) fn say(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.stream.write_all(bytes)
    }

    /// The length and the content of a message.
    pub(super) fn content(&mut self) -> io::Result<Vec<u8>> {
        let mut length = [0; 4];
        self.stream.read_exact(&mut length)?;
        let mut content = vec![0; usize::try_from(u32::from_be_bytes(length)).unwrap() - 4];
        self.stream.read_exact(&mut content)?;
        Ok(content)
    }

    /// The next message of the client.
    pub(super) fn listen(&mut self) -> io::Result<(u8, Vec<u8>)> {
        let mut kind = [0];
        self.stream.read_exact(&mut kind)?;
        Ok((kind[0], self.content()?))
    }

    /// Reads until the client waits for an answer: the kinds of its messages, and the text of the
    /// statement.
    pub(super) fn asked(&mut self) -> io::Result<(String, String)> {
        let mut kinds = String::new();
        let mut text = String::new();
        loop {
            let (kind, content) = self.listen()?;
            kinds.push(char::from(kind));
            if matches!(kind, b'P' | b'Q') {
                let content = String::from_utf8(content).unwrap();
                // The name of a statement has to be empty.
                text = content.trim_matches('\0').to_owned();
                assert!(kind == b'Q' || content.starts_with('\0'), "{content:?}");
                // Every connection begins with it, also after it was cleaned, and no test is about it.
                if !text.contains("tcp_keepalives_idle") {
                    self.note(&text);
                }
            }
            if matches!(kind, b'S' | b'H' | b'Q') {
                return Ok((kinds, text));
            }
        }
    }

    /// Answers a statement that gives nothing, or `select 7`, in one step or in two.
    pub(super) fn answer(&mut self) -> io::Result<String> {
        let (kinds, text) = self.asked()?;
        self.reply(&kinds, &text)?;
        Ok(text)
    }

    /// Answers what was asked.
    pub(super) fn reply(&mut self, kinds: &str, text: &str) -> io::Result<()> {
        match text {
            "begin" => self.status = b'T',
            "commit" | "rollback" => self.status = b'I',
            _ => {}
        }
        let ready = message(b'Z', &[self.status]);
        match kinds {
            "PDH" => {
                self.say(&message(b'1', &[]))?;
                self.say(&message(b't', &[0, 0]))?;
                self.say(&columns(&[("id", 23)]))?;
                self.asked()?;
                self.say(&message(b'2', &[]))?;
                self.say(&row(&[Some(&7_i32.to_be_bytes())]))?;
                self.say(&message(b'C', b"SELECT 1\0"))?;
                self.say(&ready)?;
            }
            "PDBES" | "PDBECS" => {
                let seven = seven();
                self.say(&seven[..seven.len() - ready.len()])?;
                self.say(&ready)?;
            }
            _ => {
                self.say(&message(b'C', b"DONE\0"))?;
                self.say(&ready)?;
            }
        }
        Ok(())
    }
}
