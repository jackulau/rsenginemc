import { WasmEngine } from './wasm_bridge.js';

let enginePromise = null;

async function getEngine() {
  if (!enginePromise) {
    enginePromise = WasmEngine.load(new URL('./rsforge.wasm', import.meta.url));
  }
  return enginePromise;
}

self.onmessage = async (e) => {
  try {
    const { circuit, version, trials, indices } = e.data;
    const eng = await getEngine();
    const result = eng.call('run_trials', {
      circuit,
      trials,
      version: version || undefined,
      max_threads: 1,
    });
    self.postMessage({ ok: true, result, indices });
  } catch (err) {
    self.postMessage({ ok: false, error: err?.message || String(err) });
  }
};
