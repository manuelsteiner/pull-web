// Small progressive enhancements; every page works without them.
(function () {
  var root = document.documentElement;
  var CHECK = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5 9.5 17 19 7"/></svg>';
  var DOWN = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M6.5 9.5 12 15l5.5-5.5"/></svg>';
  function esc(s) { return String(s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  var phone = window.matchMedia("(max-width: 599px)");

  // ---- Appearance: Auto -> Dark -> Light ----
  var icons = {
    auto: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M8 2 a6 6 0 0 1 0 12 Z" fill="currentColor"/></svg>',
    dark: '<svg viewBox="0 0 16 16"><path d="M13 9.5 A5.5 5.5 0 1 1 6.5 3 a4.5 4.5 0 0 0 6.5 6.5 Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>',
    light: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M8 1.5v1.6M8 12.9v1.6M1.5 8h1.6M12.9 8h1.6M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M3.4 12.6l1.1-1.1M11.5 4.5l1.1-1.1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>'
  };
  var names = { auto: "Auto", dark: "Dark", light: "Light" };
  function current() { return root.dataset.theme === "dark" || root.dataset.theme === "light" ? root.dataset.theme : "auto"; }
  function paint(btn) { var c = current(); btn.innerHTML = icons[c]; btn.setAttribute("aria-label", "Appearance: " + names[c]); btn.title = "Appearance: " + names[c]; }
  var themeBtn = document.getElementById("theme");
  if (themeBtn) {
    paint(themeBtn);
    themeBtn.addEventListener("click", function () {
      var next = { auto: "dark", dark: "light", light: "auto" }[current()];
      if (next === "auto") delete root.dataset.theme; else root.dataset.theme = next;
      try { if (next === "auto") localStorage.removeItem("pull.theme"); else localStorage.setItem("pull.theme", next); } catch (e) {}
      paint(themeBtn);
    });
  }

  // ---- Phone navigation: hide while scrolling down, show on the way up ----
  var nav = document.querySelector(".nav");
  if (nav) {
    var lastY = window.scrollY, acc = 0;
    window.addEventListener("scroll", function () {
      if (!phone.matches) return;
      var y = window.scrollY, dy = y - lastY;
      lastY = y;
      acc = (dy > 0) === (acc > 0) ? acc + dy : dy;
      var nearEnd = window.innerHeight + y >= document.documentElement.scrollHeight - 4;
      if (y < 24 || nearEnd || acc < -24) nav.classList.remove("away");
      else if (acc > 24) nav.classList.add("away");
    }, { passive: true });
    nav.addEventListener("focusin", function () { nav.classList.remove("away"); });
  }

  // ---- Custom select: button + list (popover; a sheet on phones) ----
  document.querySelectorAll("select.pick").forEach(function (sel) {
    var label = document.querySelector('label[for="' + sel.id + '"]');
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "pick-btn";
    btn.setAttribute("aria-haspopup", "listbox");
    btn.setAttribute("aria-expanded", "false");
    if (label) { label.htmlFor = ""; label.id = label.id || sel.id + "-label"; btn.setAttribute("aria-labelledby", label.id + " " + sel.id + "-btn"); label.addEventListener("click", function () { btn.focus(); }); }
    btn.id = sel.id + "-btn";
    sel.classList.add("pick-native");
    sel.tabIndex = -1;
    sel.setAttribute("aria-hidden", "true");
    sel.after(btn);
    function opts() { return Array.prototype.slice.call(sel.options); }
    function show() {
      var o = sel.options[sel.selectedIndex];
      var s = o && o.dataset.secondary ? '<span class="s">' + esc(o.dataset.secondary) + "</span>" : "";
      btn.innerHTML = '<span class="v">' + esc(o ? o.text : "") + "</span>" + s + DOWN;
    }
    show();
    sel.addEventListener("change", show);

    var pop, list, search, scrim, active = -1, shown = [];
    function close(focusBtn) {
      if (!pop) return;
      pop.remove(); scrim.remove(); pop = null;
      btn.setAttribute("aria-expanded", "false");
      if (focusBtn) btn.focus();
    }
    function choose(i) {
      var o = shown[i];
      if (!o) return;
      if (sel.value !== o.value) {
        sel.value = o.value;
        sel.dispatchEvent(new Event("change", { bubbles: true }));
        if (sel.hasAttribute("data-autosubmit") && sel.form) sel.form.requestSubmit ? sel.form.requestSubmit() : sel.form.submit();
      }
      close(true);
    }
    function setActive(i) {
      var items = list.children;
      if (active >= 0 && items[active]) items[active].classList.remove("active");
      active = Math.max(0, Math.min(i, shown.length - 1));
      if (items[active]) { items[active].classList.add("active"); items[active].scrollIntoView({ block: "nearest" }); list.setAttribute("aria-activedescendant", items[active].id); }
    }
    function render(q) {
      q = (q || "").trim().toLowerCase();
      shown = opts().filter(function (o) { return !q || o.text.toLowerCase().indexOf(q) >= 0 || (o.dataset.secondary || "").toLowerCase().indexOf(q) >= 0 || o.value.toLowerCase().indexOf(q) >= 0; });
      list.innerHTML = "";
      shown.forEach(function (o, i) {
        var li = document.createElement("li");
        li.id = sel.id + "-o" + i;
        li.setAttribute("role", "option");
        li.setAttribute("aria-selected", o.selected ? "true" : "false");
        li.innerHTML = CHECK + '<span class="v">' + esc(o.text) + "</span>" + (o.dataset.secondary ? '<span class="s">' + esc(o.dataset.secondary) + "</span>" : "");
        li.addEventListener("click", function () { choose(i); });
        li.addEventListener("mousemove", function () { if (active !== i) setActive(i); });
        list.appendChild(li);
      });
      if (!shown.length) { var none = document.createElement("li"); none.className = "none"; none.textContent = "Nothing found"; list.appendChild(none); }
      var cur = shown.findIndex(function (o) { return o.selected; });
      active = -1;
      setActive(q ? 0 : Math.max(cur, 0));
    }
    function open() {
      scrim = document.createElement("div");
      scrim.className = "pick-scrim";
      scrim.addEventListener("click", function () { close(true); });
      pop = document.createElement("div");
      pop.className = "pick-pop";
      var many = sel.hasAttribute("data-search") && sel.options.length > 8;
      if (many) {
        var wrap = document.createElement("div");
        wrap.className = "search";
        search = document.createElement("input");
        search.type = "search";
        search.placeholder = sel.dataset.search || "Search";
        search.setAttribute("aria-label", search.placeholder);
        search.setAttribute("autocomplete", "off");
        wrap.appendChild(search);
        pop.appendChild(wrap);
        search.addEventListener("input", function () { render(search.value); });
      } else search = null;
      list = document.createElement("ul");
      list.setAttribute("role", "listbox");
      list.tabIndex = -1;
      if (label) list.setAttribute("aria-labelledby", label.id);
      pop.appendChild(list);
      document.body.appendChild(scrim);
      document.body.appendChild(pop);
      render("");
      var r = btn.getBoundingClientRect();
      if (!phone.matches) {
        var below = window.innerHeight - r.bottom - 16, above = r.top - 16;
        var h = Math.min(360, Math.max(below, above));
        pop.style.left = Math.max(8, Math.min(r.left, window.innerWidth - Math.max(r.width, 260) - 8)) + "px";
        pop.style.width = Math.max(r.width, 260) + "px";
        pop.style.maxHeight = h + "px";
        if (below >= Math.min(260, above)) pop.style.top = r.bottom + 6 + "px";
        else pop.style.top = r.top - 6 - Math.min(h, pop.offsetHeight) + "px";
      }
      openW = window.innerWidth;
      btn.setAttribute("aria-expanded", "true");
      (search && !phone.matches ? search : list).focus();
      pop.addEventListener("keydown", key);
    }
    function key(e) {
      if (e.key === "ArrowDown") { e.preventDefault(); setActive(active + 1); }
      else if (e.key === "ArrowUp") { e.preventDefault(); setActive(active - 1); }
      else if (e.key === "Home" && e.target !== search) { e.preventDefault(); setActive(0); }
      else if (e.key === "End" && e.target !== search) { e.preventDefault(); setActive(shown.length - 1); }
      else if (e.key === "Enter") { e.preventDefault(); choose(active); }
      else if (e.key === "Escape") { e.preventDefault(); close(true); }
      else if (e.key === "Tab") { close(false); }
      else if (!search && e.key.length === 1) {
        var k = e.key.toLowerCase();
        var i = shown.findIndex(function (o, j) { return j > active && o.text.toLowerCase().indexOf(k) === 0; });
        if (i < 0) i = shown.findIndex(function (o) { return o.text.toLowerCase().indexOf(k) === 0; });
        if (i >= 0) setActive(i);
      }
    }
    btn.addEventListener("click", function () { if (pop) close(true); else open(); });
    btn.addEventListener("keydown", function (e) { if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); open(); } });
    // Close on a width change only: a phone keyboard changes the height.
    var openW = 0;
    window.addEventListener("resize", function () { if (pop && window.innerWidth !== openW) close(false); });
  });

  // ---- Password fields: show/hide ----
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
    if (input.form) input.form.addEventListener("submit", function () { input.type = "password"; });
  });

  // ---- Uploads: submit on choose, accept drops ----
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

  // ---- Confirmations, copy, row links ----
  document.querySelectorAll("form[data-confirm]").forEach(function (f) {
    f.addEventListener("submit", function (e) { if (!confirm(f.dataset.confirm)) e.preventDefault(); });
  });
  document.querySelectorAll("[data-copy]").forEach(function (b) {
    b.addEventListener("click", function () {
      var el = document.getElementById(b.dataset.copy);
      if (navigator.clipboard) navigator.clipboard.writeText(el.textContent).then(function () { b.lastChild.textContent = "Copied"; });
    });
  });
  document.querySelectorAll("tr[data-href]").forEach(function (tr) {
    tr.addEventListener("click", function (e) { if (e.target.closest("a")) return; location.href = tr.dataset.href; });
  });

  // ---- Rating drops: tapping the current value clears it ----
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

  // ---- Hub preview follows the form; "Play" runs the bag morph ----
  document.querySelectorAll("[data-preview]").forEach(function (inp) {
    inp.addEventListener("input", function () {
      document.querySelectorAll('[data-preview-out="' + inp.dataset.preview + '"]').forEach(function (o) { o.textContent = inp.value; });
    });
  });
  document.querySelectorAll("[data-play]").forEach(function (b) {
    b.addEventListener("click", function () {
      document.querySelectorAll(".hub-screen").forEach(function (s) { s.classList.remove("play"); void s.offsetWidth; s.classList.add("play"); });
    });
  });

  // ---- Chart tooltips ----
  var tip;
  document.querySelectorAll(".chart .pt[data-tip]").forEach(function (pt) {
    function showTip() {
      if (!tip) { tip = document.createElement("div"); tip.className = "chart-tip"; document.body.appendChild(tip); }
      tip.textContent = pt.dataset.tip;
      tip.style.display = "block";
      var r = pt.getBoundingClientRect();
      tip.style.left = Math.min(window.innerWidth - tip.offsetWidth - 8, Math.max(8, r.left + r.width / 2 - tip.offsetWidth / 2)) + "px";
      tip.style.top = Math.max(8, r.top - tip.offsetHeight - 6) + "px";
    }
    function hideTip() { if (tip) tip.style.display = "none"; }
    pt.addEventListener("mouseenter", showTip); pt.addEventListener("focus", showTip);
    pt.addEventListener("mouseleave", hideTip); pt.addEventListener("blur", hideTip);
    pt.addEventListener("touchstart", showTip, { passive: true });
  });

  // ---- Forms that save on change ----
  document.querySelectorAll("form[data-autosubmit-form] select").forEach(function (sel) {
    sel.addEventListener("change", function () { sel.form.submit(); });
  });

  // ---- Passkeys: add one (Settings), sign in with one ----
  function b64u(buf) {
    var s = "", b = new Uint8Array(buf);
    for (var i = 0; i < b.length; i++) s += String.fromCharCode(b[i]);
    return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }
  function unb64u(s) {
    s = s.replace(/-/g, "+").replace(/_/g, "/");
    while (s.length % 4) s += "=";
    var bin = atob(s), b = new Uint8Array(bin.length);
    for (var i = 0; i < bin.length; i++) b[i] = bin.charCodeAt(i);
    return b.buffer;
  }
  function post(url, body) {
    return fetch(url, {
      method: "POST", credentials: "same-origin",
      headers: { "Content-Type": "application/json", "Accept": "application/json" },
      body: JSON.stringify(body || {})
    }).then(function (r) {
      return r.json().catch(function () { return { error: "The server didn't answer as expected." }; });
    });
  }
  function passkeyError(el, msg) {
    if (!el) { alert(msg); return; }
    el.textContent = msg; el.hidden = false;
  }
  var canPasskey = window.PublicKeyCredential && window.isSecureContext;
  document.querySelectorAll("form[data-passkey-add]").forEach(function (f) {
    var err = f.querySelector(".notice");
    if (!canPasskey) { passkeyError(err, "This browser can't make passkeys here."); f.querySelector("button[type=submit]").disabled = true; return; }
    f.addEventListener("submit", function (e) {
      e.preventDefault();
      var name = f.elements.name.value;
      var btn = f.querySelector("button[type=submit]"); btn.disabled = true;
      post("/passkeys/register-start").then(function (r) {
        if (r.error) throw new Error(r.error);
        var o = r.options.publicKey;
        o.challenge = unb64u(o.challenge);
        o.user.id = unb64u(o.user.id);
        (o.excludeCredentials || []).forEach(function (c) { c.id = unb64u(c.id); });
        return navigator.credentials.create({ publicKey: o });
      }).then(function (c) {
        return post("/passkeys/register-finish", {
          name: name,
          credential: {
            id: c.id, rawId: b64u(c.rawId), type: c.type,
            extensions: c.getClientExtensionResults ? c.getClientExtensionResults() : {},
            response: {
              attestationObject: b64u(c.response.attestationObject),
              clientDataJSON: b64u(c.response.clientDataJSON),
              transports: c.response.getTransports ? c.response.getTransports() : undefined
            }
          }
        });
      }).then(function (r) {
        if (r.error) throw new Error(r.error);
        location.href = r.to;
      }).catch(function (x) {
        btn.disabled = false;
        passkeyError(err, x && x.name === "NotAllowedError" ? "Cancelled." : (x && x.message) || "That didn't work.");
      });
    });
  });
  document.querySelectorAll("[data-passkey-login]").forEach(function (b) {
    if (!canPasskey) { b.hidden = true; return; }
    b.addEventListener("click", function () {
      b.disabled = true;
      var id;
      post("/passkeys/login-start").then(function (r) {
        if (r.error) throw new Error(r.error);
        id = r.id;
        var o = r.options.publicKey;
        o.challenge = unb64u(o.challenge);
        (o.allowCredentials || []).forEach(function (c) { c.id = unb64u(c.id); });
        return navigator.credentials.get({ publicKey: o });
      }).then(function (c) {
        return post("/passkeys/login-finish", {
          id: id, next: b.dataset.passkeyLogin,
          credential: {
            id: c.id, rawId: b64u(c.rawId), type: c.type,
            extensions: c.getClientExtensionResults ? c.getClientExtensionResults() : {},
            response: {
              authenticatorData: b64u(c.response.authenticatorData),
              clientDataJSON: b64u(c.response.clientDataJSON),
              signature: b64u(c.response.signature),
              userHandle: c.response.userHandle ? b64u(c.response.userHandle) : null
            }
          }
        });
      }).then(function (r) {
        if (r.error) throw new Error(r.error);
        location.href = r.to;
      }).catch(function (x) {
        b.disabled = false;
        if (!(x && x.name === "NotAllowedError")) passkeyError(null, (x && x.message) || "That didn't work.");
      });
    });
  });

  // ---- Notifications (Web Push) on this browser ----
  document.querySelectorAll("[data-push]").forEach(function (card) {
    var btn = card.querySelector("[data-push-toggle]");
    var msg = card.querySelector("[data-push-msg]");
    function show(sel) { var e = card.querySelector(sel); if (e) e.hidden = false; }
    function fail(t) { msg.textContent = t; msg.hidden = false; btn.disabled = false; }
    if (!window.isSecureContext) { show("[data-push-insecure]"); return; }
    var ios = /iPhone|iPad|iPod/.test(navigator.userAgent);
    var standalone = window.navigator.standalone || window.matchMedia("(display-mode: standalone)").matches;
    if (!("serviceWorker" in navigator) || !("PushManager" in window)) {
      if (ios && !standalone) show("[data-push-ios]"); else fail("This browser can't show notifications from PULL.");
      return;
    }
    navigator.serviceWorker.register("/sw.js").then(function (reg) {
      return reg.pushManager.getSubscription().then(function (sub) {
        btn.hidden = false;
        if (sub) { btn.lastChild.textContent = "Turn off here"; btn.dataset.on = "1"; }
        btn.addEventListener("click", function () {
          btn.disabled = true;
          if (btn.dataset.on) {
            reg.pushManager.getSubscription().then(function (s) {
              if (!s) return { to: location.pathname };
              var ep = s.endpoint;
              return s.unsubscribe().then(function () { return post("/push/unsubscribe", { endpoint: ep }); });
            }).then(function (r) { location.href = r.to; }).catch(function (x) { fail(x.message); });
            return;
          }
          Notification.requestPermission().then(function (perm) {
            if (perm !== "granted") throw new Error("Notifications are blocked for this site in the browser's settings.");
            return post("/push/key");
          }).then(function (r) {
            return reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: unb64u(r.key) });
          }).then(function (s) {
            var j = s.toJSON();
            var name = ios ? "iPhone" : /Android/.test(navigator.userAgent) ? "Android" : /Mac/.test(navigator.userAgent) ? "Mac" : "Browser";
            return post("/push/subscribe", { endpoint: j.endpoint, keys: j.keys, name: name });
          }).then(function (r) {
            if (r.error) throw new Error(r.error);
            location.href = r.to;
          }).catch(function (x) { fail((x && x.message) || "That didn't work."); });
        });
      });
    }).catch(function () { fail("The notification helper didn't load."); });
  });

  // ---- Pairing: say so when the phone has used the code ----
  document.querySelectorAll("[data-pair]").forEach(function (card) {
    var done = card.querySelector(".notice[hidden]");
    if (!done) return;
    var tries = 0;
    var timer = setInterval(function () {
      if (++tries > 100) { clearInterval(timer); return; }
      post("/settings/pair/status", { code: card.dataset.pair }).then(function (r) {
        if (!r.used) return;
        clearInterval(timer);
        card.querySelectorAll(".qr, .pair-code, .secondary").forEach(function (e) { e.hidden = true; });
        done.hidden = false;
      });
    }, 3000);
  });

  // ---- Live: reload the shot list when a shot arrives ----
  if (document.getElementById("shot-days") && window.EventSource) {
    var es = new EventSource("/events");
    es.addEventListener("shot", function () { location.reload(); });
  }
})();
