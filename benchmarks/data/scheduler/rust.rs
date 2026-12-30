use std::collections::VecDeque;

enum Kind {
    Worker,
    Handler,
    Device,
}

struct Packet {
    work: i64,
    value: i64,
}

struct Task {
    kind: Kind,
    inbox: VecDeque<Packet>,
    state: i64,
}

struct System {
    tasks: Vec<Task>,
    finished: i64,
    sum: i64,
}

fn task(number: usize) -> Task {
    let kind = match number % 3 {
        0 => Kind::Worker,
        1 => Kind::Handler,
        _ => Kind::Device,
    };
    Task {
        kind,
        inbox: VecDeque::new(),
        state: number as i64,
    }
}

impl Task {
    /// Handles a packet, and says which task gets it next.
    fn handle(&mut self, packet: &Packet, at: usize) -> usize {
        match self.kind {
            Kind::Worker => {
                self.state = (self.state * 31 + packet.value) % 1000003;
                at + 1
            }
            Kind::Handler => {
                self.state += 1;
                if packet.work % 2 == 0 { at + 1 } else { at + 2 }
            }
            Kind::Device => {
                let to = at + (self.state % 4) as usize + 1;
                self.state += packet.value % 5;
                to
            }
        }
    }
}

impl System {
    fn send(&mut self, at: usize, packet: Packet) {
        let to = at % self.tasks.len();
        self.tasks[to].inbox.push_back(packet);
    }

    fn step(&mut self, at: usize) {
        let task = &mut self.tasks[at];
        let Some(packet) = task.inbox.pop_front() else {
            return;
        };
        let to = task.handle(&packet, at);
        let state = task.state;
        if packet.work == 0 {
            self.finished += 1;
            self.sum = (self.sum + state) % 1000003;
        } else {
            self.send(
                to,
                Packet {
                    work: packet.work - 1,
                    value: state,
                },
            );
        }
    }
}

fn run(packets: i64) -> System {
    let mut system = System {
        tasks: (0..6).map(task).collect(),
        finished: 0,
        sum: 0,
    };
    for number in 0..packets {
        system.send(
            (number % 6) as usize,
            Packet {
                work: 50 + number % 7,
                value: number,
            },
        );
    }
    while let Some(at) = system.tasks.iter().position(|task| !task.inbox.is_empty()) {
        system.step(at);
    }
    system
}

fn main() {
    let size = rounds::size() as i64;
    rounds::run(|| {
        let system = run(size);
        format!("{}/{}", system.finished, system.sum)
    });
}
