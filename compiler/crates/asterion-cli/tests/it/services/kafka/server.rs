//! A server that speaks as much of the protocol of Kafka as a program needs, in its oldest
//! versions: one topic `orders` with one partition, and groups with one member. It keeps the
//! messages, and what the groups are done with.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// The requests that the server knows, by their numbers in Kafka, and the version of each.
const KNOWN: [(i16, i16); 13] = [
    (0, 3),  // Produce
    (1, 4),  // Fetch
    (2, 2),  // ListOffsets
    (3, 4),  // Metadata
    (8, 2),  // OffsetCommit
    (9, 1),  // OffsetFetch
    (10, 1), // FindCoordinator
    (11, 4), // JoinGroup
    (12, 3), // Heartbeat
    (13, 1), // LeaveGroup
    (14, 3), // SyncGroup
    (18, 0), // ApiVersions
    (22, 0), // InitProducerId
];

/// The error `UNSUPPORTED_VERSION`.
const UNSUPPORTED: i16 = 35;

/// The error `OFFSET_OUT_OF_RANGE`.
const OFFSET_OUT_OF_RANGE: i16 = 1;

/// The error `REBALANCE_IN_PROGRESS`.
const REBALANCE_IN_PROGRESS: i16 = 27;

const TOPIC: &str = "orders";

/// A server that runs during a test.
pub(super) struct Server {
    address: SocketAddr,
    kept: Mutex<Kept>,
    has_ended: AtomicBool,
    fault: Fault,
}

/// What the server does wrong, or unlike most.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    None,
    /// It changes a letter in the second batch of messages, and leaves the checksum as it was.
    Damage,
    /// It refuses for 4 seconds to hear what is done, as in the middle of sharing out partitions.
    Refuse,
    /// It takes half a second to keep messages.
    Slow,
    /// It gives the member no partition, as if another one had it.
    Idle,
    /// The group was done with the first message long ago, and the first two were deleted since.
    Deleted,
    /// After the first message was given, it gives the partition to another member, which joins the
    /// group then.
    Move,
}

/// What the server keeps.
#[derive(Default)]
struct Kept {
    /// Batches of messages with the numbers of their first ones, as they came.
    batches: Vec<(i64, Vec<u8>)>,
    /// The number of the next message.
    next: i64,
    /// What the group is done with: the number of the first message that is not.
    done: Option<i64>,
    /// The first `done` that the server heard, and how often it refused to hear one.
    first_done: Option<i64>,
    refused: usize,
    /// How many members left the group.
    left: usize,
    step: Step,
}

/// How far a partition is on its way to another member (`Fault::Move`).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Stays,
    /// The member got messages of it, and hears that somebody else joined.
    Asked,
    /// The member joined its group again.
    Gone,
}

impl Server {
    /// Runs `test` with a server.
    pub(super) fn during(fault: Fault, test: impl FnOnce(&Server)) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server {
            address: listener.local_addr().unwrap(),
            kept: Mutex::new(Kept {
                done: (fault == Fault::Deleted).then_some(1),
                ..Kept::default()
            }),
            has_ended: AtomicBool::new(false),
            fault,
        };
        thread::scope(|scope| {
            let end = End(&server);
            let server = &server;
            scope.spawn(move || {
                let is_open = |_: &io::Result<_>| !server.has_ended.load(Ordering::Acquire);
                for stream in listener.incoming().take_while(is_open) {
                    let stream = stream.unwrap();
                    // A client that goes away ends its thread with an error.
                    scope.spawn(move || server.serve(stream).ok());
                }
            });
            test(server);
            drop(end);
        });
    }

    pub(super) fn servers(&self) -> String {
        format!("plaintext://{}", self.address)
    }

    /// The number of messages, of those that the group is done with, and of the members that left.
    pub(super) fn counts(&self) -> (i64, Option<i64>, usize) {
        let kept = self.kept.lock().unwrap();
        (kept.next, kept.done, kept.left)
    }

    /// What the group was done with when the server heard of it for the first time.
    pub(super) fn first_done(&self) -> Option<i64> {
        self.kept.lock().unwrap().first_done
    }

    /// Answers the requests of one connection in turn.
    fn serve(&self, mut stream: TcpStream) -> io::Result<()> {
        loop {
            let mut length = [0; 4];
            stream.read_exact(&mut length)?;
            let mut request = vec![0; usize::try_from(i32::from_be_bytes(length)).unwrap()];
            stream.read_exact(&mut request)?;
            let mut request = Request(&request);
            let (kind, version, id) = (request.short(), request.short(), request.int());
            request.text();
            let mut answer = Answer::default();
            answer.int(id);
            self.answer(kind, version, &mut request, &mut answer);
            let length = i32::try_from(answer.0.len()).unwrap();
            stream.write_all(&length.to_be_bytes())?;
            stream.write_all(&answer.0)?;
        }
    }

    fn answer(&self, kind: i16, version: i16, request: &mut Request<'_>, answer: &mut Answer) {
        match kind {
            0 => self.keep(request, answer),
            1 => self.fetch(request, answer),
            2 => self.list_offsets(request, answer),
            3 => self.metadata(answer),
            8 => self.commit(request, answer),
            9 => self.committed(answer),
            10 => {
                answer.int(0).short(0).short(-1);
                self.address(answer);
            }
            11 => self.join(request, answer),
            13 => {
                self.kept.lock().unwrap().left += 1;
                answer.int(0).short(0);
            }
            14 => self.sync(request, answer),
            18 => {
                answer.short(if version == 0 { 0 } else { UNSUPPORTED });
                answer.int(i32::try_from(KNOWN.len()).unwrap());
                for (kind, version) in KNOWN {
                    answer.short(kind).short(version).short(version);
                }
            }
            22 => {
                answer.int(0).short(0).long(1).short(0);
            }
            // The heartbeat of a member.
            _ => {
                let is_asked = self.kept.lock().unwrap().step == Step::Asked;
                let error = if is_asked { REBALANCE_IN_PROGRESS } else { 0 };
                answer.int(0).short(error);
            }
        }
    }

    /// The number and the address of this server.
    fn address(&self, answer: &mut Answer) {
        let port = i32::from(self.address.port());
        answer.int(1).text("127.0.0.1").int(port);
    }

    fn metadata(&self, answer: &mut Answer) {
        answer.int(0).int(1);
        self.address(answer);
        answer.short(-1).text("test").int(1);
        // One topic with one partition, whose only replica is this server.
        answer.int(1).short(0).text(TOPIC).byte(0);
        answer.int(1).short(0).int(0).int(1);
        answer.int(1).int(1).int(1).int(1);
    }

    /// Keeps a batch of messages.
    fn keep(&self, request: &mut Request<'_>, answer: &mut Answer) {
        request.text();
        // The acknowledgements that it wants, and its time limit.
        assert_eq!(request.short(), -1, "every replica has to keep a message");
        request.int();
        let mut batch = request.place(Request::bytes).to_vec();
        if self.fault == Fault::Slow {
            thread::sleep(Duration::from_millis(500));
        }
        let mut kept = self.kept.lock().unwrap();
        if self.fault == Fault::Damage && kept.batches.len() == 1 {
            let place = batch.windows(3).position(|text| text == b"100").unwrap();
            batch[place] = b'9';
        }
        let first = kept.next;
        let count = i32::from_be_bytes(batch[57..61].try_into().unwrap());
        kept.next += i64::from(count);
        kept.batches.push((first, batch));
        answer.place().short(0).long(first).long(-1).int(0);
    }

    /// Gives the messages from a number on, or none after a moment.
    fn fetch(&self, request: &mut Request<'_>, answer: &mut Answer) {
        request.take(4 + 4 + 4 + 4 + 1);
        if request.int() == 0 {
            answer.int(0).int(0);
            return;
        }
        request.text();
        request.take(4 + 4);
        let from = request.long();
        if from < self.first() {
            answer
                .int(0)
                .place()
                .short(OFFSET_OUT_OF_RANGE)
                .long(-1)
                .long(-1)
                .int(0);
            answer.bytes(&[]);
            return;
        }
        let mut kept = self.kept.lock().unwrap();
        let mut found = Vec::new();
        let ends = kept.batches.iter().skip(1).map(|(first, _)| *first);
        for ((first, batch), end) in kept.batches.iter().zip(ends.chain([kept.next])) {
            if end > from {
                found.extend_from_slice(&first.to_be_bytes());
                found.extend_from_slice(&batch[8..]);
            }
        }
        let next = kept.next;
        if self.fault == Fault::Move && !found.is_empty() && kept.step == Step::Stays {
            kept.step = Step::Asked;
        }
        drop(kept);
        if found.is_empty() {
            thread::sleep(Duration::from_millis(20));
        }
        answer.int(0).place().short(0).long(next).long(next).int(0);
        answer.bytes(&found);
    }

    /// The number of the first message that is still kept.
    fn first(&self) -> i64 {
        if self.fault == Fault::Deleted { 2 } else { 0 }
    }

    fn list_offsets(&self, request: &mut Request<'_>, answer: &mut Answer) {
        request.take(4);
        // What reads messages leaves out those of transactions that were taken back. The client also
        // asks where partitions end, to say how much there is to read, and not as such a reader.
        let is_reader = request.take(1) == [1];
        let time = request.place(Request::long);
        assert!(
            time == -2 || !is_reader,
            "without a place, a group reads from the first message"
        );
        let place = if time == -2 {
            self.first()
        } else {
            self.kept.lock().unwrap().next
        };
        answer.int(0).place().short(0).long(-1).long(place);
    }

    /// The one member of a group shares out the partitions, unless there seems to be another one.
    fn join(&self, request: &mut Request<'_>, answer: &mut Answer) {
        request.text();
        request.take(4 + 4);
        request.text();
        request.text();
        request.int();
        let (protocol, topics) = (request.text(), request.bytes());
        answer.int(0).short(0).int(1).text(&protocol);
        if self.has_no_partition() {
            answer.text("other").text("member").int(0);
        } else {
            answer.text("member").text("member");
            answer.int(1).text("member").bytes(topics);
        }
    }

    /// Whether another member has the partition.
    fn has_no_partition(&self) -> bool {
        let mut kept = self.kept.lock().unwrap();
        if kept.step == Step::Asked {
            kept.step = Step::Gone;
        }
        kept.step == Step::Gone || self.fault == Fault::Idle
    }

    fn sync(&self, request: &mut Request<'_>, answer: &mut Answer) {
        answer.int(0).short(0);
        if self.has_no_partition() {
            // The version, no topics, and no data of the user.
            answer.bytes(&[0; 2 + 4 + 4]);
            return;
        }
        request.text();
        request.int();
        request.text();
        request.text();
        request.int();
        request.text();
        answer.bytes(request.bytes());
    }

    fn commit(&self, request: &mut Request<'_>, answer: &mut Answer) {
        request.text();
        request.int();
        request.text();
        request.long();
        let done = request.place(Request::long);
        let mut kept = self.kept.lock().unwrap();
        // The program asks again every fifth of a second, so this takes 4 seconds.
        if self.fault == Fault::Refuse && kept.refused < 20 {
            kept.refused += 1;
            answer.place().short(REBALANCE_IN_PROGRESS);
            return;
        }
        kept.first_done.get_or_insert(done);
        kept.done = Some(done);
        answer.place().short(0);
    }

    fn committed(&self, answer: &mut Answer) {
        let done = self.kept.lock().unwrap().done;
        answer.place().long(done.unwrap_or(-1)).text("").short(0);
    }
}

/// Ends the server when the test ends, also by a panic.
struct End<'server>(&'server Server);

impl Drop for End<'_> {
    fn drop(&mut self) {
        self.0.has_ended.store(true, Ordering::Release);
        // The server waits for a connection, so it gets one.
        TcpStream::connect(self.0.address).ok();
    }
}

/// The rest of a request.
struct Request<'request>(&'request [u8]);

impl<'request> Request<'request> {
    fn take(&mut self, count: usize) -> &'request [u8] {
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        taken
    }

    fn short(&mut self) -> i16 {
        i16::from_be_bytes(self.take(2).try_into().unwrap())
    }

    fn int(&mut self) -> i32 {
        i32::from_be_bytes(self.take(4).try_into().unwrap())
    }

    fn long(&mut self) -> i64 {
        i64::from_be_bytes(self.take(8).try_into().unwrap())
    }

    /// A text, which is empty if there is none.
    fn text(&mut self) -> String {
        let length = usize::try_from(self.short()).unwrap_or_default();
        String::from_utf8(self.take(length).to_vec()).unwrap()
    }

    fn bytes(&mut self) -> &'request [u8] {
        let length = usize::try_from(self.int()).unwrap_or_default();
        self.take(length)
    }

    /// What `read` finds for the partition of the topic, which is all that a request asks about.
    fn place<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        assert_eq!((self.int(), self.text().as_str()), (1, TOPIC));
        assert_eq!((self.int(), self.int()), (1, 0));
        read(self)
    }
}

/// An answer that is written.
#[derive(Default)]
struct Answer(Vec<u8>);

impl Answer {
    fn byte(&mut self, value: u8) -> &mut Answer {
        self.0.push(value);
        self
    }

    fn short(&mut self, value: i16) -> &mut Answer {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }

    fn int(&mut self, value: i32) -> &mut Answer {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }

    fn long(&mut self, value: i64) -> &mut Answer {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }

    fn text(&mut self, value: &str) -> &mut Answer {
        self.short(i16::try_from(value.len()).unwrap());
        self.0.extend_from_slice(value.as_bytes());
        self
    }

    fn bytes(&mut self, value: &[u8]) -> &mut Answer {
        self.int(i32::try_from(value.len()).unwrap());
        self.0.extend_from_slice(value);
        self
    }

    /// The topic and its partition, before what is said about it.
    fn place(&mut self) -> &mut Answer {
        self.int(1).text(TOPIC).int(1).int(0)
    }
}
