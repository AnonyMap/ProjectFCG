// Run with node --test web/pfcg.test.cjs. No browser or disk writes required.
const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const { webcrypto } = require('node:crypto');
const source = fs.readFileSync(__dirname + '/pfcg.js', 'utf8');

function browser() {
  const storage = new Map();
  const live = new Set();
  const localStorage = {
    get length() { return storage.size; },
    key: i => [...storage.keys()][i],
    getItem: key => storage.get(key) ?? null,
    setItem: (key, value) => storage.set(key, value),
    removeItem: key => storage.delete(key),
  };
  const locks = {
    request(name, fn) { live.add(name); return fn(); },
    async query() { return { held: [...live].map(name => ({ name })) }; },
  };
  return {
    tab() {
      const context = vm.createContext({
        crypto: webcrypto, localStorage, navigator: { locks }, window: { addEventListener(type, fn) { this[type] = fn; } },
      });
      vm.runInContext(source, context);
      return context;
    },
    close(tab) { live.delete(tab.pfcg_recovery_key()); },
  };
}

function file(name, text) {
  return {
    name, writes: [],
    async getFile() { return { name, arrayBuffer: async () => Buffer.from(text) }; },
    async createWritable() {
      return { write: async bytes => this.writes.push(Buffer.from(bytes).toString()), close: async () => {} };
    },
  };
}

test('rejecting a second file keeps the original Save and AutoSave target', async () => {
  const tab = browser().tab();
  const a = file('A.pfcg', '{}');
  const b = file('B.pfcg', 'invalid');
  const files = [a, b];
  tab.window.showOpenFilePicker = async () => [files.shift()];
  const first = await tab.pfcg_open('project');
  tab.pfcg_accept_handle(first.handle);
  await tab.pfcg_save(Buffer.from('first'));
  const rejected = await tab.pfcg_open('project');
  assert.throws(() => JSON.parse(Buffer.from(rejected.bytes).toString()));
  assert.equal(tab.pfcg_can_write_quietly(), true);
  await tab.pfcg_save(Buffer.from('second'));
  assert.deepEqual(a.writes, ['first', 'second']);
  assert.deepEqual(b.writes, []);
});

test('Save As returns the filename before writing and commits only after success', async () => {
  const tab = browser().tab();
  const a = file('A.pfcg', '{}');
  const b = file('Apollo.pfcg', '');
  tab.pfcg_accept_handle(a);
  tab.window.showSaveFilePicker = async () => b;
  const dest = await tab.pfcg_pick_destination('Project1.pfcg', 'pfcg');
  assert.equal(dest.name, 'Apollo.pfcg');
  assert.deepEqual(b.writes, []);
  const create = b.createWritable;
  b.createWritable = async () => { throw Error('failed'); };
  await assert.rejects(tab.pfcg_write_destination(dest, Buffer.from('plan'), 'pfcg'));
  await tab.pfcg_save(Buffer.from('original'));
  assert.deepEqual(a.writes, ['original']);
  b.createWritable = create;
  await tab.pfcg_write_destination(dest, Buffer.from('plan'), 'pfcg');
  await tab.pfcg_save(Buffer.from('updated'));
  assert.deepEqual(b.writes, ['plan', 'updated']);
});

test('tabs have independent recovery copies and can discover closed and legacy copies', async () => {
  const env = browser();
  const a = env.tab(), b = env.tab();
  await a.pfcg_recovery_keys();
  const ka = a.pfcg_recovery_key(), kb = b.pfcg_recovery_key();
  assert.notEqual(ka, kb);
  a.pfcg_store_set(ka, 'A');
  assert.deepEqual([...await b.pfcg_recovery_keys()], []);
  b.pfcg_store_set(kb, 'B');
  b.pfcg_store_remove(kb);
  assert.equal(a.pfcg_store_get(ka), 'A');
  env.close(a);
  b.pfcg_store_set('projectfcg.autorecover', 'legacy');
  assert.deepEqual([...await env.tab().pfcg_recovery_keys()], [ka, 'projectfcg.autorecover']);
});

test('custom shortcuts exclude browser commands and only offer intercepted letters', () => {
  const tab = browser().tab();
  for (const key of 'NTWRQ') assert.equal(tab.pfcg_shortcut_allowed(key), false);
  assert.equal(tab.pfcg_shortcut_allowed('L'), true);
  for (const key of 'ABCDEFGHIJKLMNOPQRSTUVWXYZ') {
    if (!tab.pfcg_shortcut_allowed(key)) continue;
    for (const modifier of ['ctrlKey', 'metaKey']) {
      let intercepted = false;
      tab.window.keydown({ key, [modifier]: true, shiftKey: true,
        preventDefault() { intercepted = true; } });
      assert.equal(intercepted, true, key);
    }
  }
});

test('Save As distinguishes separate files even when names match', async () => {
  const tab = browser().tab();
  const original = file('Plan.pfcg', '{}');
  tab.pfcg_accept_handle(original);
  const dest = file('Plan.pfcg', '{}');
  tab.window.showSaveFilePicker = async () => dest;
  dest.isSameEntry = async other => other === original;
  assert.equal((await tab.pfcg_pick_destination('Plan.pfcg', 'pfcg')).sameFile, true);
  dest.isSameEntry = async () => false;
  assert.equal((await tab.pfcg_pick_destination('Plan.pfcg', 'pfcg')).sameFile, false);
});
