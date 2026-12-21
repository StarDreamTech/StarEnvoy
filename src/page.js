// Runs in the visible BOSS job-list tab. Keep each command synchronous so
// validating the selected job and clicking its own button are one DOM operation.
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
  if (req.personal && (!jobsPage || document.visibilityState !== 'visible')) {
    return { error: '请保持已连接的 BOSS 职位列表页可见' };
  }
  const checking = boss && [
    '/web/passport/zp/security.html',
    '/web/common/security-check.html',
  ].includes(location.pathname);
  const verification = { error: 'verification_required' };
  if (opening && location.href === 'about:blank') return ok('loading');
  if (checking && !opening) return verification;
  if (!boss || (!jobsPage && !opening)) {
    return { error: '已离开 BOSS 搜索页，任务已停止，请检查浏览器' };
  }
  const decode = (s) => s.replace(/[\ue031-\ue03a]/g, (c) => c.charCodeAt(0) - 0xe031);
  const text = (node) => decode(node?.innerText?.trim() || '');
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
    /登录\s*\/\s*注册|登录\s*BOSS|立即登录|请先登录|扫码登录/.test(body) ||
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
  if (
    req.search &&
    (params.get('query') !== req.search.query || params.get('city') !== req.search.city)
  ) {
    if (opening) return ok('mismatch');
    return { error: '浏览器的搜索条件已更改，任务已停止' };
  }
  const dialog = shown(
    document,
    '.chat-block-dialog, .greet-boss-container, .dialog-wrap, [role="dialog"]',
  );
  if (
    /达到.{0,6}沟通上限|沟通已达上限|今日沟通次数已满|沟通机会已用完|沟通次数不足|沟通机会不足|明天再来吧/.test(
      body,
    ) ||
    (dialog && /已达上限|还剩\s*0\s*次沟通|次数不足|用完/.test(text(dialog)))
  ) {
    return ok('limit');
  }
  if (req.action === 'outcome') {
    const stay = shown(document, '.greet-boss-container .cancel-btn');
    if (stay && text(stay).includes('留在此页')) {
      stay.click();
      return ok('new');
    }
    if (dialog && /还剩\s*[1-9]\d*\s*次沟通机会/.test(text(dialog))) {
      const close = shown(dialog, '.sure-btn,.default-btn,button');
      if (close && /^(好|确定|知道了)$/.test(text(close))) close.click();
      return ok('new');
    }
    return ok('waiting');
  }
  if (dialog && req.action === 'contact') return { error: '有未处理的弹窗，已停止沟通' };
  const canonical = (anchor) => {
    if (!anchor?.href) return '';
    const u = new URL(anchor.href, location.href);
    return u.origin === location.origin && /^\/job_detail\/[\w-]+\.html$/.test(u.pathname)
      ? u.origin + u.pathname
      : '';
  };
  const cardSelector = '.job-card-wrapper,.job-card-box,.job-card-wrap';
  const cards = all(document, cardSelector).filter(
    (n) => visible(n) && !n.parentElement.closest(cardSelector),
  );
  const anchor = (el) => el.querySelector('a[href*="/job_detail/"]');
  const jobName = (el) => read(el, '.job-name, [class*="job-name"]');
  if (req.action === 'cards') {
    if (!cards.length && /没有找到相关职位|暂无相关职位|未找到相关职位/.test(body)) return ok([]);
    if (!cards.length) return ok(null);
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
            tags.find((s) => /初中|中专|中技|高中|大专|本科|硕士|博士|学历不限/.test(s)) || '',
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
    return ok(jobs.length ? jobs : 'unreadable');
  }
  if (req.action === 'scroll') {
    const box = shown(document, '.job-list-container,.job-list-box,.job-list-wrapper');
    if (box) box.scrollTop = box.scrollHeight;
    window.scrollTo(0, document.body.scrollHeight);
    return ok(true);
  }
  const j = req.job;
  const compact = (s) => (s || '').replace(/\s/g, '').toLowerCase();
  const same = (a, b) => a && b && compact(a) === compact(b);
  const card = cards.find((c) => j.link && canonical(anchor(c)) === j.link && same(jobName(c), j.title));
  if (req.action === 'select') {
    if (!card) return ok(false);
    card.scrollIntoView({ block: 'nearest' });
    if (!card.matches('.active,.selected,.job-card-active,[aria-selected=true]')) {
      const target = card.querySelector('.job-info') || anchor(card);
      if (req.personal && target.closest('a[href]')) return ok(false);
      target.click();
    }
    return ok(true);
  }
  const panel =
    shown(document, '.job-detail-box') ||
    shown(document, '.job-detail,.job-detail-container,.job-detail-info');
  const mismatch = () => ok(req.action === 'contact' ? 'changed' : null);
  if (!panel || !card) return mismatch();
  const title = read(panel, '.job-name,.job-title,.name,h3');
  if (!same(title, j.title)) return mismatch();
  const panelLink = canonical(
    panel.querySelector('a.more-job-btn') ||
      panel.querySelector('a.job-name[href],.job-name a[href],a[href*="/job_detail/"]'),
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
      read(panel, '.boss-active-time') ||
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
  if (req.action === 'detail') return ok({ detail, hr });
  if (req.action !== 'contact') return { error: '未知操作' };
  if (!panelLink || panelLink !== j.link) return mismatch();
  if (
    !description ||
    ['description', 'skills', 'benefits'].some((k) => j.detail[k] !== detail[k]) ||
    ['name', 'title', 'active'].some((k) => j.hr[k] !== hr[k])
  )
    return mismatch();
  const chat = shown(panel, '.op-btn-chat,.btn-startchat');
  if (!chat || chat.disabled || chat.matches('.disabled,[aria-disabled="true"]')) return ok('missing');
  if (text(chat).includes('继续沟通')) return ok('old');
  if (text(chat) !== '立即沟通') return ok('missing');
  chat.click();
  return ok('clicked');
}
