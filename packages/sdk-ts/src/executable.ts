import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { OnionError } from './errors.js';

/**
 * onion-server 二进制定位（随 SDK 分发契约）：
 * 显式 executable > 环境变量 ONION_SERVER_EXE > npm 平台子包 > 报错指引。
 * 平台子包命名遵循 npm 生态惯例（esbuild/biome 同款）：`@ava-ai/onion-server-<platform>-<arch>`，
 * 包内约定 `<pkg>/bin/<binName>`。
 */

export interface PlatformBinary {
  /** npm 平台子包名（发布形态随 @ava-ai/sdk 以 optionalDependencies 分发）。 */
  pkg: string;
  /** 包内 bin 目录下的可执行文件名（Windows 带 .exe，类 Unix 无后缀）。 */
  binName: string;
}

const PLATFORM_BINARIES: Record<string, PlatformBinary> = {
  'win32-x64': { pkg: '@ava-ai/onion-server-win32-x64', binName: 'onion-server.exe' },
  'darwin-arm64': { pkg: '@ava-ai/onion-server-darwin-arm64', binName: 'onion-server' },
  'darwin-x64': { pkg: '@ava-ai/onion-server-darwin-x64', binName: 'onion-server' },
  'linux-x64': { pkg: '@ava-ai/onion-server-linux-x64', binName: 'onion-server' },
  'linux-arm64': { pkg: '@ava-ai/onion-server-linux-arm64', binName: 'onion-server' },
};

/** 当前（或指定）平台的平台子包契约；不支持的平台返回 null。 */
export function platformBinary(
  platform: NodeJS.Platform = process.platform,
  arch: string = process.arch,
): PlatformBinary | null {
  return PLATFORM_BINARIES[`${platform}-${arch}`] ?? null;
}

function fromPlatformPackage(binary: PlatformBinary): string | null {
  const require = createRequire(import.meta.url);
  let pkgDir: string;
  try {
    pkgDir = require.resolve(`${binary.pkg}/package.json`);
    pkgDir = join(pkgDir, '..');
  } catch {
    return null;
  }
  const candidate = join(pkgDir, 'bin', binary.binName);
  return existsSync(candidate) ? candidate : null;
}

/**
 * 解析 onion-server 可执行文件路径。
 * 顺序：显式 executable → `ONION_SERVER_EXE` → 平台子包；全部落空抛 `invalid-input`（含安装指引）。
 */
export function resolveServerExecutable(
  opts: { executable?: string; env?: NodeJS.ProcessEnv } = {},
): string {
  if (opts.executable) return opts.executable;
  const envExe = (opts.env ?? process.env)['ONION_SERVER_EXE'];
  if (envExe) return envExe;
  const binary = platformBinary();
  if (binary) {
    const resolved = fromPlatformPackage(binary);
    if (resolved) return resolved;
  }
  const triple = `${process.platform}-${process.arch}`;
  throw new OnionError(
    'invalid-input',
    `未定位到 onion-server 可执行文件（${triple}）。` +
      `发布形态：安装 npm 平台包 ${binary?.pkg ?? `@ava-ai/onion-server-${triple}`}（随 @ava-ai/sdk 自动分装）；` +
      `开发形态：设置环境变量 ONION_SERVER_EXE，或 Onion.start({ executable }) 指向构建产物（如 ava2/target/debug/onion-server.exe）。`,
  );
}
