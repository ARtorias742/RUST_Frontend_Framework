// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

// Timing harness for the Ferrum and vanilla js-framework-benchmark apps.
// Speak CDP over WebSocket to a headless Chrome launched separately:
//
//   google-chrome --headless=new --no-sandbox --remote-debugging-port=9222 about:blank
//   node benchmarks/js-framework/timeit.mjs http://127.0.0.1:8931/ ferrum
//   node benchmarks/js-framework/timeit.mjs http://127.0.0.1:8932/ vanilla
//
// Each op: click, then wait 2x requestAnimationFrame, report elapsed ms.
// 3 rounds (create -> update -> select -> swap -> remove -> add -> hide);
// reports the median per op. This is a local, reproducible approximation
// of the krausest methodology — not the official driver (which also
// computes durations/throughput via CDP tracing). See README.md.

const url = process.argv[2];
const label = process.argv[3] || url;
if (!url) { console.error("usage: timeit.mjs <url> [label]"); process.exit(2); }

const targets = await (await fetch("http://127.0.0.1:9222/json/list")).json();
const page = targets.find((t) => t.type === "page");
if (!page) { console.error("no page target; is Chrome running with --remote-debugging-port=9222?"); process.exit(2); }

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let seq = 0;
const pending = new Map();
const waiters = new Map();
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); }
  else if (msg.method && waiters.has(msg.method)) { waiters.get(msg.method).forEach((f) => f(msg.params)); }
};
function send(method, params = {}) {
  return new Promise((resolve) => { const id = ++seq; pending.set(id, resolve); ws.send(JSON.stringify({ id, method, params })); });
}
function once(method) { return new Promise((resolve) => { if (!waiters.has(method)) waiters.set(method, []); waiters.get(method).push(resolve); }); }

await send("Page.enable");
await send("Runtime.enable");
const loaded = once("Page.loadEventFired");
await send("Page.navigate", { url });
await loaded;
// apps need a tick after load to mount wasm
await new Promise((r) => setTimeout(r, 1500));

const expr = `(async () => {
  const ops = ["run","update","select","swap","remove","add","hide"];
  const times = Object.fromEntries(ops.map(o => [o, []]));
  const raf2 = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
  function rows() { return document.querySelectorAll("tbody tr").length; }
  for (let round = 0; round < 3; round++) {
    for (const op of ops) {
      const el = document.getElementById(op);
      if (!el) throw new Error("missing #" + op);
      const t0 = performance.now();
      el.click();
      await raf2();
      times[op].push(performance.now() - t0);
    }
    document.getElementById("clear").click();
    await raf2();
  }
  return { times, rowsAfterClear: rows() };
})()`;

const res = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
ws.close();
const result = res.result && res.result.result && res.result.result.value;
if (!result) { console.error("evaluate failed:", JSON.stringify(res).slice(0, 800)); process.exit(1); }
const median = (a) => a.slice().sort((x, y) => x - y)[Math.floor(a.length / 2)];
console.log(`## ${label}  (${url})`);
for (const [op, arr] of Object.entries(result.times)) {
  console.log(`${op.padEnd(8)} median ${median(arr).toFixed(2)} ms   runs: ${arr.map((x) => x.toFixed(2)).join(", ")}`);
}
console.log(`rowsAfterClear=${result.rowsAfterClear}`);
