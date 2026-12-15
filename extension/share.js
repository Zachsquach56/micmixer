// Sends this tab's audio to MicMixer's virtual mic while the tab is ticked in MicMixer.
// Runs in the extension's isolated world (the website can't see or change it). Audio from the
// page's <audio>/<video> elements is copied with captureStream() (playback isn't affected),
// converted to 48 kHz 16-bit stereo and handed to the extension's background, which forwards it to
// MicMixer on this computer. Nothing is sent anywhere else.
(() => {
  if (window.__micmixerShare) return;
  const RATE = 48000;
  const st = { ctx: null, proc: null, port: null, timer: null, elements: new Map(), starting: false };
  window.__micmixerShare = st;

  function toBase64(bytes) {
    let s = "";
    for (let i = 0; i < bytes.length; i += 0x8000) {
      s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    }
    return btoa(s);
  }

  function attach(el) {
    if (st.elements.has(el)) return;
    let stream;
    try {
      stream = el.captureStream ? el.captureStream() : null;
    } catch (e) {
      st.elements.set(el, null); // e.g. protected (DRM) media
      return;
    }
    if (!stream) return;
    st.elements.set(el, null);
    const connect = () => {
      if (st.elements.get(el) || !st.ctx || stream.getAudioTracks().length === 0) return;
      try {
        const src = st.ctx.createMediaStreamSource(stream);
        src.connect(st.proc);
        st.elements.set(el, src);
      } catch (e) {}
    };
    connect();
    stream.addEventListener("addtrack", connect);
  }

  function scan() {
    document.querySelectorAll("video, audio").forEach(attach);
    for (const el of st.elements.keys()) {
      if (!el.isConnected) {
        const src = st.elements.get(el);
        if (src) try { src.disconnect(); } catch (e) {}
        st.elements.delete(el);
      }
    }
    if (st.ctx && st.ctx.state === "suspended") st.ctx.resume().catch(() => {});
  }

  const send = (int16) => {
    if (st.port) st.port.postMessage({ b64: toBase64(new Uint8Array(int16.buffer)) });
  };

  // Preferred: an AudioWorklet on the audio thread. Fallback (if a site blocks it): the older
  // ScriptProcessor on the main thread, which can click when the page is busy.
  async function makeProcessor(ctx) {
    try {
      await ctx.audioWorklet.addModule(chrome.runtime.getURL("capture-worklet.js"));
      const node = new AudioWorkletNode(ctx, "micmixer-capture", {
        numberOfInputs: 1,
        numberOfOutputs: 1,
        outputChannelCount: [2],
        channelCount: 2,
        channelCountMode: "explicit",
      });
      node.port.onmessage = (e) => send(e.data);
      st.mode = "worklet";
      return node;
    } catch (e) {
      return makeScriptProcessor(ctx);
    }
  }

  function makeScriptProcessor(ctx) {
    st.mode = "fallback";
    const proc = ctx.createScriptProcessor(4096, 2, 2);
    proc.onaudioprocess = (e) => {
      const l = e.inputBuffer.getChannelData(0);
      const r = e.inputBuffer.numberOfChannels > 1 ? e.inputBuffer.getChannelData(1) : l;
      let peak = 0;
      for (let i = 0; i < l.length; i++) peak = Math.max(peak, Math.abs(l[i]), Math.abs(r[i]));
      if (peak < 1e-5) return; // silence: send nothing
      const out = new Int16Array(l.length * 2);
      for (let i = 0; i < l.length; i++) {
        out[2 * i] = Math.max(-32768, Math.min(32767, l[i] * 32767));
        out[2 * i + 1] = Math.max(-32768, Math.min(32767, r[i] * 32767));
      }
      send(out);
    };
    return proc;
  }

  async function start() {
    if (st.ctx || st.starting) return;
    st.starting = true;
    const ctx = new AudioContext({ sampleRate: RATE });
    const proc = await makeProcessor(ctx);
    st.starting = false;
    st.ctx = ctx;
    st.proc = proc;
    // The processor only runs when connected to the output; route it through a silent gain so
    // nothing is played twice.
    const silent = ctx.createGain();
    silent.gain.value = 0;
    proc.connect(silent);
    silent.connect(ctx.destination);
    st.port = chrome.runtime.connect({ name: "micmixer-audio" });
    st.port.onDisconnect.addListener(stop);
    st.port.postMessage({ mode: st.mode });
    scan();
    st.timer = setInterval(scan, 1000);
  }

  function stop() {
    clearInterval(st.timer);
    st.timer = null;
    for (const src of st.elements.values()) if (src) try { src.disconnect(); } catch (e) {}
    st.elements.clear();
    if (st.port) try { st.port.disconnect(); } catch (e) {}
    st.port = null;
    if (st.ctx) st.ctx.close().catch(() => {});
    st.ctx = null;
    st.proc = null;
  }

  chrome.runtime.onMessage.addListener((msg) => {
    if (msg && msg.type === "share-start") start();
    else if (msg && msg.type === "share-stop") stop();
  });
})();
