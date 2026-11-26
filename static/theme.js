// Applies the stored appearance before first paint (design/tokens.md).
try {
  var t = localStorage.getItem("pull.theme");
  if (t === "dark" || t === "light") document.documentElement.dataset.theme = t;
} catch (e) {}
