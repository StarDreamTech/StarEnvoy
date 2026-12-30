import { readJobs, supportsPage, filterJobs } from './jobs.js';

const $ = (id) => document.getElementById(id);
const example = [
  ['前端工程师', '星河工作室', '上海 · 浦东', '18–28K', '3–5年 · 本科 · Vue'],
  ['前端开发工程师', '云杉科技', '杭州 · 余杭', '16–25K', '1–3年 · 本科 · React'],
  ['前端开发实习生', '海湾设计', '上海 · 杨浦', '200–300元/天', '在校 · 本科'],
  ['Web 前端开发', '松林网络', '深圳 · 南山', '20–30K', '3–5年 · 本科 · TypeScript'],
  ['数据分析师', '山谷信息', '北京 · 海淀', '15–23K', '1–3年 · 本科 · SQL'],
  ['产品设计师', '微风互动', '上海 · 静安', '15–25K', '1–3年 · 本科 · Figma'],
].map(([title, company, area, salary, tags]) => ({ title, company, area, salary, tags }));
let jobs = [];
let source = '';

function empty(title, help) {
  $('title').textContent = title;
  $('help').textContent = help;
  $('empty').hidden = false;
  $('demo').hidden = Boolean(jobs.length);
}
function card(job) {
  const item = document.createElement('li');
  const content = document.createElement('article');
  const visit = document.createElement(job.link ? 'a' : 'span');
  if (job.link) {
    visit.href = job.link;
    visit.target = '_blank';
    visit.rel = 'noopener noreferrer';
    visit.textContent = '打开原站，核对后沟通 ↗';
  } else {
    visit.className = 'preview';
    visit.textContent = '示例 · 无真实招聘方';
  }
  const heading = document.createElement('div');
  const name = document.createElement('strong');
  name.textContent = job.title;
  const salary = document.createElement('b');
  salary.textContent = job.salary;
  heading.append(name, salary);
  const details = document.createElement('p');
  details.textContent = [job.company, job.area].filter(Boolean).join(' · ');
  const tags = document.createElement('small');
  tags.textContent = job.tags;
  content.append(heading, details, tags, visit);
  item.append(content);
  return item;
}
function show() {
  const matches = filterJobs(jobs, $('include').value, $('exclude').value);
  $('count').textContent = jobs.length
    ? source + ' · 匹配 ' + matches.length + ' / ' + jobs.length
    : '本页筛选';
  $('results').replaceChildren(...matches.map(card));
  $('results').scrollTop = 0;
  if (!jobs.length) return;
  $('empty').hidden = true;
  if (!matches.length)
    empty('暂时没有匹配岗位', '包含词需要全部命中，排除词命中任意一项就会隐藏。请尝试减少关键词。');
}

// Keep each run tied to its original tab and document. Late replies cannot restart it.
let current;
function stop() {
  clearTimeout(current?.timer);
  current = undefined;
  $('read').textContent = '开始筛选';
  $('read').setAttribute('aria-pressed', 'false');
  $('demo').disabled = false;
  if (!jobs.length) empty('已停止筛选', '在职位列表页点击工具栏中的星使，再点击「开始筛选」。');
}
function halt(run, title, help) {
  if (run !== current) return;
  jobs = [];
  show();
  stop();
  empty(title, help);
}
async function scan(run) {
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (run !== current) return;
    if (
      tab?.id == null ||
      !supportsPage(tab.url) ||
      (run.tab !== undefined && (tab.id !== run.tab || run.url !== tab.url))
    ) {
      return halt(
        run,
        '请在岗位列表页启动',
        '打开 BOSS 直聘搜索或推荐页，或鱼泡直聘职位搜索页，点击浏览器工具栏的星使图标后再开始筛选。',
      );
    }
    run.tab = tab.id;
    run.url = tab.url;
    const target = { tabId: tab.id };
    if (run.documentId) target.documentIds = [run.documentId];
    const [frame] = await chrome.scripting.executeScript({ target, func: readJobs });
    if (run !== current) return;
    if (!frame?.documentId || !Array.isArray(frame.result)) {
      return halt(run, '已暂停读取', '请回到岗位列表，完成网站要求的登录或验证后重新开始。');
    }
    run.documentId = frame.documentId;
    const signature = JSON.stringify(frame.result);
    if (signature !== run.previous) {
      run.previous = signature;
      jobs = frame.result;
      source = new URL(tab.url).hostname === 'www.zhipin.com' ? 'BOSS 直聘' : '鱼泡直聘';
      show();
      if (!jobs.length)
        empty('正在等待岗位', '列表加载后会自动筛选。若一直为空，请核对页面和登录状态。');
    }
    run.timer = setTimeout(() => scan(run), 2000);
  } catch {
    halt(run, '读取未完成', '请在要筛选的列表页重新点击星使图标，授权访问此页后重试。');
  }
}
$('include').oninput = $('exclude').oninput = show;
$('reset').onclick = () => {
  $('include').value = $('exclude').value = '';
  show();
  $('include').focus();
};
$('demo').onclick = () => {
  jobs = example;
  source = '示例岗位';
  show();
};
$('read').onclick = () => {
  if (current) return stop();
  current = {};
  jobs = [];
  show();
  empty('正在读取', '只读取当前页已加载的岗位卡片。');
  $('read').textContent = '停止筛选';
  $('read').setAttribute('aria-pressed', 'true');
  $('demo').disabled = true;
  void scan(current);
};
document.addEventListener('visibilitychange', () => {
  if (document.hidden && current) stop();
});
window.addEventListener('pagehide', stop);
show();
