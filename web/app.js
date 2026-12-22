// The page's half of Cuba in the browser (the other half is studio/src/web.rs).
import init, { kept, picked, start, workers_ready } from './cuba.js';

const $ = (s) => document.querySelector(s);
const say = (t) => { $('#say').textContent = t; };
let broken = false, dirty = false;
function fail(why) {
  if (broken) return;
  broken = true;
  console.error(why);
  $('#fail span').textContent = why;
  $('#fail').hidden = false;
}
$('#fail button').onclick = () => { dirty = false; location.reload(); };

// Files Cuba keeps in this browser: saved designs, the autosave, recent files, finished steps.
const db = await new Promise((ok) => {
  try {
    const r = indexedDB.open('cuba', 1);
    r.onupgradeneeded = () => r.result.createObjectStore('files');
    r.onsuccess = () => ok(r.result);
    r.onerror = () => ok(null);
  } catch { ok(null); }
});
const put = (f) => { if (db) { try { f(db.transaction('files', 'readwrite').objectStore('files')); } catch (e) { console.warn(e); } } };
function all() {
  return new Promise((ok) => {
    if (!db) return ok([]);
    const out = [], s = db.transaction('files').objectStore('files').openCursor();
    s.onsuccess = () => { const c = s.result; if (!c) return ok(out); out.push([c.key, c.value]); c.continue(); };
    s.onerror = () => ok(out);
  });
}

const input = document.createElement('input');
input.type = 'file';
input.style.display = 'none';
document.body.append(input);
let tag = 0;
input.onchange = async () => {
  const f = input.files[0];
  input.value = '';
  if (f) { try { picked(tag, f.name, new Uint8Array(await f.arrayBuffer())); } catch (e) { fail(String(e)); } }
};

globalThis.cubaHost = {
  // Phones grey out files whose type they do not know, .cuba among them: there, show every file.
  pick(accept, t) { tag = t; input.accept = matchMedia('(pointer: coarse)').matches ? '' : accept; input.click(); },
  saveName(stem, ext) {
    const n = prompt('File name', stem);
    if (n === null || !n.trim()) return undefined;
    return n.trim().toLowerCase().endsWith('.' + ext) ? n.trim() : n.trim() + '.' + ext;
  },
  // The bytes are a view of memory shared with the workers: copy them before they change.
  store(path, data) { const d = data.slice(); put((s) => s.put({ d, t: Date.now() }, path)); },
  forget(path) { put((s) => s.delete(path)); },
  download(name, data) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([data.slice()], { type: 'application/octet-stream' }));
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 60000);
  },
  unsaved(yes) { dirty = yes; },
  // Which keyboard a phone shows for the text field egui types through.
  numberKeys(yes) { for (const i of document.querySelectorAll('input[type=text]')) i.inputMode = yes ? 'decimal' : 'text'; },
  failed(why) { fail('Cuba stopped: ' + why + '. Reload to go on; your last autosave is kept in this browser.'); },
};
addEventListener('beforeunload', (e) => { if (dirty) e.preventDefault(); });

// A phone's keyboard covers the page: keep Cuba in the part that still shows.
if (globalThis.visualViewport && matchMedia('(pointer: coarse)').matches) {
  const fit = () => {
    const v = visualViewport, up = innerHeight - v.height > 80;
    $('#cuba').style.height = up ? v.height + 'px' : '';
    $('#cuba').style.top = up ? v.offsetTop + 'px' : '';
  };
  visualViewport.addEventListener('resize', fit);
  visualViewport.addEventListener('scroll', fit);
}

// Everything is fetched from next to this file: each version of Cuba lives in a folder of its own, so a
// browser that kept files of an older version cannot mix the two.
const here = (f) => new URL(f, import.meta.url);

// The program, unpacked and compiled while it downloads.
async function program() {
  const r = await fetch(here('cuba_bg.wasm.gz'));
  if (!r.ok) throw Error('Cuba could not be downloaded (' + r.status + '). Check the connection and reload.');
  const size = await fetch(here('size.json')).then((x) => x.json()).catch(() => ({ gz: 0 }));
  let got = 0;
  const count = new TransformStream({ transform(c, o) {
    got += c.length;
    if (size.gz) { $('#bar i').style.width = Math.min(100, got / size.gz * 100) + '%'; say(`Loading ${(got / 1e6).toFixed(0)} of ${(size.gz / 1e6).toFixed(0)} MB…`); }
    o.enqueue(c);
  }, flush() { say('Starting…'); } });
  const body = r.body.pipeThrough(count).pipeThrough(new DecompressionStream('gzip'));
  return WebAssembly.compileStreaming(new Response(body, { headers: { 'Content-Type': 'application/wasm' } }));
}

try {
  if (!globalThis.crossOriginIsolated) throw Error('This page was not served with the headers Cuba needs to use several processor cores.');
  const [module, files] = await Promise.all([program(), all()]);
  const wasm = await init({ module_or_path: module, thread_stack_size: 8 << 20 });
  for (const [path, v] of files) kept(path, v.d, v.t);
  const phone = matchMedia('(pointer: coarse)').matches;
  const asked = +new URLSearchParams(location.search).get('workers'); // for tests
  const n = asked || Math.max(2, Math.min(navigator.hardwareConcurrency || 4, phone ? 4 : 8));
  for (let i = 0; i < n; i++) {
    const w = new Worker(here('worker.js'), { type: 'module', name: 'cuba-' + i });
    w.onerror = (e) => cubaHost.failed(e.message || 'a worker did not start');
    w.onmessage = (e) => { if (e.data.failed) cubaHost.failed(e.data.failed); };
    w.postMessage({ module, memory: wasm.memory });
  }
  await start($('#cuba'));
  $('#cuba').style.visibility = 'visible';
  $('#boot').remove();
  $('#cuba').focus();
  globalThis.cubaWorkers = workers_ready;
} catch (e) { say(''); fail((e && e.message) || String(e)); }
