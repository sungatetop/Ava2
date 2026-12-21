import { test } from 'node:test';
import assert from 'node:assert/strict';
import { StdioTransport } from '../dist/stdio.js';
import { OnionError } from '../dist/errors.js';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
const echoServer = path.join(here, 'helpers', 'echo-rpc.mjs');

test('call 响应对账 + 通知流 + 关闭梯队', async () => {
  const t = new StdioTransport({
    executable: process.execPath,
    args: [echoServer],
    requestTimeoutMs: 5000,
    exitGraceMs: 2000,
  });

  // 通知流先订阅，再触发
  const notifs = [];
  const consume = (async () => {
    for await (const n of t.notifications()) {
      notifs.push(n);
      if (notifs.length >= 2) break;
    }
  })();

  const r1 = await t.call('echo', { hello: 'world' });
  assert.deepEqual(r1, { echo: { hello: 'world' } });

  // 错误响应 → OnionError.rpc
  await assert.rejects(
    () => t.call('boom', {}),
    (e) => e instanceof OnionError && e.code === 'server',
  );

  await t.call('emit', { count: 2 });
  await consume;
  assert.equal(notifs.length, 2);
  assert.equal(notifs[0].method, 'test.event');
  assert.deepEqual(notifs[0].params, { seq: 1 });

  const code = await t.close();
  assert.equal(code, 0);
  assert.equal(t.exited, true);

  // 关闭后调用拒绝
  await assert.rejects(() => t.call('echo', {}), (e) => e instanceof OnionError && e.code === 'unavailable');
});

test('子进程崩溃 → 请求以 unavailable 失败', async () => {
  const t = new StdioTransport({
    executable: process.execPath,
    args: ['-e', 'process.exit(3)'],
    requestTimeoutMs: 5000,
  });
  await assert.rejects(
    () => t.call('anything', {}),
    (e) => e instanceof OnionError && e.code === 'unavailable' && String(e.message).includes('code=3'),
  );
  assert.equal(t.exitCode, 3);
});
