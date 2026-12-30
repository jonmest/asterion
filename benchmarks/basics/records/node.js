import { run, size } from "../../shared/rounds.js";

const paid = (account, amount) => ({
  ...account,
  balance: account.balance + amount,
  payments: account.payments + 1,
  largest: Math.max(account.largest, amount),
});

function afterAll(size) {
  let account = { owner: "Ada", balance: 0, payments: 0, largest: 0, isOpen: true };
  for (let number = 0; number < size; number++) account = paid(account, number % 1000);
  return account;
}

run(() => {
  const { owner, balance, payments, largest, isOpen } = afterAll(size);
  return `${owner}/${balance}/${payments}/${largest}/${isOpen}`;
});
