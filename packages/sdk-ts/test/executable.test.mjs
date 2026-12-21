//! executable 模块单元测试（二进制定位解析链：显式 > ONION_SERVER_EXE > 平台子包 > 报错指引）。
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { platformBinary, resolveServerExecutable } from '../dist/index.js';

test('显式 executable 最高优先', () => {
  const p = resolveServerExecutable({
    executable: 'C:/custom/onion-server.exe',
    env: { ONION_SERVER_EXE: 'C:/env/onion-server.exe' },
  });
  assert.equal(p, 'C:/custom/onion-server.exe');
});

test('无显式时读 ONION_SERVER_EXE', () => {
  const p = resolveServerExecutable({ env: { ONION_SERVER_EXE: '/opt/ava/onion-server' } });
  assert.equal(p, '/opt/ava/onion-server');
});

test('平台子包映射表（win/darwin/linux × arch）', () => {
  assert.deepEqual(platformBinary('win32', 'x64'), {
    pkg: '@ava-ai/onion-server-win32-x64',
    binName: 'onion-server.exe',
  });
  assert.deepEqual(platformBinary('darwin', 'arm64'), {
    pkg: '@ava-ai/onion-server-darwin-arm64',
    binName: 'onion-server',
  });
  assert.deepEqual(platformBinary('darwin', 'x64'), {
    pkg: '@ava-ai/onion-server-darwin-x64',
    binName: 'onion-server',
  });
  assert.deepEqual(platformBinary('linux', 'x64'), {
    pkg: '@ava-ai/onion-server-linux-x64',
    binName: 'onion-server',
  });
  assert.deepEqual(platformBinary('linux', 'arm64'), {
    pkg: '@ava-ai/onion-server-linux-arm64',
    binName: 'onion-server',
  });
  assert.equal(platformBinary('sunos', 'x64'), null);
  assert.equal(platformBinary('win32', 'arm64'), null);
});

test('解析链全落空时报 invalid-input 且含平台与安装指引', () => {
  // 当前测试环境未安装平台子包；若将来 node_modules 出现平台包，
  // 解析会命中真实路径，此时跳过该断言以保持测试与分发状态无关。
  try {
    resolveServerExecutable({ env: {} });
    const binary = platformBinary();
    if (binary === null) assert.fail('应抛出 OnionError');
    // 平台包已安装：解析链成功返回即视为契约成立，无需断言。
  } catch (e) {
    assert.equal(e.code, 'invalid-input');
    const msg = String(e.message ?? e);
    assert.match(msg, /onion-server/);
    assert.match(msg, /ONION_SERVER_EXE/);
    assert.match(msg, /@ava-ai\/onion-server-/);
  }
});
