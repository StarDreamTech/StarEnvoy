'use strict';
const $ = (id) => document.getElementById(id);
const version = chrome.runtime.getManifest().version;
$('version').textContent = 'StarEnvoy · ' + version;
let timer, ticket;
const automatic = $('automatic');
const preferenceHint = () => {
  $('preference').textContent = automatic.checked
    ? '桌面端点开始即可运行。关闭此选项后，下次需手动确认。'
    : '请逐次确认。重新开启后，从下次任务生效。';
};
async function loadPreference() {
  try {
    const pref = await chrome.storage.local.get('automatic');
    automatic.checked = pref.automatic === undefined || pref.automatic === true;
    automatic.disabled = false;
    preferenceHint();
  } catch {
    $('preference').textContent = '无法读取自动接手设置，请重新加载扩展。';
  }
}
automatic.onchange = async () => {
  automatic.disabled = true;
  try {
    await chrome.storage.local.set({ automatic: automatic.checked });
    preferenceHint();
  } catch {
    automatic.checked = !automatic.checked;
    $('preference').textContent = '设置保存失败，请重试。';
  } finally {
    automatic.disabled = false;
  }
};
loadPreference();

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
    $('message').textContent = state?.idle ? '已就绪，请在星使桌面端开始任务。' : state?.stopped ? '任务已断开。' : state?.error || '请重新打开扩展。';
    $('start').textContent = '重新检查任务';
    if (type === 'preview' && (state?.error || state?.idle)) await offerReload();
    $('start').disabled = false;
    return;
  }
  $('start').disabled = false;
  const both = state.platform === 'both';
  const platform = both ? 'BOSS + 鱼泡' : state.platform === 'yupao' ? '鱼泡直聘' : 'BOSS 直聘';
  const source = {recommend:'仅推荐', recommend_first:'先推荐再搜索'}[state.bossSource];
  $('city').textContent = platform + ' · ' + state.cityName + (source ? ' · BOSS ' + source : ' · ' + state.queries.length + ' 个搜索词');
  const limit = both ? '每个平台最多沟通 ' + state.contacts + ' 个，共 ' + state.contacts * 2 + ' 个' : '最多沟通 ' + state.contacts + ' 个岗位';
  const words = state.queries.join('、');
  $('queries').textContent = source ? 'BOSS 网页推荐' +
    (words ? (state.bossSource === 'recommend' ? '。鱼泡搜索 ' : ' → ') + words : '') : words;
  const mode = state.contacts ? limit + '，间隔至少 ' + state.interval + ' 秒。'
    : '仅采集符合条件的岗位，不发消息。';
  const retry = state.passes > 1 ? '未满时最多补搜 ' + (state.passes - 1) + ' 轮，补搜不重置上限。' : '';
  $('message').textContent = (state.connected ? '已授权，可切换标签页。' : both ? '授权后同时打开两个独立任务页。' : '授权后打开独立任务页，逐屏下滑。') + mode + retry;
  $('start').textContent = state.contacts ? '授权搜索并打招呼' : '授权搜索并采集';
  if (state.connected) timer = setTimeout(() => send('state'), 1200);
}
$('start').onclick = () => send(ticket ? 'authorize' : 'preview');
$('stop').onclick = () => send('stop');
send('preview');
