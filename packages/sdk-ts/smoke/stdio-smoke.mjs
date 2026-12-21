// stdio 模式真实冒烟：spawn `onion-server --stdio sdk`，走完整协议链：
// initialize → session/prompt（懒建会话）→ 收 session.event / session.status 通知流
// 至 turn_end → session/wait（阻塞至空闲）→ shutdown 优雅退出。
// 不轮询、不 sleep 猜状态；事件驱动。
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Onion, isOnionError } from '../dist/index.js';

const here = dirname(fileURLToPath(import.meta.url));
const exe = process.env.ONION_EXE ?? join(here, '..', '..', '..', 'target', 'debug', 'onion-server.exe');
const home = process.env.ONION_HOME ?? join(here, '..', '..', '..', '.onion-test');
const cwd = process.env.ONION_CWD ?? join(here, '..', '..', '..');

if (!existsSync(exe)) {
  console.error(`[smoke] 找不到 onion-server 可执行文件: ${exe}（先 cargo build）`);
  process.exit(2);
}

const tmpHomeBackup = home;
let exitCode = null;
let sawTurnEnd = null;
let sawStatus = [];
let eventCount = 0;
let assistantText = '';

const onion = await Onion.start({
  executable: exe,
  args: ['--stdio', 'sdk'],
  env: { ...process.env, ONION_HOME: tmpHomeBackup },
  initializeParams: { cwd },
});

console.log(`[1] initialize: ${JSON.stringify(onion.initializeResult)}`);
console.log(`[2] sessionId: ${onion.sessionId}`);

// 先挂通知消费者再投递消息（先订阅后发送，防漏帧）。
const consumer = (async () => {
  const deadline = Date.now() + 120_000;
  for await (const n of onion.events()) {
    eventCount++;
    if (n.kind === 'status') {
      sawStatus.push(typeof n.status === 'string' ? n.status : JSON.stringify(n.status));
      continue;
    }
    const event = n.event ?? {};
    if (event.type === 'assistant_message') {
      const blocks = event.message?.blocks ?? [];
      for (const block of blocks) if (block.type === 'text' && typeof block.text === 'string') assistantText += block.text;
    }
    if (event.type === 'turn_end') {
      sawTurnEnd = { turn: event.turn, reason: event.reason };
      break;
    }
    if (Date.now() > deadline) break;
  }
})();

const messageId = await onion.prompt('只回复两个字：pong');
console.log(`[3] prompt 回执: messageId=${messageId}`);
await consumer;
console.log(`[4] 通知流: 共 ${eventCount} 帧; status=${JSON.stringify(sawStatus)}; turn_end=${JSON.stringify(sawTurnEnd)}`);
console.log(`[5] assistant 回复片段: ${JSON.stringify(assistantText.slice(-80))}`);

await onion.waitIdle(60_000);
console.log('[6] session/wait 返回（已空闲）');

const wd = await onion.workingDirectory();
console.log(`[7] working-directory: ${wd}`);

exitCode = await onion.close();
console.log(`[8] shutdown 退出码: ${exitCode}`);

let failed = false;
if (!messageId) { console.error('✗ 未取得 messageId'); failed = true; }
if (!sawTurnEnd) { console.error('✗ 通知流未收到 turn_end'); failed = true; }
if (eventCount === 0) { console.error('✗ 通知流为空'); failed = true; }
if (!assistantText.includes('pong')) { console.error(`✗ 回复未含 pong: ${JSON.stringify(assistantText)}`); failed = true; }
if (exitCode !== 0) { console.error(`✗ 退出码非 0: ${exitCode}`); failed = true; }

if (failed) process.exit(1);
console.log('stdio 冒烟通过 ✅');
