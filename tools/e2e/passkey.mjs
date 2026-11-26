// Drives Chromium with a virtual authenticator: add a passkey in Settings,
// sign out, sign in with it.
import { spawn } from "node:child_process";
// Usage: node tools/e2e/passkey.mjs <empty chrome profile dir>
// Needs pull-server on localhost:8099 with the owner admin / admintest.
const B = process.env.PULL_URL || "http://localhost:8099";
const chrome = spawn("chromium", ["--headless=new", "--no-sandbox", "--disable-gpu", "--remote-debugging-port=9333", "--user-data-dir=" + process.argv[2], "about:blank"], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let targets;
for (let i = 0; i < 50; i++) { try { targets = await (await fetch("http://127.0.0.1:9333/json/list")).json(); if (targets.length) break; } catch {} await sleep(200); }
const page = targets.find((t) => t.type === "page");
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let n = 0; const waiting = new Map();
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && waiting.has(d.id)) { waiting.get(d.id)(d); waiting.delete(d.id); } };
const send = (method, params = {}) => new Promise((r) => { const id = ++n; waiting.set(id, r); ws.send(JSON.stringify({ id, method, params })); });
const evaluate = async (expr) => (await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true })).result?.result?.value;
const go = async (url) => { await send("Page.navigate", { url }); await sleep(1200); };
const check = (ok, what) => { console.log((ok ? "ok   " : "FAIL ") + what); if (!ok) process.exitCode = 1; };

await send("Page.enable");
await send("WebAuthn.enable");
await send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true } });

await go(B + "/login");
await evaluate(`document.getElementById("username").value="admin"; document.getElementById("password").value="admintest"; document.querySelector("form").submit()`);
await sleep(1200);
check((await evaluate("location.pathname")) === "/", "signed in with the password");

await go(B + "/settings");
check(await evaluate(`!!document.querySelector("form[data-passkey-add]")`), "Settings offers to add a passkey");
await evaluate(`document.querySelector("details.add form[data-passkey-add]").closest("details").open = true; document.getElementById("passkey-name").value = "Test laptop"; document.querySelector("form[data-passkey-add] button[type=submit]").click()`);
await sleep(2500);
const after = await evaluate("location.href + ' | ' + (document.querySelector('.notice')?.textContent || '')");
check(after.includes("saved=Passkey"), "passkey added: " + after);
check((await evaluate(`[...document.querySelectorAll(".list .what > span:first-child")].map(e=>e.textContent).join(",")`)).includes("Test laptop"), "listed in Settings");

await evaluate(`document.querySelector("form.signout").submit()`);
await sleep(1200);
await go(B + "/login?next=%2Fshots");
check(await evaluate(`!!document.querySelector("[data-passkey-login]")`), "sign-in offers the passkey");
await evaluate(`document.querySelector("[data-passkey-login]").click()`);
await sleep(2500);
check((await evaluate("location.pathname")) === "/shots", "signed in with the passkey, back at /shots");
check((await evaluate(`document.querySelector("h1")?.textContent`)) === "Shots", "the page is the shot list");

ws.close(); chrome.kill();
