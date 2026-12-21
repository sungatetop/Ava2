// REST 冒烟：对运行中的边车（默认 http://127.0.0.1:9800）走一遍
// connect → meta/agents/apps → createSession → SSE 订阅 → send(wait) → 收 turn_report → messages 历史。
// 低频纪律：wait:true 阻塞收尾 + SSE 流式接收，全程零轮询。
import assert from 'node:assert/strict';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Onion } from '../dist/index.js';

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const baseUrl = process.env.ONION_BASE_URL ?? 'http://127.0.0.1:9800';
const cwd = process.env.ONION_SMOKE_CWD ?? repoRoot;

const onion = await Onion.connect({ baseUrl });
console.log('[1] connect 成功（meta 校验可达）');

const meta = await onion.meta();
console.log('[2] meta:', JSON.stringify(meta));
const agents = await onion.agents();
console.log(`[3] agents: ${agents.map((a) => a.name).join(', ')}`);
const apps = await onion.listApps();
console.log(`[4] apps: ${apps.length} 个（${apps.slice(0, 5).map((a) => a.manifest?.id ?? '?').join(', ')}${apps.length > 5 ? '…' : ''}）`);
assert.ok(apps.length > 0, '已装 App 应非空');

const info = await onion.createSession({ cwd });
console.log(`[5] session: ${info.id}（agent=${info.agent} model=${info.model}）`);
const s = onion.session(info.id);

// 先订阅 SSE，再发送（快照帧对齐 + 不丢事件）
const stop = new AbortController();
const seen = { durable: 0, live: 0, turnReport: null, assistantText: '' };
const consume = (async () => {
  for await (const notice of s.events(stop.signal)) {
    switch (notice.type) {
      case 'snapshot':
        seen.durable += Array.isArray(notice.events) ? notice.events.length : 0;
        break;
      case 'durable': {
        seen.durable += 1;
        const ev = notice.event ?? {};
        if (ev.type === 'assistant_message') {
          const blocks = ev.message?.content ?? [];
          const text = blocks.filter((b) => b.type === 'text').map((b) => b.text).join('');
          if (text) seen.assistantText = text;
        }
        break;
      }
      case 'live':
        seen.live += 1;
        break;
      case 'turn_report':
        seen.turnReport = notice;
        return; // 本轮收尾即止
      case 'session_closed':
        return;
      default:
        break;
    }
  }
})();

const run = await s.send('只回复两个字：pong', { wait: true });
console.log(`[6] send 回执: taskId=${run.taskId} completed=${run.completed}`);
assert.equal(run.sessionId, info.id);
assert.equal(run.completed, true);

await Promise.race([consume, new Promise((r) => setTimeout(r, 30000))]);
stop.abort();
console.log(`[7] SSE 收到: durable=${seen.durable} live=${seen.live} turn_report=${seen.turnReport ? '有' : '无'}`);
assert.ok(seen.turnReport, '应收到 turn_report');
assert.ok(seen.durable > 0, '应收到 durable 事件');
console.log(`[8] 助手文本: ${seen.assistantText.slice(0, 60) || '(空)'}`);

const history = await s.messages();
console.log(`[9] messages 历史: ${history.length} 条`);
assert.ok(history.length > 0, '历史应非空');

await onion.close();
console.log('REST 冒烟通过 ✅');
