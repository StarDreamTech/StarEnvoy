// Verify redirected stdio in the installed Windows GUI binary and macOS app.
const { spawnSync } = require('node:child_process');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const dir = process.env.STARENVOY_DATA_DIR;
const exe = process.env.STARENVOY_EXE;
assert(dir && exe);
fs.mkdirSync(dir, { recursive: true });
fs.writeFileSync(path.join(dir, 'settings.json'), '{"auto_contact":false}', { flag: 'wx' });
function run(args, input = '') {
  const proc = spawnSync(exe, args, { input, encoding: 'utf8', timeout: 12000 });
  assert.equal(proc.status, 0, String(proc.error || proc.stderr));
  return proc.stdout;
}
const config = JSON.parse(run(['mcp', 'config']));
assert.deepEqual(config.mcpServers.starenvoy.args, ['mcp']);
const input = [
  { id: 1, method: 'initialize', params: {protocolVersion: '2025-11-25', clientInfo: {name:'test', version:'1'}, capabilities:{}} },
  { method: 'notifications/initialized' },
  { id: 2, method: 'tools/list' },
  { id: 3, method: 'tools/call', params: {name:'starenvoy_preview',arguments:{patch:{city:'上海'}}} },
].map(x => JSON.stringify({ jsonrpc: '2.0', ...x })).join('\n')+'\n';
const replies = run(['mcp'],input).trim().split('\n').map(x => JSON.parse(x));
assert.equal(replies.length, 3);
assert(replies[1].result.tools.some(t => t.name === 'starenvoy_jobs'));
assert.equal(replies[2].result.structuredContent.filters.city, '上海');
assert.equal(JSON.parse(run(['config', 'get'])).auto_contact, false);
console.log('Installed CLI and MCP stdio passed');
