/**
 * Zero-dependency WebAssembly + Optional Native Bridge for RSEngineMC Studio.
 * Works identically in Chrome, Firefox, Safari, Web Workers, and Node.js.
 */

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8');

// Flagged like an RPC error so callAsync does not rerun the job on the main thread after a deliberate stop.
function poolTerminatedError() {
  const err = new Error('Worker pool terminated');
  err._isWorkerRpcError = true;
  return err;
}

export class WasmEngine {
  constructor(instance, module = null, wasmUrl = null) {
    this.instance = instance;
    this.module = module;
    this.wasmUrl = wasmUrl;
    this.exports = instance.exports;
    this.reqId = 1;
    this._inPtr = 0;
    this._inCap = 0;
    this.nativeBridge = null;
    this._workerPool = [];
    this._workerQueue = [];
    this._workerReqId = 1;
    this._poolEpoch = 0;
    this._maxWorkers = typeof navigator !== 'undefined'
      ? Math.max(1, Math.min(navigator.hardwareConcurrency || 4, 8))
      : 4;
  }

  static async fromModule(mod, wasmUrl = null) {
    const instance = await WebAssembly.instantiate(mod, {});
    return new WasmEngine(instance, mod, wasmUrl);
  }

  static async load(wasmSource = './rsforge.wasm') {
    if (wasmSource instanceof WebAssembly.Module) {
      return await WasmEngine.fromModule(wasmSource);
    }

    let resolvedUrl = null;
    if (typeof wasmSource === 'string' || wasmSource instanceof URL) {
      if (typeof window !== 'undefined' && window.location?.href) {
        try {
          resolvedUrl = new URL(wasmSource, window.location.href).href;
        } catch {
          resolvedUrl = String(wasmSource);
        }
      } else {
        resolvedUrl = String(wasmSource);
      }
    }

    let mod;
    if (wasmSource instanceof ArrayBuffer || ArrayBuffer.isView(wasmSource)) {
      mod = await WebAssembly.compile(wasmSource);
    } else if (typeof fetch === 'function' && !(typeof process !== 'undefined' && process.versions?.node)) {
      const resp = await fetch(wasmSource);
      if (!resp.ok) throw new Error(`Failed to fetch ${wasmSource}: HTTP ${resp.status}`);
      if (typeof WebAssembly.compileStreaming === 'function') {
        const clone = resp.clone();
        try {
          mod = await WebAssembly.compileStreaming(resp);
          clone.body?.cancel?.().catch(() => {});
        } catch {
          const bytes = await clone.arrayBuffer();
          mod = await WebAssembly.compile(bytes);
        }
      } else {
        const bytes = await resp.arrayBuffer();
        mod = await WebAssembly.compile(bytes);
      }
    } else {
      // Node.js fallback
      const fs = await import('node:fs/promises');
      const bytes = await fs.readFile(wasmSource);
      mod = await WebAssembly.compile(bytes);
    }
    return await WasmEngine.fromModule(mod, resolvedUrl);
  }

  _canUseWorkers() {
    return typeof Worker !== 'undefined' && typeof window !== 'undefined';
  }

  _spawnPoolWorker() {
    const worker = new Worker(new URL('./trial_worker.js', import.meta.url), { type: 'module' });
    const slot = { worker, busy: false, pending: new Map(), dead: false };

    worker.onmessage = (e) => {
      const data = e.data || {};
      const reqId = data.reqId;
      if (reqId === undefined) return;
      const entry = slot.pending.get(reqId);
      if (!entry) return;
      slot.pending.delete(reqId);
      this._releaseWorker(slot);
      if (data.ok) {
        entry.resolve(data);
      } else {
        const err = new Error(data.error || 'Worker RPC failed');
        err._isWorkerRpcError = true;
        entry.reject(err);
      }
    };

    worker.onerror = (err) => {
      slot.dead = true;
      const idx = this._workerPool.indexOf(slot);
      if (idx !== -1) this._workerPool.splice(idx, 1);
      try { worker.terminate(); } catch {}
      const pending = Array.from(slot.pending.values());
      slot.pending.clear();
      const failure = err instanceof Error ? err : new Error(err?.message || 'Web Worker error');
      for (const p of pending) p.reject(failure);
      this._releaseWorker(slot);
    };

    // Instantiate directly from the pre-compiled WebAssembly.Module (zero re-download & zero recompilation)
    if (this.module instanceof WebAssembly.Module) {
      try {
        worker.postMessage({ type: 'init', module: this.module });
      } catch {
        worker.postMessage({ type: 'init', wasmUrl: this.wasmUrl });
      }
    } else if (this.wasmUrl) {
      worker.postMessage({ type: 'init', wasmUrl: this.wasmUrl });
    }

    this._workerPool.push(slot);
    return slot;
  }

  _acquireWorker() {
    for (const slot of this._workerPool) {
      if (!slot.busy && !slot.dead) {
        slot.busy = true;
        return Promise.resolve(slot);
      }
    }
    if (this._workerPool.length < this._maxWorkers) {
      const slot = this._spawnPoolWorker();
      slot.busy = true;
      return Promise.resolve(slot);
    }
    return new Promise((resolve) => {
      this._workerQueue.push(resolve);
    });
  }

  _releaseWorker(slot) {
    if (slot.dead) {
      if (this._workerQueue.length > 0 && this._workerPool.length < this._maxWorkers) {
        const next = this._workerQueue.shift();
        try {
          const fresh = this._spawnPoolWorker();
          fresh.busy = true;
          next(fresh);
        } catch {
          next(null);
        }
      }
      return;
    }
    if (this._workerQueue.length > 0) {
      const next = this._workerQueue.shift();
      slot.busy = true;
      next(slot);
    } else {
      slot.busy = false;
    }
  }

  async _runOnWorkerPool(payload) {
    const epoch = this._poolEpoch;
    const slot = await this._acquireWorker();
    if (!slot) throw epoch === this._poolEpoch ? new Error('Web Worker pool unavailable') : poolTerminatedError();
    const reqId = this._workerReqId++;
    return await new Promise((resolve, reject) => {
      slot.pending.set(reqId, { resolve, reject });
      try {
        slot.worker.postMessage({ ...payload, reqId });
      } catch (err) {
        slot.pending.delete(reqId);
        this._releaseWorker(slot);
        reject(err);
      }
    });
  }

  terminateWorkers() {
    this._poolEpoch++;
    const pool = this._workerPool.splice(0);
    for (const slot of pool) {
      slot.dead = true;
      try { slot.worker.terminate(); } catch {}
      for (const p of slot.pending.values()) {
        p.reject(poolTerminatedError());
      }
      slot.pending.clear();
    }
    const queued = this._workerQueue.splice(0);
    for (const resolve of queued) resolve(null);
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

  _ensureInputBuffer(len) {
    const need = Math.max(256, len);
    if (this._inPtr && this._inCap >= need) return this._inPtr;
    if (this._inPtr && this._inCap > 0) {
      try { this.exports.dealloc(this._inPtr, this._inCap); } catch {}
    }
    const nextCap = Math.max(need, this._inCap ? this._inCap * 2 : 4096);
    this._inPtr = this.exports.alloc(nextCap);
    this._inCap = nextCap;
    return this._inPtr;
  }

  call(method, params = {}) {
    const req = JSON.stringify({ id: this.reqId++, method, params });
    const reqBytes = encoder.encode(req);
    const ptr = this._ensureInputBuffer(reqBytes.length);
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
  }

  /**
   * Run heavy stateless RPCs (hill_climb, verify_cross_version, verify_symbolic_sat, jit_benchmark, etc.)
   * on a warm pooled Web Worker so the Studio UI stays 100% responsive.
   * Falls back cleanly to synchronous main-thread WASM in Node.js or if Workers are unavailable.
   */
  async callAsync(method, params = {}) {
    if (this._canUseWorkers()) {
      try {
        const msg = await this._runOnWorkerPool({ type: 'rpc', method, params });
        return msg.result;
      } catch (err) {
        if (err && err._isWorkerRpcError) throw err;
      }
    }
    return this.call(method, params);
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
   *  2) Persistent warm Browser Web Worker pool (`studio/trial_worker.js`) when running purely static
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
    if (this._canUseWorkers() && trials.length >= 4) {
      const t0 = performance.now();
      const cores = Math.min(this._maxWorkers, trials.length);
      const chunks = Array.from({ length: cores }, () => []);
      trials.forEach((tr, i) => chunks[i % cores].push({ idx: i, trial: tr }));

      const promises = chunks.map((chunk) =>
        this._runOnWorkerPool({
          type: 'run_trials',
          circuit,
          version,
          trials: chunk.map((c) => c.trial),
          indices: chunk.map((c) => c.idx),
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
