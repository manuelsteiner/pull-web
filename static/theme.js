// Applies the stored appearance before first paint (design/tokens.md).
try {
  var t = localStorage.getItem("pull.theme");
  if (t === "dark" || t === "light") document.documentElement.dataset.theme = t;
} catch (e) {}
// Motion that plays once: the sign-in drop once per tab; curves don't draw
// in again when a page comes back with back/forward.
try {
  var root = document.documentElement;
  if (location.pathname === "/login") {
    if (sessionStorage.getItem("pull.intro")) root.classList.add("intro-seen");
    else sessionStorage.setItem("pull.intro", "1");
  }
  var nav = performance.getEntriesByType && performance.getEntriesByType("navigation")[0];
  if (nav && nav.type === "back_forward") root.classList.add("no-draw");
} catch (e) {}
