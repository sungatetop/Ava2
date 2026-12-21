import { test } from 'node:test';
import assert from 'node:assert/strict';
import { OnionError, isOnionError } from '../dist/errors.js';

test('fromHttp：结构化错误体 {error:{code,message}}', () => {
  const e = OnionError.fromHttp(400, JSON.stringify({ error: { code: 'invalid-input', message: 'cwd 不存在' } }));
  assert.equal(e.code, 'invalid-input');
  assert.equal(e.message, 'cwd 不存在');
  assert.equal(e.status, 400);
});

test('fromHttp：404 → not-found，纯文本体', () => {
  const e = OnionError.fromHttp(404, 'session not found');
  assert.equal(e.code, 'not-found');
  assert.equal(e.message, 'session not found');
});

test('fromHttp：503 → unavailable，5xx 默认 server', () => {
  assert.equal(OnionError.fromHttp(503, '').code, 'unavailable');
  assert.equal(OnionError.fromHttp(500, 'oops').code, 'server');
});

test('fromHttp：{message} 形状', () => {
  const e = OnionError.fromHttp(400, JSON.stringify({ message: 'bad parts' }));
  assert.equal(e.message, 'bad parts');
});

test('rpc：协议错误映射', () => {
  assert.equal(OnionError.rpc(-32602, 'params 校验失败').code, 'invalid-input');
  assert.equal(OnionError.rpc(-32700, 'parse error').code, 'protocol');
  assert.equal(OnionError.rpc(-32000, 'server oops').code, 'server');
});

test('isOnionError', () => {
  assert.ok(isOnionError(new OnionError('server', 'x')));
  assert.ok(!isOnionError(new Error('x')));
});
