// MicMixer Tab Control: reports tabs that play sound to the MicMixer desktop app over a local
// WebSocket (127.0.0.1 only) and applies the mute / volume / pause commands MicMixer sends back.
// No data leaves the computer.

const PORT = 47391;
const WS_URL = `ws://127.0.0.1:${PORT}`;
const VERSION = chrome.runtime.getManifest().version;

let ws = null;
let connecting = false;
let pingTimer = null;
let sendTimer = null;

// ---- Browser name (so MicMixer can nest tabs under the right app) ----
function browserName() {
  const brands = ((navigator.userAgentData && navigator.userAgentData.brands) || []).map((b) => b.brand);
  if (navigator.brave || brands.includes("Brave")) return "Brave";
  if (brands.includes("Microsoft Edge")) return "Microsoft Edge";
  if (brands.includes("Opera")) return "Opera";
  if (brands.includes("Google Chrome")) return "Google Chrome";
  return "Chromium";
}

// ---- Persistent state (survives the service worker being put to sleep) ----
// volumes: { tabId: 0..1 }  seen: { tabId: true } (played sound)  paused: { tabId: true } (paused by MicMixer)
async function getState() {
  const s = await chrome.storage.session.get(["volumes", "seen", "paused"]);
  return { volumes: s.volumes || {}, seen: s.seen || {}, paused: s.paused || {} };
}
async function setState(st) {
  await chrome.storage.session.set(st);
}

// ---- Running code in a page (all frames). page.js is normally already there (content script);
// injecting it again is harmless and covers tabs opened before the extension was installed. ----
async function inPage(tabId, func, args) {
  try {
    await chrome.scripting.executeScript({ target: { tabId, allFrames: true }, world: "MAIN", files: ["page.js"] });
    const res = await chrome.scripting.executeScript({ target: { tabId, allFrames: true }, world: "MAIN", func, args });
    return res.map((r) => r.result);
  } catch (e) {
    // Pages like the Web Store or brave:// settings can't be scripted. Mute still works there.
    return [];
  }
}

const pageSetVolume = (f) => window.__micmixer && window.__micmixer.setFactor(f);
const pagePause = () => (window.__micmixer ? window.__micmixer.pause() : 0);
const pagePlay = () => (window.__micmixer ? window.__micmixer.play() : 0);

// ---- Reporting ----
async function buildState() {
  const st = await getState();
  const tabs = await chrome.tabs.query({});
  const out = [];
  let changed = false;
  for (const t of tabs) {
    if (t.audible && !st.seen[t.id]) {
      st.seen[t.id] = true;
      changed = true;
    }
    // Browsers keep a tab "audible" for ~2 s after the sound stops, so only treat it as resumed
    // (from the page itself) once it has kept playing well past that.
    if (t.audible && st.paused[t.id] && Date.now() - st.paused[t.id] > 5000) {
      delete st.paused[t.id];
      changed = true;
    }
    const vol = st.volumes[t.id] ?? 1;
    const muted = !!(t.mutedInfo && t.mutedInfo.muted);
    const paused = !!st.paused[t.id];
    if (!(t.audible || muted || paused || vol !== 1 || st.seen[t.id])) continue;
    let site = "";
    try { site = new URL(t.url || t.pendingUrl || "").hostname.replace(/^www\./, ""); } catch (e) {}
    out.push({ id: t.id, title: t.title || site || "Tab", site, audible: !!t.audible, muted, paused, volume: vol });
  }
  if (changed) await setState(st);
  return { type: "state", browser: browserName(), version: VERSION, tabs: out };
}

function scheduleSend() {
  if (sendTimer) return;
  sendTimer = setTimeout(async () => {
    sendTimer = null;
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify(await buildState()));
    }
  }, 150);
}

// ---- Commands from MicMixer ----
async function handle(msg) {
  if (msg.type === "mute") {
    await chrome.tabs.update(msg.tab, { muted: !!msg.muted }).catch(() => {});
  } else if (msg.type === "volume") {
    const v = Math.min(1, Math.max(0, Number(msg.volume) || 0));
    const st = await getState();
    st.volumes[msg.tab] = v;
    await setState(st);
    await inPage(msg.tab, pageSetVolume, [v]);
  } else if (msg.type === "pause") {
    const n = (await inPage(msg.tab, pagePause, [])).reduce((a, b) => a + (b || 0), 0);
    if (n > 0) {
      const st = await getState();
      st.paused[msg.tab] = Date.now();
      await setState(st);
    }
  } else if (msg.type === "play") {
    await inPage(msg.tab, pagePlay, []);
    const st = await getState();
    delete st.paused[msg.tab];
    await setState(st);
  } else if (msg.type === "reload") {
    // MicMixer updated the extension's files on disk; load the new version.
    chrome.runtime.reload();
    return;
  }
  scheduleSend();
}

// ---- Connection ----
function connect() {
  if (connecting || (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING))) return;
  connecting = true;
  let sock;
  try {
    sock = new WebSocket(WS_URL);
  } catch (e) {
    connecting = false;
    return;
  }
  ws = sock;
  sock.onopen = () => {
    connecting = false;
    scheduleSend();
    // Regular traffic keeps the service worker awake while MicMixer is running.
    clearInterval(pingTimer);
    pingTimer = setInterval(() => {
      if (sock.readyState === WebSocket.OPEN) sock.send('{"type":"ping"}');
    }, 20000);
  };
  sock.onmessage = (ev) => {
    try { handle(JSON.parse(ev.data)); } catch (e) {}
  };
  sock.onclose = () => {
    connecting = false;
    clearInterval(pingTimer);
    if (ws === sock) ws = null;
  };
  sock.onerror = () => {
    // MicMixer isn't running; try again later.
  };
}

// ---- Events ----
chrome.tabs.onUpdated.addListener(async (tabId, info) => {
  if (info.status === "complete") {
    const st = await getState();
    const v = st.volumes[tabId];
    if (v !== undefined && v !== 1) inPage(tabId, pageSetVolume, [v]); // a reload starts at 100%
    if (st.paused[tabId]) {
      delete st.paused[tabId];
      await setState(st);
    }
  }
  if ("audible" in info || "mutedInfo" in info || "title" in info || "url" in info || "status" in info) {
    if (info.audible) {
      connect();
      // Started playing again (e.g. from the page's own play button).
      const st = await getState();
      if (st.paused[tabId] && Date.now() - st.paused[tabId] > 1000) {
        delete st.paused[tabId];
        await setState(st);
      }
    }
    scheduleSend();
  }
});
chrome.tabs.onRemoved.addListener(async (tabId) => {
  const st = await getState();
  delete st.volumes[tabId];
  delete st.seen[tabId];
  delete st.paused[tabId];
  await setState(st);
  scheduleSend();
});

chrome.alarms.create("micmixer-reconnect", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener(() => connect());
chrome.runtime.onStartup.addListener(connect);
chrome.runtime.onInstalled.addListener(connect);
connect();
