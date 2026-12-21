// 迷你 JSON-RPC 测试服务：echo 回显 / boom 报错 / emit 发通知 / 收到 shutdown 退出。
import readline from 'node:readline';

const rl = readline.createInterface({ input: process.stdin });
let seq = 0;

rl.on('line', (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let msg;
  try {
    msg = JSON.parse(trimmed);
  } catch {
    return;
  }
  const { id, method, params } = msg;
  switch (method) {
    case 'echo':
      reply(id, { echo: params });
      break;
    case 'boom':
      process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, error: { code: -32000, message: '爆炸了' } }) + '\n');
      break;
    case 'emit': {
      const count = (params && params.count) || 1;
      for (let i = 0; i < count; i++) {
        seq += 1;
        process.stdout.write(JSON.stringify({ jsonrpc: '2.0', method: 'test.event', params: { seq } }) + '\n');
      }
      reply(id, { ok: true });
      break;
    }
    case 'shutdown':
      reply(id, { ok: true });
      process.exit(0);
      break;
    default:
      process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, error: { code: -32601, message: 'unknown method' } }) + '\n');
  }
});

function reply(id, result) {
  process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, result }) + '\n');
}
