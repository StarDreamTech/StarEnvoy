// Offline list fixtures. JSDOM provides the DOM only, never opens a live job page.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM } = require('jsdom');
const dir = path.join(__dirname, '../store/chrome/extension');
const { readJobs, filterJobs, supportsPage } = require(path.join(dir, 'jobs.js'));
const boss = 'https://www.zhipin.com/web/geek/jobs/?city=101020100';
const fish = 'https://www.yupao.com/topic/a25c0/?keywords=Python';

function list(name, url) {
  const html = fs.readFileSync(path.join(__dirname, name), 'utf8');
  const { window } = new JSDOM(html, { url, pretendToBeVisual: true });
  Object.defineProperty(window.HTMLElement.prototype, 'innerText', {
    get() {
      return this.textContent;
    },
  });
  window.HTMLElement.prototype.getClientRects = function () {
    return this.hidden ? [] : [{}];
  };
  Object.assign(global, {
    document: window.document,
    location: window.location,
    getComputedStyle: window.getComputedStyle.bind(window),
  });
  return window.document;
}
test('BOSS cards and preferences are read locally with no contact click', () => {
  const doc = list('page.html', boss);
  let clicks = 0;
  doc.addEventListener('click', () => clicks++);
  const rows = readJobs();
  assert.equal(rows.length, 1);
  assert.equal(rows[0].title, 'Python 全栈');
  assert.equal(rows[0].salary, '12-20K');
  assert.equal(rows[0].link, 'https://www.zhipin.com/job_detail/example.html');
  assert.equal(filterJobs(rows, 'PYTHON，杭州', '实习 兼职').length, 1);
  assert.equal(filterJobs(rows, 'python，杭州', '全栈').length, 0);
  assert.equal(filterJobs(rows, 'Python 上海', '').length, 0);
  assert.equal(clicks, 0);
});
test('Yupao canonical detail links omit tracking and do not include recruiters', () => {
  list('yupao.html', fish);
  const rows = readJobs();
  assert.equal(rows.length, 1);
  assert.equal(rows[0].link, 'https://www.yupao.com/zhaogong/123.html');
  assert.equal(rows[0].company, '测试公司');
  assert.equal(rows[0].area, '上海·浦东');
  assert.equal(JSON.stringify(rows).includes('招聘员'), false);
});
test('skips duplicates, hidden entries, off-site destinations, and verification overlays', () => {
  const doc = list('page.html', boss);
  const card = doc.querySelector('.job-card-wrap');
  doc.body.append(card.cloneNode(true));
  assert.equal(readJobs().length, 1);
  card.hidden = true;
  doc.querySelectorAll('a.job-name')[1].href = 'https://example.org/job_detail/test.html';
  assert.deepEqual(readJobs(), []);
  doc.body.insertAdjacentHTML('beforeend', '<section aria-modal="true"></section>');
  assert.equal(readJobs(), null);
});
test('only allows the two supported HTTPS list routes', () => {
  assert(supportsPage(boss) && supportsPage(fish));
  for (const url of [
    null,
    'bad',
    'https://www.zhipin.com/web/user/',
    'https://www.yupao.com/login',
    'http://www.yupao.com/topic/a25c0/',
    'https://www.zhipin.com.example.com/web/geek/jobs',
  ]) {
    assert.equal(supportsPage(url), false);
  }
  list('page.html', 'https://example.com');
  assert.equal(readJobs(), null);
});
test('store manifest needs a toolbar gesture and includes no host access or native messaging', () => {
  const manifest = require(path.join(dir, 'manifest.json'));
  assert.deepEqual(manifest.permissions, ['activeTab', 'scripting', 'sidePanel']);
  assert(!manifest.host_permissions && !manifest.content_scripts && !manifest.key);
  assert.match(manifest.content_security_policy.extension_pages, /connect-src 'none'/);
  for (const name of [
    manifest.side_panel.default_path,
    manifest.background.service_worker,
    ...Object.values(manifest.icons),
  ])
    assert(fs.existsSync(path.join(dir, name)));
});
test('interactive demo, real-list simulation, automatic refresh, manual link and stop', async () => {
  const { window } = new JSDOM(fs.readFileSync(path.join(dir, 'panel.html'), 'utf8'));
  Object.assign(global, { window, document: window.document });
  const $ = (id) => document.getElementById(id);
  const tick = () => new Promise((resolve) => setImmediate(resolve));
  let refresh,
    pending,
    injections = 0;
  const wait = global.setTimeout;
  const tab = { id: 90, url: boss };
  global.chrome = {
    tabs: { query: async () => [tab] },
    scripting: {
      executeScript: async ({ target, func }) => {
        injections++;
        assert.equal(target.tabId, 90);
        assert.equal(func, readJobs);
        if (injections === 2) assert.deepEqual(target.documentIds, ['example']);
        if (injections === 3)
          return new Promise((resolve) => {
            pending = resolve;
          });
        const row = {
          title: '研发',
          company: '<i>原样</i>',
          link: 'https://www.zhipin.com/job_detail/test.html',
        };
        return [
          {
            documentId: 'example',
            result: injections === 1 ? [row] : [row, { ...row, title: '开发' }],
          },
        ];
      },
    },
  };
  global.setTimeout = (fn, ms, ...args) => {
    if (ms !== 2000) return wait(fn, ms, ...args);
    refresh = fn;
  };
  try {
    await import('../store/chrome/extension/panel.js');
    $('demo').click();
    assert.equal($('results').children.length, 6);
    $('include').value = '前端';
    $('exclude').value = '实习';
    $('include').oninput();
    assert.equal($('results').children.length, 3);
    assert.equal($('results').querySelector('a'), null);
    $('reset').click();
    assert.equal(injections, 0);
    $('read').click();
    await tick();
    assert.equal($('results').children.length, 1);
    assert.equal($('results').querySelector('i'), null);
    assert.equal($('results').querySelector('a').target, '_blank');
    await refresh();
    assert.equal($('results').children.length, 2);
    const late = refresh();
    await tick();
    $('read').click();
    pending([{ documentId: 'example', result: [] }]);
    await late;
    assert.equal($('results').children.length, 2);
    assert.equal($('read').textContent, '开始筛选');
    tab.url = 'https://example.org/';
    $('read').click();
    await tick();
    assert.equal(injections, 3);
    assert.equal($('results').children.length, 0);
  } finally {
    global.setTimeout = wait;
    window.close();
  }
});
