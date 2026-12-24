// Connects six times to a server that takes two connections at once, asks it to stop, and only then greets it and makes a
// call on each connection. Prints what came back, each answer once: its status, and the letter.
const http2 = require("node:http2");
const net = require("node:net");
const [port, server] = process.argv.slice(2).map(Number);

const connected = () =>
  new Promise((done, failed) => {
    const socket = net.connect(port, "127.0.0.1", () => done(socket));
    socket.on("error", failed);
  });

// The message `Letter` with the text "hi", with its length before it.
const letter = Buffer.from([0, 0, 0, 0, 4, 10, 2, 104, 105]);

const called = (socket) =>
  new Promise((done, failed) => {
    const session = http2.connect("http://localhost", { createConnection: () => socket });
    session.on("error", failed);
    session.on("close", () => failed("closed without an answer"));
    const call = session.request({
      ":method": "POST",
      ":path": "/letters.v1.Post/Echo",
      "content-type": "application/grpc",
      te: "trailers",
    });
    let answer = Buffer.alloc(0);
    let status = "none";
    call.on("error", failed);
    call.on("data", (part) => (answer = Buffer.concat([answer, part])));
    call.on("trailers", (trailers) => (status = trailers["grpc-status"]));
    call.on("end", () => {
      done(`${status} ${answer.equals(letter)}`);
      session.close();
    });
    call.end(letter);
  });

(async () => {
  const sockets = await Promise.all(Array.from({ length: 6 }, connected));
  process.kill(server, "SIGTERM");
  await new Promise((done) => setTimeout(done, 30));
  const answers = await Promise.allSettled(sockets.map(called));
  console.log(...new Set(answers.map(({ value, reason }) => value ?? String(reason))));
})();
