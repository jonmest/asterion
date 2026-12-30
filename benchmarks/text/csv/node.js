import { numbers, run, size } from "../../shared/rounds.js";

// Node has no reader for CSV in its library, so this is one by hand.
function parsed(text) {
  const rows = [];
  let row = [];
  let at = 0;
  while (at < text.length) {
    let field = "";
    if (text[at] === '"') {
      let end = text.indexOf('"', at + 1);
      let start = at + 1;
      while (text[end + 1] === '"') {
        field += text.slice(start, end + 1);
        start = end + 2;
        end = text.indexOf('"', start);
      }
      field += text.slice(start, end);
      at = end + 1;
    } else {
      const start = at;
      while (at < text.length && text[at] !== "," && text[at] !== "\n") at++;
      field = text.slice(start, at);
    }
    row.push(field);
    if (text[at] !== ",") {
      rows.push(row);
      row = [];
    }
    at++;
  }
  return rows;
}

function read(text) {
  const [, ...rows] = parsed(text);
  return rows.map(([id, item, count, price]) => ({ id: Number(id), item, count: Number(count), price: Number(price) }));
}

function row(number) {
  const item = number % 5 === 0 ? `"cake, ${number % 10} ""big"" ones"` : `tea ${number}`;
  return `${number},${item},${number % 9},${number % 100}.5`;
}

const text = `id,item,count,price\n${numbers(size, 100000).map(row).join("\n")}\n`;
run(() => {
  const sales = read(text);
  const length = sales.reduce((sum, sale) => sum + sale.item.length, 0);
  const total = sales.reduce((sum, sale) => sum + sale.count * sale.price, 0);
  return `${length}/${total.toFixed(1)}`;
});
