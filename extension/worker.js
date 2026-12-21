'use strict';

// Chrome serializes this local function for the isolated world. The desktop
// cannot supply a script, a destination URL or a browser tab ID.
importScripts('page.js');

let session;
const pageAllowed = (tab) => {
  if (!tab?.active || !tab.url || tab.pendingUrl) return false;
  const url = new URL(tab.url);
  return url.origin === 'https://www.zhipin.com' && /^\/web\/geek\/jobs\/?$/.test(url.pathname);
};

function end(s) {
  if (session !== s) return;
  session = null;
  clearInterval(s.heartbeat);
  clearTimeout(s.timeout);
  s.socket?.close();
  chrome.action.setBadgeText({ text: '' });
  s.answer?.({ error: '连接失败，请检查星使中的配对码和任务状态。' });
}

function fail(s, message) {
  s.answer?.({ error: message });
  s.answer = null;
  end(s);
}

async function handle(s, event) {
  if (session !== s) return;
  const msg = JSON.parse(event.data);
  if (s.busy || msg.id !== ++s.id) throw new Error('命令顺序异常');
  s.busy = true;
  let result;
  if (s.id === 1) {
    if (msg.action !== 'hello' || typeof msg.search?.query !== 'string' ||
        !msg.search.query.trim() || !/^\d{9}$/.test(msg.search.city) ||
        !Number.isInteger(msg.contacts) || msg.contacts < 0 || msg.contacts > 1000 ||
        !Number.isInteger(msg.interval) || msg.interval < 3 || msg.interval > 300) {
      throw new Error('无法确认任务设置');
    }
    const params = new URL((await chrome.tabs.get(s.tabId)).url).searchParams;
    if (params.get('city') !== msg.search.city || params.get('query') !== msg.search.query) {
      result = { error: '城市或搜索词不一致，请核对星使设置与当前 BOSS 搜索页。' };
    } else if (msg.contacts && !s.allowContact) {
      result = { error: '扩展未授权本次沟通。可关闭自动沟通后重新采集。' };
    } else {
      s.search = msg.search;
      s.limit = msg.contacts;
      s.interval = msg.interval * 1000;
      result = { data: true };
    }
  } else {
    const { action, job } = msg;
    const allowed = ['cards', 'scroll', 'select', 'detail'];
    if (s.limit && s.allowContact) allowed.push('contact', 'outcome');
    if (!s.search || !allowed.includes(action)) throw new Error('操作未授权');
    if (action === 'contact' && (s.pending || s.sent >= s.limit || Date.now() < s.next)) {
      throw new Error('已达沟通限制');
    }
    if (action === 'outcome' && !s.pending) throw new Error('没有待确认的操作');
    const tab = await chrome.tabs.get(s.tabId);
    if (session !== s || !pageAllowed(tab)) throw new Error('已离开原页面');
    const [response] = await chrome.scripting.executeScript({
      target: { tabId: s.tabId, documentIds: [s.documentId] },
      world: 'ISOLATED',
      func: jobPage,
      args: [{ action, job: job ?? null, search: s.search, personal: true }],
    });
    if (response?.documentId !== s.documentId || !response.result) throw new Error('页面已更改');
    result = response.result;
    if (action === 'contact' && result.data === 'clicked') {
      s.pending = true;
      s.sent++;
      s.next = Date.now() + s.interval;
    }
    if (action === 'outcome' && result.data === 'new') s.pending = false;
  }
  if (session !== s) return;
  s.socket.send(JSON.stringify({ ...result, id: msg.id }));
  s.busy = false;
  if (msg.id === 1) {
    if (result.error) return fail(s, result.error);
    clearTimeout(s.timeout);
    chrome.action.setBadgeText({ text: 'ON' });
    s.heartbeat = setInterval(() => {
      if (s.socket.readyState === WebSocket.OPEN) s.socket.send('ping');
    }, 15000);
    s.answer({ connected: true, limit: s.limit });
    s.answer = null;
  }
}

async function connect(s, code) {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!pageAllowed(tab)) return fail(s, '请先切到 BOSS 直聘的职位搜索结果页，再点扩展。');
  s.tabId = tab.id;
  s.windowId = tab.windowId;
  // Pin the top-level document. Reloading the same URL also ends authorization.
  const [document] = await chrome.scripting.executeScript({
    target: { tabId: tab.id },
    world: 'ISOLATED',
    func: () => location.origin === 'https://www.zhipin.com' &&
      /^\/web\/geek\/jobs\/?$/.test(location.pathname) && window === window.top,
  });
  if (session !== s) return;
  if (!document?.result || !document.documentId) return fail(s, '请刷新搜索页并重新连接。');
  s.documentId = document.documentId;
  const port = Number(code.slice(0, 5));
  if (!/^\d{11}$/.test(code) || port < 1024 || port > 65535) return fail(s, '配对码格式错误。');
  const socket = new WebSocket('ws://127.0.0.1:' + port + '/starenvoy/v1/' + code.slice(5));
  s.socket = socket;
  socket.onmessage = (e) => handle(s, e).catch(() => fail(s, '页面已变化或操作未授权，连接已停止。'));
  socket.onclose = socket.onerror = () => end(s);
}

chrome.runtime.onMessage.addListener((msg, sender, answer) => {
  if (sender.id !== chrome.runtime.id || sender.url !== chrome.runtime.getURL('popup.html')) return;
  if (msg.type === 'stop') {
    if (session) end(session);
    answer({ connected: false });
  } else if (msg.type === 'state' || session) {
    answer({ connected: Boolean(session), limit: session?.limit || 0 });
  } else if (msg.type === 'connect') {
    const s = { answer, allowContact: msg.allowContact === true, id: 0, sent: 0, next: 0 };
    session = s;
    s.timeout = setTimeout(() => end(s), 10000);
    connect(s, msg.code).catch(() => fail(s, '无法连接此页，请检查扩展权限和配对码。'));
    return true;
  }
});

chrome.tabs.onRemoved.addListener((id) => {
  if (session?.tabId === id) end(session);
});
chrome.tabs.onActivated.addListener(({ tabId, windowId }) => {
  if (session && session.windowId === windowId && session.tabId !== tabId) end(session);
});
chrome.tabs.onUpdated.addListener((id, change) => {
  if (session?.tabId === id && change.status === 'loading') end(session);
});
