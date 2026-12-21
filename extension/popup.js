'use strict';
const $ = (id) => document.getElementById(id);
const form = document.querySelector('form');
const initial = $('message').textContent;
let refresh;
async function send(msg) {
  clearTimeout(refresh);
  $('start').disabled = true;
  const state = await chrome.runtime.sendMessage(msg).catch(() => ({ error: '扩展未就绪，请重新打开。' }));
  $('start').disabled = false;
  form.hidden = !!state.connected;
  $('stop').hidden = !state.connected;
  $('message').className = state.error ? 'error' : '';
  $('message').textContent = state.error || (state.connected
    ? (state.limit ? '本次最多沟通 ' + state.limit + ' 个岗位。' : '已连接，仅采集。') + '请保持职位列表页处于选中状态，任务结束后会自动断开。'
    : initial);
  if (state.connected) {
    $('code').value = '';
    $('allow').checked = false;
    refresh = setTimeout(() => send({ type: 'state' }), 1000);
  } else {
    $('code').focus();
  }
}
form.onsubmit = (e) => {
  e.preventDefault();
  send({ type: 'connect', code: $('code').value.replace(/[\s-]/g, ''), allowContact: $('allow').checked });
};
$('stop').onclick = () => {
  $('allow').checked = false;
  $('code').value = '';
  send({ type: 'stop' });
};
send({ type: 'state' });
