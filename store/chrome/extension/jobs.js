// Self-contained isolated-world function. Never follow links or interact with page controls.
export function readJobs() {
  const { origin, pathname } = location;
  const boss = origin === 'https://www.zhipin.com' && /^\/web\/geek\/jobs\/?$/.test(pathname);
  const fish = origin === 'https://www.yupao.com' && pathname.startsWith('/topic/');
  if ((!boss && !fish) || document.hidden) return null;
  const visible = (el) =>
    el && el.getClientRects().length && getComputedStyle(el).visibility !== 'hidden';
  const overlays = document.querySelectorAll(
    '.login-dialog,.login-register-wrapper,.geetest_panel,.verify-slider,.captcha-container,iframe[src*="captcha"],[aria-modal="true"]',
  );
  if (Array.from(overlays).some(visible)) return null;
  const text = (el) => {
    if (!visible(el)) return '';
    const value = el.innerText?.trim().replace(/\s+/g, ' ').slice(0, 120) || '';
    return boss
      ? value.replace(/[\ue031-\ue03a]/g, (c) => String(c.charCodeAt(0) - 0xe031))
      : value;
  };
  const rows = new Map();
  function add(anchor, job) {
    if (!job.title || !anchor || rows.size >= 500) return;
    let url;
    try {
      url = new URL(anchor.href);
    } catch {
      return;
    }
    if (url.origin !== origin || url.username || url.password) return;
    if (boss && !/^\/job_detail\/[\w-]+\.html$/.test(url.pathname)) return;
    if (fish) {
      const id = url.pathname.match(/^\/zhaogong\/([1-9]\d{0,19})(?:\/[\w-]+)?\.html$/)?.[1];
      if (!id) return;
      url.pathname = '/zhaogong/' + id + '.html';
    }
    const link = origin + url.pathname;
    if (!rows.has(link)) rows.set(link, { ...job, link });
  }
  if (boss) {
    const selector = '.job-card-wrapper,.job-card-box,.job-card-wrap';
    for (const card of document.querySelectorAll(selector)) {
      if (!visible(card) || card.parentElement.closest(selector)) continue;
      const read = (css) => text(Array.from(card.querySelectorAll(css)).find(visible));
      const anchor =
        card.querySelector('a.job-name[href*="/job_detail/"]') ||
        card.querySelector('a[href*="/job_detail/"]');
      add(anchor, {
        title: read('.job-name,[class*="job-name"]'),
        company: read('.company-name,[class*="company-name"],.job-card-footer .boss-name'),
        area: read('.job-area,.job-address,.company-location,[class*="area"]'),
        salary: read('.job-salary,.salary,[class*="salary"]'),
        tags: read('.tag-list,.job-card-info,.job-info-tags'),
      });
    }
  } else {
    const list = document.querySelector('main')?.firstElementChild;
    for (const anchor of list?.querySelectorAll('a[href*="/zhaogong/"]') || []) {
      if (!visible(anchor)) continue;
      const [heading, tags] = anchor.firstElementChild?.children || [];
      const footer = anchor.nextElementSibling;
      add(anchor, {
        title: text(heading?.firstElementChild),
        salary: text(heading?.children[1]),
        company: text(footer?.querySelector('a[href*="/qiye/"]') || footer?.firstElementChild),
        area: text(footer?.lastElementChild),
        tags: text(tags),
      });
    }
  }
  return [...rows.values()];
}

export function supportsPage(url) {
  if (!url) return false;
  try {
    const { origin, pathname } = new URL(url);
    return (
      (origin === 'https://www.zhipin.com' && /^\/web\/geek\/jobs\/?$/.test(pathname)) ||
      (origin === 'https://www.yupao.com' && pathname.startsWith('/topic/'))
    );
  } catch {
    return false;
  }
}

export function filterJobs(jobs, include, exclude) {
  const words = (s) =>
    s
      .trim()
      .toLowerCase()
      .split(/[\s,，、]+/)
      .filter(Boolean);
  const yes = words(include),
    no = words(exclude);
  return jobs.filter(({ title, company, area, salary, tags }) => {
    const card = [title, company, area, salary, tags].join(' ').toLowerCase();
    return yes.every((w) => card.includes(w)) && !no.some((w) => card.includes(w));
  });
}
