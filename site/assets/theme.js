// Run before the stylesheet so the first paint uses the saved choice.
(() => {
  const root = document.documentElement;
  const system = matchMedia("(prefers-color-scheme: dark)");
  const key = "tributary-theme";
  let choice;
  try {
    choice = localStorage.getItem(key);
  } catch { /* Storage is optional. */ }

  function apply(dark) {
    root.classList.toggle("night", dark);
    for (const meta of document.querySelectorAll('meta[name="theme-color"]')) {
      meta.content = dark ? "#05152a" : "#fff4df";
    }
    document.querySelector("#theme")?.setAttribute("aria-label",
      dark ? "Switch to Day theme" : "Switch to Night theme");
  }

  root.classList.add("js");
  if (choice !== "day" && choice !== "night") {
    system.addEventListener("change", followSystem);
    choice = null;
  }
  function followSystem() { apply(system.matches); }
  apply(choice ? choice === "night" : system.matches);
  document.addEventListener("DOMContentLoaded", () => {
    apply(root.classList.contains("night"));
    document.querySelector("#theme").onclick = () => {
      system.removeEventListener("change", followSystem);
      choice = root.classList.contains("night") ? "day" : "night";
      apply(choice === "night");
      try {
        localStorage.setItem(key, choice);
      } catch { /* Keep the manual choice for this page. */ }
    };
  });
})();
