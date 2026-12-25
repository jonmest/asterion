// Connects six times to a server that takes two connections at once, asks it to stop, and only then greets it and makes a
// call on each connection. Prints what came back, each answer once: its status, and the letter. The server takes the
// first call of a connection for 400 ms. A call that comes later is refused, and one that only begins later finds its
// connection closed. Its client can try both again: on a slow machine that is right as well, and prints
// "refused after its time".
const http2 = require("node:http2");
const net = require("node:net");
const [port, server] = process.argv.slice(2).map(Number);

const TIME = 400;

const connected = () =>
  new Promise((done, failed) => {
    const began = Date.now();
    const socket = net.connect(port, "127.0.0.1", () => done({ socket, began }));
    socket.on("error", failed);
  });

// The message `Letter` with the text "hi", with its length before it.
const letter = Buffer.from([0, 0, 0, 0, 4, 10, 2, 104, 105]);

const called = ({ socket, began }) =>
  new Promise((done, failed) => {
    const session = http2.connect("http://localhost", { createConnection: () => socket });
    const is_late = () => Date.now() - began >= TIME;
    const began_late = is_late();
    session.on("error", failed);
    session.on("close", () => {
      if (began_late) done("refused after its time");
      else failed("closed without an answer");
    });
    const call = session.request({
      ":method": "POST",
      ":path": "/letters.v1.Post/Echo",
      "content-type": "application/grpc",
      te: "trailers",
    });
    let answer = Buffer.alloc(0);
    let status = "none";
    call.on("error", (error) => {
      const is_refused = http2.constants.NGHTTP2_REFUSED_STREAM === call.rstCode;
      if (is_refused && is_late()) done("refused after its time");
      else failed(error);
    });
    call.on("data", (part) => (answer = Buffer.concat([answer, part])));
    call.on("trailers", (trailers) => (status = trailers["grpc-status"]));
    call.on("end", () => {
      // A refused call ends as well, and its error comes after that.
      if (status === "none") return;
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
