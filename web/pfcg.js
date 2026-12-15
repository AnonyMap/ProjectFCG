// ProjectFCG's link to the browser (loaded before the app; see
// src/app/web.rs, which calls these globals). Files go through the File
// System Access API where there is one (Chrome, Edge), else uploads and
// downloads; preferences and AutoRecover go to localStorage.
let pfcgHandle = null;   // the open project's file, when the browser can save to it
let pfcgWritable = false; // written to (or picked in Save As) since it was opened: no prompt needed
let pfcgDirty = false;
window.addEventListener('beforeunload', (e) => { if (pfcgDirty) { e.preventDefault(); e.returnValue = ''; } });

// Keys the app uses that browsers would act on first: F1–F10 and F12
// (help, reload, Go To, Save As), Ctrl+F/H/G/D… (find, history, bookmarks),
// Ctrl+−/=/0 (the app's delete, zoom and text size, not the page's),
// Alt+arrows/Home/End/PgUp/PgDn (the app's scrolling, not back/forward or
// the home page). The app still receives every one of them. Never Ctrl+C/
// V/X: the clipboard needs the browser's own copy and paste.
// Only advertise letter combinations handled here. In particular, leave
// private windows, restore/close tab, reload and quit to the browser.
const PFCG_CUSTOM_KEYS = new Set(['d', 'f', 'g', 'l', 'y']);
function pfcg_shortcut_allowed(letter) {
  return PFCG_CUSTOM_KEYS.has(letter.toLowerCase());
}
window.addEventListener('keydown', (e) => {
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  const ctrl = (e.ctrlKey || e.metaKey) && !e.altKey;
  const fkey = /^F([1-9]|10|12)$/.test(k);
  const ctrlKey = ctrl && (pfcg_shortcut_allowed(k) || ['a', 'e', 'h', 'j', 'k', 'u', '-', '_', '=', '+', '0', '/', '>', '<', ',', '.'].includes(k));
  const altNav = e.altKey && !e.ctrlKey && ['ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown'].includes(k);
  if (fkey || ctrlKey || altNav) e.preventDefault();
}, true);

const PFCG_TYPES = {
  project: [{ description: 'Projects (ProjectFCG, MPP, XML, Excel)', accept: { 'application/octet-stream': ['.pfcg', '.ganttry', '.gantry', '.xml', '.mpp', '.xlsx'] } }],
  xlsx: [{ description: 'Export Excel', accept: { 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet': ['.xlsx'] } }],
  ics: [{ description: 'Export Calendar', accept: { 'text/calendar': ['.ics'] } }],
  svg: [{ description: 'Milestone Timeline', accept: { 'image/svg+xml': ['.svg'] } }],
  pfcg: [{ description: 'ProjectFCG project', accept: { 'application/octet-stream': ['.pfcg'] } }],
  csv: [{ description: 'CSV', accept: { 'text/csv': ['.csv'] } }],
  xml: [{ description: 'MS Project XML', accept: { 'application/xml': ['.xml'] } }],
  pdf: [{ description: 'PDF', accept: { 'application/pdf': ['.pdf'] } }],
  png: [{ description: 'PNG image', accept: { 'image/png': ['.png'] } }],
};
const PFCG_ACCEPT = { project: '.pfcg,.ganttry,.gantry,.xml,.mpp,.xlsx', csv: '.csv' };

function pfcg_can_save_in_place() { return 'showSaveFilePicker' in window; }
function pfcg_has_handle() { return pfcgHandle !== null; }
// AutoSave writes only when no permission prompt can appear: browsers ask
// only in answer to a click, so a file that was opened (read permission)
// waits for its first Save.
function pfcg_can_write_quietly() { return pfcgHandle !== null && pfcgWritable; }
function pfcg_accept_handle(handle) { pfcgHandle = handle ?? null; pfcgWritable = false; }
function pfcg_forget_handle() { pfcg_accept_handle(null); }
function pfcg_set_title(t) { document.title = t; }
function pfcg_set_dirty(d) { pfcgDirty = d; }

async function pfcg_write(h, bytes) {
  const w = await h.createWritable();
  try { await w.write(bytes); await w.close(); }
  catch (e) { try { await w.abort(); } catch (_) {} throw e; }
}

function pfcg_download(name, bytes, mime) {
  const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
  const a = document.createElement('a');
  a.href = url; a.download = name; document.body.appendChild(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}

// Resolves to {name, bytes} or null (cancelled).
async function pfcg_open(kind) {
  if ('showOpenFilePicker' in window) {
    try {
      const [h] = await window.showOpenFilePicker({ id: 'pfcg', types: PFCG_TYPES[kind] || [] });
      const f = await h.getFile();
      const bytes = new Uint8Array(await f.arrayBuffer());
      // Rust commits the handle only after parsing the corresponding bytes.
      const handle = kind === 'project' && /\.pfcg$/i.test(f.name) ? h : null;
      return { name: f.name, bytes, handle };
    } catch (e) { if (e.name === 'AbortError') return null; throw e; }
  }
  return new Promise((resolve, reject) => {
    const i = document.createElement('input');
    i.type = 'file'; i.accept = PFCG_ACCEPT[kind] || '';
    i.onchange = async () => {
      const f = i.files[0];
      if (!f) return resolve(null);
      try { resolve({ name: f.name, bytes: new Uint8Array(await f.arrayBuffer()) }); } catch (e) { reject(e); }
    };
    i.oncancel = () => resolve(null);
    i.click();
  });
}

// Pick before serializing so Rust can use the chosen project title.
async function pfcg_pick_destination(name, kind) {
  if (!pfcg_can_save_in_place()) return { name };
  try {
    const handle = await window.showSaveFilePicker({ id: 'pfcg-' + kind, suggestedName: name, types: PFCG_TYPES[kind] || [] });
    const sameFile = kind === 'pfcg' && pfcgHandle !== null &&
      (handle === pfcgHandle || (typeof handle.isSameEntry === 'function' && await handle.isSameEntry(pfcgHandle)));
    return { name: handle.name, handle, sameFile };
  } catch (e) { if (e.name === 'AbortError') return null; throw e; }
}

async function pfcg_write_destination({ name, handle }, data, kind, mime) {
  const bytes = data.slice();
  if (handle) {
    await pfcg_write(handle, bytes);
    if (kind === 'pfcg') { pfcgHandle = handle; pfcgWritable = true; }
  } else {
    pfcg_download(name, bytes, mime);
  }
  return name;
}

async function pfcg_save_as(name, data, kind, mime) {
  const bytes = data.slice(); // wasm view expires while the picker is open
  const dest = await pfcg_pick_destination(name, kind);
  return dest ? pfcg_write_destination(dest, bytes, kind, mime) : null;
}

// Save: back to the open file. Resolves to its name, or null when there's
// no file to save to (then the app asks for one).
async function pfcg_save(data) {
  if (!pfcgHandle) return null;
  const bytes = data.slice();
  const h = pfcgHandle;
  await pfcg_write(h, bytes);
  if (h === pfcgHandle) pfcgWritable = true;
  return h.name;
}

// Print: the PDF in a new tab, where the browser's viewer prints it.
function pfcg_open_pdf(data, name) {
  const url = URL.createObjectURL(new Blob([data.slice()], { type: 'application/pdf' }));
  const w = window.open(url, '_blank');
  if (!w) pfcg_download(name, data.slice(), 'application/pdf');
  setTimeout(() => URL.revokeObjectURL(url), 600000);
  return !!w;
}

function pfcg_store_get(k) { try { return localStorage.getItem(k); } catch (_) { return null; } }
function pfcg_store_set(k, v) { try { localStorage.setItem(k, v); return true; } catch (_) { return false; } }
function pfcg_store_remove(k) { try { localStorage.removeItem(k); } catch (_) {} }

// A fresh key even for duplicated tabs. Keep a Web Lock for the tab's
// lifetime so startup can skip recovery copies still in use.
const pfcgRecoveryPrefix = 'projectfcg.autorecover';
const pfcgRecoveryKey = pfcgRecoveryPrefix + '.' + Array.from(crypto.getRandomValues(new Uint32Array(4))).join('-');
function pfcg_recovery_key() { return pfcgRecoveryKey; }

async function pfcg_recovery_keys() {
  let live = new Set();
  try {
    if (navigator.locks) {
      navigator.locks.request(pfcgRecoveryKey, () => new Promise(() => {})).catch(() => {});
      const { held } = await navigator.locks.query();
      live = new Set(held.map(lock => lock.name));
    }
  } catch (_) { /* Storage still works in browsers without Web Locks. */ }
  const keys = [];
  try {
    for (let i = 0; i < localStorage.length; ++i) {
      const key = localStorage.key(i);
      if (key && (key === pfcgRecoveryPrefix || key.startsWith(pfcgRecoveryPrefix + '.')) &&
          key !== pfcgRecoveryKey && !live.has(key)) keys.push(key);
    }
  } catch (_) {}
  return keys;
}
