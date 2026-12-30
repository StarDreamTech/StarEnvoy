'use strict';
const $ = (id) => document.getElementById(id);
const form = $('filters');
const field = (name) => form.elements.namedItem(name);
const isYupao = () => field('platform').value === 'yupao';
const isBoth = () => field('platform').value === 'both';
const bossSource = () => isYupao() ? 'search' : field('boss_source').value;
const feedOnly = () => !isBoth() && bossSource() === 'recommend';
const platformName = () => isBoth() ? '双平台' : isYupao() ? '鱼泡直聘' : 'BOSS 直聘';
const sites = ['boss', 'yupao'];
const siteStats = {};
function quota(auto) {
  const limit = Number(field(auto ? 'max_contacts' : 'max_results').value);
  return '每个平台' + (auto ? '沟通' : '匹配') + '上限 ' + limit + ' 个，合计最多 ' + limit * 2 + ' 个';
}
function siteProgress(site, status, error = false) {
  const line = $(site + 'Progress');
  const stats = siteStats[site];
  const auto = field('auto_contact').checked;
  if (status !== undefined) {
    line.querySelector('span').textContent = status;
    line.title = status;
    line.classList.toggle('error', error);
  }
  const done = auto ? stats.contacted : stats.matched;
  line.querySelector('b').textContent = (auto ? '新沟通 ' : '匹配 ') + done + ' / ' +
    field(auto ? 'max_contacts' : 'max_results').value;
}
function resetSites(status) {
  for (const site of sites) {
    siteStats[site] = Object.fromEntries(counts.map(k => [k,0]));
    siteProgress(site,status);
  }
}
const { invoke, Channel } = window.__TAURI__.core;
const jobs = [];
let records = [],
  historyTotal = 0;
let tab = 'filters',
  running = false,
  loginRequired = false,
  failure = null,
  pairing = false,
  ready = false,
  page = 1;
let revision, dirty = false, saving = Promise.resolve();
let noticeTimer,
  saveTimer,
  renderFrame,
  channel,
  loadSequence = 0;
const pageSize = 50;
const counts = ['scanned', 'skipped', 'matched', 'contacted'];
const send = async (cmd, args) => {
  try {
    return await invoke(cmd, args);
  } catch (error) {
    notice(String(error));
    return undefined;
  }
};
function notice(text) {
  $('notice').textContent = text;
  $('notice').hidden = false;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => {
    $('notice').hidden = true;
  }, 5000);
}
function element(tag, text) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  return node;
}
function options() {
  const data = { personal_browser: $('personal').checked, company_scales: [] };
  for (const el of form.querySelectorAll('[name]')) {
    const k = el.name;
    if (k === 'experiences' || k === 'educations') {
      data[k] = [el.value];
    } else if (k === 'company_scales') {
      if (el.checked) data[k].push(el.value);
    } else if (el.type === 'radio') {
      if (el.checked) data[k] = el.value;
    } else if (el.type === 'checkbox') data[k] = el.checked;
    else if (el.type === 'number') data[k] = Number(el.value);
    else if (el.type === 'textarea') data[k] = el.value.split('\n');
    else data[k] = el.value;
  }
  return data;
}
function setState(title, detail, error = false) {
  $('state').textContent = title;
  $('state').parentElement.classList.toggle('error', error);
  $('status').textContent = detail;
}
function searchPlan() {
  if (feedOnly()) return [];
  const words = new Map();
  const inputs = [field('query').value];
  if (field('search_title_keywords').checked) inputs.push(field('title_keywords').value);
  for (const value of inputs) {
    for (const part of value.split(/[,，\n]/)) {
      const word = part.trim();
      const key = word.toLowerCase();
      if (word && !words.has(key)) words.set(key, word);
    }
  }
  return [...words.values()];
}
let lastSalary = '';
async function previewSalary() {
  const mode = field('salary_mode').value;
  const target = field('salary_k');
  const ceiling = field('salary_max');
  const enabled = field('salary_max_enabled');
  target.disabled = enabled.disabled = mode === '不限';
  ceiling.disabled = enabled.disabled || !enabled.checked;
  const box = $('salaryPreview');
  const useBoss = field('use_boss_filters').checked;
  const bossSalary = field('boss_salary').value || '自动';
  const values = {
    platform: field("platform").value,
    salary_mode: mode,
    salary_k: target.disabled ? 0 : Number(target.value),
    salary_max_enabled: !ceiling.disabled,
    salary_max: ceiling.disabled ? 0 : Number(ceiling.value),
    use_boss_filters: useBoss,
    use_yupao_filters: field('use_yupao_filters').checked,
    yupao_salary: field('yupao_salary').value || '自动',
    boss_salary: bossSalary,
  };
  ceiling.setCustomValidity(!ceiling.disabled && ceiling.value && values.salary_max <= values.salary_k
    ? '排除上限必须高于目标月薪' : '');
  const key = JSON.stringify(values);
  if ((!target.validity.valid && !target.disabled) || (!ceiling.validity.valid && !ceiling.disabled)) {
    lastSalary = '';
    box.classList.add('invalid');
    box.textContent = ceiling.validity.customError ? ceiling.validationMessage : '月薪请填写 1–200 之间的整数。';
    return;
  }
  if (lastSalary === key) return;
  lastSalary = key;
  box.classList.remove('invalid');
  box.replaceChildren();
  try {
    const preview = await invoke('preview_salary', { options: values });
    if (key !== lastSalary) return;
    box.append(element('div', preview.summary));
    if ($('nativeSummary')) $('nativeSummary').textContent =
      [preview.boss_filter, preview.yupao_filter].filter(Boolean).join(' · ');
    for (const [label, samples] of [['通过', preview.pass], ['跳过', preview.skip]]) {
      if (!samples.length) continue;
      const row = element('div');
      row.append(element('b', label), samples.join('、'));
      row.className = label === '通过' ? 'pass' : 'skip';
      box.append(row);
    }
  } catch (e) {
    if (key !== lastSalary) return;
    lastSalary = '';
    box.textContent = String(e);
  }
}
function sync() {
  const auto = field('auto_contact').checked;
  const personal = $('personal').checked;
  $('install').hidden = !personal;
  $('login').hidden = personal;
  $('bossEnabled').checked = !isYupao();
  $('yupaoEnabled').checked = isYupao() || isBoth();
  $('bossSource').hidden = isYupao();
  $('bossSourceNote').textContent = {
    search: '按搜索词逐个查找，不读取推荐列表。',
    recommend_first: '先看网页推荐，再按词搜索。两种来源去重，共用 BOSS 上限。',
    recommend: '只看网页推荐，仍按岗位名称和岗位要求筛选。',
  }[bossSource()];
  $('queryField').hidden = $('searchTitles').hidden = feedOnly();
  field('query').required = !feedOnly();
  field('query').disabled = feedOnly();
  $('queryLabel').textContent = isBoth() && bossSource() === 'recommend' ? '鱼泡搜索词' : '搜索词';
  $('scrollLabel').textContent = feedOnly() ? '推荐滚动轮数' :
    bossSource() === 'search' ? '每词滚动轮数' : '每个来源滚动轮数';
  $('bossFilters').hidden = isYupao();
  $('sites').hidden = !isBoth();
  $('matchLabel').textContent = isBoth() ? '每个平台匹配上限' : '匹配上限';
  $('contactLabel').textContent = isBoth() ? '每个平台沟通上限' : '本次沟通上限';
  $('fishFilters').hidden = !isYupao() && !isBoth();
  $('chatAction').textContent = isBoth() ? 'BOSS 的「立即沟通」和鱼泡的「免费聊」或「聊一聊」' : isYupao() ? '鱼泡直聘的「免费聊」或「聊一聊」' : 'BOSS 直聘的「立即沟通」';
  const plan = searchPlan();
  $('keywordNote').textContent = feedOnly() ? '用逗号或换行分隔。仅用于筛选推荐岗位。' :
    (isBoth() && bossSource() === 'recommend' ? '仅鱼泡使用搜索词。' : '用逗号或换行分隔。') +
    (field('search_title_keywords').checked ? '合并去重后' : '岗位名仅用于筛选，') +
    '共搜索 ' + plan.length + ' 个词。';
  $('keywordNote').title = plan.join(' → ');
  const exclusions = field('requirement_block_keywords').value;
  $('blockNote').textContent = field('skip_sales_roles').checked && exclusions.split(/\r?\n/).some((s) => s.trim() === '销售')
    ? '已排除销售岗。保留「销售」还会排除提到销售系统的技术岗。'
    : '每行一个。检查职位描述、技能和福利。';
  const python = field('allow_python_alternatives').checked;
  $('pythonHint').textContent = python
    ? 'Python、FastAPI、Django、Flask 不分大小写。' +
      (field('keyword_mode').value === '包含任一关键词'
        ? '提到任一项即可通过岗位名筛选。'
        : '「全部」模式仍须匹配所有岗位名关键词。') +
      '命中后忽略 Spring Boot 排除词，其他条件照常检查。'
    : '仅按岗位名称匹配关键词，严格检查所有排除词。';
  const required = auto || !!exclusions.trim();
  previewSalary();
  const exp = field('experiences').value;
  $('experienceHint').textContent = exp === '不限' ? '不按工作经验筛选。'
    : exp === '经验不限' ? '只保留标明「经验不限」的岗位。'
    : '保留 ' + exp + ' 及更低档位，也接受经验不限。';
  const edu = field('educations').value;
  $('educationHint').textContent = edu === '不限' ? '不按学历筛选。'
    : edu === '本科' ? '保留本科及以下、学历不限，跳过硕士和博士。'
    : '保留' + edu + (edu === '初中及以下' ? '' : '及以下') + '、学历不限的岗位。';
  const boss = !isYupao() && field('use_boss_filters').checked;
  const fish = (isYupao() || isBoth()) && field('use_yupao_filters').checked;
  field('job_type').disabled = !boss && !fish;
  $('bossOverride').hidden = !boss;
  $('fishOverrides').hidden = !fish;
  $('filterState').textContent = boss && fish ? '两站同步' : boss ? '同步 BOSS' : fish ? '同步鱼泡' : '仅本地筛选';
  $('activeHint').textContent = {
    '仅最近活跃': '跳过半年活跃和较久活跃，未标明的保留。',
    '跳过较久活跃': '保留最近活跃、半年活跃和未标明的岗位。',
    '不限': '不按招聘人活跃度筛选。',
  }[field('hr_activity_mode').value];
  field('max_contacts').disabled = field('contact_interval').disabled = !auto;
  field('fetch_detail').disabled = required;
  if (required) field('fetch_detail').checked = true;
  $('mode').textContent = auto
    ? '未满时最多补搜两轮，已联系和待核实的岗位会跳过。'
    : '仅采集模式，可在岗位结果中查看详情。';
  if (isBoth()) {
    const short = auto && Number(field('max_results').value) < Number(field('max_contacts').value);
    $('mode').textContent = quota(auto) + '。' + (short
      ? '当前匹配上限较低，可能提前结束。' : auto ? '补搜不重置上限。' : '仅采集，不发送消息。');
  }
  const collect = loginRequired ? '重新采集' : '开始采集';
  $('start').querySelector('span').textContent = running ? '停止任务' : auto ? '开始沟通' : collect;
}
function readyState() {
  if (isBoth()) {
    resetSites('准备就绪');
    const auto = field('auto_contact').checked;
    setState('双平台 · 准备就绪', quota(auto) + (auto ? '，各自间隔 ' + field('contact_interval').value + ' 秒' : '，仅采集'));
    return;
  }
  setState(
    platformName() + ' · 准备就绪',
    $('personal').checked
      ? field('auto_contact').checked
        ? '点击即按当前条件自动沟通，最多 ' + field('max_contacts').value + ' 个，间隔 ' + field('contact_interval').value + ' 秒'
        : '点击即在 Chrome 搜索，仅采集，不发消息'
      : field('auto_contact').checked ? '匹配后将发起沟通，启动前需确认' : '仅采集岗位，不会发起沟通',
  );
}
function updated(event) {
  if (!ready || running) return;
  const togglePlatform = event.target === $('bossEnabled') || event.target === $('yupaoEnabled');
  if (togglePlatform) {
    const boss = $('bossEnabled').checked;
    const fish = $('yupaoEnabled').checked;
    if (!boss && !fish) {
      event.target.checked = true;
      notice('请至少开启一个招聘平台。');
      return;
    }
    field('platform').value = boss && fish ? 'both' : boss ? 'boss' : 'yupao';
  }
  if (event.target === $('personal') || togglePlatform) {
    failure = null;
    loginRequired = false;
    switchTab('filters');
  }
  sync();
  if ([
    'city', 'boss_source', 'query', 'title_keywords', 'search_title_keywords', 'auto_contact',
    'use_boss_filters', 'use_yupao_filters', 'yupao_salary', 'yupao_settlement', 'boss_salary', 'job_type', 'company_scales',
    'experiences', 'educations', 'salary_mode', 'salary_k', 'salary_max_enabled', 'salary_max',
  ].includes(event.target.name)) failure = null;
  if (!loginRequired && !failure) readyState();
  clearTimeout(saveTimer);
  dirty = true;
  saveTimer = setTimeout(save, 400);
}
function save() {
  saveTimer = null;
  if (!ready || running || !form.checkValidity()) return;
  const snapshot = options();
  saving = saving.then(async () => {
    try {
      revision = await invoke('save', { options: snapshot, revision });
      dirty = JSON.stringify(snapshot) !== JSON.stringify(options());
      $('savedText').textContent = '设置已保存在本机';
    } catch (e) {
      $('savedText').textContent = '有未保存的编辑';
      notice(String(e));
      await refreshSettings();
    }
  });
}
function setRunning(value) {
  running = value;
  for (const fs of form.querySelectorAll('fieldset')) fs.disabled = value;
  for (const id of ['login', 'clear', 'import', 'resume', 'personal']) $(id).disabled = value;
  $('start').classList.toggle('stop', value);
  $('start').disabled = false;
  sync();
}
function log(text) {
  const line = element('div');
  line.append(
    element('time', new Date().toLocaleTimeString('zh-CN', { hour12: false })),
    document.createTextNode(text),
  );
  const el = $('entries');
  el.append(line);
  if (el.childElementCount > 3000) el.firstElementChild.remove();
  if (tab === 'logs' && $('follow').checked) el.scrollTop = el.scrollHeight;
}
function eventReceived({ type, data }) {
  if (type === 'platform') {
    const {platform, event} = data;
    const label = platform === 'boss' ? 'BOSS' : '鱼泡';
    if (event.type === 'stats') {
      siteStats[platform] = event.data;
      counts.forEach(k => { $(k).textContent = siteStats.boss[k] + siteStats.yupao[k]; });
      siteProgress(platform);
    } else if (event.type === 'log') {
      log('[' + label + '] ' + event.data);
    } else if (event.type === 'status') {
      siteProgress(platform, event.data);
      if (!$('start').disabled) setState('双平台任务中', '各自计算上限，停止任务将同时停止两边');
    } else if (event.type === 'finished') {
      const result = event.data;
      const message = result.login_required ? '未登录，请先登录' + label : result.message;
      siteProgress(platform, message, result.error);
      log('[' + label + '] ' + message);
    } else if (event.type === 'job') {
      eventReceived(event);
    }
    return;
  }
  if (type === 'pairing' || type === 'manual_approval') {
    pairing = type;
    if (type === 'manual_approval') setState('等待确认', '自动接手已关闭，请点 Chrome 工具栏的星使扩展。');
    else setState('连接 Chrome', '正在等待星使扩展接手任务…');
    render();
  }
  if (pairing && (type === 'finished' || type === 'status')) {
    pairing = false;
    render();
  }
  if (type === 'log') log(data);
  if (type === 'status') setState('采集中', data);
  if (type === 'stats') counts.forEach((k) => ($(k).textContent = data[k]));
  if (type === 'job') {
    jobs.push(data);
    renderSoon();
  }
  if (type === 'finished') {
    channel = null;
    loginRequired = data.login_required;
    failure = data.error ? data : null;
    setRunning(false);
    let title = data.message === '用户已停止' ? '已停止' : '任务结束';
    if (data.error) title = isBoth() ? '双平台任务有异常' : '任务中止';
    if (isBoth()) {
      for (const site of sites) {
        if ($(site + 'Progress').querySelector('span').textContent === '等待启动')
          siteProgress(site, data.error ? '未启动' : '已停止', data.error);
      }
    }
    if (data.resume_query) title = '搜索页未就绪';
    if (loginRequired) title = platformName() + '未登录';
    setState(title, data.message, data.error);
    log(loginRequired ? title + ' · ' + data.message : data.message);
    if (tab === 'history') reload();
    else render();
  }
}
$('personal').onchange = updated;
$('install').onclick = $('pairHelp').onclick = () => $('extensionHelp').showModal();
$('showExtension').onclick = async () => {
  try {
    await invoke('show_extension');
  } catch (e) {
    $('extensionHelp').close();
    notice(String(e));
  }
};
async function start(useCurrent = false) {
  clearTimeout(saveTimer);
  saveTimer = null;
  const snapshot = options();
  if (useCurrent) snapshot.auto_contact = false;
  setRunning(true);
  setState('正在启动', '正在检查设置和数据目录…');
  channel = new Channel();
  const queued = [];
  channel.onmessage = (msg) => queued.push(msg);
  try {
    await saving;
    revision = await invoke('start', { options: snapshot, events: channel, useCurrent, revision });
    if (!useCurrent) dirty = false;
    loginRequired = false;
    failure = null;
    jobs.length = 0;
    if (!useCurrent) $('entries').replaceChildren();
    counts.forEach((k) => ($(k).textContent = '0'));
    if (isBoth()) resetSites('等待启动');
    switchTab('results');
    channel.onmessage = eventReceived;
    queued.forEach(eventReceived);
  } catch (e) {
    channel = null;
    setRunning(false);
    await refreshSettings();
    setState('无法启动', String(e), true);
    notice(String(e));
  }
}
$('resume').onclick = () => {
  if (running || !failure?.resume_query) return;
  if (!form.checkValidity()) {
    switchTab('filters');
    form.reportValidity();
    return;
  }
  start(true);
};
$('start').onclick = async () => {
  if (running) {
    $('start').disabled = true;
    setState('正在停止', '等待当前操作结束并保存记录…');
    try {
      await invoke('stop');
    } catch (e) {
      $('start').disabled = false;
      notice(String(e));
    }
    return;
  }
  if (!form.checkValidity()) {
    switchTab('filters');
    form.reportValidity();
    return;
  }
  const o = options();
  if (o.personal_browser || !o.auto_contact) return start();
  const words = searchPlan();
  const plan = words.length + ' 个搜索词（' + words.join('、') + '）';
  $('summary').textContent =
    o.city +
    ' · ' +
    (bossSource() === 'recommend' ? 'BOSS 仅推荐' + (isBoth() ? '，鱼泡使用 ' + plan : '') :
      bossSource() === 'recommend_first' ? 'BOSS 先推荐再搜索，' + plan : plan) +
    (isBoth() ? '，' + quota(true) + '，各自至少间隔 ' :
      '，本次最多新沟通 ' + o.max_contacts + ' 个岗位，每次至少间隔 ') +
    o.contact_interval +
    ' 秒。未达到上限时最多补搜 ' + Math.min(2, o.max_scrolls - 1) + ' 轮，所有轮次共用本次上限。';
  if (o.allow_python_alternatives) $('summary').textContent += $('pythonHint').textContent;
  $('confirm').returnValue = '';
  $('confirm').showModal();
};
$('confirm').onclose = () => {
  if ($('confirm').returnValue === 'run') start();
};
$('login').onclick = async () => {
  $('login').disabled = $('start').disabled = true;
  try {
    await invoke('login', { platform: field('platform').value });
    notice('请在专用浏览器中完成登录，再开始采集。');
  } catch (e) {
    notice(String(e));
  } finally {
    $('login').disabled = false;
    $('start').disabled = !ready;
  }
};
function switchTab(next) {
  tab = next;
  for (const btn of document.querySelectorAll('[data-tab]'))
    btn.classList.toggle('current', btn.dataset.tab === tab);
  form.hidden = tab !== 'filters';
  $('logs').hidden = tab !== 'logs';
  $('list').hidden = tab !== 'results' && tab !== 'history';
  const hist = tab === 'history';
  $('refresh').hidden = $('import').hidden = !hist;
  $('clear').hidden = $('export').hidden = hist;
  $('listTitle').textContent = hist ? '沟通记录' : '岗位结果';
  $('find').value = $('kind').value = '';
  page = 1;
  if (hist) {
    records = [];
    historyTotal = 0;
    reload();
  }
  if (tab === 'logs' && $('follow').checked) $('entries').scrollTop = $('entries').scrollHeight;
  render();
}
async function reload() {
  const id = ++loadSequence;
  const response = await send('history', { page, query: $('find').value, status: $('kind').value });
  if (!response || id !== loadSequence || tab !== 'history') return;
  records = response.records;
  page = response.page;
  historyTotal = response.total;
  if (response.invalid) notice('已跳过 ' + response.invalid + ' 条无效历史记录');
  if (tab === 'history') render();
}
const baseColumns = {
  platform: '平台',
  title: '岗位',
  company: '公司',
  salary: '月薪',
  area: '地区',
  experience: '经验',
  education: '学历',
  'hr.name': '招聘人',
  status: '沟通状态',
};
const moreColumns = {
  'company_profile.industry': '行业',
  'company_profile.scale': '规模',
  'company_profile.stage': '融资阶段',
  'hr.title': '职务',
  'hr.active': '活跃',
  'hr.kind': '身份',
  'hr.activity_bucket': '活跃级别',
  'detail.skills': '技能',
  'detail.description': '职位描述',
  'detail.benefits': '福利',
  'detail.address': '工作地址',
  tags: '标签',
  'detail.status': '详情状态',
  link: '链接',
};
const historyColumns = {
  platform: '平台',
  recorded_at: '记录时间',
  title: '岗位',
  company: '公司',
  salary: '月薪',
  'hr.name': '招聘人',
  'search.query': '来源 / 搜索词',
  status: '沟通状态',
};
const cell = (j, k) => k === 'platform'
  ? (j.recommended ? 'BOSS 推荐' : j.link?.startsWith('https://www.yupao.com/') || j.search?.platform === 'yupao' ? '鱼泡' : 'BOSS')
  : k === 'search.query' && j.recommended ? '网页推荐' : k.split('.').reduce((obj, part) => obj?.[part], j);
function renderSoon() {
  if (renderFrame) return;
  renderFrame = requestAnimationFrame(() => {
    renderFrame = null;
    render();
  });
}
function render() {
  $('count').textContent = jobs.length;
  $('count').hidden = !jobs.length;
  if ($('list').hidden) return;
  const hist = tab === 'history';
  const q = $('find').value.trim().toLowerCase(),
    status = $('kind').value;
  const source = hist ? records : jobs;
  const rows = hist
    ? records
    : source.filter(
        (j) =>
          j.status.includes(status) &&
          [j.title, j.company, j.hr.name].join(' ').toLowerCase().includes(q),
      );
  const columns = { ...(hist ? historyColumns : baseColumns) };
  if ($('expand').checked) Object.assign(columns, baseColumns, moreColumns);
  const header = element('tr');
  Object.values(columns).forEach((title) => header.append(element('th', title)));
  document.querySelector('thead').replaceChildren(header);
  const total = hist ? historyTotal : rows.length;
  const pages = Math.max(1, Math.ceil(total / pageSize));
  page = Math.min(page, pages);
  const frag = document.createDocumentFragment();
  for (const j of hist ? rows : rows.slice((page - 1) * pageSize, page * pageSize)) {
    const tr = element('tr');
    for (const k of Object.keys(columns)) {
      const value =
        k === 'recorded_at' ? (j.recorded_at || '').slice(0, 19).replace('T', ' ') : cell(j, k);
      const td = element('td', value || '—');
      td.title = String(value || '').slice(0, 160);
      if (k === 'status')
        td.className = value === '已发起沟通' ? 'sent' : /待核实|上限/.test(value) ? 'alert' : '';
      tr.append(td);
    }
    tr.tabIndex = 0;
    tr.onclick = () => detail(j);
    tr.onkeydown = (e) => {
      if (e.key === 'Enter') detail(j);
    };
    frag.append(tr);
  }
  document.querySelector('tbody').replaceChildren(frag);
  $('export').disabled = !source.length;
  $('empty').hidden = !!rows.length;
  const needsLogin = !hist && loginRequired && !source.length;
  const failed = !hist && !source.length && failure;
  $('pairing').hidden = hist || !pairing;
  $('resume').hidden = !failed?.resume_query;
  const empty = $('empty');
  empty.querySelector('use').setAttribute('href', needsLogin ? '#loginIcon' : '#case');
  const heading = empty.querySelector('b'),
    hint = empty.querySelector('p');
  if (!hist && pairing) {
    const manual = pairing === 'manual_approval';
    heading.textContent = manual ? '请在 Chrome 的星使扩展中确认' : '正在连接 Chrome 的星使扩展';
    hint.textContent = manual
      ? '已关闭自动接手。请核对本次任务，点击扩展中的授权按钮。'
      : '请保持 Chrome 打开。首次安装或升级后，请在扩展管理页加载新版星使。';
  } else if (needsLogin) {
    heading.textContent = '请先登录' + platformName();
    hint.textContent = $('personal').checked
      ? '请在 Chrome 登录' + platformName() + '，然后重新开始任务。'
      : '若已关闭登录页，可点击右上角「登录平台」重新打开。';
  } else if (failed?.resume_query) {
    heading.textContent = failed.message;
    const step = failed.resume_query === 'BOSS 推荐' && bossSource() !== 'search'
      ? '切换到「推荐」' : `搜索「${failed.resume_query}」`;
    hint.textContent = `请在星使打开的原标签页选择「${field('city').value}」，${step}。如有验证，请按页面提示完成。看到岗位列表后再读取，仅采集当前列表，不会发起沟通。`;
  } else if (failed) {
    heading.textContent = '任务中止';
    hint.textContent = failed.message;
  } else if (source.length || q || status) {
    heading.textContent = '没有符合条件的记录';
    hint.textContent = '尝试其他关键词或状态。';
  } else if (hist) {
    heading.textContent = '暂无沟通记录';
    hint.textContent = '可导入旧版的 contact_history.jsonl。';
  } else {
    heading.textContent = running ? '正在采集岗位' : '暂无匹配岗位';
    hint.textContent = running ? '筛选过程可在采集日志中查看。' : '在采集设置中调整条件并开始采集。';
  }
  $('prev').disabled = page <= 1;
  $('next').disabled = page >= pages;
  $('page').textContent = page + ' / ' + pages;
  $('total').textContent = failed ? '详情见采集日志' : '共 ' + total + ' 条 · 点击一行查看详情';
}
function detail(j) {
  const dlg = $('detail'),
    body = dlg.querySelector('.body');
  dlg.querySelector('h2').textContent = j.title + '  ·  ' + j.salary;
  body.replaceChildren();
  const fields = {
    ...baseColumns,
    ...moreColumns,
    recorded_at: '记录时间',
    contacted_at: '沟通时间',
    'search.query': '来源 / 搜索词',
  };
  for (const [key, label] of Object.entries(fields)) {
    const value = cell(j, key);
    if (!value || key === 'title' || key === 'salary' || key === 'link') continue;
    const line = element('p');
    line.append(element('b', label + '　'), document.createTextNode(value));
    body.append(line);
  }
  $('openJob').disabled = !j.link;
  $('openJob').onclick = () => send('open_job', { link: j.link });
  dlg.showModal();
  body.scrollTop = 0;
}
$('closeDetail').onclick = () => $('detail').close();
for (const btn of document.querySelectorAll('[data-tab]'))
  btn.onclick = () => switchTab(btn.dataset.tab);
$('expand').oninput = renderSoon;
let filterTimer;
for (const id of ['find', 'kind'])
  $(id).oninput = () => {
    page = 1;
    if (tab !== 'history') return renderSoon();
    ++loadSequence;
    clearTimeout(filterTimer);
    filterTimer = setTimeout(() => {
      if (tab === 'history') reload();
    }, 150);
  };
for (const id of ['prev', 'next'])
  $(id).onclick = () => {
    page += id === 'prev' ? -1 : 1;
    if (tab === 'history') reload();
    else render();
    document.querySelector('#list .scroll').scrollTop = 0;
  };
$('clear').onclick = () => {
  jobs.length = 0;
  failure = null;
  render();
};
$('clearLog').onclick = () => $('entries').replaceChildren();
let assistantInfo;
let promptPurpose = 'history';
const promptDrafts = new Map();
function renderPrompt() {
  const local = $('includePaths').checked;
  const history = promptPurpose === 'history';
  $('historyPrompt').setAttribute('aria-pressed', String(history));
  $('resumePrompt').setAttribute('aria-pressed', String(!history));
  const key = promptPurpose + local;
  const box = $('promptText');
  box.value = promptDrafts.get(key) ?? starenvoyPrompt(assistantInfo, promptPurpose, local);
  box.scrollTop = 0;
  $('copyPrompt').disabled = !box.value.trim();
  $('promptHint').textContent = (local
    ? '本机连接免密，路径可能包含电脑用户名。发给网页 AI 时可取消勾选。'
    : '已省略自动生成的本机路径。') +
    (history ? '复制内容不含投递记录。' : '请在 AI 对话中另附脱敏简历。');
  $('promptStatus').textContent = '';
}
function showAssistantPanel(prompts) {
  $('promptPanel').hidden = !prompts;
  $('connectionPanel').hidden = prompts;
  $('showPrompts').setAttribute('aria-pressed', String(prompts));
  $('showConnection').setAttribute('aria-pressed', String(!prompts));
  $('aiHelp').scrollTop = 0;
  if (prompts) renderPrompt();
}
$('showPrompts').onclick = () => showAssistantPanel(true);
$('showConnection').onclick = () => showAssistantPanel(false);
$('aiClose').onclick = () => $('aiHelp').close();
$('historyPrompt').onclick = () => { promptPurpose = 'history'; renderPrompt(); };
$('resumePrompt').onclick = () => { promptPurpose = 'resume'; renderPrompt(); };
$('includePaths').onchange = renderPrompt;
$('promptText').oninput = () => {
  promptDrafts.set(promptPurpose + $('includePaths').checked, $('promptText').value);
  $('copyPrompt').disabled = !$('promptText').value.trim();
  $('promptStatus').textContent = '';
};
$('resetPrompt').onclick = () => {
  promptDrafts.delete(promptPurpose + $('includePaths').checked);
  renderPrompt();
};
$('assistant').onclick = async () => {
  const config = await send('ai_connection');
  if (!config) return;
  assistantInfo = config;
  showAssistantPanel(true);
  $('mcpConfig').value = JSON.stringify(config.connection, null, 2);
  $('dataPath').textContent = config.directory;
  $('aiData').open = false;
  $('aiStatus').textContent = '';
  $('aiHelp').showModal();
};
$('openData').onclick = async () => {
  try { await invoke('show_folder'); } catch (e) { $('aiStatus').textContent = String(e); }
};
async function copyBox(box, status, success) {
  const value = box.value;
  if (!value.trim()) return;
  try {
    await navigator.clipboard.writeText(value);
    if (box.value === value) status.textContent = success;
  } catch {
    if (box.value !== value) return;
    box.focus();
    box.select();
    status.textContent = '已选中文字，请按 ⌘C 或 Ctrl+C 复制';
    if (document.execCommand?.('copy')) status.textContent = success;
  }
}
$('copyPrompt').onclick = () => copyBox($('promptText'), $('promptStatus'), '已复制，粘贴到你的 AI 对话即可');
$('copyMcp').onclick = () => copyBox($('mcpConfig'), $('aiStatus'), '已复制 MCP 配置');
$('addSkill').onclick = async () => {
  try {
    const path = await invoke('install_skill');
    $('aiStatus').textContent = '已安装到 ' + path;
    assistantInfo.guide = path + (path.includes('\\') ? '\\' : '/') + 'SKILL.md';
  } catch (e) {
    $('aiStatus').textContent = String(e);
  }
};
$('github').onclick = () => send('open_github');
$('folder').onclick = () => send('show_folder');
$('refresh').onclick = reload;
$('import').onclick = async () => {
  const result = await send('import_history');
  if (!result) return;
  await reload();
  notice('新增 ' + result[0] + ' 条，忽略 ' + result[1] + ' 条无效记录，重复记录已跳过。');
};
$('export').onclick = async () => {
  if (await send('export', { jobs })) notice('已导出全部岗位及详情字段');
};
form.onsubmit = (e) => e.preventDefault();
form.addEventListener('input', updated);
form.addEventListener('change', updated);
window.addEventListener('blur', () => {
  if (saveTimer) {
    clearTimeout(saveTimer);
    saveTimer = null;
    save();
  }
});
async function refreshSettings(discard = false) {
  if (!ready || running || $('confirm').open) return;
  const previous = revision;
  const data = await send('initial');
  if (!data || data.revision === revision || running || previous !== revision || $('confirm').open) return;
  if (dirty && !discard) {
    $('savedText').textContent = '条件已更新，本地编辑未保存';
    $('reloadSettings').hidden = false;
    return;
  }
  clearTimeout(saveTimer);
  saveTimer = null;
  failure = null;
  loginRequired = false;
  populate(data);
  $('savedText').textContent = '已同步最新条件';
}
window.addEventListener('focus', async () => {
  await saving;
  await refreshSettings();
});
$('reloadSettings').onclick = async () => {
  await saving;
  await refreshSettings(true);
};
async function init() {
  const data = await send('initial');
  if (!data) {
    setState('设置加载失败', '请检查数据目录中的设置文件', true);
    return;
  }
  data.cities.forEach((c) => field('city').add(new Option(c, c)));
  populate(data);
  ready = true;
  $('start').disabled = false;
}
function populate(data) {
  revision = data.revision;
  dirty = false;
  $('reloadSettings').hidden = true;
  if (!ready) {
    for (const name of data.job_types || ['不限', '全职', '兼职']) {
      field('job_type').add(new Option(name, name));
    }
    for (const name of data.yupao_salaries) field('yupao_salary').add(new Option(name, name));
    for (const name of data.settlements) field('yupao_settlement').add(new Option(name, name));
    for (const name of data.boss_salaries || ['自动', '不限', '3K以下', '3-5K', '5-10K', '10-20K', '20-50K', '50K以上']) {
      field('boss_salary').add(new Option(name, name));
    }
    const box = $('scaleChoices');
    box.replaceChildren();
    for (const name of data.scales || []) {
      const label = element('label');
      label.className = 'check';
      const input = element('input');
      input.type = 'checkbox';
      input.name = 'company_scales';
      input.value = name;
      label.append(input, document.createTextNode(name));
      box.append(label);
    }
  }
  for (const [k, v] of Object.entries(data.options)) {
    if (k === 'experiences' || k === 'educations') {
      if (!ready) for (const name of data[k]) {
        const label = name === '经验不限' ? '仅限无经验要求' : name === '不限' ? '不限制' : name;
        field(k).add(new Option(label, name));
      }
      field(k).value = v[0] || '不限';
    } else if (k === 'company_scales') {
      const selected = new Set(Array.isArray(v) ? v : []);
      for (const el of form.querySelectorAll('input[name="company_scales"]')) {
        el.checked = selected.has(el.value);
      }
    } else if (!field(k)) {
      continue;
    } else if (typeof v === 'boolean') field(k).checked = v;
    else field(k).value = Array.isArray(v) ? v.join('\n') : v;
  }
  sync();
  readyState();
}
init();
