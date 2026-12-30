import { run, size } from "../../shared/rounds.js";

// Handles a packet, and says which task gets it next.
function handle(task, packet, at) {
  switch (task.kind) {
    case "worker":
      task.state = (task.state * 31 + packet.value) % 1000003;
      return at + 1;
    case "handler":
      task.state++;
      return packet.work % 2 === 0 ? at + 1 : at + 2;
    default: {
      const to = at + (task.state % 4) + 1;
      task.state += packet.value % 5;
      return to;
    }
  }
}

function send(system, at, packet) {
  system.tasks[at % system.tasks.length].inbox.push(packet);
}

function step(system, at) {
  const task = system.tasks[at];
  const packet = task.inbox.shift();
  const to = handle(task, packet, at);
  if (packet.work === 0) {
    system.finished++;
    system.sum = (system.sum + task.state) % 1000003;
  } else {
    send(system, to, { work: packet.work - 1, value: task.state });
  }
}

function finished(packets) {
  const kinds = ["worker", "handler", "device"];
  const tasks = Array.from({ length: 6 }, (_, number) => ({ kind: kinds[number % 3], inbox: [], state: number }));
  const system = { tasks, finished: 0, sum: 0 };
  for (let number = 0; number < packets; number++) {
    send(system, number % 6, { work: 50 + (number % 7), value: number });
  }
  for (;;) {
    const at = system.tasks.findIndex((task) => task.inbox.length > 0);
    if (at < 0) return system;
    step(system, at);
  }
}

run(() => {
  const system = finished(size);
  return `${system.finished}/${system.sum}`;
});
