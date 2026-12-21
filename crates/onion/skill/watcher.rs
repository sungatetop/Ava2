//! 技能目录文件监听：底层变更自动触发 `registry.refresh()`。
//!
//! 设计取舍（诚实降级）：不引入 `notify` crate（跨平台 inotify/FSEvents/
//! ReadDirectoryChangesW 封装，依赖面大）。改为**轮询指纹**：按固定间隔扫描各
//! 技能 root 的目录项 + 文件 mtime/size，指纹变化即回调。轮询间隔可配
//! （`ONION_SKILL_WATCH_INTERVAL_MS`，缺省 2000ms，0 = 关闭）。
//!
//! 语义与 chokidar 式 watcher 等价（变更后目录可见），代价是延迟一个轮询周期；
//! 对技能这种低频变更内容足够，且零新增依赖、三平台同构。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// 缺省轮询间隔（ms）。
pub const DEFAULT_WATCH_INTERVAL_MS: u64 = 2000;

/// 一次扫描的目录指纹（路径 + mtime + size 的稳定摘要）。
pub fn fingerprint(roots: &[PathBuf]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for root in roots {
        root.hash(&mut hasher);
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            name.hash(&mut hasher);
            let path = root.join(&name);
            // 目录形态：再看 SKILL.md；flat 形态：看文件本身。
            let target = if path.is_dir() {
                path.join(crate::skill::SKILL_INSTRUCTION_FILE)
            } else {
                path
            };
            if let Ok(meta) = std::fs::metadata(&target) {
                meta.len().hash(&mut hasher);
                if let Ok(modified) = meta.modified() {
                    if let Ok(elapsed) = modified.duration_since(std::time::UNIX_EPOCH) {
                        elapsed.as_millis().hash(&mut hasher);
                    }
                }
            }
        }
    }
    hasher.finish()
}

/// 技能目录监听器：轮询指纹，变化时回调。
pub struct SkillWatcher {
    roots: Vec<PathBuf>,
    interval: Duration,
    stop: Arc<AtomicBool>,
}

impl SkillWatcher {
    /// 构造监听器。`interval_ms = 0` 表示关闭（`start` 直接返回）。
    pub fn new(roots: Vec<PathBuf>, interval_ms: u64) -> Self {
        Self {
            roots,
            interval: Duration::from_millis(interval_ms),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// 从环境变量解析轮询间隔（`ONION_SKILL_WATCH_INTERVAL_MS`，缺省 2000）。
    pub fn interval_from_env() -> u64 {
        std::env::var("ONION_SKILL_WATCH_INTERVAL_MS")
            .ok()
            .and_then(|raw| raw.trim().parse::<u64>().ok())
            .unwrap_or(DEFAULT_WATCH_INTERVAL_MS)
    }

    /// 停止监听（幂等）。
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// 启动后台轮询任务；返回停止句柄。间隔为 0 时不启动（返回 None）。
    ///
    /// `on_change` 在指纹变化时被调用（宿主传入 `registry.refresh()` 包装）。
    pub fn start<F>(self, on_change: F) -> Option<Arc<Self>>
    where
        F: Fn() + Send + 'static,
    {
        if self.interval.is_zero() {
            return None;
        }
        let watcher = Arc::new(self);
        // 基线指纹在 spawn 之前同步取：否则任务真正开始跑时可能已包含调用方
        // 刚做的变更，导致首次变更被吞掉（测试与真实场景都会踩）。
        let mut last = fingerprint(&watcher.roots);
        let inner = watcher.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(inner.interval).await;
                if inner.stop.load(Ordering::SeqCst) {
                    break;
                }
                let current = fingerprint(&inner.roots);
                if current != last {
                    last = current;
                    on_change();
                }
            }
        });
        Some(watcher)
    }
}

/// 收集技能 root 路径（供装配期构造 watcher）。
///
/// 与 `filesystem` provider 的 root 布局同源：project 级四桶 + user 级四桶。
pub fn watch_roots(project_root: Option<&Path>, user_root: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(project_root) = project_root {
        for dir in [".onion", ".claude", ".dsh", ".agents"] {
            roots.push(project_root.join(dir).join("skills"));
        }
    }
    roots.push(user_root.join("skills"));
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home = PathBuf::from(home);
        for dir in [".claude", ".dsh", ".agents"] {
            roots.push(home.join(dir).join("skills"));
        }
    }
    roots
}

#[cfg(test)]
#[path = "watcher_tests.rs"]
mod tests;
