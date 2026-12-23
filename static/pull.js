// Small progressive enhancements; every page works without them.
(function () {
  var root = document.documentElement;
  var CHECK = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5 9.5 17 19 7"/></svg>';
  var CLOSE = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/></svg>';
  var TRASH = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 7h14M10 7V4.5h4V7M7 7l1 13h8l1-13"/></svg>';
  var DOWN = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M6.5 9.5 12 15l5.5-5.5"/></svg>';
  function esc(s) { return String(s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  var phone = window.matchMedia("(max-width: 599px)");

  // ---- Bottom sheets (phones): the page behind stays put, and a sheet can
  //      be dragged down to close. `scroller` is a list inside that scrolls
  //      on its own; dragging starts there only when it's at the top. ----
  var locks = 0;
  function lockPage(on) {
    locks = Math.max(0, locks + (on ? 1 : -1));
    root.classList.toggle("sheet-open", locks > 0);
  }
  function noScroll(e) { e.preventDefault(); }
  function sheetDrag(sheet, scrim, scroller, close) {
    scrim.addEventListener("touchmove", noScroll, { passive: false });
    var y0 = null, dy = 0, t0 = 0, inList = false;
    sheet.addEventListener("touchstart", function (e) {
      if (!phone.matches || e.touches.length > 1) return;
      inList = !!(scroller && scroller.contains(e.target) && scroller.scrollHeight > scroller.clientHeight);
      if (inList && scroller.scrollTop > 0) { y0 = null; return; }
      y0 = e.touches[0].clientY; dy = 0; t0 = Date.now();
    }, { passive: true });
    sheet.addEventListener("touchmove", function (e) {
      if (y0 === null) { if (!inList) e.preventDefault(); return; }
      dy = e.touches[0].clientY - y0;
      if (dy <= 0 && inList) { y0 = null; sheet.style.transform = ""; return; }
      e.preventDefault();
      sheet.style.transition = "none";
      sheet.style.transform = "translateY(" + Math.max(0, dy) + "px)";
    }, { passive: false });
    function end() {
      if (y0 === null) return;
      y0 = null;
      sheet.style.transition = "transform 220ms cubic-bezier(.2, .8, .2, 1)";
      var fast = dy / Math.max(1, Date.now() - t0) > 0.5;
      if (dy > 90 || (fast && dy > 24)) {
        sheet.style.transform = "translateY(110%)";
        scrim.style.transition = "opacity 220ms"; scrim.style.opacity = "0";
        setTimeout(close, 200);
      } else sheet.style.transform = "";
    }
    sheet.addEventListener("touchend", end);
    sheet.addEventListener("touchcancel", end);
  }

  // ---- Appearance (Settings → General): Auto, Dark, Light; per browser ----
  function current() { return root.dataset.theme === "dark" || root.dataset.theme === "light" ? root.dataset.theme : "auto"; }
  document.querySelectorAll("[data-theme-pick]").forEach(function (seg) {
    var cur = seg.querySelector('input[value="' + current() + '"]');
    if (cur) cur.checked = true;
    seg.addEventListener("change", function (e) {
      var next = e.target.value;
      if (next === "auto") delete root.dataset.theme; else root.dataset.theme = next;
      try { if (next === "auto") localStorage.removeItem("pull.theme"); else localStorage.setItem("pull.theme", next); } catch (err) {}
    });
  });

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
  function enhancePick(sel) {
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
      btn.innerHTML = '<span class="vs"><span class="v">' + esc(o ? o.text : "") + "</span>" + s + "</span>" + DOWN;
    }
    show();
    sel.addEventListener("change", show);

    var pop, list, search, scrim, active = -1, shown = [];
    var viewport = window.visualViewport;
    function fitKeyboard() {
      if (!pop || !phone.matches || !viewport) return;
      var bottom = Math.max(0, document.documentElement.clientHeight - viewport.height - viewport.offsetTop);
      pop.style.bottom = bottom + "px";
      pop.style.setProperty("--pick-max-height", Math.min(viewport.height * 0.9, document.documentElement.clientHeight * 0.72) + "px");
    }
    function close(focusBtn) {
      if (!pop) return;
      window.removeEventListener("resize", closeOnResize);
      if (viewport) {
        viewport.removeEventListener("resize", fitKeyboard);
        viewport.removeEventListener("scroll", fitKeyboard);
      }
      pop.remove(); scrim.remove(); pop = null;
      lockPage(false);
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
      if (!shown.length) {
        active = -1;
        list.removeAttribute("aria-activedescendant");
        return;
      }
      active = Math.max(0, Math.min(i, shown.length - 1));
      if (items[active]) { items[active].classList.add("active"); items[active].scrollIntoView({ block: "nearest" }); list.setAttribute("aria-activedescendant", items[active].id); }
    }
    function render(q) {
      q = (q || "").trim().toLowerCase();
      shown = opts().filter(function (o) {
        return !o.disabled && !o.hasAttribute("data-native-only") && (!q || o.text.toLowerCase().indexOf(q) >= 0 || (o.dataset.secondary || "").toLowerCase().indexOf(q) >= 0 || o.value.toLowerCase().indexOf(q) >= 0);
      });
      list.innerHTML = "";
      shown.forEach(function (o, i) {
        var li = document.createElement("li");
        li.id = sel.id + "-o" + i;
        li.setAttribute("role", "option");
        li.setAttribute("aria-selected", o.selected ? "true" : "false");
        if (o.hasAttribute("data-muted")) li.className = "muted";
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
    function open(initialQuery) {
      if (pop) return;
      scrim = document.createElement("div");
      scrim.className = "pick-scrim";
      scrim.addEventListener("click", function () { close(true); });
      pop = document.createElement("div");
      pop.className = "pick-pop";
      if (sel.hasAttribute("data-search")) {
        var wrap = document.createElement("div");
        wrap.className = "search";
        search = document.createElement("input");
        search.type = "search";
        search.placeholder = sel.dataset.search || "Search";
        search.value = initialQuery || "";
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
      lockPage(true);
      sheetDrag(pop, scrim, list, function () { close(false); });
      render(search ? search.value : "");
      var r = btn.getBoundingClientRect();
      if (!phone.matches) {
        var below = window.innerHeight - r.bottom - 16, above = r.top - 16;
        var h = Math.min(360, Math.max(below, above));
        // A chip at the right edge: the list ends where the chip does, and
        // is wide enough for a long name with its count.
        var chip = sel.classList.contains("chip-pick"), w = Math.max(r.width, chip ? 360 : 260);
        pop.style.left = Math.max(8, Math.min(chip ? r.right - w : r.left, window.innerWidth - w - 8)) + "px";
        pop.style.width = w + "px";
        pop.style.maxHeight = h + "px";
        if (below >= Math.min(260, above)) pop.style.top = r.bottom + 6 + "px";
        else pop.style.top = r.top - 6 - Math.min(h, pop.offsetHeight) + "px";
      }
      openW = window.innerWidth;
      window.addEventListener("resize", closeOnResize);
      btn.setAttribute("aria-expanded", "true");
      if (search && phone.matches && viewport) {
        fitKeyboard();
        viewport.addEventListener("resize", fitKeyboard);
        viewport.addEventListener("scroll", fitKeyboard);
      }
      (search || list).focus({ preventScroll: true });
      pop.addEventListener("keydown", key);
    }
    function key(e) {
      if (e.isComposing) return;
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
    btn.addEventListener("keydown", function (e) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); open(); }
      else if (sel.hasAttribute("data-search") && e.key.length === 1 && e.key !== " " && !e.isComposing && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        open(e.key);
      }
    });
    // Close on a width change only: a phone keyboard changes the height.
    var openW = 0;
    function closeOnResize() { if (window.innerWidth !== openW) close(false); }
    return btn;
  }
  document.querySelectorAll("select.pick").forEach(function (sel) {
    if (!sel.closest(".prep-step")) enhancePick(sel);
  });

  // ---- Dial-in: the chip picks which setup's chart is shown ----
  document.querySelectorAll("select[data-shows]").forEach(function (sel) {
    var box = document.getElementById(sel.dataset.shows);
    if (!box) return;
    function sync() {
      Array.prototype.forEach.call(box.children, function (el, i) { el.classList.toggle("on", i === sel.selectedIndex); });
    }
    sync();
    box.classList.add("js-setups");
    sel.addEventListener("change", sync);
  });

  // ---- The drawing by the title: Automatic follows the name while it's typed ----
  // As pull_domain::pictures `matching`: the longest word that fits wins.
  document.querySelectorAll(".pic-pick[data-from]").forEach(function (box) {
    var tiles = Array.prototype.slice.call(box.querySelectorAll(".pic-tile")), auto = tiles[0];
    var from = box.dataset.from.split(" ").map(function (id) { return document.getElementById(id); }).filter(Boolean);
    var method = box.dataset.method && document.getElementById(box.dataset.method);
    var methods = {};
    box.dataset.methods.split(" ").forEach(function (m) { var kv = m.split("="); methods[kv[0]] = kv[1]; });
    var sum = box.querySelector("summary");
    function tile(key) { return tiles.filter(function (t) { return t.querySelector("input").value === key; })[0]; }
    function match(text) {
      var t = " " + text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim(), best = null, len = 0;
      ranked.forEach(function (el) {
        el.dataset.words.split(",").forEach(function (w) { if (w.length > len && t.indexOf(" " + w) >= 0) { best = el; len = w.length; } });
      });
      return best;
    }
    var ranked = tiles.slice(1).sort(function (a, b) { return a.dataset.rank - b.dataset.rank; });
    function update() {
      var hit = null;
      from.forEach(function (i) { hit = hit || match(i.options ? (i.value ? i.options[i.selectedIndex].text : "") : i.value); });
      hit = hit || tile(method && methods[method.value] || box.dataset.plain);
      if (!hit) return;
      auto.querySelector(".pic").innerHTML = hit.querySelector(".pic").innerHTML;
      var on = tiles.filter(function (t) { return t.querySelector("input").checked; })[0] || auto;
      var art = on.querySelector(".pic").innerHTML;
      sum.querySelector(".pic").innerHTML = art;
      var name = hit.querySelector("span").textContent;
      auto.querySelector("small").textContent = name;
      sum.setAttribute("aria-label", "Picture: " + (on === auto ? "Automatic, " + name : on.querySelector("span").textContent));
    }
    from.concat(method || []).forEach(function (i) { i.addEventListener("input", update); i.addEventListener("change", update); });
    box.addEventListener("change", update);
    // A click picks and closes, as do Enter and Space; the arrow keys keep
    // it open to look around. (An arrow key's own click has detail 0.)
    function close() { box.open = false; sum.focus({ preventScroll: true }); }
    tiles.forEach(function (t) {
      t.addEventListener("click", function (e) { if (e.detail > 0) setTimeout(function () { box.open = false; }, 160); });
    });
    box.querySelector(".pic-pop").addEventListener("keydown", function (e) {
      if (e.key !== "Enter" && e.key !== " ") return;
      e.preventDefault();
      if (e.target.type === "radio" && !e.target.checked) { e.target.checked = true; update(); }
      close();
    });
    box.addEventListener("keydown", function (e) { if (e.key === "Escape" && box.open) { e.stopPropagation(); close(); } });
    document.addEventListener("click", function (e) { if (box.open && !box.contains(e.target)) box.open = false; });
    box.addEventListener("toggle", function () {
      var on = box.open && box.querySelector("input:checked");
      if (on) on.focus({ preventScroll: true });
    });
    update();
  });

  // ---- The cover photo: a pick posts; the cover itself only closes ----
  document.querySelectorAll(".cover-pick").forEach(function (box) {
    var sum = box.querySelector("summary"), now = box.querySelector('[aria-pressed="true"]');
    function close() { box.open = false; sum.focus({ preventScroll: true }); }
    now.addEventListener("click", function (e) { e.preventDefault(); close(); });
    box.addEventListener("keydown", function (e) { if (e.key === "Escape" && box.open) { e.stopPropagation(); close(); } });
    document.addEventListener("click", function (e) { if (box.open && !box.contains(e.target)) box.open = false; });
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
    // Without a drop zone the image it replaces takes the drop.
    var zone = form.querySelector(".drop-zone") || form;
    var note = form.querySelector(".drop-zone span") || form.parentNode.querySelector(".up-note");
    input.addEventListener("change", function () {
      if (!input.files.length) return;
      // A cutout shows on the card's hub previews at once, before the upload ends.
      var card = form.closest(".card");
      if (/\/cutout$/.test(form.action) && card) {
        var url = URL.createObjectURL(input.files[0]);
        card.querySelectorAll(".hub-screen .slot").forEach(function (slot) {
          slot.classList.add("has-bag");
          var img = slot.querySelector("img");
          if (!img) { img = document.createElement("img"); img.alt = ""; slot.insertBefore(img, slot.firstChild); }
          img.src = url;
        });
      }
      note.textContent = "Uploading…";
      form.submit();
    });
    ["dragenter", "dragover"].forEach(function (ev) { zone.addEventListener(ev, function (e) { e.preventDefault(); zone.classList.add("over"); }); });
    ["dragleave", "drop"].forEach(function (ev) { zone.addEventListener(ev, function (e) { if (ev === "drop" || !zone.contains(e.relatedTarget)) zone.classList.remove("over"); }); });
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
  // A form with hidden _confirm fields (ui::ask) asks in a dialog first;
  // confirming posts it with confirm=yes. Without JS the server asks instead.
  var askDlg;
  function askDialog() {
    if (askDlg) return askDlg;
    askDlg = document.createElement("dialog");
    askDlg.className = "ask";
    askDlg.setAttribute("aria-labelledby", "ask-q");
    askDlg.setAttribute("aria-describedby", "ask-d");
    askDlg.innerHTML = '<form method="dialog"><h2 id="ask-q"></h2><p id="ask-d" class="secondary"></p>' +
      '<div class="actions"><button class="pill ask-no" value="cancel">' + CLOSE + 'Cancel</button><button class="pill ask-ok" value="ok"></button></div></form>';
    askDlg.addEventListener("click", function (e) { if (e.target === askDlg) askDlg.close("cancel"); });
    document.body.appendChild(askDlg);
    return askDlg;
  }
  document.addEventListener("submit", function (e) {
    var f = e.target;
    var q = f.querySelector && f.querySelector('input[name="_confirm"]');
    if (!q || f.dataset.sure || e.defaultPrevented) return;
    e.preventDefault();
    var v = function (n) { var i = f.querySelector('input[name="' + n + '"]'); return i ? i.value : ""; };
    var d = askDialog();
    var kind = v("_confirm_kind") === "main" ? "main" : "danger";
    d.querySelector("#ask-q").textContent = q.value;
    d.querySelector("#ask-d").textContent = v("_confirm_detail");
    d.querySelector("#ask-d").hidden = !v("_confirm_detail");
    var ok = d.querySelector(".ask-ok");
    ok.className = "pill ask-ok " + kind;
    // What can't be undone gets the bin, the rest a check, like the page's own buttons.
    ok.innerHTML = (kind === "danger" ? TRASH : CHECK) + esc(v("_confirm_ok") || "Confirm");
    var submitter = e.submitter && e.submitter.form === f ? e.submitter : null;
    d.returnValue = "";
    d.onclose = function () {
      d.onclose = null;
      if (d.returnValue !== "ok") { if (submitter) submitter.focus({ preventScroll: true }); return; }
      var y = document.createElement("input");
      y.type = "hidden"; y.name = "confirm"; y.value = "yes";
      f.appendChild(y);
      f.dataset.sure = "1";
      if (f.requestSubmit) f.requestSubmit(submitter || undefined); else f.submit();
    };
    d.showModal();
    // What can't be undone starts on Cancel; the rest on the action.
    (kind === "danger" ? d.querySelector(".ask-no") : ok).focus();
  });

  // ---- Undo toast: a few seconds, then gone; a reload doesn't bring it back ----
  var undo = document.querySelector("[data-undo]");
  if (undo) {
    try {
      var u = new URL(location.href);
      u.searchParams.delete("undo");
      u.searchParams.delete("added");
      history.replaceState(history.state, "", u.pathname + u.search + u.hash);
    } catch (e) {}
    var hide = function () { undo.classList.add("out"); setTimeout(function () { undo.remove(); }, 250); };
    var timer = setTimeout(hide, 8000);
    undo.addEventListener("pointerenter", function () { clearTimeout(timer); });
    undo.addEventListener("focusin", function () { clearTimeout(timer); });
    undo.addEventListener("pointerleave", function () { timer = setTimeout(hide, 4000); });
  }
  // Copy: the clipboard API needs a secure context (HTTPS or localhost); on
  // plain HTTP from a LAN address it is missing, so fall back to a hidden
  // textarea and execCommand. If that fails too, select the text and say so.
  function copyText(text) {
    if (navigator.clipboard && window.isSecureContext) {
      return navigator.clipboard.writeText(text).then(function () { return true; }, function () { return legacyCopy(text); });
    }
    return Promise.resolve(legacyCopy(text));
  }
  function legacyCopy(text) {
    var ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.style.position = "fixed"; ta.style.top = "0"; ta.style.left = "0"; ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.focus(); ta.select(); ta.setSelectionRange(0, text.length);
    var ok = false;
    try { ok = document.execCommand("copy"); } catch (e) { ok = false; }
    document.body.removeChild(ta);
    return ok;
  }
  function selectText(el) {
    var r = document.createRange(); r.selectNodeContents(el);
    var sel = window.getSelection(); sel.removeAllRanges(); sel.addRange(r);
  }
  document.querySelectorAll("[data-copy]").forEach(function (b) {
    b.addEventListener("click", function () {
      var el = document.getElementById(b.dataset.copy);
      if (!el) return;
      copyText(el.textContent.trim()).then(function (ok) {
        if (!ok) selectText(el);
        if (b.classList.contains("icon-btn")) {
          var was = b.innerHTML;
          if (ok) { b.innerHTML = CHECK; b.classList.add("done"); }
          b.setAttribute("aria-label", ok ? "Copied" : "Selected: copy it by hand");
          b.title = ok ? "Copied" : "Selected: copy it by hand";
          setTimeout(function () { b.innerHTML = was; b.classList.remove("done"); }, 1600);
        } else {
          var label = b.lastChild, was2 = label.textContent;
          label.textContent = ok ? "Copied" : "Selected: copy it by hand";
          setTimeout(function () { label.textContent = was2; }, ok ? 1600 : 4000);
        }
      });
    });
  });

  // ---- Card menus: long-press (touch) or right-click opens a sheet with
  //      the card's <template> actions. A form with data-confirm asks in the
  //      sheet itself. ----
  var openMenu = null;
  function closeMenu() {
    if (!openMenu) return;
    var m = openMenu; openMenu = null;
    m.sheet.classList.add("out"); m.scrim.classList.add("out");
    lockPage(false);
    setTimeout(function () { m.sheet.remove(); m.scrim.remove(); }, 200);
    if (m.from) m.from.focus({ preventScroll: true });
  }
  function showMenu(card, x, y) {
    closeMenu();
    var tpl = card.querySelector(":scope > template");
    if (!tpl) return;
    var scrim = document.createElement("div");
    scrim.className = "menu-scrim";
    var sheet = document.createElement("div");
    sheet.className = "menu-sheet";
    sheet.setAttribute("role", "menu");
    sheet.setAttribute("aria-label", card.dataset.menu || "Actions");
    var title = document.createElement("div");
    title.className = "menu-title";
    title.textContent = card.dataset.menu || "";
    var list = document.createElement("div");
    list.className = "menu-list";
    var open = document.createElement("a");
    open.href = card.getAttribute("href");
    open.innerHTML = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M9.5 5.5 16 12l-6.5 6.5"/></svg>Open';
    list.appendChild(open);
    list.appendChild(tpl.content.cloneNode(true));
    list.querySelectorAll("a, button").forEach(function (el) { el.setAttribute("role", "menuitem"); });
    if (title.textContent) sheet.appendChild(title);
    sheet.appendChild(list);
    document.body.appendChild(scrim);
    document.body.appendChild(sheet);
    if (!phone.matches && x != null) {
      var w = sheet.offsetWidth, h = sheet.offsetHeight;
      sheet.style.left = Math.min(x, innerWidth - w - 12) + "px";
      sheet.style.top = Math.min(y, innerHeight - h - 12) + "px";
    }
    scrim.addEventListener("click", closeMenu);
    lockPage(true);
    sheetDrag(sheet, scrim, null, closeMenu);
    try { window.getSelection().removeAllRanges(); } catch (e) {}
    sheet.addEventListener("keydown", function (e) {
      var items = Array.prototype.slice.call(sheet.querySelectorAll("a, button"));
      var i = items.indexOf(document.activeElement);
      if (e.key === "Escape") { e.preventDefault(); closeMenu(); }
      else if (e.key === "ArrowDown") { e.preventDefault(); items[(i + 1) % items.length].focus(); }
      else if (e.key === "ArrowUp") { e.preventDefault(); items[(i - 1 + items.length) % items.length].focus(); }
    });
    openMenu = { sheet: sheet, scrim: scrim, from: card };
    // Keyboard and mouse: focus the first item. On touch, a highlighted
    // "Open" would just look pressed.
    var first = sheet.querySelector("a, button");
    if (first && !phone.matches) first.focus({ preventScroll: true });
    else sheet.tabIndex = -1, sheet.focus({ preventScroll: true });
    if (navigator.vibrate) try { navigator.vibrate(8); } catch (e) {}
  }
  document.querySelectorAll("[data-menu]").forEach(function (card) {
    var timer = null, sx = 0, sy = 0, fired = false;
    card.addEventListener("contextmenu", function (e) { e.preventDefault(); showMenu(card, e.clientX, e.clientY); });
    card.addEventListener("touchstart", function (e) {
      fired = false;
      var t = e.touches[0]; sx = t.clientX; sy = t.clientY;
      card.classList.add("pressing");
      root.classList.add("pressing");
      timer = setTimeout(function () { fired = true; card.classList.remove("pressing"); root.classList.remove("pressing"); showMenu(card, sx, sy); }, 450);
    }, { passive: true });
    function cancel() { clearTimeout(timer); card.classList.remove("pressing"); root.classList.remove("pressing"); }
    card.addEventListener("touchmove", function (e) {
      var t = e.touches[0];
      if (Math.abs(t.clientX - sx) > 8 || Math.abs(t.clientY - sy) > 8) cancel();
    }, { passive: true });
    card.addEventListener("touchend", function (e) { cancel(); if (fired) e.preventDefault(); });
    card.addEventListener("touchcancel", cancel);
    card.addEventListener("selectstart", function (e) { e.preventDefault(); });
    card.addEventListener("click", function (e) { if (fired) { e.preventDefault(); fired = false; } });
    // Keyboard: Shift+F10 or the context-menu key.
    card.addEventListener("keydown", function (e) {
      if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) { e.preventDefault(); var r = card.getBoundingClientRect(); showMenu(card, r.left + 16, r.top + 16); }
    });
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

  // ---- Quick rating (shot and bag pages): saves in the background ----
  // Each drop is a submit button (ui::quick_rating); without JS the form
  // posts and the page comes back with ?saved=. Here the drops repaint at
  // once, the post runs behind, and a failed save puts the old value back.
  var QR_CHECK = '<svg class="check check-draw" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5 L6.5 12 L13 4.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"></path></svg>';
  document.querySelectorAll("form.quick-rate").forEach(function (f) {
    var btns = f.querySelectorAll("button[data-v]");
    var group = f.querySelector(".qr-drops");
    var note = f.querySelector(".qr-saved");
    var seq = 0, fadeT = 0;
    function paint(n, prev, tapped) {
      f.dataset.rating = String(n);
      group.setAttribute("aria-label", n > 0 ? "Rating, " + n + " of 5" : "Rating, not rated");
      btns.forEach(function (b) {
        var i = +b.dataset.v;
        // Fill upwards from the old value, empty downwards towards the new one.
        b.style.setProperty("--i", n >= prev ? Math.max(0, i - prev - 1) : Math.max(0, prev - i));
        b.classList.toggle("on", i <= n);
        b.value = i === n ? "0" : String(i);
        b.setAttribute("aria-pressed", i === n ? "true" : "false");
        b.setAttribute("aria-label", i === n ? i + " of 5, tap to clear" : "Rate " + i + " of 5");
        b.title = i === n ? "Clear the rating" : i + " of 5";
        b.classList.remove("pop");
      });
      if (tapped && n > 0) { void tapped.offsetWidth; tapped.classList.add("pop"); }
    }
    function say(html, ok) {
      clearTimeout(fadeT);
      note.classList.remove("out");
      note.innerHTML = html;
      if (ok) fadeT = setTimeout(function () { note.classList.add("out"); fadeT = setTimeout(function () { note.innerHTML = ""; note.classList.remove("out"); }, 450); }, 1600);
    }
    f.addEventListener("submit", function (e) {
      var btn = e.submitter;
      if (!btn || !btn.dataset.v) return;
      e.preventDefault();
      var prev = +f.dataset.rating || 0, n = +btn.value, mine = ++seq;
      paint(n, prev, btn);
      f.classList.add("busy");
      fetch(f.action, {
        method: "POST", credentials: "same-origin",
        headers: { "Content-Type": "application/x-www-form-urlencoded" },
        body: "rating=" + n
      }).then(function (r) {
        if (!r.ok) throw new Error("The rating didn't save.");
        var m = /[?&]error=([^&]*)/.exec(r.url || "");
        if (m) throw new Error(decodeURIComponent(m[1].replace(/\+/g, " ")));
        if (mine !== seq) return;
        say(QR_CHECK + (n > 0 ? "Saved" : "Cleared"), true);
      }).catch(function (err) {
        if (mine !== seq) return;
        paint(prev, n, null);
        say(esc(err && err.message ? err.message : "The rating didn't save."), false);
      }).then(function () { if (mine === seq) f.classList.remove("busy"); });
    });
  });

  // ---- Hub preview follows the form; "Play" runs the bag morph ----
  document.querySelectorAll("[data-preview]").forEach(function (inp) {
    if (inp.dataset.preview === "origin") return;
    inp.addEventListener("input", function () {
      document.querySelectorAll('[data-preview-out="' + inp.dataset.preview + '"]').forEach(function (o) { o.textContent = inp.value; });
    });
  });
  // The origin line: the bag's own, else country and process (as
  // pull_domain::bean::origin_line); the field's placeholder shows the fallback.
  (function () {
    var own = document.querySelector('[data-preview="origin"]');
    if (!own) return;
    var parts = document.querySelectorAll("[data-origin-part]");
    function update() {
      var auto = Array.prototype.map.call(parts, function (p) { return p.value.trim(); }).filter(Boolean).join(", ");
      if (own.dataset.placeholder === undefined) own.dataset.placeholder = own.placeholder;
      own.placeholder = auto || own.dataset.placeholder;
      var line = own.value.trim() || auto;
      document.querySelectorAll('[data-preview-out="origin"]').forEach(function (o) { o.textContent = line; });
    }
    own.addEventListener("input", update);
    parts.forEach(function (p) { p.addEventListener("input", update); });
  })();
  document.querySelectorAll("[data-play]").forEach(function (b) {
    b.addEventListener("click", function () {
      document.querySelectorAll(".hub-screen").forEach(function (s) { s.classList.remove("play"); void s.offsetWidth; s.classList.add("play"); });
    });
  });

  // ---- Chart tooltips ----
  var tip;
  document.querySelectorAll(".chart [data-tip]").forEach(function (pt) {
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
  document.querySelectorAll("form[data-autosubmit-form] select, form[data-autosubmit-form] input[type=radio]").forEach(function (el) {
    el.addEventListener("change", function () { el.form.submit(); });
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
  // A message under the passkey form or button (no browser pop-ups).
  function passkeyError(el, msg, after) {
    if (!el && after) {
      el = after.parentNode.querySelector("[data-passkey-msg]");
      if (!el) {
        el = document.createElement("p");
        el.className = "notice amber"; el.setAttribute("role", "alert"); el.setAttribute("data-passkey-msg", "");
        after.insertAdjacentElement("afterend", el);
      }
    }
    if (!el) return;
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
        if (!(x && x.name === "NotAllowedError")) passkeyError(null, (x && x.message) || "That didn't work.", b);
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

  // ---- A smart kettle's page: its state, water and target, live ----
  // Every 2 s while the page is visible, for up to 15 minutes.
  document.querySelectorAll("[data-kettle-live]").forEach(function (card) {
    var url = card.dataset.kettleLive, tries = 0, busy = false;
    var put = function (k, v) { var e = card.querySelector('[data-k="' + k + '"]'); if (e) e.textContent = v; };
    var timer = setInterval(function () {
      if (++tries > 450) { clearInterval(timer); return; }
      if (document.hidden || busy) return;
      busy = true;
      post(url).then(function (r) {
        busy = false;
        if (!r || r.error) return;
        put("state", r.label); put("temp", r.temp); put("target", r.target);
        var d = card.querySelector('[data-k="dot"]');
        if (d) d.className = r.dot;
      }, function () { busy = false; });
    }, 2000);
  });

  // ---- A shot's figures count up from 0 once, keeping their decimals ----
  // The HTML holds the final values (no JS: nothing moves).
  if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    var counts = document.querySelectorAll("[data-count]");
    if (counts.length) {
      var items = Array.prototype.map.call(counts, function (el) {
        var text = el.textContent.trim(), dot = text.indexOf(".");
        return { el: el, end: parseFloat(text), places: dot < 0 ? 0 : text.length - dot - 1, text: text };
      }).filter(function (it) { return isFinite(it.end); });
      var t0 = null;
      var step = function (now) {
        if (t0 === null) t0 = now;
        var p = Math.min(1, (now - t0) / 700), e = 1 - Math.pow(1 - p, 3);
        items.forEach(function (it) { it.el.textContent = p < 1 ? (it.end * e).toFixed(it.places) : it.text; });
        if (p < 1) requestAnimationFrame(step);
      };
      items.forEach(function (it) { it.el.textContent = (0).toFixed(it.places); });
      requestAnimationFrame(step);
    }
  }

  // ---- Date fields: say what empty means ("Unknown", "Still frozen") ----
  // dates.rs `date_input` renders the line; this keeps it current.
  document.querySelectorAll("[data-unset-for]").forEach(function (note) {
    var input = document.getElementById(note.dataset.unsetFor);
    var needs = note.dataset.unsetNeeds ? document.getElementById(note.dataset.unsetNeeds) : null;
    if (!input) return;
    function update() { note.hidden = !!input.value || (needs != null && !needs.value); }
    [input, needs].forEach(function (el) {
      if (!el) return;
      el.addEventListener("input", update);
      el.addEventListener("change", update);
    });
    update();
  });

  // ---- Recipe picker: only the recipes for the brew's method ----
  // The method is the Method pick, else the brewer's. A recipe kept from
  // before (an older brew) stays listed until the brewer or method changes.
  document.querySelectorAll("[data-recipe-for]").forEach(function (sel) {
    var ids = sel.dataset.recipeFor.split(" ");
    var brewer = document.getElementById(ids[0]), method = document.getElementById(ids[1]);
    function current() {
      if (method && method.value) return method.value;
      var o = brewer && brewer.options[brewer.selectedIndex];
      return o && o.dataset.method ? o.dataset.method : "";
    }
    function filter(changed) {
      var m = current();
      Array.prototype.forEach.call(sel.options, function (o) {
        if (!o.dataset.method) return;
        var off = !!m && o.dataset.method !== m && !(o.selected && !changed);
        o.disabled = off;
        o.hidden = off;
      });
      var cur = sel.options[sel.selectedIndex];
      if (cur && cur.disabled) {
        sel.value = "";
        sel.dispatchEvent(new Event("change", { bubbles: true }));
      }
    }
    [brewer, method].forEach(function (el) { if (el) el.addEventListener("change", function () { filter(true); }); });
    filter(false);
  });

  // ---- Recipe cues: the timed lines as the app will call them out ----
  // Same rule as pull_domain::brew::cues: a line that starts with m:ss
  // (a bullet before it is fine) is a cue; "to 150 g" is the weight.
  document.querySelectorAll("[data-cues-for]").forEach(function (list) {
    var area = document.getElementById(list.dataset.cuesFor);
    if (!area) return;
    function cues(text) {
      var out = [];
      text.split(/\r?\n/).forEach(function (line) {
        var l = line.trim().replace(/^[-*•·]+\s*/, "");
        var m = /^(\d{1,2}):(\d{2})[,.:\-–]*(?:\s+(.*))?$/.exec(l);
        if (!m || +m[2] >= 60) return;
        var rest = (m[3] || "").replace(/^[\s\-–:]+/, "").trim();
        out.push({ at: +m[1] * 60 + +m[2], clock: m[1].replace(/^0(?=\d)/, "") + ":" + m[2], text: rest });
      });
      return out.sort(function (a, b) { return a.at - b.at; });
    }
    function render() {
      list.textContent = "";
      cues(area.value).forEach(function (c) {
        var li = document.createElement("li"), at = document.createElement("span"), tx = document.createElement("span");
        at.className = "at"; at.textContent = c.clock; tx.textContent = c.text;
        li.appendChild(at); li.appendChild(tx); list.appendChild(li);
      });
    }
    area.addEventListener("input", render);
  });

  // ---- Live: reload the shot list when a shot arrives ----
  if (document.getElementById("shot-days") && window.EventSource) {
    var es = new EventSource("/events");
    es.addEventListener("shot", function () { location.reload(); });
  }

  // Puck prep: add and remove whole rows. Without JS the server's spare row
  // lets you add a step, and each existing row's native menu can clear it.
  document.querySelectorAll("[data-add-step]").forEach(function (btn) {
    var box = btn.parentNode;
    var rows = function () { return Array.prototype.slice.call(box.querySelectorAll(".prep-step")); };
    function renumber() {
      rows().forEach(function (r, i) {
        r.querySelector(".n").textContent = (i + 1) + ".";
        r.querySelector("label").textContent = "Step " + (i + 1) + " tool";
        r.querySelector("input").setAttribute("aria-label", "Step " + (i + 1) + " setting");
        var x = r.querySelector("[data-rm-step]");
        if (x) x.setAttribute("aria-label", "Remove step " + (i + 1));
      });
    }
    function wire(r) {
      var x = r.querySelector("[data-rm-step]");
      if (!x) return;
      x.hidden = false;
      x.addEventListener("click", function () {
        r.remove();
        renumber();
        btn.focus();
      });
      return enhancePick(r.querySelector("select"));
    }
    var spare = rows().pop();
    var template = spare.cloneNode(true);
    spare.remove();
    rows().forEach(wire);
    btn.hidden = false;
    var next = 1000;
    btn.addEventListener("click", function () {
      if (!template) return;
      var row = template.cloneNode(true);
      var n = next++;
      var sel = row.querySelector("select"), inp = row.querySelector("input");
      sel.id = "prep-tool-" + n;
      sel.name = "prep_tool_" + n;
      row.querySelector("label").htmlFor = sel.id;
      inp.name = "prep_setting_" + n;
      var last = rows().pop();
      if (last) last.after(row); else box.insertBefore(row, btn);
      var picker = wire(row);
      renumber();
      picker.focus();
    });
    renumber();
  });
})();

// Hub page: the screen preview follows the Next bean list (hover, focus,
// pick) before anything is saved; leaving the list shows the pick again.
(function () {
  var screen = document.querySelector("[data-live-preview] .hub-screen");
  var list = document.querySelector(".bean-pick");
  if (!screen || !list) return;
  function show(c) {
    if (!c) return;
    var d = c.dataset;
    screen.querySelector(".htag").textContent = d.tag || "";
    screen.querySelector(".hname").textContent = d.name || "";
    screen.querySelector(".horigin").textContent = d.origin || "";
    var slot = screen.querySelector(".slot");
    slot.className = d.cutout ? "slot has-bag" : "slot";
    slot.textContent = "";
    if (d.cutout) {
      var img = document.createElement("img");
      img.src = d.cutout; img.alt = "";
      slot.appendChild(img);
    }
    if (d.target) {
      var g = document.createElement("span");
      g.className = "grams";
      g.innerHTML = '<span class="n"></span><span class="unit">g</span>';
      g.querySelector(".n").textContent = d.target;
      slot.appendChild(g);
    }
  }
  function picked() {
    var i = list.querySelector("input:checked");
    return i && i.closest(".choice");
  }
  list.querySelectorAll(".choice").forEach(function (c) {
    c.addEventListener("pointerenter", function () { show(c); });
    c.addEventListener("focusin", function () { show(c); });
  });
  list.addEventListener("pointerleave", function () { show(picked()); });
  list.addEventListener("change", function () { show(picked()); });
})();

// New bag: the roast date, today unless picked otherwise. Quick days set the
// date picker, the picker lights the matching one, and a line says what the
// date means for resting (as bean_id.rs `rest_preview` does). On the phone
// the "…" menu's New bag opens the same form in the sheet.
(function () {
  var MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  function dayNum(iso) {
    var m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso || "");
    return m ? Date.UTC(+m[1], +m[2] - 1, +m[3]) / 864e5 : null;
  }
  function iso(n) { return new Date(n * 864e5).toISOString().slice(0, 10); }
  // As dates.rs `plain_day`: "9 Dec", with the year when it isn't this one.
  function label(n, today) {
    var d = new Date(n * 864e5), y = d.getUTCFullYear();
    return d.getUTCDate() + " " + MONTHS[d.getUTCMonth()] + (y === new Date(today * 864e5).getUTCFullYear() ? "" : " " + y);
  }
  document.querySelectorAll("form.rebuy-form").forEach(function (form) {
    var input = form.querySelector("input[type=date]");
    var chips = form.querySelector(".quick-days");
    var rest = form.querySelector(".rebuy-rest");
    var today = dayNum(form.dataset.today);
    var from = form.dataset.restFrom, to = form.dataset.restTo;
    function update() {
      var r = dayNum(input.value);
      chips.querySelectorAll("button").forEach(function (b) {
        var on = b.dataset.days === "" ? !input.value : r != null && today - r === +b.dataset.days;
        b.setAttribute("aria-pressed", on ? "true" : "false");
      });
      if (!rest || from == null || to == null) return;
      if (r == null) { rest.textContent = "No roast date yet: the resting count starts once you add it."; return; }
      var ready = r + +from, until = r + +to;
      rest.textContent = today < ready ? "Resting, ready from " + label(ready, today) + " · best until " + label(until, today)
        : today <= until ? "In its window, best until " + label(until, today)
        : "Past its best since " + label(until + 1, today);
    }
    chips.hidden = false;
    chips.addEventListener("click", function (e) {
      var b = e.target.closest("button[data-days]");
      if (!b) return;
      input.value = b.dataset.days === "" ? "" : iso(today - +b.dataset.days);
      update();
    });
    input.addEventListener("input", update);
    input.addEventListener("change", update);
    update();

    // Desktop popover: the Add button is ready for Enter.
    var pop = form.closest("details.rebuy-pop");
    if (pop) pop.addEventListener("toggle", function () { if (pop.open) form.querySelector("button[type=submit]").focus(); });

    // Phone: the "…" menu's New bag opens this form in the sheet.
    document.querySelectorAll("[data-rebuy-open]").forEach(function (btn) {
      btn.addEventListener("click", function (e) {
        e.preventDefault();
        var menu = btn.closest("details");
        if (menu) menu.open = false;
        var home = form.parentNode, next = form.nextSibling;
        Sheet.open(btn.dataset.rebuyOpen, form, { onClose: function () { home.insertBefore(form, next); } });
      });
    });
  });
})();

// "…" menus (and the New bag popover) close on a click elsewhere or Escape.
(function () {
  var MENUS = "details.head-more, details.rebuy-pop";
  function closeAll(except) {
    document.querySelectorAll("details.head-more[open], details.rebuy-pop[open]").forEach(function (d) { if (d !== except) d.open = false; });
  }
  document.addEventListener("click", function (e) { closeAll(e.target.closest && e.target.closest(MENUS)); });
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") closeAll(null); });
})();

// Settings side nav (the settings layout puts it on every settings page; on
// a sub-page its links just go to /settings#section). On the overview, on
// wide screens it switches the section shown (the
// hash keeps it, and the last one is remembered for this tab); on the
// phone, and without JS, every section shows and the links just scroll.
(function () {
  var nav = document.querySelector(".settings-nav");
  if (!nav) return;
  var groups = Array.prototype.slice.call(document.querySelectorAll(".sgroup[id]"));
  if (!groups.length) return;
  var wide = window.matchMedia("(min-width: 1000px)");
  var links = Array.prototype.slice.call(nav.querySelectorAll("a"));
  // Old links keep working: the sections were called Connections and Maintenance.
  var aliases = { connections: "keys", maintenance: "firmware" };
  function known(id) { return groups.some(function (g) { return g.id === id; }); }
  function remembered() { try { return sessionStorage.getItem("pull-settings-section"); } catch (e) { return null; } }
  var current = location.hash.slice(1);
  current = aliases[current] || current;
  // Firmware is its own page in the slot on wide screens: an old
  // #firmware / #maintenance link goes there.
  if (wide.matches && current === "firmware") { location.replace("/settings/firmware"); return; }
  if (!known(current)) current = aliases[remembered()] || remembered();
  if (!known(current) || current === "firmware") current = groups[0].id;
  function show() {
    groups.forEach(function (g) { g.hidden = wide.matches && g.id !== current; });
    links.forEach(function (a) {
      var on = a.hash === "#" + current;
      a.classList.toggle("on", on);
      if (on) a.setAttribute("aria-current", "true"); else a.removeAttribute("aria-current");
    });
  }
  links.forEach(function (a) {
    a.addEventListener("click", function (e) {
      if (!wide.matches || !a.hash) return;
      e.preventDefault();
      current = a.hash.slice(1);
      try { sessionStorage.setItem("pull-settings-section", current); } catch (x) {}
      history.replaceState(history.state, "", location.pathname + location.search + "#" + current);
      show();
      window.scrollTo(0, 0);
    });
  });
  window.addEventListener("hashchange", function () {
    var h = location.hash.slice(1);
    h = aliases[h] || h;
    if (wide.matches && h === "firmware") { location.assign("/settings/firmware"); return; }
    if (known(h)) { current = h; show(); }
  });
  if (wide.addEventListener) wide.addEventListener("change", show);
  show();
})();

// ---- Sheets: a centred modal on wide screens, a bottom sheet on the phone.
// Everything opened here has a real page or an inline <details> behind it,
// so without JS the same links and forms work as plain pages. ----
var Sheet = (function () {
  var dlg, body, title, pushed = false, onClose = null;
  var X = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  function build() {
    dlg = document.createElement("dialog");
    dlg.className = "sheet";
    dlg.setAttribute("aria-labelledby", "sheet-title");
    dlg.innerHTML = '<div class="sheet-grab" aria-hidden="true"></div><div class="sheet-head"><h2 id="sheet-title" class="sheet-title" tabindex="-1"></h2>' +
      '<button type="button" class="icon-btn sheet-close" aria-label="Close">' + X + '</button></div><div class="sheet-body"></div>';
    document.body.appendChild(dlg);
    body = dlg.querySelector(".sheet-body");
    title = dlg.querySelector(".sheet-title");
    dlg.querySelector(".sheet-close").addEventListener("click", close);
    dlg.addEventListener("click", function (e) { if (e.target === dlg) close(); });
    dlg.addEventListener("cancel", function (e) { e.preventDefault(); close(); });
    dlg.addEventListener("close", done);
    // Phone: drag the handle or the head down to close.
    var y0 = null;
    dlg.addEventListener("touchstart", function (e) { y0 = e.target.closest(".sheet-grab, .sheet-head") ? e.touches[0].clientY : null; }, { passive: true });
    dlg.addEventListener("touchmove", function (e) {
      if (y0 == null) return;
      var dy = Math.max(0, e.touches[0].clientY - y0);
      dlg.style.transform = "translateY(" + dy + "px)";
    }, { passive: true });
    dlg.addEventListener("touchend", function (e) {
      if (y0 == null) return;
      var dy = e.changedTouches[0].clientY - y0;
      y0 = null;
      dlg.style.transform = "";
      if (dy > 90) close();
    });
  }
  function done() {
    var f = onClose;
    onClose = null;
    if (f) f();
    body.textContent = "";
    dlg.classList.remove("wide", "photo");
  }
  function open(t, content, opts) {
    opts = opts || {};
    if (!dlg) build();
    if (dlg.open) { dlg.close(); }
    title.textContent = t || "";
    body.appendChild(content);
    dlg.classList.toggle("wide", !!opts.wide);
    dlg.classList.toggle("photo", !!opts.photo);
    onClose = opts.onClose || null;
    dlg.showModal();
    // The back gesture closes the sheet instead of leaving the page.
    if (!pushed) { try { history.pushState({ sheet: 1 }, ""); pushed = true; } catch (e) {} }
    var first = body.querySelector("input:not([type=hidden]):not([disabled]), select, textarea");
    if (first && !opts.noFocus && window.matchMedia("(min-width: 600px)").matches) first.focus();
    else title.focus();
  }
  function close() {
    if (!dlg || !dlg.open) return;
    if (pushed) { pushed = false; history.back(); } else dlg.close();
  }
  window.addEventListener("popstate", function () { if (dlg && dlg.open) { pushed = false; dlg.close(); } });
  function setTitle(t) { if (title) title.textContent = t || ""; }
  return { open: open, close: close, setTitle: setTitle };
})();

(function () {
  // Inline forms (<details class="add">, or any <details data-sheet="Title">)
  // open in a sheet; without JS they unfold in place. Their content moves
  // into the sheet and back.
  var sheetable = Array.prototype.slice.call(document.querySelectorAll("details.add:not([open]), details[data-sheet]"));
  function openDetails(d, extra) {
    var s = d.querySelector(":scope > summary");
    var kids = Array.prototype.filter.call(d.children, function (c) { return c !== s; });
    var box = document.createElement("div");
    if (extra) box.appendChild(extra);
    kids.forEach(function (k) { box.appendChild(k); });
    Sheet.open(d.dataset.sheet || s.textContent.trim(), box, {
      onClose: function () { kids.forEach(function (k) { d.appendChild(k); }); if (extra) extra.remove(); }
    });
    // A post from the sheet that comes back with an error reopens it.
    box.addEventListener("submit", function () {
      try { sessionStorage.setItem("pull.sheet", location.pathname + "|" + sheetable.indexOf(d)); } catch (e) {}
    });
  }
  sheetable.forEach(function (d) {
    var s = d.querySelector(":scope > summary");
    if (!s) return;
    s.addEventListener("click", function (e) { e.preventDefault(); openDetails(d); });
  });
  try {
    var last = sessionStorage.getItem("pull.sheet");
    sessionStorage.removeItem("pull.sheet");
    var err = document.querySelector("main .notice.amber[role=alert]:not([hidden])");
    if (last && err && new URLSearchParams(location.search).has("error")) {
      var parts = last.split("|");
      var d = sheetable[+parts[1]];
      if (parts[0] === location.pathname && d) openDetails(d, err.cloneNode(true));
    }
  } catch (e) {}

  function bindComparisonSearch(root) {
    var form = root.querySelector("[data-compare-search]");
    var results = root.querySelector("[data-compare-results]");
    if (!form || !results) return;
    var input = form.elements.q;
    var timer, request;
    function refresh() {
      if (!form.isConnected) return;
      var controller = new AbortController();
      request = controller;
      var url = new URL(form.action);
      if (input.value.trim()) url.searchParams.set("q", input.value.trim());
      results.setAttribute("aria-busy", "true");
      fetch(url, { signal: controller.signal }).then(function (response) {
        if (!response.ok) throw new Error(response.status);
        return response.text();
      }).then(function (html) {
        var doc = new DOMParser().parseFromString(html, "text/html");
        var matches = doc.querySelector("[data-compare-results]");
        if (!matches) throw new Error("Missing comparison results");
        if (!controller.signal.aborted) {
          results.replaceChildren(...matches.children);
          results.scrollTop = 0;
        }
      }).catch(function () {
        if (!controller.signal.aborted && form.isConnected) {
          var error = document.createElement("p");
          error.className = "secondary";
          error.textContent = "Couldn’t search shots. Try again.";
          results.replaceChildren(error);
        }
      }).finally(function () {
        if (request === controller) results.removeAttribute("aria-busy");
      });
    }
    form.addEventListener("submit", function (e) {
      e.preventDefault();
      clearTimeout(timer);
      if (request) request.abort();
      refresh();
    });
    input.addEventListener("input", function () {
      clearTimeout(timer);
      if (request) request.abort();
      timer = setTimeout(refresh, 180);
    });
    if (window.matchMedia("(min-width: 600px)").matches) input.focus({ preventScroll: true });
  }
  bindComparisonSearch(document);

  // Links with data-sheet-url show that page's main content in a sheet
  // (Compare with, a hub log); the href stays for no JS and new tabs.
  document.addEventListener("click", function (e) {
    var a = e.target.closest && e.target.closest("a[data-sheet-url]");
    if (!a || e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    fetch(a.dataset.sheetUrl, { credentials: "same-origin" }).then(function (r) {
      if (!r.ok) throw new Error(r.status);
      return r.text();
    }).then(function (html) {
      var doc = new DOMParser().parseFromString(html, "text/html");
      var main = doc.querySelector("main");
      if (!main) throw new Error("no main");
      var h1 = main.querySelector(".page-head h1");
      var box = document.createElement("div");
      Array.prototype.forEach.call(main.children, function (c) {
        if (c.classList.contains("back")) return;
        if (c.classList.contains("page-head")) {
          var acts = c.querySelector(".head-actions");
          if (acts) box.appendChild(document.importNode(acts, true));
          return;
        }
        box.appendChild(document.importNode(c, true));
      });
      Sheet.open(h1 ? h1.textContent.trim() : "", box, { wide: a.hasAttribute("data-sheet-wide"), noFocus: true });
      bindComparisonSearch(box);
    }).catch(function () { location.href = a.href; });
  });

  // Bean photos: full size in a sheet, fitted to it; with more than one,
  // previous and next (buttons, arrow keys, a swipe on the phone), wrapping.
  var photos = Array.prototype.slice.call(document.querySelectorAll("a[data-lightbox]"));
  var PREV = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M14.5 5.5 8 12l6.5 6.5"/></svg>';
  var NEXT = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M9.5 5.5 16 12l-6.5 6.5"/></svg>';
  function openPhoto(start) {
    var n = photos.length, at = start;
    var stage = document.createElement("div");
    stage.className = "lightbox";
    var img = document.createElement("img");
    img.className = "lightbox-img";
    stage.appendChild(img);
    function label(i) { return n > 1 ? "Photo " + (i + 1) + " of " + n : "Photo"; }
    function show(i) {
      at = (i + n) % n;
      img.src = photos[at].href;
      img.alt = label(at);
      Sheet.setTitle(label(at));
      // The next one is likely wanted: fetch it ahead.
      if (n > 1) { var pre = new Image(); pre.src = photos[(at + 1) % n].href; }
    }
    function button(cls, html, name, step) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = "icon-btn lightbox-nav " + cls;
      b.setAttribute("aria-label", name);
      b.innerHTML = html;
      b.addEventListener("click", function () { show(at + step); });
      stage.appendChild(b);
    }
    var onKey = null;
    if (n > 1) {
      button("prev", PREV, "Previous photo", -1);
      button("next", NEXT, "Next photo", 1);
      onKey = function (e) {
        if (e.altKey || e.metaKey || e.ctrlKey) return;
        if (e.key === "ArrowLeft") { e.preventDefault(); show(at - 1); }
        else if (e.key === "ArrowRight") { e.preventDefault(); show(at + 1); }
      };
      document.addEventListener("keydown", onKey);
      var x0 = null, y0 = null;
      stage.addEventListener("touchstart", function (e) {
        if (e.touches.length !== 1) { x0 = null; return; }
        x0 = e.touches[0].clientX; y0 = e.touches[0].clientY;
      }, { passive: true });
      stage.addEventListener("touchend", function (e) {
        if (x0 == null) return;
        var dx = e.changedTouches[0].clientX - x0, dy = e.changedTouches[0].clientY - y0;
        x0 = null;
        if (Math.abs(dx) > 50 && Math.abs(dx) > 1.5 * Math.abs(dy)) show(at + (dx < 0 ? 1 : -1));
      });
    }
    Sheet.open(label(at), stage, {
      wide: true, photo: true,
      onClose: function () { if (onKey) document.removeEventListener("keydown", onKey); }
    });
    show(at);
  }
  photos.forEach(function (a, i) {
    a.addEventListener("click", function (e) {
      if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey) return;
      e.preventDefault();
      openPhoto(i);
    });
  });

  // A token shown once (new API key, new hub token) opens as a modal.
  var tok = document.querySelector("main .token-card");
  if (tok) {
    var home = tok.parentNode, next = tok.nextSibling;
    var h = tok.querySelector("h2");
    var doneBtn = document.createElement("button");
    doneBtn.type = "button";
    doneBtn.className = "pill main";
    doneBtn.innerHTML = CHECK + "Done";
    doneBtn.addEventListener("click", function () { Sheet.close(); });
    var acts = tok.querySelector(".actions");
    if (acts) acts.appendChild(doneBtn);
    if (h) h.hidden = true;
    Sheet.open(h ? h.textContent.trim() : "Token", tok, {
      noFocus: true,
      onClose: function () { if (h) h.hidden = false; doneBtn.remove(); home.insertBefore(tok, next); }
    });
  }
})();
