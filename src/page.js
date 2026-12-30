// Validating the selected job and clicking its own contact button are synchronous.
// Only dismissal of an informational quota notice may wait for a DOM update.
function jobPage(req) {
  const boss = location.origin === 'https://www.zhipin.com' || location.origin === 'https://zhipin.com';
  const login = { error: 'login_required' };
  // A passport redirect can arrive before the login form or even document.body.
  // Inspect the top-level path only. The return URL may contain the original search.
  if (boss && /^\/web\/user\/?$/.test(location.pathname)) return login;
  const opening = req.action === 'cards' && req.opening === true;
  const ok = (data) => ({ data });
  const www = location.origin === 'https://www.zhipin.com';
  const jobsPage = www && /^\/web\/geek\/jobs\/?$/.test(location.pathname);
  const checking = boss && [
    '/web/passport/zp/security.html',
    '/web/common/security-check.html',
  ].includes(location.pathname);
  const verification = { error: 'verification_required' };
  if (opening && location.href === 'about:blank') return ok('loading');
  if (checking && (req.personal || !opening)) return verification;
  if (!boss || (!jobsPage && !opening)) {
    return { error: '已离开 BOSS 搜索页，任务已停止，请检查浏览器' };
  }
  const decode = (s) => s.replace(/[\ue031-\ue03a]/g, (c) => c.charCodeAt(0) - 0xe031);
  const text = (node) => decode(node?.innerText?.trim() || '');
  const label = (el) => text(el).replace(/\s/g, '');
  const visible = (n) => n && n.getClientRects().length && getComputedStyle(n).visibility !== 'hidden';
  const all = (root, css) => Array.from(root.querySelectorAll(css));
  const shown = (root, css) => all(root, css).find(visible);
  const read = (root, css) => text(shown(root, css));
  const items = (root, css) => all(root, css).map(text).filter(Boolean);
  const body = text(document.body);
  if (
    /请完成(?:安全|滑块|人机)验证|请拖动滑块|访问过于频繁|访问频繁|当前访问受限|请进行安全验证/.test(
      body,
    ) ||
    shown(document, '.geetest_panel, .verify-slider, .captcha-container')
  ) {
    return verification;
  }
  if (checking) return ok('checking');
  if (opening && document.readyState === 'loading') return ok('loading');
  if (
    /登录\s*\/\s*注册|登录\s*BOSS|立即登录|请先登录|扫码登录|登录账号[，,]?\s*查看更多好职位/.test(body) ||
    shown(document, '.login-dialog, .login-register-wrapper')
  ) {
    return login;
  }
  if (!jobsPage) {
    const form = shown(document, 'form[action="/web/geek/jobs"]');
    if (www && (/^\/$/.test(location.pathname) || form)) return ok('home');
    return ok('redirect');
  }
  const params = new URLSearchParams(location.search);
  const filterKeys = ['jobType', 'salary', 'experience', 'degree', 'scale'];
  const normFilter = (v) =>
    v && v !== '0'
      ? String(v)
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean)
          .sort()
          .join(',')
      : '';
  const recommend = req.search?.recommend === true;
  if (req.search) {
    const expected = req.search;
    const changed = params.get('city') !== expected.city ||
      filterKeys.some((k) => normFilter(params.get(k)) !== normFilter(expected[k]));
    if (recommend) {
      // Search, personalized expectations and the feed use the same route.
      // A missing URL keyword alone cannot authorize acting on this page.
      const tab = shown(document, '.c-expect-select a.synthesis.active');
      const city = read(document, '.c-filter-condition .cur-city-label');
      const unexpected = [...params.keys()].some(k => params.getAll(k).length !== 1 ||
        (!['city', 'query', 'industry', 'position', 'ka', '_security_check', ...filterKeys].includes(k) && !!params.get(k)));
      if (changed || unexpected || params.get('query') || params.get('position') || params.get('industry') ||
          label(tab) !== '推荐' || !city || city !== expected.cityName) {
        if (opening) return ok('recommend_mismatch');
        return { error: '无法确认 BOSS 推荐页、城市或筛选条件，任务已停止' };
      }
    } else if (changed || !expected.query || params.get('query') !== expected.query ||
               shown(document, '.c-expect-select a.synthesis.active')) {
      if (opening) return ok('mismatch');
      return { error: '浏览器的搜索条件已更改，任务已停止' };
    }
  }
  const dialogs = all(
    document,
    '.chat-block-dialog, .greet-boss-container, .dialog-wrap, .dialog-container, [role="dialog"], [role="alertdialog"], dialog[open]',
  ).filter(visible);
  // Some versions render an unlabelled popup outside the standard dialog.
  // Only accept a local container with the exact success title and both choices.
  const sent = '已向BOSS发送消息';
  if (body.replace(/\s/g, '').includes(sent)) {
    const title = all(document.body, 'h2,h3,h4,div,span,p,strong')
      .find((el) => el.childElementCount === 0 && visible(el) && label(el) === sent);
    let parent = title?.parentElement;
    for (let n = 0; n < 5 && parent && parent !== document.body; n++, parent = parent.parentElement) {
      const content = label(parent);
      if (content.includes('留在此页') && content.includes('继续沟通')) {
        if (!parent.querySelector('.job-detail-box, .job-card-wrap')) dialogs.push(parent);
        break;
      }
    }
  }
  const compactBody = body.replace(/\s/g, '');
  if (
    /达到.{0,6}沟通上限|沟通已达上限|今日沟通次数已满|沟通机会已用完|沟通次数不足|沟通机会不足|明天再来吧/.test(
      body,
    ) ||
    /还剩0次沟通机会/.test(compactBody) ||
    dialogs.some((root) => /已达上限|还剩0次沟通|次数不足|用完/.test(label(root)))
  ) {
    return ok('limit');
  }
  const remaining = /还剩[1-9]\d*次沟通机会/;
  if (remaining.test(compactBody) && ['outcome', 'select', 'contact'].includes(req.action)) {
    // The footer can be a sibling of the message. Locate the smallest
    // enclosing notice rather than the first dialog or the first page button.
    const targets = new Map();
    const controls = 'button,a,[role="button"],.sure-btn,.default-btn,.btn';
    const daily = /(?:您)?今[天日]已与\d+位BOSS沟通[，,]?还剩[1-9]\d*次沟通机会/i;
    for (const el of all(document.body, controls + ',span,div')) {
      if (!/^(好|确定|知道了)$/.test(decode(el.textContent).replace(/\s/g, '')) || !visible(el)) continue;
      const button = el.closest(controls) || el;
      if (label(button) !== label(el) || (!button.matches(controls) && el.childElementCount)) continue;
      let root = button.parentElement;
      while (root && root !== document.body) {
        if (root.matches('.job-card-wrap,.job-detail-box') ||
            root.querySelector('.job-card-wrap,.job-detail-box')) break;
        const content = label(root);
        if (remaining.test(content) && (dialogs.includes(root) ||
            (content.includes('温馨提示') && daily.test(content)))) {
          targets.set(button, root);
          break;
        }
        if (root.matches('dialog,[role="dialog"],[role="alertdialog"]')) break;
        root = root.parentElement;
      }
    }
    const [button] = targets.keys();
    const link = button?.closest('a[href]');
    const unavailable = targets.size !== 1 || button.closest(':disabled, .disabled, [disabled], [aria-disabled="true"], [inert]') ||
      (link && !/^(?:#?|javascript:\s*(?:;|void\(0\);?)?)$/i.test(link.getAttribute('href').trim()));
    if (unavailable || req.afterQuota) {
      if (req.action === 'outcome' && !req.afterQuota) return ok('waiting');
      return { error: '无法确认剩余沟通机会提示中的「好」，请检查任务页' };
    }
    // Never queue a delayed send behind a popup.
    if (req.action === 'contact') return ok('changed');
    const root = targets.get(button);
    const reported = daily.test(label(root));
    button.click();
    // Background tabs throttle timers. Observe teardown and bound the wait
    // with one deadline rather than repeatedly clicking while it animates.
    return new Promise((resolve) => {
      const observer = new MutationObserver(() => check(false));
      const timer = setTimeout(() => check(true), 1800);
      function check(expired) {
        const open = root.isConnected && visible(root) && remaining.test(label(root));
        if (open && !expired) return;
        observer.disconnect();
        clearTimeout(timer);
        resolve(!open);
      }
      observer.observe(document.body, { childList: true, subtree: true, attributes: true, characterData: true });
      check(false);
    }).then(async (closed) => {
      if (!closed) return { error: '已点击「好」，但剩余沟通机会提示仍未关闭，请检查任务页' };
      // BOSS can mount the success dialog after the first one animates out.
      if (req.action === 'outcome') await new Promise((resolve) => setTimeout(resolve, 350));
      return jobPage({ ...req, afterQuota: true, reported });
    });
  }
  if (req.action === 'outcome') {
    // The two choices can be siblings inside an outer dialog. Never use
    // their order or a generic primary/secondary button as the deciding signal.
    const choices = new Set();
    for (const root of dialogs) {
      const content = label(root);
      if (!root.matches('.greet-boss-container') && !content.includes(sent) &&
          !content.includes('继续沟通')) continue;
      const controls = '.cancel-btn, .default-btn, button, a, [role="button"], .btn';
      for (const el of all(root, controls + ', div, span')) {
        if (!visible(el) || label(el) !== '留在此页') continue;
        const button = el.closest(controls);
        if (button && root.contains(button)) {
          if (label(button) === '留在此页') choices.add(button);
        } else if (el.childElementCount === 0) choices.add(el);
      }
    }
    const [stay] = choices;
    if (choices.size === 1 && !stay.closest(':disabled, .disabled, [aria-disabled="true"]')) {
      stay.click();
      return ok('new');
    }
    if (req.afterQuota && req.reported && !dialogs.length) return ok('new');
    return ok('waiting');
  }
  if (dialogs.length && (req.action === 'contact' || req.action === 'select')) {
    return { error: '任务页有未关闭的弹窗，已停止操作，请查看 BOSS 提示' };
  }
  const canonical = (anchor) => {
    if (!anchor?.href) return '';
    const u = new URL(anchor.href, location.href);
    return u.origin === location.origin && /^\/job_detail\/[\w-]+\.html$/.test(u.pathname)
      ? u.origin + u.pathname
      : '';
  };
  const cardSelector = '.job-card-wrapper,.job-card-box,.job-card-wrap';
  const listRoot = recommend ? shown(document, '.job-list-container .rec-job-list') : document;
  const cards = (listRoot ? all(listRoot, cardSelector) : []).filter(
    (n) => visible(n) && !n.parentElement.closest(cardSelector),
  );
  const anchor = (el) => el.querySelector('a.job-name[href*="/job_detail/"]') ||
    el.querySelector('a[href*="/job_detail/"]');
  const jobName = (el) => read(el, '.job-name, [class*="job-name"]');
  if (req.action === 'cards') {
    if (!cards.length) {
      if (/没有找到相关职位|暂无相关职位|未找到相关职位|没有符合条件的职位|暂无符合条件的职位|没有找到匹配的职位/.test(body)) return ok([]);
      // A committed jobs page can render its empty list before the first batch.
      const list = recommend ? listRoot : shown(document, '.job-list-container,.rec-job-list,.job-list-box');
      if (document.readyState === 'complete' && list && !dialogs.length &&
          !list.querySelector('a[href*="/job_detail/"]') && !text(list)) return ok('empty_list');
      return ok(null);
    }
    const jobs = cards
      .map((card) => {
        const tags = items(card, '.tag-list li,.job-card-info li,.job-info-tags li');
        const companyTags = items(card, '.company-tag-list li');
        const scale = companyTags.find((s) => /\d+人|规模/.test(s)) || '';
        const stage = companyTags.find((s) => /融资|上市|天使|轮/.test(s)) || '';
        const industry = companyTags.find((s) => s !== scale && s !== stage) || '';
        return {
          title: jobName(card),
          link: canonical(anchor(card)),
          salary: read(card, '.job-salary,.salary,[class*="salary"]'),
          area: read(card, '.job-area,.job-address,.company-location,[class*="area"]'),
          experience: tags.find((s) => /经验|应届|在校|年以?内|\d+-\d+年|年以上/.test(s)) || '',
          education:
            tags.find((s) => /初中|中专|中技|高中|大专|专科|本科|学士|硕士|博士|研究生|学历不限/.test(s)) || '',
          company: read(card, '.company-name,[class*="company-name"],.boss-name'),
          tags: tags.join(' / '),
          company_profile: { scale, stage, industry },
          hr: {
            name: read(card, '.info-public em,.hr-info .boss-name'),
            title: read(card, '.info-public,.hr-info'),
          },
          detail: { status: '未读取' },
          status: '未沟通',
        };
      })
      .filter((j) => j.title);
    if (!jobs.length) return ok('unreadable');
    if (req.personal && !jobs.some((job) => job.link)) return ok('no_links');
    return ok(jobs);
  }
  if (req.action === 'scroll') {
    // Follow the list itself. The detail pane may have an independent scrollbar.
    let box = cards.at(-1)?.parentElement;
    while (box && box !== document.body && box !== document.documentElement) {
      if (box.scrollHeight > box.clientHeight + 1 &&
          /^(auto|scroll|overlay)$/.test(getComputedStyle(box).overflowY)) break;
      box = box.parentElement;
    }
    if (!box || box === document.body) box = document.scrollingElement || document.documentElement;
    const from = box.scrollTop;
    const bottom = Math.max(0, box.scrollHeight - box.clientHeight);
    const step = Math.max(1, Math.floor(box.clientHeight * 0.8));
    // A late batch may have extended the list since the last read.
    const back = req.backtrack && from >= bottom - 1;
    const top = back ? Math.max(0, from - step) : Math.min(bottom, from + step);
    if (!req.backtrack || back) box.scrollTo({ top, behavior: 'instant' });
    return ok({ from: Math.round(from), top: Math.round(box.scrollTop), bottom });
  }
  const j = req.job;
  const compact = (s) => (s || '').replace(/\s/g, '').toLowerCase();
  const same = (a, b) => a && b && compact(a) === compact(b);
  const card = cards.find((c) => j.link && canonical(anchor(c)) === j.link && same(jobName(c), j.title));
  if (recommend && card && !same(read(card, '.job-area,.job-address,.company-location,[class*="area"]'), j.area)) {
    return ok(req.action === 'select' ? false : req.action === 'contact' ? 'changed' : null);
  }
  if (req.action === 'select') {
    if (!card) return ok(false);
    card.scrollIntoView({ block: 'nearest' });
    if (!card.matches('.active,.selected,.job-card-active,[aria-selected=true]')) {
      const target = [card.querySelector('.job-info'), card.querySelector('.job-card-box'), card]
        .find((node) => node && !node.closest('a[href]'));
      if (!target) return ok(false);
      target.click();
    }
    return ok(true);
  }
  const panel =
    shown(document, '.job-detail-box') ||
    shown(document, '.job-detail,.job-detail-container,.job-detail-info');
  const mismatch = () => ok(req.action === 'contact' ? 'changed' : null);
  if (!panel || !card) return mismatch();
  const title = read(panel, '.job-detail-header .job-name, .job-name, .job-title') ||
    read(panel, '.job-detail-header h3, .job-detail-header .name');
  if (!same(title, j.title)) return mismatch();
  const panelLink = canonical(
    panel.querySelector('a.more-job-btn[href], .job-detail-header a[href*="/job_detail/"]') ||
      panel.querySelector('a.job-name[href],.job-name a[href]'),
  );
  const company = read(panel, '.company-name, .company-info .name');
  const selected = '.active,.selected,.job-card-active,[aria-selected=true]';
  const active = cards.find((c) => c.matches(selected) || c.querySelector('.job-card-box.active'));
  const pay = read(panel, '.salary,.job-salary');
  if (
    (panelLink && panelLink !== j.link) ||
    (active && active !== card) ||
    (!panelLink && pay && j.salary && !same(pay, j.salary)) ||
    (company && j.company && !same(company, j.company))
  )
    return mismatch();
  // A matching title by itself is insufficient, in particular for adjacent identical titles.
  const unique = cards.filter((c) => same(jobName(c), j.title)).length === 1;
  if (
    !panelLink &&
    !(
      same(company, j.company) &&
      cards.filter(
        (c) =>
          same(jobName(c), j.title) &&
          same(read(c, '.company-name,[class*="company-name"],.boss-name'), company),
      ).length === 1
    ) &&
    !(unique && active === card && same(pay, j.salary))
  )
    return mismatch();
  const section = (start, stop) => {
    const lines = text(panel)
      .split('\n')
      .map((l) => l.trim());
    const i = lines.indexOf(start);
    if (i < 0) return '';
    const end = lines.findIndex((l, k) => k > i && stop.includes(l));
    return lines
      .slice(i + 1, end < 0 ? undefined : end)
      .join('\n')
      .trim();
  };
  const description =
    read(
      panel,
      '.job-detail-body .desc,.job-sec-text,.job-detail-section .text,[class*="job-sec"] .text',
    ) || section('职位描述', ['工作地址', '去App', '前往App', '查看更多信息']);
  const hrText = read(panel, '.job-boss-info,.boss-info,[class*="boss-info"]');
  const hr = {
    name:
      read(panel, '.job-boss-info .name,.boss-name,[class*="boss-name"]') ||
      hrText.split('\n')[0] ||
      j.hr.name,
    title: hrText.match(/·\s*([^\n]+)/)?.[1]?.trim() || j.hr.title,
    active:
      read(panel, '.boss-active-time,.boss-online-tag') ||
      hrText.match(
        /(?:刚刚|今日|本周|本月|最近|\d+(?:分钟|小时|天|周)内|\d+个?月(?:前|内)?|几个月前|近?半年(?:前|内)?)(?:活跃|在线)|活跃于[^\n]*/,
      )?.[0] ||
      '',
  };
  const detail = {
    description,
    status: description ? '已读取' : '无职位描述',
    skills: items(
      panel,
      '.job-label-list li,.job-keyword-list li,.job-detail-body .tag-list li,[class*="keyword"] li',
    ).join(' / '),
    benefits: items(panel, '.job-tags li,.welfare-list li,[class*="welfare"] li').join(' / '),
    address:
      read(panel, '.job-address-desc,.location-address,[class*="location-address"]') ||
      section('工作地址', ['点击查看地图', '查看更多信息']),
  };
  if (hr.active) hr.name = hr.name.replace(hr.active, '').trim();
  const chatButtons = all(panel,
    '.op-btn-chat, .btn-startchat, :is(.job-detail-op, .job-detail-header) :is(a, button, [role="button"])')
    .filter((el) => visible(el) && /^(立即沟通|继续沟通)$/.test(label(el)));
  const chat = chatButtons.length === 1 ? chatButtons[0] : null;
  const ready = panelLink === j.link && chat && !chat.matches(':disabled,.disabled,[aria-disabled="true"]');
  if (req.action === 'detail') {
    const button = !panelLink ? 'no_link' : !ready ? 'missing' : label(chat) === '继续沟通' ? 'old' : 'ready';
    return ok({ detail, hr, button });
  }
  if (req.action !== 'contact') return { error: '未知操作' };
  if (!panelLink || panelLink !== j.link) return mismatch();
  if (
    !description ||
    ['description', 'skills', 'benefits'].some((k) => j.detail[k] !== detail[k]) ||
    ['name', 'title', 'active'].some((k) => j.hr[k] !== hr[k])
  )
    return mismatch();
  if (!ready) return ok('missing');
  if (label(chat) === '继续沟通') return ok('old');
  chat.click();
  return ok('clicked');
}
