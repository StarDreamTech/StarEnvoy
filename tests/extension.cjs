// Offline MV3 service worker tests. No browser, network, or real accounts.
'use strict';
const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const test = require('node:test');

const file = (name) => fs.readFileSync(path.join(__dirname, '..', name), 'utf8');
const manifest = JSON.parse(file('extension/manifest.json'));
const id = Array.from(createHash('sha256').update(Buffer.from(manifest.key, 'base64'))
  .digest('hex').slice(0, 32), (c) => String.fromCharCode(97 + parseInt(c, 16))).join('');
const root = 'chrome-extension://' + id + '/';
const sender = { id, url: root + 'popup.html' };
const hello = { action: 'hello', search: { city: '101020100', query: 'Python' }, contacts: 0, interval: 8 };
const tick = () => new Promise((r) => setImmediate(r));

function fixture() {
  const tab = { active: true, id: 12, windowId: 22, url: 'https://www.zhipin.com/web/geek/jobs?city=101020100&query=Python' };
  const events = {};
  const on = (key) => ({ addListener(fn) { events[key] = fn; } });
  const actions = [];
  let socket;
  class Socket {
    constructor(url) {
      assert.equal(url, 'ws://127.0.0.1:54321/starenvoy/v1/123456');
      socket = this;
      this.sent = [];
    }
    send(text) { this.sent.push(JSON.parse(text)); }
    close() { this.closed = true; }
  }
  const context = vm.createContext({
    URL, WebSocket: Socket,
    setInterval() {}, setTimeout() {}, clearTimeout() {}, clearInterval() {},
    importScripts: () => vm.runInContext(file('src/page.js'), context),
    chrome: {
      runtime: { id, getURL: (s) => root + s, onMessage: on('message') },
      action: { setBadgeText() {} },
      tabs: {
        query: async () => [tab], get: async () => tab,
        onUpdated: on('updated'), onRemoved: on('removed'), onActivated: on('activated'),
      },
      scripting: {
        async executeScript({ target, func, args, world }) {
          assert.equal(world, 'ISOLATED');
          assert.equal(target.tabId, 12);
          if (!args) return [{ documentId: 'fixed', result: true }];
          assert.equal(func.name, 'jobPage');
          assert.deepEqual([...target.documentIds], ['fixed']);
          const command = args[0];
          assert.equal(command.personal, true);
          assert.equal(command.search.query, 'Python');
          actions.push(command.action);
          const data = { contact: 'clicked', outcome: 'new', cards: [] }[command.action] ?? true;
          return [{ documentId: 'fixed', result: { data } }];
        },
      },
    },
  });
  vm.runInContext(file('extension/worker.js'), context);
  let reply;
  let seq = 0;
  return {
    tab, events, actions,
    get socket() { return socket; },
    get reply() { return reply; },
    async start(allowContact = false) {
      events.message({ type: 'connect', code: '54321123456', allowContact }, sender, (v) => reply = v);
      await tick();
    },
    async receive(msg) {
      await socket.onmessage({ data: JSON.stringify({ ...msg, id: ++seq }) });
    },
  };
}

test('manifest pins server origin and grants only explicit tab access', () => {
  assert.ok(file('src/personal.rs').includes(root.slice(0, -1)));
  assert.deepEqual(manifest.permissions, ['activeTab', 'scripting']);
  assert.equal(manifest.host_permissions, undefined);
  assert.equal(manifest.content_scripts, undefined);
});

test('rejects other websites, browser pages and lookalike hosts', async () => {
  for (const url of ['https://www.zhipin.com.evil.invalid/web/geek/jobs',
    'https://www.zhipin.com/web/user/', 'http://www.zhipin.com/web/geek/jobs', 'chrome://settings/']) {
    const f = fixture();
    f.tab.url = url;
    await f.start();
    assert.ok(f.reply.error);
    assert.equal(f.socket, undefined);
  }
});

test('only the popup can start a session', async () => {
  const f = fixture();
  f.events.message({ type: 'connect' }, { id, url: 'https://www.zhipin.com/' }, assert.fail);
  await tick();
  assert.equal(f.socket, undefined);
});

test('rejects mismatch and missing consent before first job command', async () => {
  for (const task of [{ ...hello, contacts: 3 }, { ...hello, search: { ...hello.search, city: '101210100' } }]) {
    const f = fixture();
    await f.start();
    await f.receive(task);
    assert.ok(f.reply.error && f.socket.closed);
    assert.deepEqual(f.actions, []);
  }
});

test('pairing pins the document and ignores navigation and contact requests in preview', async () => {
  for (const action of ['contact', 'outcome', 'navigate', 'eval']) {
    const f = fixture();
    await f.start(true);
    await f.receive(hello);
    assert.ok(f.reply.connected);
    await f.receive({ action: 'cards', search: { query: 'changed' } });
    await f.receive({ action });
    assert.deepEqual(f.actions, ['cards']);
    assert.ok(f.socket.closed);
  }
});

test('navigation, tab switch, tab close and manual stop release the session', async () => {
  for (const stop of [(f) => f.events.updated(12, { status: 'loading' }),
    (f) => f.events.activated({ tabId: 13, windowId: 22 }),
    (f) => f.events.removed(12), (f) => f.events.message({ type: 'stop' }, sender, () => {})]) {
    const f = fixture();
    await f.start();
    await f.receive(hello);
    stop(f);
    await f.receive({ action: 'cards' });
    assert.ok(f.socket.closed);
    assert.deepEqual(f.actions, []);
  }
});

test('contact is only allowed after dual confirmation and has an independent cap', async () => {
  const f = fixture();
  await f.start(true);
  await f.receive({ ...hello, contacts: 1 });
  await f.receive({ action: 'contact' });
  await f.receive({ action: 'outcome' });
  await f.receive({ action: 'contact' });
  assert.deepEqual(f.actions, ['contact', 'outcome']);
  assert.ok(f.socket.closed);
});
