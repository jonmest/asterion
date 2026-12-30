import { run, size } from "../../shared/rounds.js";

// Node has no channels in its library. This one has place for one value, which is all that is needed here.
class Channel {
  #values = [];
  #waiting = null;

  send(value) {
    if (this.#waiting === null) {
      this.#values.push(value);
    } else {
      const wake = this.#waiting;
      this.#waiting = null;
      wake(value);
    }
  }

  async receive() {
    if (this.#values.length > 0) return this.#values.shift();
    return new Promise((resolve) => {
      this.#waiting = resolve;
    });
  }
}

async function answer(questions, answers) {
  for (;;) {
    const number = await questions.receive();
    if (number === null) return;
    answers.send(((number * 3) % 1000003) + 1);
  }
}

run(async () => {
  const questions = new Channel();
  const answers = new Channel();
  const answering = answer(questions, answers);
  let number = 1;
  for (let round = 0; round < size; round++) {
    questions.send(number);
    number = await answers.receive();
  }
  questions.send(null);
  await answering;
  return number;
});
