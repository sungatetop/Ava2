import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SseParser } from '../dist/sse.js';

test('完整单帧解析', () => {
  const p = new SseParser();
  const frames = p.push('event: durable\ndata: {"a":1}\n\n');
  assert.equal(frames.length, 1);
  assert.equal(frames[0].event, 'durable');
  assert.deepEqual(frames[0].data, ['{"a":1}']);
});

test('跨 chunk 切帧（帧被网络分片）', () => {
  const p = new SseParser();
  assert.deepEqual(p.push('event: turn_'), []);
  assert.deepEqual(p.push('report\ndata: {"turn":3}\n'), []);
  const frames = p.push('\n');
  assert.equal(frames.length, 1);
  assert.equal(frames[0].event, 'turn_report');
  assert.deepEqual(frames[0].data, ['{"turn":3}']);
});

test('CRLF 归一', () => {
  const p = new SseParser();
  const frames = p.push('event: live\r\ndata: [1,2]\r\n\r\n');
  assert.equal(frames.length, 1);
  assert.equal(frames[0].event, 'live');
});

test('keep-alive 注释行与无 data 帧不投递', () => {
  const p = new SseParser();
  assert.deepEqual(p.push(': keep-alive\n\n'), []);
  assert.deepEqual(p.push('event: ping\n\n'), []);
});

test('多行 data 按 \\n 拼接', () => {
  const p = new SseParser();
  const frames = p.push('data: {"a":\ndata: 1}\n\n');
  assert.equal(frames.length, 1);
  assert.deepEqual(frames[0].data, ['{"a":', '1}']);
});

test('连续多帧', () => {
  const p = new SseParser();
  const frames = p.push('event: a\ndata: 1\n\nevent: b\ndata: 2\n\n');
  assert.equal(frames.length, 2);
  assert.equal(frames[0].event, 'a');
  assert.equal(frames[1].event, 'b');
});

test('无 event 名帧缺省 message', () => {
  const p = new SseParser();
  const frames = p.push('data: x\n\n');
  assert.equal(frames[0].event, 'message');
});
