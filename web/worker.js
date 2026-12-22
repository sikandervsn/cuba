// One of Cuba's workers: the same program on the same memory, waiting for jobs for ever.
import { initSync, work } from './cuba.js';
self.onmessage = (e) => {
  try { initSync({ module: e.data.module, memory: e.data.memory, thread_stack_size: 8 << 20 }); work(); }
  catch (err) { self.postMessage({ failed: String((err && err.message) || err) }); }
};
