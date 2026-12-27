const copy = document.querySelector("#copy");
const code = document.querySelector("code");
const feedback = document.querySelector("#status");
const label = copy.textContent;
let reset;
copy.onclick = async () => {
  clearTimeout(reset);
  try {
    await navigator.clipboard.writeText(code.textContent);
    copy.textContent = "Copied ✓";
    feedback.textContent = "Commands copied";
  } catch {
    window.getSelection().selectAllChildren(code);
    copy.textContent = "Copy selection";
    feedback.textContent = "Commands selected. Use your device’s Copy command.";
  }
  reset = setTimeout(resetCopy, 3000);
};
function resetCopy() {
  copy.textContent = label;
  feedback.textContent = "";
}
window.addEventListener("pagehide", () => {
  clearTimeout(reset);
  resetCopy();
});
