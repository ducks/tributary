const rooms = document.querySelectorAll(".rooms button");
const lines = [...document.querySelectorAll(".chat div")];
const scripts = [
  lines.map(line => line.lastChild.data.trim()),
  ["where’s the meetup?", "by the roundabout.", "which one?"],
  ["still there?", "back online.", "welcome back!"]
];
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
let timer;

function reveal(count = lines.length) {
  clearTimeout(timer);
  // Reserve the final wrapped height, even during replay.
  lines.forEach((line, i) => line.classList.toggle("pending", i >= count));
  if (count < lines.length) timer = setTimeout(() => reveal(count + 1), 800);
}
rooms.forEach((room, index) => {
  room.disabled = false;
  room.onclick = () => {
    rooms.forEach(button => {
      button.classList.toggle("active", button === room);
      button.setAttribute("aria-pressed", String(button === room));
    });
    lines.forEach((line, i) => {
      line.lastChild.data = " " + scripts[index][i];
    });
    reveal();
  };
});
document.querySelector("#replay").onclick = () => reveal(reduced.matches ? lines.length : 1);
reduced.addEventListener("change", () => reveal());

window.addEventListener("pagehide", () => reveal());
