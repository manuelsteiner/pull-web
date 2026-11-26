// Small progressive enhancements; every page works without them.
(function () {
  var root = document.documentElement;
  var icons = {
    auto: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M8 2 a6 6 0 0 1 0 12 Z" fill="currentColor"/></svg>',
    dark: '<svg viewBox="0 0 16 16"><path d="M13 9.5 A5.5 5.5 0 1 1 6.5 3 a4.5 4.5 0 0 0 6.5 6.5 Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>',
    light: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M8 1.5v1.6M8 12.9v1.6M1.5 8h1.6M12.9 8h1.6M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M3.4 12.6l1.1-1.1M11.5 4.5l1.1-1.1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>'
  };
  var names = { auto: "Auto", dark: "Dark", light: "Light" };
  function current() { return root.dataset.theme === "dark" || root.dataset.theme === "light" ? root.dataset.theme : "auto"; }
  function paint(btn) { var c = current(); btn.innerHTML = icons[c]; btn.setAttribute("aria-label", "Appearance: " + names[c]); }
  var btn = document.getElementById("theme");
  if (btn) {
    paint(btn);
    btn.addEventListener("click", function () {
      var next = { auto: "dark", dark: "light", light: "auto" }[current()];
      if (next === "auto") delete root.dataset.theme; else root.dataset.theme = next;
      try { if (next === "auto") localStorage.removeItem("pull.theme"); else localStorage.setItem("pull.theme", next); } catch (e) {}
      paint(btn);
    });
  }

  // Password fields: show/hide.
  document.querySelectorAll(".eye").forEach(function (b) {
    var input = document.getElementById(b.getAttribute("aria-controls"));
    if (!input) return;
    b.hidden = false;
    b.addEventListener("click", function () {
      var show = input.type === "password";
      input.type = show ? "text" : "password";
      b.setAttribute("aria-pressed", show ? "true" : "false");
      b.setAttribute("aria-label", show ? "Hide password" : "Show password");
      input.focus();
    });
    // Hide again on submit, so the browser's password manager sees a password field.
    if (input.form) input.form.addEventListener("submit", function () { input.type = "password"; });
  });

  // Upload forms: submit on choose, accept drops.
  document.querySelectorAll("form.upload").forEach(function (form) {
    var input = form.querySelector("input[type=file]");
    var zone = form.querySelector(".drop-zone");
    input.addEventListener("change", function () { if (input.files.length) { zone.querySelector("span").textContent = "Uploading…"; form.submit(); } });
    ["dragenter", "dragover"].forEach(function (ev) { zone.addEventListener(ev, function (e) { e.preventDefault(); zone.classList.add("over"); }); });
    ["dragleave", "drop"].forEach(function (ev) { zone.addEventListener(ev, function () { zone.classList.remove("over"); }); });
    zone.addEventListener("drop", function (e) {
      e.preventDefault();
      if (!e.dataTransfer.files.length) return;
      var dt = new DataTransfer();
      for (var i = 0; i < e.dataTransfer.files.length; i++) { dt.items.add(e.dataTransfer.files[i]); if (!input.multiple) break; }
      input.files = dt.files;
      input.dispatchEvent(new Event("change"));
    });
  });

  // Confirmations.
  document.querySelectorAll("form[data-confirm]").forEach(function (f) {
    f.addEventListener("submit", function (e) { if (!confirm(f.dataset.confirm)) e.preventDefault(); });
  });

  // Copy buttons.
  document.querySelectorAll("[data-copy]").forEach(function (b) {
    b.addEventListener("click", function () {
      var el = document.getElementById(b.dataset.copy);
      if (navigator.clipboard) navigator.clipboard.writeText(el.textContent).then(function () { b.textContent = "Copied"; });
    });
  });

  // Shot rows open their shot.
  document.querySelectorAll("tr[data-href]").forEach(function (tr) {
    tr.addEventListener("click", function (e) { if (e.target.closest("a")) return; location.href = tr.dataset.href; });
  });

  // Rating drops: clicking the current value clears it.
  document.querySelectorAll("fieldset.rating").forEach(function (fs) {
    function paintDrops() {
      var v = +(fs.querySelector("input:checked") || { value: 0 }).value;
      fs.querySelectorAll("label").forEach(function (l, i) { l.classList.toggle("on", i < v); });
    }
    fs.querySelectorAll("label input").forEach(function (inp) {
      inp.addEventListener("click", function () {
        if (fs.dataset.rating === inp.value) { fs.querySelector("#r0").checked = true; fs.dataset.rating = "0"; }
        else fs.dataset.rating = inp.value;
        paintDrops();
      });
    });
  });

  // Hub preview follows the form; "Play" runs the bag morph once.
  document.querySelectorAll("[data-preview]").forEach(function (inp) {
    inp.addEventListener("input", function () {
      document.querySelectorAll('[data-preview-out="' + inp.dataset.preview + '"]').forEach(function (o) { o.textContent = inp.value; });
    });
  });
  var play = document.getElementById("play");
  function run() {
    document.querySelectorAll(".hub-screen").forEach(function (s) { s.classList.remove("play"); void s.offsetWidth; s.classList.add("play"); });
  }
  if (play) { play.addEventListener("click", run); }

  // Live updates: reload the shot list when the hub uploads a shot.
  if (document.getElementById("shot-days") && window.EventSource) {
    var es = new EventSource("/events");
    es.addEventListener("shot", function () { location.reload(); });
  }
})();
