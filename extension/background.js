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
// volumes: { tabId: 0..1 }  seen: { tabId: true } (played sound)  paused: { tabId: time } (paused by
// MicMixer)  shared: { tabId: true } (audio sent to MicMixer's virtual mic)  sendOnly: { tabId: true }
// (shared but muted here, so only the call hears it; we muted it, so we unmute it later)
async function getState() {
  const s = await chrome.storage.session.get(["volumes", "seen", "paused", "shared", "sendOnly"]);
  return {
    volumes: s.volumes || {},
    seen: s.seen || {},
    paused: s.paused || {},
    shared: s.shared || {},
    sendOnly: s.sendOnly || {},
  };
}

// "Send only": mute the tab in the browser; its audio copy for the call keeps flowing.
async function setSendOnly(st, tabId, on) {
  if (on && !st.sendOnly[tabId]) {
    st.sendOnly[tabId] = true;
    await chrome.tabs.update(tabId, { muted: true }).catch(() => {});
  } else if (!on && st.sendOnly[tabId]) {
    delete st.sendOnly[tabId];
    await chrome.tabs.update(tabId, { muted: false }).catch(() => {});
  }
}

// ---- Sending a tab's audio to MicMixer's virtual mic ----
async function startSharing(tabId) {
  try {
    await chrome.scripting.executeScript({ target: { tabId, allFrames: true }, files: ["share.js"] });
    await chrome.tabs.sendMessage(tabId, { type: "share-start" });
  } catch (e) {
    // Pages like brave:// settings can't be shared.
  }
}
async function stopSharing(tabId) {
  try {
    await chrome.tabs.sendMessage(tabId, { type: "share-stop" });
  } catch (e) {}
}

// share.js in each shared tab/frame sends 48 kHz 16-bit stereo chunks; forward them as binary:
// [tab id u32][frame id u32][sample rate u32][samples...], little-endian.
const captureMode = {};
chrome.runtime.onConnect.addListener((port) => {
  if (port.name !== "micmixer-audio" || !port.sender || !port.sender.tab) return;
  const tabId = port.sender.tab.id;
  const frameId = port.sender.frameId || 0;
  port.onMessage.addListener((msg) => {
    if (msg && msg.mode) {
      captureMode[tabId] = msg.mode; // "worklet" or "fallback" (reported for troubleshooting)
      scheduleSend();
      return;
    }
    if (!ws || ws.readyState !== WebSocket.OPEN || !msg || typeof msg.b64 !== "string") return;
    const bin = atob(msg.b64);
    const buf = new Uint8Array(12 + bin.length);
    const dv = new DataView(buf.buffer);
    dv.setUint32(0, tabId, true);
    dv.setUint32(4, frameId, true);
    dv.setUint32(8, 48000, true);
    for (let i = 0; i < bin.length; i++) buf[12 + i] = bin.charCodeAt(i);
    ws.send(buf);
  });
});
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
    const shared = !!st.shared[t.id];
    const sendOnly = !!st.sendOnly[t.id];
    if (!(t.audible || muted || paused || shared || vol !== 1 || st.seen[t.id])) continue;
    let site = "";
    try { site = new URL(t.url || t.pendingUrl || "").hostname.replace(/^www\./, ""); } catch (e) {}
    // A send-only tab is muted by us, not by the user: report it as not muted.
    out.push({
      id: t.id, title: t.title || site || "Tab", site, audible: !!t.audible,
      muted: muted && !sendOnly, paused, shared, hear: !sendOnly, volume: vol,
      capture: shared ? captureMode[t.id] || "" : "",
    });
  }
  if (changed) await setState(st);
  return { type: "state", browser: browserName(), version: VERSION, protocol: 1, capabilities: ["focus","pcm48"], tabs: out };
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
  if (msg.type === "refresh") {
    scheduleSend();
    return;
  }
  if (msg.type === "focus") {
    const tab = await chrome.tabs.update(msg.tab, {active:true}).catch(() => null);
    if (tab) await chrome.windows.update(tab.windowId, {focused:true}).catch(() => {});
    return;
  }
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
  } else if (msg.type === "share") {
    const st = await getState();
    if (msg.on) {
      const wasShared = !!st.shared[msg.tab];
      st.shared[msg.tab] = true;
      await setSendOnly(st, msg.tab, msg.hear === false);
      await setState(st);
      if (!wasShared) await startSharing(msg.tab);
    } else {
      delete st.shared[msg.tab];
      await setSendOnly(st, msg.tab, false);
      await setState(st);
      await stopSharing(msg.tab);
    }
  } else if (msg.type === "share-none") {
    const st = await getState();
    for (const id of Object.keys(st.shared)) await stopSharing(Number(id));
    for (const id of Object.keys(st.sendOnly)) await setSendOnly(st, Number(id), false);
    st.shared = {};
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
    if (st.shared[tabId]) startSharing(tabId); // keep sending after the page reloads/navigates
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
  delete st.shared[tabId];
  delete st.sendOnly[tabId];
  await setState(st);
  scheduleSend();
});

chrome.alarms.create("micmixer-reconnect", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener(() => connect());
chrome.runtime.onStartup.addListener(connect);
chrome.runtime.onInstalled.addListener(connect);
connect();
