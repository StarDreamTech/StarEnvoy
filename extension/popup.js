'use strict';
const $ = (id) => document.getElementById(id);
const version = chrome.runtime.getManifest().version;
$('version').textContent = 'StarEnvoy · ' + version;
let timer, ticket;

async function offerReload() {
  // An unpacked popup can already be reading new files while Chrome still
  // runs the previously loaded manifest and worker. Only offer a reload
  // after a failed preview, never interrupt a live task or retry authorization.
  try {
    const url = chrome.runtime.getURL('manifest.json');
    const file = await (await fetch(url, { cache: 'no-store' })).json();
    if (file.version === version || !/^\d+(?:\.\d+){1,3}$/.test(file.version)) return;
    $('message').textContent = 'Chrome 正在使用扩展 ' + version + '，本地文件已更新到 ' +
      file.version + '。重新加载后请再点一次工具栏的星使图标。';
    $('start').textContent = '重新加载扩展';
    $('start').onclick = () => chrome.runtime.reload();
  } catch {
    // Keep the specific preview error and manual retry if reading the file fails.
  }
}

async function send(type) {
  clearTimeout(timer);
  $('start').disabled = true;
  const state = await chrome.runtime.sendMessage({ type, ticket })
    .catch(() => ({ error: '扩展未就绪，请在扩展管理页重新加载星使。' }));
  ticket = state?.ticket;
  $('stop').hidden = !state?.connected;
  $('start').hidden = !!state?.connected || !!state?.stopped;
  document.querySelector('section').hidden = !ticket;
  if (!ticket) {
    $('message').textContent = state?.stopped ? '任务已断开。' : state?.error || '请重新打开扩展。';
    $('start').textContent = '重新检查任务';
    if (type === 'preview' && state?.error) await offerReload();
    $('start').disabled = false;
    return;
  }
  $('start').disabled = false;
  $('city').textContent = state.cityName + ' · ' + state.queries.length + ' 个搜索词';
  $('queries').textContent = state.queries.join('、');
  const mode = state.contacts ? '最多沟通 ' + state.contacts + ' 个岗位，间隔至少 ' + state.interval + ' 秒。'
    : '仅采集符合条件的岗位，不发消息。';
  const retry = state.passes > 1 ? '未满时最多补搜 ' + (state.passes - 1) + ' 轮，共用本次上限。' : '';
  $('message').textContent = (state.connected ? '已授权，可切换标签页。' : '授权后打开独立任务页，逐屏下滑并自动换词。') + mode + retry;
  $('start').textContent = state.contacts ? '授权搜索并打招呼' : '授权搜索并采集';
  if (state.connected) timer = setTimeout(() => send('state'), 1200);
}
$('start').onclick = () => send(ticket ? 'authorize' : 'preview');
$('stop').onclick = () => send('stop');
send('preview');
