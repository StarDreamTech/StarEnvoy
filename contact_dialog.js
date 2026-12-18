function contactDialog(stayed, acknowledged) {
  const text = node => (node.innerText || '').replace(/\s+/g, '');
  const visible = node => node.getClientRects().length > 0 &&
    getComputedStyle(node).visibility === 'visible' && !node.closest('[aria-hidden="true"],[hidden]');
  if (!document.body) return 'loading';
  const dialogs = Array.from(document.querySelectorAll(
    '.greet-boss-container,.chat-block-dialog,.dialog-wrap,.dialog-container,.dialog-content,.dialog-box,[role="dialog"],dialog'
  )).filter(visible).reverse();

  // Only dismiss a button inside a recognized receipt. Never follow the chat link.
  function dismiss(root, label) {
    const selector = 'button,a,[role="button"],[class*="btn"],[class*="button"]';
    const matches = Array.from(root.querySelectorAll(selector + ',span,div'))
      .filter(el => visible(el) && label.test(text(el)));
    // A wrapper around one button can have exactly the same innerText. Dispatch
    // on the actual control (or its nested label), so the click bubbles up.
    const target = matches.at(-1);
    if (!target || matches.some(el => !el.contains(target))) return false;
    if (target.closest(':disabled,.disabled,[aria-disabled="true"],[inert]')) return false;
    const control = target.closest('button,a,[role="button"]');
    if (control && (!root.contains(control) || !label.test(text(control)))) return false;
    (control || target).click();
    return true;
  }

  const limit = /达到.{0,6}沟通上限|已达上限|沟通已达上限|沟通次数已满|沟通机会已用完|(?:机会|次数)不足|还剩0次沟通|明天再来/;
  if (dialogs.some(node => limit.test(text(node)))) return 'limit';
  const body = text(document.body);
  if (/达到沟通上限|沟通已达上限|今日沟通次数已满|沟通机会已用完|还剩0次沟通/.test(body)) return 'limit';

  const quota = dialogs.find(node => /还剩[1-9]\d*次沟通机会/.test(text(node)));
  if (quota) {
    return !acknowledged && dismiss(quota, /^(好|确定|知道了)$/) ? 'ack' : 'quota';
  }

  const sent = /已向BOSS发送消息/i;
  let receipt = dialogs.find(node => text(node).includes('留在此页') &&
    (node.matches('.greet-boss-container') || sent.test(text(node))));
  // New layouts can change both container and button classes. Find the smallest
  // enclosing block with the success heading and both choices, never the whole page.
  if (!receipt && sent.test(body)) {
    const heading = Array.from(document.querySelectorAll('h1,h2,h3,h4,p,span,div,strong,b'))
      .find(node => visible(node) && /^已向BOSS发送消息[！!。]?$/i.test(text(node)));
    for (let node = heading?.parentElement; node && node !== document.body; node = node.parentElement) {
      const labels = text(node);
      if (labels.includes('留在此页') && labels.includes('继续沟通')) {
        receipt = node;
        break;
      }
    }
    if (!receipt) return 'sent';
  }
  if (!receipt) return 'clear';
  return !stayed && dismiss(receipt, /^留在此页$/) ? 'stay' : 'sent';
}
