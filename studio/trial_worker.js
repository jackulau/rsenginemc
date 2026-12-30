import { WasmEngine } from './wasm_bridge.js';

let enginePromise = null;

function getEngine(wasmUrl = null) {
  if (!enginePromise) {
    enginePromise = WasmEngine.load(wasmUrl || new URL('./rsforge.wasm', import.meta.url)).catch((err) => {
      enginePromise = null;
      throw err;
    });
  }
  return enginePromise;
}

self.onmessage = async (e) => {
  const msg = e.data || {};
  const reqId = msg.reqId;
  try {
    if (msg.type === 'init') {
      if (!enginePromise) {
        const p = msg.module instanceof WebAssembly.Module
          ? WasmEngine.fromModule(msg.module)
          : WasmEngine.load(msg.wasmUrl || new URL('./rsforge.wasm', import.meta.url));
        enginePromise = p.catch((err) => {
          enginePromise = null;
          throw err;
        });
      }
      await enginePromise;
      if (reqId !== undefined) {
        self.postMessage({ type: 'init_ack', reqId, ok: true });
      }
      return;
    }

    if (msg.type === 'rpc') {
      const eng = await getEngine(msg.wasmUrl);
      const result = eng.call(msg.method, msg.params || {});
      self.postMessage({ type: 'rpc_result', reqId, ok: true, result });
      return;
    }

    // Default / 'run_trials' (also supports legacy payloads without `type`)
    const { circuit, version, trials, indices } = msg;
    const eng = await getEngine(msg.wasmUrl);
    const result = eng.call('run_trials', {
      circuit,
      trials,
      version: version || undefined,
      max_threads: 1,
    });
    self.postMessage({ type: 'trials_result', reqId, ok: true, result, indices });
  } catch (err) {
    self.postMessage({ type: 'error', reqId, ok: false, error: err?.message || String(err) });
  }
};
