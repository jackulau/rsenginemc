/**
 * Zero-dependency WebAssembly + Optional Native Bridge for RSEngineMC Studio.
 * Works identically in Chrome, Firefox, Safari, Web Workers, and Node.js.
 */

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8');

export class WasmEngine {
  constructor(instance) {
    this.instance = instance;
    this.exports = instance.exports;
    this.reqId = 1;
    this.nativeBridge = null;
  }

  static async load(wasmSource = './rsforge.wasm') {
    let bytes;
    if (wasmSource instanceof ArrayBuffer || ArrayBuffer.isView(wasmSource)) {
      bytes = wasmSource;
    } else if (typeof fetch === 'function' && !(typeof process !== 'undefined' && process.versions?.node)) {
      const resp = await fetch(wasmSource);
      if (!resp.ok) throw new Error(`Failed to fetch ${wasmSource}: HTTP ${resp.status}`);
      bytes = await resp.arrayBuffer();
    } else {
      // Node.js fallback
      const fs = await import('node:fs/promises');
      bytes = await fs.readFile(wasmSource);
    }
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new WasmEngine(instance);
  }

  async detectNativeBridge() {
    if (typeof fetch !== 'function' || typeof window === 'undefined') return null;
    const host = window.location?.hostname || '';
    const isLocal = host === 'localhost' || host === '127.0.0.1' || host === '::1' || host === '[::1]';
    if (!isLocal) return null;
    try {
      const r = await fetch('/api/health', { cache: 'no-store' });
      if (r.ok) {
        const j = await r.json();
        if (j && j.ok) {
          this.nativeBridge = j;
          return j;
        }
      }
    } catch {
      // Running as pure static web app (e.g., GitHub Pages) — 100% WASM mode!
    }
    return null;
  }

  call(method, params = {}) {
    const req = JSON.stringify({ id: this.reqId++, method, params });
    const reqBytes = encoder.encode(req);
    const allocLen = Math.max(1, reqBytes.length);
    const ptr = this.exports.alloc(allocLen);
    try {
      const mem = new Uint8Array(this.exports.memory.buffer, ptr, reqBytes.length);
      mem.set(reqBytes);
      const outPtr = this.exports.rpc_call(ptr, reqBytes.length);
      const outLen = this.exports.rpc_result_len();
      const outView = new Uint8Array(this.exports.memory.buffer, outPtr, outLen);
      const respText = decoder.decode(outView);
      const resp = JSON.parse(respText);
      if (!resp.ok) {
        throw new Error(resp.error || `WASM RPC '${method}' failed`);
      }
      return resp.result;
    } finally {
      this.exports.dealloc(ptr, allocLen);
    }
  }

  async callNative(method, params = {}) {
    const resp = await fetch('/api/rpc', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ method, params }),
    });
    const j = await resp.json();
    if (!j.ok) throw new Error(j.error || `Native RPC '${method}' failed`);
    return j.result;
  }

  /**
   * Run parallel trials using:
   *  1) Native 32-core Rust bridge when launched via `python cli.py studio`
   *  2) Browser Web Worker pool (`studio/trial_worker.js`) when running purely static
   *  3) Direct in-thread WASM fallback for tiny suites or Node.js
   */
  async runTrialsParallel(circuit, trials, version = null, preferNative = true) {
    if (preferNative && this.nativeBridge && trials.length >= 2) {
      return await this.callNative('run_trials', {
        circuit,
        trials,
        version: version || undefined,
        max_threads: this.nativeBridge.cpu_cores || 16,
      });
    }
    if (
      typeof Worker !== 'undefined' &&
      typeof window !== 'undefined' &&
      trials.length >= 4
    ) {
      const t0 = performance.now();
      const cores = Math.min(navigator.hardwareConcurrency || 4, trials.length, 16);
      const chunks = Array.from({ length: cores }, () => []);
      trials.forEach((tr, i) => chunks[i % cores].push({ idx: i, trial: tr }));

      const promises = chunks.map(
        (chunk) =>
          new Promise((resolve, reject) => {
            const w = new Worker(new URL('./trial_worker.js', import.meta.url), { type: 'module' });
            w.onmessage = (e) => {
              w.terminate();
              if (e.data.ok) resolve(e.data);
              else reject(new Error(e.data.error));
            };
            w.onerror = (err) => {
              w.terminate();
              reject(err);
            };
            w.postMessage({
              circuit,
              version,
              trials: chunk.map((c) => c.trial),
              indices: chunk.map((c) => c.idx),
            });
          })
      );

      const parts = await Promise.all(promises);
      const merged = new Array(trials.length);
      for (const p of parts) {
        p.indices.forEach((origIdx, k) => {
          merged[origIdx] = p.result.outcomes[k];
        });
      }
      const passed = merged.filter((r) => r && r.passed).length;
      const elapsedMs = Math.max(0.01, performance.now() - t0);
      return {
        total: merged.length,
        passed,
        failed: merged.length - passed,
        threads_used: cores,
        elapsed_ms: elapsedMs,
        outcomes: merged,
        backend: `WebAssembly (${cores} Web Workers)`,
      };
    }

    const t0 = typeof performance !== 'undefined' ? performance.now() : Date.now();
    const res = this.call('run_trials', {
      circuit,
      trials,
      version: version || undefined,
      max_threads: 1,
    });
    const dt = Math.max(0.01, (typeof performance !== 'undefined' ? performance.now() : Date.now()) - t0);
    if (!res.elapsed_ms || res.elapsed_ms <= 0) {
      res.elapsed_ms = dt;
    }
    res.backend = 'WebAssembly (Main Thread)';
    return res;
  }
}
