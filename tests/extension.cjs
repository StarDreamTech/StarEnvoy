// Offline MV3 tests. Chrome's tab API is simulated. No account or network.
'use strict';
const assert = require('node:assert/strict');
const { createHash, randomUUID } = require('node:crypto');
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
const hello = { action: 'hello', id: 1, version: manifest.version, queries: ['C++ & Rust', '后端'],
  city: '101020100', cityName: '上海', contacts: 0, interval: 8 };
const cards = { action: 'cards', opening: true };
const tick = () => new Promise((r) => setImmediate(r));

function fixture(preference) {
  const events = {}, actions = [], urls = [];
  const on = (key) => ({ addListener(fn) { events[key] = fn; } });
  const port = { sent: [], onMessage: on('command'), onDisconnect: on('disconnect'),
    disconnect() { this.closed = true; }, postMessage(msg) { this.sent.push(msg); } };
  const tab = { id: 91, active: false, status: 'complete' };
  const tabs = new Map();
  function navigate(url, tab) {
    urls.push(url);
    events.updated(tab.id, { status: 'loading' }, tab);
    tab.url = url;
    tab.doc = 'document-' + urls.length;
    return tab;
  }
  let now = 0;
  const context = vm.createContext({
    Date: { now: () => now },
    URL, URLSearchParams, crypto: { randomUUID }, clearTimeout() {},
    setTimeout(fn, ms) {
      if (ms === 500 && fn.name === 'watch') events.reconnect = fn;
      else if (ms < 6000) {
        tab.waits = (tab.waits ?? 0) + 1;
        queueMicrotask(() => { tab.onWait?.(); fn(); });
      }
    },
    importScripts: (...files) => files.forEach(name => vm.runInContext(file('src/'+name), context)),
    chrome: {
      runtime: {
        id, getURL: (s) => root + s, onMessage: on('popup'), getManifest: () => manifest,
        onStartup: on('startup'), onInstalled: on('installed'),
        connectNative(name) { assert.equal(name, 'com.stardreamfly.starenvoy'); port.open = true; return port; },
      },
      storage: { local: { async get() {
        if (preference instanceof Error) throw preference;
        if (typeof preference === 'function') return preference();
        return { automatic: preference };
      } } },
      alarms: { onAlarm: on('alarm'), create(name) { events.alarmName = name; } },
      action: { setBadgeText({ text }) { tab.badge = text; } },
      tabs: {
        // The original tab is deliberately unavailable, even for reading.
        query: assert.fail,
        get: async (id) => { assert.ok(tabs.has(id)); return tabs.get(id); },
        create: async ({ url, active }) => {
          assert.equal(active, true);
          assert.ok(tabs.size < 2);
          const item = tabs.size ? {id:92,status:'complete'} : tab;
          tabs.set(item.id,item);
          return navigate(url,item);
        },
        update: async (id, { url }) => { assert.ok(tabs.has(id)); return navigate(url,tabs.get(id)); },
        onRemoved: on('removed'), onUpdated: on('updated'),
      },
      scripting: {
        async executeScript({ target, func, args, world }) {
          assert.equal(world, 'ISOLATED');
          const tab = tabs.get(target.tabId);
          assert.ok(tab);
          const fish = new URL(tab.url).hostname === 'www.yupao.com';
          assert.equal(func.name, fish ? 'yupaoPage' : 'jobPage');
          const cmd = args[0];
          if (!cmd.opening) assert.deepEqual([...target.documentIds], [tab.doc]);
          assert.equal(cmd.personal, true);
          if (!fish && new URL(tab.url).searchParams.get('query') === null) {
            assert.equal(cmd.search.recommend, true);
            assert.equal(cmd.search.cityName, '上海');
          }
          assert.equal(cmd.search.query, new URL(tab.url).searchParams.get(fish ? 'keywords' : 'query'));
          actions.push(cmd.action);
          const data = { contact: 'clicked', outcome: 'new', cards: tab.cards ?? [] }[cmd.action] ?? true;
          return [{ documentId: tab.doc, result: { data } }];
        },
      },
    },
  });
  vm.runInContext(file('extension/worker.js'), context);
  let reply, seq = 1;
  function popup(type, ticket = reply?.ticket) {
    events.popup({ type, ticket }, sender, (v) => { reply = v; });
    return reply;
  }
  async function receive(msg) {
    const before = port.sent.length;
    events.command({ id: ++seq, ...msg });
    await tick();
    return port.sent[before];
  }
  async function start(task = hello) {
    popup('preview');
    events.command(task);
    await tick();
    return reply;
  }
  async function ready(task = hello) {
    await start(task);
    assert.ok(popup('authorize').connected);
    assert.equal((await receive({ action: 'search' })).data, true);
    assert.equal((await receive(cards)).data.length, 0);
  }
  return { events, port, tab, tabs, actions, urls, start, ready, popup, receive,
    advance(ms) { now += ms; } };
}

test('native host is limited to this extension and only the two recruitment hosts is requested', () => {
  assert.ok(file('src/personal.rs').includes(root));
  assert.deepEqual(manifest.permissions, ['nativeMessaging', 'scripting', 'storage', 'alarms']);
  assert.deepEqual(manifest.host_permissions, ['https://www.zhipin.com/*','https://www.yupao.com/*']);
  assert.equal(manifest.content_scripts, undefined);
});

test('only our popup can preview or authorize a specific task', async () => {
  const f = fixture();
  f.events.popup({ type: 'preview' }, { id, url: 'https://www.zhipin.com/' }, assert.fail);
  assert.ok(!f.port.open);
  const preview = await f.start();
  assert.equal(preview.connected, false);
  assert.equal(preview.contacts, 0);
  assert.ok(f.popup('authorize', 'stale').error);
  assert.ok((await f.receive({ action: 'search' })).error);
  assert.equal(f.urls.length, 0);
});

test('mismatched versions, invalid commands and no task are reported before authorization', async () => {
  for (const task of [{ ...hello, version: '2.1.0' }, { ...hello, queries: [] },
    { ...hello, contacts: -1 }, { ...hello, interval: 1 }, { ...hello, city: 'bad' }, { error: '未启动' }]) {
    const f = fixture();
    assert.ok((await f.start(task)).error && f.port.closed);
    assert.deepEqual(f.urls, []);
  }
});

test('a single authorization opens a visible task tab and reuses it across queries', async () => {
  const f = fixture();
  await f.ready();
  assert.equal(f.urls[0], 'https://www.zhipin.com/web/geek/jobs?query=C%2B%2B+%26+Rust&city=101020100&industry=&position=');
  f.events.removed(12);
  f.events.updated(12, { status: 'loading' }, {});
  assert.equal((await f.receive({ action: 'detail' })).data, true);
  await f.receive({ action: 'search', url: 'https://example.org/' });
  await f.receive(cards);
  assert.equal(new URL(f.urls[1]).searchParams.get('query'), '后端');
  assert.equal(new URL(f.urls[1]).origin, 'https://www.zhipin.com');
  assert.deepEqual(f.actions, ['cards', 'detail', 'cards']);
  assert.ok((await f.receive({ action: 'search' })).error);
  assert.equal(f.urls.length, 2);
});

test('waits for a committed document, without reloading a slow search', async () => {
  const f = fixture();
  await f.start();
  f.popup('authorize');
  await f.receive({ action: 'search' });
  f.tab.status = 'loading';
  assert.equal((await f.receive(cards)).data, 'loading');
  f.tab.status = 'complete';
  f.tab.url = f.urls[0].replace('101020100', '101210100');
  assert.equal((await f.receive(cards)).data, 'mismatch');
  f.tab.url = f.urls[0];
  await f.receive(cards);
  assert.deepEqual(f.actions, ['cards']);
  assert.equal(f.urls.length, 1);
});

test('handles login, verification, URL changes and lookalike hosts before injecting', async () => {
  for (const [url, reason] of [
    ['https://www.zhipin.com/web/user/?fromUrl=x', 'login_required'],
    ['https://www.zhipin.com/web/passport/zp/security.html', 'verification_required'],
    ['https://www.zhipin.com.evil.invalid/web/geek/jobs'],
    ['https://www.zhipin.com/web/geek/jobs?query=changed'],
    ['https://www.zhipin.com/'],
  ]) {
    const f = fixture();
    await f.ready({ ...hello, contacts: 1 });
    f.tab.url = url;
    if (reason) f.events.updated(f.tab.id, { status: 'loading' }, f.tab);
    const result = await f.receive({ action: 'contact' });
    assert.ok(result.error);
    if (reason) assert.equal(result.error, reason);
    assert.deepEqual(f.actions, ['cards']);
  }
});

test('rejects contact in collection mode and arbitrary scripts or links', async () => {
  for (const action of ['contact', 'outcome', 'navigate', 'eval']) {
    const f = fixture();
    await f.ready();
    assert.ok((await f.receive({ action })).error);
    assert.deepEqual(f.actions, ['cards']);
  }
});

test('stop, tab close, desktop completion and disconnect invalidate the ticket', async () => {
  for (const stop of [(f) => f.events.removed(91), (f) => f.popup('stop'),
    (f) => f.receive({ action: 'done' }), (f) => f.events.disconnect()]) {
    const f = fixture();
    await f.ready();
    await stop(f);
    await f.receive(cards);
    assert.ok(f.port.closed);
    assert.ok(f.popup('state').error);
    assert.deepEqual(f.actions, ['cards']);
  }
});

test('a click requires a receipt before another action and enforces the cap and interval', async () => {
  for (const [contacts, receipt] of [[1, true], [2, true], [2, false]]) {
    const f = fixture();
    await f.ready({ ...hello, contacts });
    await f.receive({ action: 'contact' });
    if (receipt) await f.receive({ action: 'outcome' });
    assert.ok((await f.receive({ action: 'contact' })).error);
    assert.equal(f.actions.filter((x) => x === 'contact').length, 1);
  }
});

test('retry after expiry only accepts the new preview ticket', async () => {
  const f = fixture();
  const first = await f.start();
  f.events.disconnect();
  const second = await f.start({ ...hello, contacts: 2 });
  assert.notEqual(first.ticket, second.ticket);
  assert.ok(f.popup('authorize', first.ticket).error);
  assert.equal(f.port.sent.length, 0);
  assert.ok(f.popup('authorize', second.ticket).connected);
  assert.equal(f.port.sent.length, 1);
  assert.equal(f.urls.length, 0);
});

test('a same-URL reload after binding never receives another job action', async () => {
  for (const action of ['detail', 'contact', 'search']) {
    const f = fixture();
    await f.ready({ ...hello, contacts: 2 });
    f.tab.doc = 'reloaded';
    f.events.updated(f.tab.id, { status: 'loading' }, f.tab);
    const reply = await f.receive({ action });
    assert.match(reply.error, /刷新/);
    assert.deepEqual(f.actions, ['cards']);
    assert.equal(f.urls.length, 1);
  }
});

test('short login and verification redirects between polls stop the first search', async () => {
  for (const [path, reason] of [['/web/user/', 'login_required'],
    ['/web/passport/zp/security.html', 'verification_required']]) {
    const f = fixture();
    await f.start();
    f.popup('authorize');
    await f.receive({ action: 'search' });
    f.events.updated(f.tab.id, { url: 'https://www.zhipin.com' + path }, f.tab);
    f.events.updated(f.tab.id, { url: f.urls[0] }, f.tab);
    assert.equal((await f.receive(cards)).error, reason);
    assert.deepEqual(f.actions, []);
    assert.equal(f.urls.length, 1);
  }
});

test('after a receipt a transient tab state does not end the next selection or repeat the click', async () => {
  for (const change of [{ status: 'loading' }, { pendingUrl: 'https://www.zhipin.com/' },
    { url: undefined }, { url: 'https://www.zhipin.com/web/geek/jobs' }]) {
    const f = fixture();
    await f.ready({ ...hello, contacts: 10 });
    await f.receive({ action: 'contact' });
    await f.receive({ action: 'outcome' });
    Object.assign(f.tab, change);
    f.tab.onWait = () => {
      if (f.tab.waits === 2) Object.assign(f.tab, { status: 'complete', pendingUrl: null, url: f.urls[0] });
    };
    assert.equal((await f.receive({ action: 'select' })).data, true);
    assert.equal(f.tab.waits, 2);
    assert.deepEqual(f.actions, ['cards', 'contact', 'outcome', 'select']);
    assert.equal(f.urls.length, 1);
  }
});

test('a persistent mismatch explains the cause without executing, navigating or logging URLs', async () => {
  for (const [change, reason] of [
    [{ status: 'loading' }, /加载/], [{ url: undefined }, /权限/],
    [{ url: 'https://www.zhipin.com/web/geek/chat' }, /离开.*搜索页/],
    [{ url: 'https://www.zhipin.com/web/geek/jobs' }, /缺少/],
    [{ url: 'https://www.zhipin.com/web/geek/jobs?query=other&city=101020100' }, /搜索词.*更改/],
    [{ url: 'https://www.zhipin.com/web/geek/jobs?query=C%2B%2B+%26+Rust&city=101210100' }, /城市.*更改/],
  ]) {
    const f = fixture();
    await f.ready({ ...hello, contacts: 10 });
    Object.assign(f.tab, change);
    const { error } = await f.receive({ action: 'select' });
    assert.match(error, reason);
    assert.match(error, /选择岗位/);
    assert.doesNotMatch(error, /https|query=|other/);
    assert.ok((f.tab.waits || 0) <= 20);
    assert.deepEqual(f.actions, ['cards']);
    assert.equal(f.urls.length, 1);
  }
});

test('waiting cannot cross a stop, a reload or a login or verification redirect', async () => {
  for (const [change, reason] of [
    [f => f.popup('stop'), null],
    [f => f.events.updated(f.tab.id, { status: 'loading' }), /刷新/],
    [f => f.events.updated(f.tab.id, { url: 'https://www.zhipin.com/web/user/' }), /login_required/],
    [f => f.events.updated(f.tab.id, { url: 'https://www.zhipin.com/web/common/security-check.html' }), /verification_required/],
  ]) {
    const f = fixture();
    await f.ready({ ...hello, contacts: 10 });
    f.tab.status = 'loading';
    f.tab.onWait = () => { f.tab.status = 'complete'; change(f); };
    const result = await f.receive({ action: 'select' });
    if (reason) assert.match(result.error, reason);
    else assert.equal(result, undefined);
    assert.deepEqual(f.actions, ['cards']);
  }
});

test('the fourth job follows three receipts and a brief loading state, without resending', async () => {
  const f = fixture();
  await f.ready({ ...hello, contacts: 10 });
  for (let job = 1; job <= 4; job++) {
    if (job === 4) {
      f.tab.status = 'loading';
      f.tab.onWait = () => { f.tab.status = 'complete'; };
    }
    assert.equal((await f.receive({ action: 'select' })).data, true);
    assert.equal((await f.receive({ action: 'detail' })).data, true);
    assert.equal((await f.receive({ action: 'contact' })).data, 'clicked');
    assert.equal((await f.receive({ action: 'outcome' })).data, 'new');
    f.advance(8000);
  }
  assert.equal(f.actions.filter(x => x === 'contact').length, 4);
  assert.equal(f.actions.filter(x => x === 'outcome').length, 4);
  assert.equal(f.urls.length, 1);
});

test('a send is never queued behind an uncertain navigation', async () => {
  const f = fixture();
  await f.ready({ ...hello, contacts: 10 });
  f.tab.status = 'loading';
  f.tab.onWait = () => { f.tab.status = 'complete'; };
  assert.match((await f.receive({ action: 'contact' })).error, /沟通前检查/);
  assert.deepEqual(f.actions, ['cards']);
  assert.equal(f.tab.waits, undefined);
});

test('supplemental searches share the original order, word list and contact budget', async () => {
  const f = fixture();
  await f.ready({ ...hello, contacts: 1, passes: 3 });
  await f.receive({action: 'contact'});
  await f.receive({action: 'outcome'});
  assert.equal((await f.receive({ action: 'search', index: 3 })).data, true);
  await f.receive(cards);
  assert.equal(new URL(f.urls[1]).searchParams.get('query'), hello.queries[1]);
  f.advance(20000);
  assert.match((await f.receive({action: 'contact'})).error, /限制/);
  assert.equal(f.actions.filter(a => a === 'contact').length, 1);
});

test('extension rejects unauthorized extra passes and replay of an earlier query', async () => {
  for (const index of [0, -1, 4, 1.25]) {
    const f = fixture();
    await f.ready({ ...hello, contacts: 2, passes: 2 });
    assert.ok((await f.receive({ action: 'search',index })).error);
    assert.equal(f.urls.length, 1);
  }
  for (const task of [{ ...hello, passes: 2 }, { ...hello, contacts: 5, passes: 4 }]) {
    const f = fixture();
    assert.ok((await f.start(task)).error);
  }
});

test('a confirmed empty list can advance, but a user navigation still blocks switching', async () => {
  for (const changed of [false, true]) {
    const f = fixture();
    await f.start();
    f.popup('authorize');
    await f.receive({ action: 'search' });
    f.tab.cards = 'empty_list';
    assert.equal((await f.receive(cards)).data, 'empty_list');
    assert.equal((await f.receive(cards)).data, 'empty_list');
    if (changed) f.tab.url = 'https://www.zhipin.com/web/geek/chat';
    const result = await f.receive({ action: 'search', index: 1 });
    if (changed) {
      assert.match(result.error, /离开/);
      assert.equal(f.urls.length, 1);
    } else {
      assert.equal(result.data, true);
      assert.equal(new URL(f.urls[1]).searchParams.get('query'), '后端');
      f.tab.cards = [{ title: '后端工程师' }];
      assert.equal((await f.receive(cards)).data[0].title, '后端工程师');
    }
  }
});

test('preview distinguishes an old desktop from malformed settings without issuing a ticket', async () => {
  for (const [fields, reason] of [
    [{ version: '2.3.0' }, /2\.3\.0.*Chrome/],
    [{ city: 'invalid' }, /城市/],
    [{ contacts: 0, passes: 3 }, /搜索轮数/],
    [{ queries: ['  '] }, /搜索词/],
  ]) {
    const f = fixture();
    const reply = await f.start({ ...hello, ...fields });
    assert.match(reply.error, reason);
    if (fields.version) assert.ok(reply.error.includes(manifest.version));
    assert.equal(reply.ticket, undefined);
    assert.ok(f.port.closed);
    assert.equal(f.urls.length, 0);
  }
});

async function openPopup(version, state, fileVersion = manifest.version) {
  const elements = { automatic: {}, preference: {}, start: {}, stop: {}, version: {}, message: {}, section: {}, queries: {}, city: {} };
  const events = [];
  const runtime = {
    getManifest: () => ({ version }),
    getURL: (path) => root + path,
    async sendMessage({ type }) { events.push(type); return state; },
    reload() { events.push('reload'); },
  };
  vm.runInNewContext(file('extension/popup.js'), {
    document: { getElementById: (key) => elements[key], querySelector: (key) => elements[key] },
    chrome: { runtime, storage: { local: {
      async get() { return {}; }, async set(value) { events.push(value.automatic); },
    } } }, setTimeout() {}, clearTimeout() {},
    async fetch(url) {
      events.push(url);
      if (!fileVersion) throw Error('unavailable');
      return { json: async () => ({ version: fileVersion }) };
    },
  });
  await tick();
  return { elements, events };
}

test('a new popup over an older loaded manifest offers a user-triggered reload only after preview failed', async () => {
  const { elements, events } = await openPopup('2.3.0', { error: '无法确认任务' });
  assert.match(elements.version.textContent, /2\.3\.0/);
  assert.ok(elements.message.textContent.includes(manifest.version));
  assert.deepEqual(events, ['preview', root + 'manifest.json']);
  assert.equal(elements.start.textContent, '重新加载扩展');
  assert.equal(elements.start.disabled, false);
  elements.start.onclick();
  assert.deepEqual(events, ['preview', root + 'manifest.json', 'reload']);
});

test('a valid preview and a running task are never replaced by a reload prompt', async () => {
  for (const connected of [true, false]) {
    const preview = { ...hello, connected, ticket: 'test-ticket' };
    const { elements, events } = await openPopup('2.3.0', preview);
    assert.deepEqual(events, ['preview']);
    assert.equal(elements.start.hidden, connected);
    assert.equal(elements.stop.hidden, !connected);
    assert.equal(elements.start.textContent, '授权搜索并采集');
  }
});

test('a current or unreadable manifest keeps the task error and allows manual preview', async () => {
  for (const disk of [manifest.version, null]) {
    const { elements, events } = await openPopup(manifest.version, { error: '请先开始任务' }, disk);
    assert.equal(elements.message.textContent, '请先开始任务');
    assert.equal(elements.start.textContent, '重新检查任务');
    await elements.start.onclick();
    assert.deepEqual(events.filter(e => e !== root + 'manifest.json'), ['preview', 'preview']);
  }
});

test('Chrome startup and idle checks only watch, then a validated desktop click starts once without the popup', async () => {
  for (const boot of ['startup', 'installed']) {
    const f = fixture();
    f.events[boot]();
    assert.ok(f.port.open);
    f.events.command({ action: 'idle', version: manifest.version });
    await tick();
    assert.equal(f.port.sent[0].action, 'watch');
    assert.equal(f.urls.length, 0);
    f.events.alarm({ name: f.events.alarmName });
    f.events.command({ ...hello, contacts: 1, desktopStart: true });
    await tick();
    assert.equal(f.port.sent.length, 2);
    assert.equal(f.port.sent[1].data, true);
    assert.equal(f.tab.badge, 'ON');
    await f.receive({ action: 'search' });
    await f.receive(cards);
    assert.equal(f.urls.length, 1);
    assert.equal((await f.receive({ action: 'contact' })).data, 'clicked');
    await f.receive({ action: 'outcome' });
    assert.ok((await f.receive({ action: 'contact' })).error);
    const active = f.popup('preview');
    assert.equal(active.connected, true);
    assert.ok(f.popup('stop',active.ticket).stopped);
    assert.ok(f.port.closed);
    assert.equal(f.tab.badge,'');
    f.events.reconnect();
    f.events.command({ action:'idle',version:manifest.version });
    await tick();
    assert.equal(f.port.sent.at(-1).action,'watch');
    assert.equal(f.urls.length,1);
    assert.equal(f.actions.filter(a => a === 'contact').length,1);
  }
});

test('manual preference, invalid stored value or read failure require a fresh popup decision', async () => {
  for (const pref of [false, 'false', new Error('unavailable')]) {
    const f = fixture(pref);
    f.events.startup();
    f.events.command({ ...hello, desktopStart:true });
    await tick();
    assert.equal(f.port.sent.length, 1);
    assert.equal(f.port.sent[0].manual, true);
    assert.equal(f.tab.badge,'?');
    assert.equal(f.urls.length, 0);
    const preview = f.popup('preview');
    assert.equal(preview.connected,false);
    assert.ok(f.popup('authorize','old').error);
    assert.equal(f.port.sent.length,1);
    assert.ok(f.popup('authorize',preview.ticket).connected);
    assert.equal(f.port.sent[1].data,true);
    await f.receive({ action:'search' });
    await f.receive(cards);
    assert.ok((await f.receive({action:'contact'})).error);
    assert.deepEqual(f.actions,['cards']);
  }
});

test('a disconnect during preference lookup cannot start a timed-out task', async () => {
  let resolve;
  const f = fixture(() => new Promise(r => {resolve=r;}));
  f.events.startup();
  f.events.command({ ...hello, desktopStart:true, contacts:1 });
  f.events.disconnect();
  resolve({automatic:true});
  await tick();
  assert.equal(f.port.sent.length,0);
  assert.equal(f.urls.length,0);
});

test('invalid desktop previews cannot automatically authorize or open tabs',async () => {
  for (const invalid of [{contacts:1001}, {queries:[]}, {version:'2.4.0'}, {interval:0}]) {
    const f = fixture();
    f.events.startup();
    f.events.command({...hello,desktopStart:true,...invalid});
    await tick();
    assert.ok(f.port.closed);
    assert.equal(f.port.sent.length,0);
    assert.equal(f.urls.length,0);
  }
});

test('popup can persist opt-out while idle without approving any task',async () => {
  const {elements,events}=await openPopup(manifest.version,{idle:true});
  assert.equal(elements.automatic.checked,true);
  elements.automatic.checked=false;
  await elements.automatic.onchange();
  assert.equal(events.at(-1),false);
  assert.equal(events.includes('authorize'),false);
});

test('native BOSS filter parameters are validated, applied across queries and guarded against changes', async () => {
  for (const bad of [
    { filters: [] },
    { filters: { unknown: '1' } },
    { filters: { jobType: '1902' } },
    { filters: { salary: '405,406' } },
    { filters: { experience: '101,101' } },
    { filters: { degree: '999' } },
    { filters: { scale: '' } },
  ]) {
    const f = fixture();
    assert.ok((await f.start({ ...hello, ...bad })).error && f.port.closed);
    assert.deepEqual(f.urls, []);
  }

  const filters = {
    jobType: '1901',
    salary: '405',
    experience: '101,108,102,103,104',
    degree: '209,208,206,202,203',
    scale: '302,304',
  };
  const f = fixture();
  await f.ready({ ...hello, contacts: 1, filters });
  const firstUrl = new URL(f.urls[0]);
  assert.equal(firstUrl.searchParams.get('jobType'), '1901');
  assert.equal(firstUrl.searchParams.get('salary'), '405');
  assert.equal(firstUrl.searchParams.get('experience'), '101,108,102,103,104');
  assert.equal(firstUrl.searchParams.get('degree'), '209,208,206,202,203');
  assert.equal(firstUrl.searchParams.get('scale'), '302,304');

  // Raw commas and reordered multi-select codes from BOSS Vue router remain valid.
  f.tab.url = 'https://www.zhipin.com/web/geek/jobs?query=C%2B%2B+%26+Rust&city=101020100&jobType=1901&salary=405&experience=104,101,108,102,103&degree=203,202,206,208,209&scale=304,302';
  assert.equal((await f.receive({ action: 'detail' })).data, true);

  // Clearing or changing a filter mid-task immediately blocks contact.
  f.tab.url = 'https://www.zhipin.com/web/geek/jobs?query=C%2B%2B+%26+Rust&city=101020100&jobType=1901&salary=406&experience=101,108,102,103,104&degree=209,208,206,202,203&scale=302,304';
  const tampered = await f.receive({ action: 'contact' });
  assert.match(tampered.error, /筛选条件已更改/);
});

const yupaoTask = { ...hello, platform: 'yupao', city: '25', filters: {} };

test('Yupao uses the approved city and exact keyword, scrolling and switching in its own tab', async () => {
  const f = fixture();
  await f.ready(yupaoTask);
  assert.equal(f.urls[0], 'https://www.yupao.com/topic/a25c0/?keywords=C%2B%2B+%26+Rust');
  f.events.updated(f.tab.id, {status:'loading'}, f.tab); // embedded map reload
  assert.ok((await f.receive({ action:'select' })).data);
  assert.ok((await f.receive({ action:'detail' })).data);
  assert.ok((await f.receive({ action:'scroll' })).data);
  assert.ok((await f.receive({ action:'search' })).data);
  assert.deepEqual((await f.receive(cards)).data, []);
  assert.equal(new URL(f.urls[1]).searchParams.get('keywords'), '后端');
  assert.match((await f.receive({action:'contact'})).error, /未授权/);
  assert.ok(!f.actions.includes('contact'));
});

test('Yupao rejects unrecognized platforms, cities and BOSS-only parameters', async () => {
  for (const patch of [{platform:'unknown'},{city:'025'},{cityName:'北京'},{city:'25/c0'},
                       {city:'101020100'},{filters:{jobType:'1901'}}]) {
    const f = fixture();
    assert.ok((await f.start({...yupaoTask, ...patch})).error);
    assert.equal(f.urls.length, 0);
  }
});

test('Yupao cannot act on another document, platform, search or login screen', async () => {
  for (const mutate of [
    f => { f.tab.doc = 'new-document'; },
    f => { f.tab.url = f.tab.url.replace('a25c0', 'a2c0'); },
    f => { f.tab.url += '&keywords=JS'; },
    f => { f.tab.url = 'https://www.yupao.com/login/'; },
    f => { f.tab.url = 'https://www.yupao.com/verify/'; },
    f => { f.tab.url = 'https://www.zhipin.com/web/geek/jobs?query=x'; },
  ]) {
    const f = fixture();
    await f.ready({...yupaoTask, contacts:1});
    mutate(f);
    assert.ok((await f.receive({action:'contact'})).error);
    assert.ok(!f.actions.includes('contact'));
  }
});

const dual = {...hello, platform:'both', yupaoCity:'25', contacts:100, filters:{salary:'405'}};
const feed = {...hello, platform:'boss', queries:[], bossSource:'recommend', filters:{jobType:'1901',degree:'209,203'}};

test('feed alone has no keyword, still uses native filters and does not authorize contact', async () => {
  const f = fixture();
  await f.ready(feed);
  assert.equal(f.popup('state').bossSource, 'recommend');
  assert.equal(f.urls[0], 'https://www.zhipin.com/web/geek/jobs?city=101020100&jobType=1901&degree=209%2C203');
  assert.equal((await f.receive({action:'scroll'})).data,true);
  assert.match((await f.receive({action:'contact'})).error,/未授权/);
  assert.ok(!f.actions.includes('contact'));
});

test('feed and search in one tab share the contact limit and require a receipt', async () => {
  const f=fixture();
  await f.ready({...feed,bossSource:'recommend_first',queries:['BOSS 推荐'],contacts:1});
  assert.equal((await f.receive({action:'contact'})).data,'clicked');
  assert.equal((await f.receive({action:'outcome'})).data,'new');
  f.advance(8000);
  assert.equal((await f.receive({action:'search'})).data,true);
  assert.equal(new URL(f.urls[1]).searchParams.get('query'),'BOSS 推荐');
  assert.deepEqual((await f.receive(cards)).data,[]);
  assert.equal(f.tabs.size,1);
  assert.match((await f.receive({action:'contact'})).error,/沟通限制/);
  assert.equal(f.actions.filter(a=>a==='contact').length,1);
});

test('only explicit BOSS feed plans allow an empty keyword list', async()=>{
  for (const task of [{...feed, bossSource:'random'}, {...feed,bossSource:'recommend_first'},
    {...feed, platform:'both',yupaoCity:'25'}, {...dual,platform:'yupao',city:'25', filters:{},bossSource:'recommend'},
    {...feed,queries:['unexpected']}, {...hello,queries:[null]}]) {
    const f = fixture();
    assert.ok((await f.start(task)).error);
    assert.equal(f.urls.length,0);
  }
});

test('feed fails closed on changed city, keyword, duplicate city or missing filter before contact', async()=>{
  for(const modify of [p=>p.set('city','101210100'),p=>p.set('query','x'),
    p=>p.append('city','101020100'),p=>p.delete('degree'),p=>p.set('position','42')]) {
    const f=fixture();
    await f.ready({...feed,contacts:1});
    const url=new URL(f.tab.url);
    modify(url.searchParams);
    f.tab.url=url.href;
    assert.match((await f.receive({action:'contact'})).error,/推荐页/);
    assert.deepEqual(f.actions,['cards']);
  }
});

test('recommend-first retries and feed-only dual tasks never offset the Yupao keyword index', async()=>{
  for(const bossSource of ['recommend','recommend_first']) {
    const {f,command}=await dualFixture({...dual,bossSource,passes:2});
    assert.equal(new URL(f.urls[0]).searchParams.has('query'),false);
    assert.equal((await command('yupao','search',{index:1})).data,true);
    assert.equal(new URL(f.urls.at(-1)).searchParams.get('keywords'),'后端');
    assert.equal((await command('boss','search',{index:1})).data,true);
    assert.equal(new URL(f.urls.at(-1)).searchParams.get('query'),bossSource==='recommend'?null:hello.queries[0]);
    assert.deepEqual((await command('boss','cards',{opening:true})).data,[]);
    if (bossSource==='recommend_first') {
      assert.equal((await command('boss','search',{index:3})).data,true);
      assert.equal(new URL(f.urls.at(-1)).searchParams.has('query'),false);
    }
  }
});

async function dualFixture(task = dual) {
  const f=fixture();
  const plan=await f.start(task);
  assert.equal(plan.platform,'both');
  assert.equal(plan.contacts,task.contacts);
  assert.ok(f.popup('authorize').connected);
  const command=(platform,action,extra={}) => f.receive({platform,action,...extra});
  for(const site of ['boss','yupao']) {
    assert.equal((await command(site,'search')).data,true);
    assert.deepEqual((await command(site,'cards',{opening:true})).data,[]);
  }
  assert.equal(f.tabs.size,2);
  assert.equal(new URL(f.urls[0]).searchParams.get('salary'),'405');
  assert.equal(f.urls[1],'https://www.yupao.com/topic/a25c0/?keywords=C%2B%2B+%26+Rust');
  return {f,command};
}

test('one approval, two independent 100-contact budgets and overlapping receipts', async () => {
  const {f, command} = await dualFixture();
  for (let n=0;n<100;n++) {
    assert.equal((await command('boss','contact')).data,'clicked');
    assert.equal((await command('yupao','contact')).data,'clicked');
    assert.equal((await command('yupao','outcome')).data,'new');
    assert.equal((await command('boss','outcome')).data,'new');
    f.advance(8000);
  }
  assert.equal(f.actions.filter(a=>a==='contact').length,200);
  for (const site of ['boss','yupao']) assert.match((await command(site,'contact')).error,/沟通限制/);
  assert.equal(f.actions.filter(a=>a==='contact').length,200);
});

test('closing one tab or a login redirect cannot end the other platform', async () => {
  for (const reason of ['login','close','reload']) {
    const {f,command}=await dualFixture();
    if(reason==='login') f.events.updated(91,{url:'https://www.zhipin.com/web/user/'});
    if(reason==='close') f.events.removed(91);
    if(reason==='reload') f.events.updated(91,{status:'loading'});
    assert.ok((await command('boss','cards')).error);
    assert.equal((await command('yupao','search')).data,true);
    assert.equal(new URL(f.tabs.get(92).url).searchParams.get('keywords'),'后端');
    assert.deepEqual((await command('yupao','cards',{opening:true})).data,[]);
    assert.equal((await command('yupao','contact')).data,'clicked');
    assert.equal((await command('yupao','outcome')).data,'new');
    assert.ok(f.popup('stop').stopped);
    assert.ok(f.port.closed);
  }
});

test('dual collection cannot contact, accept a third site or ambiguous city',async()=>{
  const {f,command}=await dualFixture({...dual,contacts:0});
  for(const site of ['boss','yupao']) assert.match((await command(site,'contact')).error,/未授权/);
  assert.ok(!f.actions.includes('contact'));
  for(const value of [undefined,'2','25/','']) assert.ok((await fixture().start({...dual,yupaoCity:value})).error);
  const other=await dualFixture();
  assert.match((await other.command('elsewhere','cards')).error,/未授权/);
});

const native = {salary:'10000_20000',settlement:'3007',education:'本科',experience:'3-5年',
  scales:['20-99人'],activity:'仅最近活跃',jobType:'全职'};
test('Yupao encodes only native filters and preserves the selection across keywords',async()=>{
  const f=fixture();
  await f.ready({...yupaoTask,yupaoFilters:native});
  assert.equal(new URL(f.urls[0]).pathname, '/topic/a25c0/p_3007s_10000_20000/');
  await f.receive({action:'search'});
  assert.equal(new URL(f.urls[1]).pathname,new URL(f.urls[0]).pathname);
  assert.deepEqual((await f.receive(cards)).data,[]);
  f.tab.url=f.tab.url.replace('p_3007','p_3006');
  assert.ok((await f.receive({action:'select'})).error);
});
test('Yupao menu configuration rejects unknown values, paths and cross-site payloads',async()=>{
  for(const patch of [{salary:'405'},{salary:'10000_20000/..'},{settlement:3007},{scales:['100']},
    {scale:'99'},{education:'研究员'},{jobType:'1901'},{experience:'all'},{activity:true}]) {
    const f=fixture();
    assert.ok((await f.start({...yupaoTask,yupaoFilters:{...native,...patch}})).error);
    assert.equal(f.urls.length,0);
  }
  assert.ok((await fixture().start({...hello,yupaoFilters:native})).error);
});
test('Yupao native selection locks the document and blocks unrelated actions until ready', async()=>{
  for(const action of ['scroll','search','contact','cards']) {
    const f=fixture();
    await f.start({...yupaoTask,contacts:1,yupaoFilters:native});
    f.popup('authorize');
    await f.receive({action:'search'});
    f.tab.cards={filtering:'学历要求'};
    assert.equal((await f.receive(cards)).data.filtering,'学历要求');
    if(action==='cards'){
      f.tab.cards={yupaoReport:'学历要求',rows:[]};
      assert.ok((await f.receive(cards)).data.rows);
      assert.ok((await f.receive({action:'scroll'})).data);
    }else assert.ok((await f.receive({action})).error);
    assert.ok(!f.actions.includes('contact'));
  }
});
