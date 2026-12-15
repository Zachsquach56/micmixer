// Runs inside every page (main world, before the page's own scripts). Keeps track of the page's
// <audio>/<video> elements so MicMixer can scale their volume and pause/resume them.
// It does nothing until MicMixer asks for something; no data leaves the page.
(() => {
  if (window.__micmixer) return;
  const proto = HTMLMediaElement.prototype;
  const desc = Object.getOwnPropertyDescriptor(proto, "volume");
  const origPlay = proto.play;
  const intended = new WeakMap(); // the volume the site asked for
  const known = new Set(); // media elements that have played (also ones not in the page, like `new Audio()`)

  const st = {
    factor: 1,
    pausedByUs: [],

    apply(el) {
      let iv = intended.get(el);
      if (iv === undefined) {
        iv = desc.get.call(el);
        intended.set(el, iv);
      }
      try { desc.set.call(el, Math.min(1, Math.max(0, iv * st.factor))); } catch (e) {}
    },

    all() {
      const s = new Set(known);
      document.querySelectorAll("video, audio").forEach((e) => s.add(e));
      for (const e of known) if (!e.isConnected && e.paused) known.delete(e);
      return [...s];
    },

    setFactor(f) {
      st.factor = f;
      st.all().forEach((e) => st.apply(e));
    },

    pause() {
      const playing = st.all().filter((e) => !e.paused);
      playing.forEach((e) => { try { e.pause(); } catch (_) {} });
      if (playing.length) st.pausedByUs = playing;
      return playing.length;
    },

    play() {
      let list = st.pausedByUs.filter((e) => e.paused && !e.ended);
      if (!list.length) list = st.all().filter((e) => e.paused && e.currentTime > 0 && !e.ended).slice(0, 1);
      st.pausedByUs = [];
      list.forEach((e) => { const p = origPlay.call(e); if (p && p.catch) p.catch(() => {}); });
      return list.length;
    },
  };

  Object.defineProperty(proto, "volume", {
    configurable: true,
    enumerable: desc.enumerable,
    get() {
      const iv = intended.get(this);
      return iv === undefined ? desc.get.call(this) : iv;
    },
    set(v) {
      if (typeof v !== "number" || !(v >= 0 && v <= 1)) return desc.set.call(this, v); // keep native errors
      intended.set(this, v);
      desc.set.call(this, Math.min(1, Math.max(0, v * st.factor)));
    },
  });
  proto.play = function (...args) {
    known.add(this);
    st.apply(this);
    return origPlay.apply(this, args);
  };
  document.addEventListener(
    "play",
    (e) => {
      if (e.target instanceof HTMLMediaElement) {
        known.add(e.target);
        st.apply(e.target);
      }
    },
    true,
  );

  Object.defineProperty(window, "__micmixer", { value: st, configurable: false, enumerable: false });
})();
