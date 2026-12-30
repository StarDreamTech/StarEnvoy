'use strict';

importScripts('page.js', 'yupao.js');

const yupao = 'https://www.yupao.com';
const yupaoCities = new Map(Object.entries({
  全国:'1', 北京:'2', 上海:'25', 广州:'76', 深圳:'77', 杭州:'383',
  南京:'220', 苏州:'221', 成都:'322', 武汉:'180', 西安:'311',
}));

const site = 'https://www.zhipin.com';
const host = 'com.stardreamfly.starenvoy';
const filterRules = {
  jobType: new Set(['1901', '1903']),
  salary: new Set(['402', '403', '404', '405', '406', '407']),
  experience: new Set(['101', '108', '102', '103', '104', '105', '106', '107']),
  degree: new Set(['209', '208', '206', '202', '203', '204', '205']),
  scale: new Set(['301', '302', '303', '304', '305', '306']),
};
const singleFilters = new Set(['jobType', 'salary']);
const filterKeys = Object.keys(filterRules);
const normFilter = (v) =>
  v && v !== '0'
    ? String(v).split(',').map((s) => s.trim()).filter(Boolean).sort().join(',')
    : '';
function validFilters(filters) {
  if (filters === undefined) return true;
  if (!filters || typeof filters !== 'object' || Array.isArray(filters)) return false;
  for (const [key, value] of Object.entries(filters)) {
    const allowed = filterRules[key];
    if (!allowed || typeof value !== 'string' || !value) return false;
    const parts = value.split(',');
    if (singleFilters.has(key) && parts.length !== 1) return false;
    if (new Set(parts).size !== parts.length || !parts.every((p) => allowed.has(p))) return false;
  }
  return true;
}
const yupaoRules = {
  salary: ['', '0_3000', '3000_5000', '5000_10000', '10000_20000', '20000_30000', '30000_40000', '40000_50000', '50000_1'],
  settlement: ['', '3005', '3006', '3007', '3336'],
  education: ['不限', '初中及以下', '中专/中技', '高中', '大专', '本科', '硕士', '博士'],
  experience: ['不限', '经验不限', '在校/应届', '1年以内', '1-3年', '3-5年', '5-10年', '10年以上'],
  activity: ['不限', '仅最近活跃', '跳过较久活跃'],
  jobType: ['不限', '全职', '兼职'],
  scales: ['0-20人', '20-99人', '100-499人', '500-999人', '1000-9999人', '10000人以上'],
};
function validYupaoFilters(f) {
  return f && typeof f === 'object' && !Array.isArray(f)
    && Object.keys(f).length === Object.keys(yupaoRules).length
    && Object.entries(yupaoRules).every(([k, choices]) => k === 'scales'
      ? Array.isArray(f[k]) && f[k].length <= choices.length && new Set(f[k]).size === f[k].length &&
        f[k].every(v => choices.includes(v))
      : choices.includes(f[k]));
}
let session;

// A native messaging port keeps the MV3 worker available while Chrome runs.
// A periodic wakeup recovers from a missing host or an interrupted idle port.
const alarm = 'starenvoy-reconnect';
function watch() {
  if (!session) startPreview();
}
function boot() {
  chrome.alarms.create(alarm, { periodInMinutes: 1 });
  watch();
}
chrome.runtime.onInstalled.addListener(boot);
chrome.runtime.onStartup.addListener(boot);
chrome.alarms.onAlarm.addListener((event) => {
  if (event.name === alarm) watch();
});

function authorize(s) {
  if (session !== s || s.authorized || s.failed || !s.task) return;
  s.authorized = true;
  s.port.postMessage({ id: 1, data: true });
  chrome.action.setBadgeText({ text: 'ON' });
}

function state(s) {
  const { contacts, interval, cityName, queries } = s.task;
  return { platform: s.task.platform, bossSource: s.task.bossSource, connected: s.authorized, ticket: s.ticket, contacts, interval, cityName, queries, passes: s.task.passes ?? 1 };
}

function end(s, error) {
  if (session !== s) return;
  session = null;
  clearTimeout(s.timeout);
  s.port?.disconnect();
  chrome.action.setBadgeText({ text: '' });
  for (const answer of s.waiters) answer({ error: error || '任务已结束。' });
  // Only reconnect automatically for a new task. Never replay a command.
  if (s.task || s.idle) setTimeout(watch, 500);
}

function startPreview(answer) {
  const s = {
    waiters: answer ? [answer] : [], id: 0, sent: 0, next: 0, index: 0, authorized: false,
    ticket: crypto.randomUUID(),
  };
  session = s;
  s.timeout = setTimeout(() => end(s, '星使未响应，请检查桌面端和扩展版本。'), 10000);
  try {
    const port = s.port = chrome.runtime.connectNative(host);
    port.onDisconnect.addListener(() => {
      const error = chrome.runtime.lastError?.message;
      if (session !== s) return;
      end(s, error
        ? '无法启动本机助手。请在星使 2.5 开始任务，并在扩展管理页重新加载新版扩展。' + error
        : '任务已结束或授权已过期，请在星使重新开始。');
    });
    port.onMessage.addListener((msg) => {
      handle(s, msg).catch((e) => {
        if (session !== s) return;
        const error = e.message || '扩展操作失败';
        if (msg?.id) port.postMessage({ id: msg.id, error });
        else end(s, error);
        // The desktop closes the port after saving the failure.
        s.failed = true;
      });
    });
  } catch {
    end(s, '请在扩展管理页重新加载星使并允许本机消息通信。');
  }
}

async function preview(s, msg) {
  if (msg.error) return end(s, msg.error);
  if (msg.action === 'idle' && msg.version === chrome.runtime.getManifest().version) {
    clearTimeout(s.timeout);
    s.timeout = setTimeout(() => end(s, '星使助手未响应。'), 15000);
    s.idle = true;
    for (const answer of s.waiters.splice(0)) answer({ idle: true });
    s.port.postMessage({ action: 'watch' });
    return;
  }
  s.idle = false;
  if (msg.action !== 'hello' || msg.id !== 1 || typeof msg.version !== 'string' ||
      !/^\d+(?:\.\d+){1,3}$/.test(msg.version)) {
    return end(s, '没有收到有效的任务预览，请在星使桌面端重新开始任务。');
  }
  const version = chrome.runtime.getManifest().version;
  if (msg.version !== version) {
    return end(s, '发起任务的桌面端是 ' + msg.version + '，Chrome 正在使用扩展 ' + version +
      '。请在同版本的桌面端开始任务，或更新扩展并在 Chrome 扩展管理页重新加载。');
  }
  let invalid;
  const fish = msg.platform === 'yupao';
  const both = msg.platform === 'both';
  const source = msg.bossSource === undefined ? 'search' : msg.bossSource;
  const onlyFeed = source === 'recommend' && !both;
  if (msg.platform !== undefined && !fish && !both && msg.platform !== 'boss') invalid = '招聘平台';
  else if (!['search', 'recommend_first', 'recommend'].includes(source) ||
      (source !== 'search' && (fish || !msg.platform))) invalid = 'BOSS 岗位来源';
  else if (!Array.isArray(msg.queries) || (onlyFeed ? msg.queries.length !== 0 : !msg.queries.length) ||
      !msg.queries.every((q) => typeof q === 'string' && q.trim())) invalid = '搜索词';
  else if (typeof msg.cityName !== 'string' || !msg.cityName.trim() ||
           typeof msg.city !== 'string' || (fish ? yupaoCities.get(msg.cityName) !== msg.city : !/^\d{9}$/.test(msg.city))) invalid = '城市';
  else if (both && (!yupaoCities.has(msg.cityName) || yupaoCities.get(msg.cityName) !== msg.yupaoCity)) invalid = '鱼泡城市';
  else if (!Number.isInteger(msg.contacts) || msg.contacts < 0 || msg.contacts > 1000) invalid = '沟通上限';
  else if (![1, 2, 3].includes(msg.passes ?? 1) ||
           (!msg.contacts && (msg.passes ?? 1) !== 1)) invalid = '搜索轮数';
  else if (!Number.isInteger(msg.interval) || msg.interval < 3 || msg.interval > 300) invalid = '沟通间隔';
  else if (!validFilters(msg.filters) || (fish && Object.keys(msg.filters ?? {}).length)) invalid = '页面筛选';
  else if (msg.yupaoFilters !== undefined && ((!fish && !both) || !validYupaoFilters(msg.yupaoFilters))) invalid = '鱼泡筛选';
  if (invalid) return end(s, '任务的' + invalid + '无效，请检查桌面端设置后重新开始。');
  clearTimeout(s.timeout);
  if (s.checking) return end(s, '收到重复的任务预览，已断开。');
  s.checking = true;
  let automatic = false;
  if (msg.desktopStart === true) {
    try {
      const pref = await chrome.storage.local.get('automatic');
      automatic = pref.automatic === undefined || pref.automatic === true;
    } catch {
      // Unreadable preferences require a manual decision.
    }
  }
  if (session !== s || s.failed) return;
  s.task = msg;
  if (both) {
    // Only the native port and sequence are shared. Each site pins its own
    // document and has its own navigation, throttle and in-flight receipt.
    const route = task => ({ owner:s, task, sent:0, next:0, index:0 });
    s.routes = new Map([
      ['boss', route({ ...msg, platform:'boss' })],
      ['yupao', route({ ...msg, platform:'yupao', city:msg.yupaoCity, filters:{} })],
    ]);
  }
  s.id = 1;
  if (automatic) authorize(s);
  else if (msg.desktopStart === true) {
    s.port.postMessage({ id: 1, manual: true });
    chrome.action.setBadgeText({ text: '?' });
  }
  for (const answer of s.waiters.splice(0)) answer(state(s));
}

chrome.runtime.onMessage.addListener((msg, sender, answer) => {
  if (sender.id !== chrome.runtime.id || sender.url !== chrome.runtime.getURL('popup.html')) return;
  const s = session;
  if (msg.type === 'preview') {
    if (s?.task) answer(state(s));
    else if (s?.idle) answer({ idle: true });
    else if (s) s.waiters.push(answer);
    else startPreview(answer);
    return true;
  }
  if (!s?.task || msg.ticket !== s.ticket) {
    answer({ error: '本次授权已结束。' });
  } else if (msg.type === 'stop') {
    end(s);
    answer({ stopped: true });
  } else if (msg.type === 'authorize' && !s.authorized) {
    authorize(s);
    answer(state(s));
  } else if (msg.type === 'state') {
    answer(state(s));
  }
});

function blocked(u) {
  if (u.origin === yupao) {
    if (/^\/(?:login|passport)(?:\/|$)/i.test(u.pathname)) return 'login_required';
    if (/^\/(?:verify|captcha|security)(?:\/|$)/i.test(u.pathname)) return 'verification_required';
  }
  if (u.origin !== site) return;
  if (/^\/web\/user\/?$/.test(u.pathname)) return 'login_required';
  if (['/web/passport/zp/security.html', '/web/common/security-check.html'].includes(u.pathname)) {
    return 'verification_required';
  }
}

function inspect(tab, search) {
  if (!tab?.url || tab.url === 'about:blank') return 'loading';
  const u = new URL(tab.url);
  if (u.origin !== (search.path ? yupao : site) || u.username || u.password)
    throw Error(search.path ? '任务页已离开鱼泡直聘。' : '任务页已离开 BOSS 直聘。');
  const reason = blocked(u);
  if (reason) throw Error(reason);
  if (tab.pendingUrl || tab.status === 'loading') return 'loading';
  if (search.path) {
    if (u.pathname !== search.path) return 'home';
    if ([...u.searchParams.keys()].join(',') !== 'keywords') return 'mismatch';
    return new URLSearchParams({query:u.searchParams.get('keywords'), city:search.city});
  }
  if (!/^\/web\/geek\/jobs\/?$/.test(u.pathname)) return 'home';
  return u.searchParams;
}

function matches(params, search) {
  return params instanceof URLSearchParams &&
    (search.recommend
      ? !params.get('query') && !params.get('position') && !params.get('industry') &&
        ![...params.keys()].some(k => params.getAll(k).length > 1)
      : params.get('query') === search.query) &&
    params.get('city') === search.city &&
    filterKeys.every((k) => normFilter(params.get(k)) === normFilter(search[k]));
}

function mismatchReason(tab, params, search) {
  if (search.path) return '鱼泡页面的地址、城市、关键词或筛选条件已变化';
  if (!tab.url && tab.status === 'complete' && !tab.pendingUrl) {
    return '无法读取任务页地址，请检查扩展的 BOSS 网站权限';
  }
  if (params === 'loading') return '任务页仍在加载或跳转';
  if (params === 'home') return '任务页已离开 BOSS 搜索页';
  if (search.recommend) return '推荐页的城市、来源或筛选条件已更改';
  if (!params.get('query') || !params.get('city')) return '搜索页地址缺少搜索词或城市';
  if (params.get('city') !== search.city) return '搜索城市已更改';
  if (params.get('query') !== search.query) return '搜索词已更改';
  return '页面筛选条件已更改';
}

const steps = {
  search: '切换搜索词', cards: '读取列表', scroll: '滚动列表', select: '选择岗位',
  detail: '读取详情', contact: '沟通前检查', outcome: '核对沟通回执',
};

async function inspectTask(s, action) {
  // Only retry reading tab metadata, never the action itself. The desktop
  // waits 10s per command. Keep the check under 3s and pin the same document.
  const deadline = Date.now() + 3000;
  for (let attempt = 0; ; attempt++) {
    if (session !== (s.owner || s) || s.failed) throw Error('已断开连接。');
    const tab = await chrome.tabs.get(s.tabId);
    if (session !== (s.owner || s) || s.failed) throw Error('已断开连接。');
    if (s.blocked) throw Error(s.blocked);
    const params = inspect(tab, s.search);
    if (s.reloaded) throw Error('任务页已刷新，已停止操作。请重新开始任务。');
    if (!s.documentId || matches(params, s.search)) return { tab, params };

    // Never defer a send. A different non-empty city or query is a real
    // change, even if it later switches back. Initial navigation is handled
    // by the desktop's separate list-loading loop.
    const transient = params === 'loading' || (params instanceof URLSearchParams &&
      (!params.get('city') || params.get('city') === s.search.city) &&
      (!params.get('query') || params.get('query') === s.search.query) &&
      filterKeys.every((k) => !params.get(k) || normFilter(params.get(k)) === normFilter(s.search[k])));
    if (!transient || action === 'contact' || attempt >= 15 || Date.now() >= deadline) {
      throw Error(steps[action] + '时' + mismatchReason(tab, params, s.search) + '，已停止操作。');
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

async function search(s, index = s.index) {
  const { queries, passes = 1, bossSource = 'search' } = s.task;
  const fish = s.task.platform === 'yupao';
  // The plan is built from the authorized preview, never a URL from a command.
  // Null is internal only. Even a literal keyword "BOSS 推荐" remains a search.
  const plan = fish || bossSource === 'search' ? queries :
    bossSource === 'recommend' ? [null] : [null, ...queries];
  if (s.filtering) throw Error('鱼泡筛选尚未完成。');
  if (!Number.isSafeInteger(index) || index < s.index || index >= plan.length * passes) {
    throw Error('没有更多已授权的搜索词。');
  }
  s.index = index + 1;
  const query = plan[index % plan.length];
  const native = fish && s.task.yupaoFilters;
  const segment = (native?.settlement ? 'p_' + native.settlement : '') + (native?.salary ? 's_' + native.salary : '');
  const path = '/topic/a' + s.task.city + 'c0/' + (segment ? segment + '/' : '');
  const url = fish ? new URL(path, yupao) : new URL('/web/geek/jobs', site);
  const next = { query, city: s.task.city, ...(fish ? { path, ...(native ? { native } : {}) } : s.task.filters ?? {}) };
  if (query === null) {
    next.recommend = true;
    next.cityName = s.task.cityName;
    url.search = new URLSearchParams({ city: next.city, ...s.task.filters });
  } else {
    url.search = new URLSearchParams(fish ? { keywords: query } : { ...next, industry: '', position: '' });
  }
  if (!s.tabId) {
    const tab = await chrome.tabs.create({ url: url.href, active: true });
    if (!tab?.id) throw Error('无法创建星使任务页。');
    s.tabId = tab.id;
  } else {
    if (!s.documentId) throw Error('请先确认岗位列表。');
    await inspectTask(s, 'search');
    s.documentId = null;
    await chrome.tabs.update(s.tabId, { url: url.href });
  }
  s.filtering = false;
  s.search = next;
  return { data: true };
}

async function runPage(s, { action, job, opening, backtrack, lastStep }) {
  const allowed = ['cards', 'scroll', 'select', 'detail'];
  if (s.task.contacts) allowed.push('contact', 'outcome');
  if (!s.search || !allowed.includes(action)) throw Error('操作未授权。');
  if (action === 'contact' && (s.sent >= s.task.contacts || Date.now() < s.next)) {
    throw Error('已达本次沟通限制。');
  }
  const first = !s.documentId && action === 'cards' && opening === true;
  if (s.filtering && (action !== 'cards' || !opening)) throw Error('鱼泡网页筛选尚未完成。');
  if (!first && !s.documentId) throw Error('请先确认岗位列表。');
  const { tab, params } = await inspectTask(s, action);
  if (first && typeof params === 'string') {
    if (params === 'loading' && !tab.url && tab.status === 'complete' && !tab.pendingUrl) {
      throw Error('无法访问任务页，请允许扩展访问当前招聘网站，并检查是否跳转到其他网站。');
    }
    return { data: params };
  }
  if (first && !matches(params, s.search)) return { data: s.search.recommend ? 'recommend_mismatch' : 'mismatch' };
  const target = { tabId: s.tabId };
  if (!first) target.documentIds = [s.documentId];
  const [response] = await chrome.scripting.executeScript({
    target, world: 'ISOLATED', func: s.search.path ? yupaoPage : jobPage,
    args: [{ action, job: job ?? null, opening: first || !!s.filtering, lastStep, search: s.search, personal: true,
      backtrack: action === 'scroll' && backtrack === true }],
  }).catch(() => {
    throw Error('任务页已刷新或无法读取，请检查扩展的网站权限。');
  });
  if (!response?.documentId || (!first && response.documentId !== s.documentId) || !response.result) {
    throw Error('任务页已刷新或无法读取，请检查扩展的网站权限。');
  }
  const result = response.result;
  // Pin even an empty list so the next approved search can leave it safely.
  if (first || s.filtering) {
    if (result.data?.filtering && s.search.native) {
      s.documentId = response.documentId;
      s.filtering = true;
    } else if (Array.isArray(result.data) || Array.isArray(result.data?.rows) || result.data === 'empty_list') {
      s.documentId = response.documentId;
      s.filtering = false;
    }
  }
  if (action === 'contact' && result.data === 'clicked') {
    s.pending = true;
    s.sent++;
    s.next = Date.now() + s.task.interval * 1000;
  }
  if (action === 'outcome' && result.data === 'new') s.pending = false;
  return result;
}

async function handle(s, msg) {
  if (session !== s) return;
  if (!s.task) return preview(s, msg);
  if (msg.action === 'done') return end(s);
  if (s.failed || !s.authorized || s.busy || msg.id !== ++s.id) throw Error('任务未授权或命令顺序异常。');
  const route = s.routes ? s.routes.get(msg.platform) : s;
  if (!route || (!s.routes && msg.platform !== undefined)) throw Error('未授权的招聘平台。');
  s.busy = true;
  let result;
  try {
    if (route.failed) throw Error('该平台的任务页已关闭或任务已中止。');
    if (Boolean(route.pending) !== (msg.action === 'outcome')) throw Error('沟通回执状态异常。');
    result = msg.action === 'search' ? await search(route, msg.index) : await runPage(route, msg);
    if (s.routes && result.error) route.failed = true;
  } catch (e) {
    if (!s.routes) throw e;
    route.failed = true;
    result = {error: e.message || '平台操作失败'};
  } finally {
    s.busy = false;
  }
  if (session !== s) return;
  s.port.postMessage({ ...result, id: msg.id });
}

function routeForTab(id) {
  if (!session?.routes) return session?.tabId === id ? session : null;
  return [...session.routes.values()].find(route => route.tabId === id);
}

chrome.tabs.onRemoved.addListener((id) => {
  const route = routeForTab(id);
  if (route?.owner) route.failed = true;
  else if (route) end(route);
});

chrome.tabs.onUpdated.addListener((id, change) => {
  // A planned keyword switch clears documentId before navigating.
  const s = routeForTab(id);
  if (!s) return;
  if (change.url) s.blocked ||= blocked(new URL(change.url));
  // Yupao refreshes the embedded address map on each selection. Chrome can
  // report loading for that subframe. Still target the original top document
  // by documentId on every injection, including after reading a new card.
  if (s.documentId && !s.search?.path && change.status === 'loading') s.reloaded = true;
});
