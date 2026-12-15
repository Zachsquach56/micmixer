// Runs on the browser's audio thread (not the page's main thread), so page stutters can't glitch
// the captured audio. Collects 48 kHz stereo into 16-bit chunks of 4096 frames for share.js.
class MicMixerCapture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buf = new Int16Array(4096 * 2);
    this.n = 0;
    this.peak = 0;
  }
  process(inputs) {
    const inp = inputs[0];
    if (!inp || inp.length === 0) return true;
    const l = inp[0];
    const r = inp.length > 1 ? inp[1] : inp[0];
    for (let i = 0; i < l.length; i++) {
      const a = l[i], b = r[i];
      const pa = a < 0 ? -a : a, pb = b < 0 ? -b : b;
      if (pa > this.peak) this.peak = pa;
      if (pb > this.peak) this.peak = pb;
      this.buf[this.n++] = Math.max(-32768, Math.min(32767, a * 32767));
      this.buf[this.n++] = Math.max(-32768, Math.min(32767, b * 32767));
      if (this.n === this.buf.length) {
        if (this.peak >= 1e-5) this.port.postMessage(this.buf, [this.buf.buffer]); // silence: send nothing
        this.buf = new Int16Array(4096 * 2);
        this.n = 0;
        this.peak = 0;
      }
    }
    return true;
  }
}
registerProcessor("micmixer-capture", MicMixerCapture);
