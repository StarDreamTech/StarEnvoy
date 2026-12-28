// Self-contained for both Chrome's isolated world and the dedicated browser.
// Match the two columns by their public job ID, never by a changing CSS class.
function yupaoPage(req) {
  const ok = data => ({ data });
  const fail = error => ({ error });
  const opening = req.action === 'cards' && req.opening;
  const mismatch = () => ok(req.action === 'contact' ? 'changed' : null);
  const origin = 'https://www.yupao.com';
  if (location.origin !== origin) return opening ? ok('loading') : fail('已离开鱼泡直聘，任务停止');
  const url = new URL(location.href);
  if (/^\/(?:login|passport)(?:\/|$)/i.test(url.pathname)) return fail('login_required');
  if (/^\/(?:verify|captcha|security)(?:\/|$)/i.test(url.pathname)) return fail('verification_required');
  const visible = el => el && el.getClientRects().length && getComputedStyle(el).visibility !== 'hidden';
  const all = (n, s) => Array.from(n?.querySelectorAll(s) || []).filter(visible);
  const text = n => n?.innerText?.trim() || '';
  const compact = s => s.replace(/\s/g, '');
  const label = el => compact(text(el));
  const header = all(document, 'header').find(h => h.querySelector('a[href*="/zhaogong/"]'));
  const main = document.querySelector('main');
  // Next.js mounts a clipped 1px live region on every route. It isn't a dialog.
  const overlays = all(document, '[role="dialog"],[aria-modal="true"],[role="alert"],dialog[open],iframe[src*="captcha"]')
    .filter(n => !(n.matches('p#__next-route-announcer__[role="alert"]') &&
      n.offsetWidth <= 1 && n.offsetHeight <= 1 && !n.childElementCount));
  const alerts = overlays.map(label).join('\n');
  if (overlays.some(n => n.tagName === 'IFRAME') || /安全验证|请完成验证|拖动滑块|访问过于频繁|访问受限|请完成安全检查/.test(alerts + (!main ? label(document.body).slice(0, 380) : '')))
    return fail('verification_required');
  if (/扫码登录|登录后查看|验证码登录|登录鱼泡/.test(alerts)) return fail('login_required');
  if (/今日.{0,10}(?:沟通|联系|招呼).{0,10}(?:上限|用完|耗尽)|沟通次数已达上限/.test(alerts)) return ok('limit');
  if (/扫码(?:沟通|联系|聊天)|请.{0,5}扫码|购买沟通|充值|消耗.{0,6}(?:币|积分)/.test(alerts))
    return fail('鱼泡提示扫码或付费，请在页面核实，本次任务已停止');
  if (url.username || url.password || !/^\/topic\/a[1-9]\d*c0\/(?:(?:p_(?:3005|3006|3007|3336))(?:s_\d+_\d+)?\/|s_\d+_\d+\/)?$/.test(url.pathname))
    return opening ? ok('home') : fail('已离开鱼泡搜索页');
  const input = all(document,'input[placeholder*="搜索职位"]')[0];
  if (req.search?.path !== url.pathname || [...url.searchParams.keys()].join(',') !== 'keywords'
      || url.searchParams.get('keywords') !== req.search.query || (input && input.value.trim() !== req.search.query))
    return opening ? ok('mismatch') : fail('鱼泡搜索词或城市已变更，任务停止');
  // Wait for the client to hydrate before trusting an apparently logged-out header.
  if (header && /登录[丨|\/·]?注册|立即登录/.test(label(header)) && document.readyState === 'complete')
    return fail('login_required');
  const signedIn = header && label(header).includes('消息') && label(header).includes('简历');
  if (!signedIn) return opening ? ok('loading') : fail('login_required');
  if (!main) return opening ? ok('loading') : fail('未找到鱼泡岗位列表');
  const [list, panel] = main.children;
  const filters = req.search.native;
  const report = [];
  // The salary and settlement menus are encoded in the URL. The other menus
  // are React multi-selects. Only activate a known option inside the filter bar.
  if (filters && req.action !== 'outcome') {
    const bars = [...document.querySelectorAll('span')].filter(n =>
      n.textContent === '清空筛选条件' && visible(n) && !main.contains(n));
    const bar = bars.length === 1 && bars[0].parentElement;
    if (!bar) return opening ? ok('loading') : fail('未找到鱼泡筛选栏，已停止该平台');
    const groups = [...bar.children].filter(n => n.firstElementChild?.tagName === 'SPAN');
    const byTitle = name => groups.find(g => g.firstElementChild.firstElementChild?.textContent === name);
    const options = g => [...(g?.lastElementChild?.children || [])].filter(n =>
      n.tagName === 'DIV' && n.firstElementChild?.tagName === 'DIV' && !n.firstElementChild.childElementCount);
    const value = el => compact(el.firstElementChild.textContent).replace(/[~–—至]/g, '-');
    const selected = el => !!el.querySelector('.yp-gou,[aria-checked="true"]') || el.getAttribute('aria-selected') === 'true';
    const salary = {'0_3000':'3千以下','3000_5000':'3千-5千','5000_10000':'5千-1万',
      '10000_20000':'1万-2万','20000_30000':'2万-3万','30000_40000':'3万-4万',
      '40000_50000':'4万-5万','50000_1':'5万以上'};
    const payment = {'3005':'日结','3006':'周结','3007':'月结','3336':'完工结算'};
    const degree = ['初中及以下','中专/中技','高中','大专','本科','硕士','博士'];
    const exp = ['经验不限','在校/应届','1年以内','1-3年','3-5年','5-10年','10年以上'];
    const grade = s => {
      if (/学历不限|经验不限|不限学历|不限经验|无经验要求|无需经验/.test(s)) return 0;
      if (/^初中|^小学/.test(s)) return 1;
      if (/中专|中技|技校|职高/.test(s) && !s.includes('高中')) return 2;
      if (s.includes('高中')) return 3;
      if (/专科|大专/.test(s)) return 4;
      if (/本科|学士/.test(s)) return 5;
      if (/硕士|研究生/.test(s)) return 6;
      if (s.includes('博士')) return 7;
      return -1;
    };
    const years = s => {
      if (/经验不限|不限经验|无经验|无需经验/.test(s)) return 0;
      if (/应届|在校|毕业生/.test(s)) return 1;
      if (/1年以内|1年以下|不满1年|1年内|^0-1年/.test(s)) return 2;
      return exp.indexOf(s.replace(/工作经验|经验/g,''));
    };
    const plans = [];
    const missing = [];
    const fixed = (name, code, mapping) => {
      if (code) plans.push([name, s => s === mapping[code], true]);
    };
    fixed('薪资待遇',filters.salary,salary);
    fixed('结算方式',filters.settlement,payment);
    if (degree.includes(filters.education) && filters.education !== '博士')
      plans.push(['学历要求', s => grade(s) >= 0 && grade(s) <= degree.indexOf(filters.education)+1]);
    if (exp.includes(filters.experience) && filters.experience !== '10年以上')
      plans.push(['经验要求', s => years(s) >= 0 && years(s) <= exp.indexOf(filters.experience)]);
    if (filters.jobType && filters.jobType !== '不限')
      plans.push(['求职类型', s => s === filters.jobType]);
    if (filters.scales?.length && filters.scales.length < 6)
      plans.push(['公司规模', s => filters.scales.includes(s.replace(/^少于20人|^20人以下/,'0-20人'))]);
    if (filters.activity && filters.activity !== '不限') {
      // This menu is single-select. Choose the widest available recent window.
      // "在线" alone would discard most recently active recruiters.
      const days = s => {
        if (/^(今日|今天|当天)活跃$/.test(s)) return 1;
        if (s === '本周活跃') return 7;
        if (s === '本月活跃') return 30;
        if (/^(?:近)?半年内?活跃$/.test(s)) return 180;
        const m = s.match(/^(?:近|最近)?(\d+|一|三|七)(天|日|周|个?月)内?活跃$/);
        return m ? (Number(m[1]) || ({一:1,三:3,七:7})[m[1]]) *
          (m[2].includes('月') ? 30 : m[2] === '周' ? 7 : 1) : 0;
      };
      const limit = filters.activity === '仅最近活跃' ? 30 : 180;
      const recent = options(byTitle('招聘者活跃状态')).map(value)
        .filter(s => days(s) > 0 && days(s) <= limit).sort((a,b) => days(b)-days(a))[0];
      plans.push(['招聘者活跃状态', s => s === recent]);
    }
    for (const [name, accept, fromUrl] of plans) {
      const group = byTitle(name);
      const choices = options(group);
      const wanted = choices.filter(el => value(el) !== '不限' && accept(value(el)));
      const have = choices.filter(selected);
      if (name === '公司规模' && wanted.length !== filters.scales.length) {
        if (have.length) return fail('鱼泡公司规模已变化');
        missing.push(name);
        continue;
      }
      if (!wanted.length) {
        if (fromUrl || have.length) return fail('鱼泡未确认' + name + '，已停止该平台');
        missing.push(name);
        continue;
      }
      if (have.some(el => !wanted.includes(el))) return fail('鱼泡' + name + '已更改，已停止该平台');
      const next = wanted.find(el => !selected(el));
      if (next) {
        if (!opening || fromUrl) return fail('鱼泡' + name + '与任务不一致，已停止该平台');
        const filtering = name + ' · ' + value(next);
        if (overlays.length) return ok('loading');
        if (next.closest('a,button,[role="button"],[inert],[aria-disabled="true"]')) return fail('鱼泡筛选项不可用');
        if (req.lastStep !== filtering) next.click();
        return ok({filtering});
      }
      report.push(name + ' ' + have.map(value).join('、'));
    }
    if (missing.length) report.push('页面无对应选项 ' + missing.join('、'));
    // Allow the last selection to replace the old list before taking any cards.
    if (opening && req.lastStep && req.lastStep !== '等待筛选结果') return ok({filtering:'等待筛选结果'});
  }
  function idOf(a) {
    if (!a?.href) return '';
    const link = new URL(a.href);
    if (link.origin !== origin || link.username || link.password) return '';
    return link.pathname.match(/^\/zhaogong\/([1-9]\d{0,19})(?:\/[\w-]+)?\.html$/)?.[1] || '';
  }
  const canonical = id => origin + '/zhaogong/' + id + '.html';
  const cards = [];
  for (const a of all(list,'a[href*="/zhaogong/"]')) {
    const id = idOf(a);
    if (!id) continue;
    const [heading, meta] = a.firstElementChild?.children || [];
    const title = text(heading?.firstElementChild);
    if (!title) continue;
    const salary = text(heading.children[1]);
    const tags = Array.from(meta?.children || [], text).filter(Boolean);
    const footer = a.nextElementSibling;
    const company = text(footer?.querySelector('a[href*="/qiye/"]')) || text(footer?.firstElementChild);
    const area = text(footer?.lastElementChild);
    const experience = tags.find(s => /^(?:经验不限|在校(?:生)?|应届(?:生)?|在校\/应届|\d+(?:[-~]\d+)?年(?:以[上内]|内)?)$/.test(s)) || '';
    const education = tags.find(s => /^(?:学历不限|初中(?:及以下)?|中专(?:\/中技)?|中技|高中|大专|专科|本科|硕士|博士|研究生)(?:及以上)?$/.test(s)) || '';
    cards.push({ a, id, job: { title, salary, experience, education, company, area,
      tags: tags.join(' / '), link: canonical(id), status:'未沟通' } });
  }
  if (req.action === 'cards') {
    if (!cards.length) {
      if (/暂无(?:相关|符合|匹配|更多)?(?:的)?(?:岗位|职位|工作|结果)|未找到相关|没有找到|没有符合|暂无数据/.test(label(main))) return ok('empty_list');
      return ok(list?.querySelector('a[href*="/zhaogong/"]') ? 'unreadable' : 'no_links');
    }
    const rows = cards.map(c => c.job);
    return opening && report.length ? ok({yupaoReport:report.join(' · '),rows}) : ok(rows);
  }
  if (req.action === 'scroll') {
    let root = list;
    while (root && !(root.scrollHeight > root.clientHeight && /auto|scroll/.test(getComputedStyle(root).overflowY)))
      root = root.parentElement;
    root ||= document.scrollingElement;
    const from = Math.round(root.scrollTop);
    const bottom = Math.max(0,root.scrollHeight-root.clientHeight);
    const step = Math.ceil(root.clientHeight * 0.8);
    root.scrollTo({top: Math.min(bottom, Math.max(0,from + (req.backtrack ? -step : step))), behavior:'instant'});
    return ok({from,top:Math.round(root.scrollTop),bottom});
  }

  const j = req.job;
  const matches = cards.filter(c => c.job.link === j?.link);
  const selected = matches.length === 1 ? matches[0] : null;
  const heading = all(panel,'h1')[0];
  const detailId = all(panel,'a[href*="/y/"]').map(a => a.pathname.match(/^\/y\/(\d+)\.html$/)?.[1]).find(Boolean);
  const more = all(panel,'a[href*="/zhaogong/"]').find(a => label(a) === '查看更多信息');
  const panelId = detailId || idOf(more);
  const aligned = selected && selected.id === panelId && (!more || idOf(more) === panelId)
    && text(heading) === j.title && text(heading?.nextElementSibling) === j.salary;
  const bar = panel?.firstElementChild;
  const isChat = el => !el.contains(heading) && /^(免费聊|聊一聊|继续沟通|继续聊|已沟通)$/.test(label(el));
  const buttons = bar?.contains(heading) ? all(bar,'button,div,a,[role="button"]').filter(isChat)
    .filter(n => !all(n,'button,div,a,[role="button"]').some(isChat)) : [];
  const chat = buttons.length === 1 ? buttons[0] : null;
  const old = chat && /^(继续沟通|继续聊|已沟通)$/.test(label(chat));
  if (req.action === 'outcome') {
    if (aligned && (old || /^(?:打招呼成功|已成功发起沟通|沟通成功|消息发送成功)[！!。]?$/.test(alerts))) return ok('new');
    return ok('waiting');
  }
  if (!selected || ['title','salary','company','area','experience','education','tags'].some(k => selected.job[k] !== j[k]))
    return req.action === 'select' ? ok(false) : mismatch();
  if (req.action === 'select') {
    if (!aligned) {
      // The site's click handler populates the right column. Prevent the anchor's default new tab.
      selected.a.addEventListener('click', e => e.preventDefault(), { once:true });
      selected.a.click();
    }
    return ok(true);
  }
  if (!aligned || !bar || !panel.contains(bar)) return mismatch();
  const body = Array.from(panel.children).find(n => /^职位详情[：:]/.test(label(n)));
  if (!body) return mismatch();
  const address = all(body,'a[href*="/y/"]')[0];
  const addressLabel = [...body.children].find(n => /^工作地址[：:]/.test(label(n)));
  // Logged-in panels can insert a contact strip between the recruiter and address.
  const identity = all(body, 'span').find(n => /^IP[：:]/i.test(label(n)))?.parentElement;
  const info = identity?.parentElement || addressLabel?.previousElementSibling?.lastElementChild;
  const person = info?.parentElement;
  const name = text(info?.firstElementChild?.firstElementChild);
  const role = info?.children[1]?.lastElementChild;
  const active = text(person).match(/(?:刚刚|今日|本周|本月|最近|\d+(?:分钟|小时|天|周|日)内|\d+个?月(?:前|内)?|几个月前|近?半年(?:前|内)?)?(?:活跃|在线)/)?.[0] || '';
  const hr = { name, title:role?.tagName === 'SPAN' ? text(role) : '', active };
  const skills = [...(body.children[1]?.children || [])].map(text).filter(Boolean).join(' / ');
  const description = text(body.children[2]);
  const detail = {description, skills, address:text(address), benefits:'', status:description ? '已读取' : '无职位描述'};
  const ready = chat && name && !chat.closest(':disabled,.disabled,[aria-disabled="true"],[inert]') &&
    !/付费|购买|充值|消耗|扣除|[0-9]+(?:元|币|积分)/.test(label(bar).replace(label(heading.parentElement), '')) &&
    getComputedStyle(chat).pointerEvents !== 'none';
  if (req.action === 'detail') {
    const button = old ? 'old' : ready ? 'ready' : !chat ? 'missing' : !name ? 'no_recruiter' : 'disabled';
    return ok({detail,hr,button});
  }
  if (req.action !== 'contact') return fail('未知操作');
  if (old) return ok('old');
  if (!ready || !description || overlays.length) return ok('missing');
  if (['description','skills','address'].some(k => detail[k] !== j.detail?.[k]) ||
      ['name','title','active'].some(k => hr[k] !== j.hr?.[k])) return mismatch();
  chat.click();
  return ok('clicked');
}
