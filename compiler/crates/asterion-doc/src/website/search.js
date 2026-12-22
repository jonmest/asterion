const field = document.getElementById("search");
const list = document.getElementById("found");
const page = document.getElementById("page");
const most = 50;

// The place where all words are: 0 is the name, 1 the comment.
function rank(name, summary, words) {
  if (words.every((word) => name.includes(word))) return name.length;
  const all = `${name} ${summary}`;
  return words.every((word) => all.includes(word)) ? 1000 + name.length : undefined;
}

function show() {
  const words = field.value.toLowerCase().split(/[\s./]+/).filter((word) => word !== "");
  list.hidden = words.length === 0;
  page.hidden = !list.hidden;
  const found = names
    .map((entry) => [rank(entry[0].toLowerCase(), entry[2].toLowerCase(), words), entry])
    .filter(([place]) => place !== undefined)
    .sort(([one], [other]) => one - other);
  const lines = found.slice(0, most).map(([, [name, address, summary]]) => {
    const line = document.createElement("li");
    const link = document.createElement("a");
    link.href = document.body.dataset.root + address;
    link.textContent = name;
    const about = document.createElement("span");
    about.textContent = summary;
    line.append(link, about);
    return line;
  });
  if (lines.length === 0) lines.push("Nothing has these words.");
  list.replaceChildren(...lines);
}

field.addEventListener("input", show);
// A link to a place on the same page leaves the search.
list.addEventListener("click", () => {
  field.value = "";
  setTimeout(show);
});
document.addEventListener("keydown", (event) => {
  if (event.key === "/" && document.activeElement !== field) {
    event.preventDefault();
    field.focus();
  }
});
