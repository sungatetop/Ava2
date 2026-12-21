//! 任务注册表：kind 无关的 spawn / settle(first-wins) / kill / list / owner 清理。
//!
//! 并发语义：`settle` 与 `kill` 均 first-wins——首个终态落地后，后续调用返回
//! `AlreadySettled` 语义，不覆盖已落地事实（settle first-wins）。
//! 注册表不持有执行器（进程/PTY 归 `shell_exec`），只管状态与归属，故可独立测试。
//!
//! 取消钩子：执行器不一定是进程（如 workflow 跑在 tokio 任务里），这类任务没有
//! 可 kill 的进程句柄，故可经 [`JobRegistry::register_with_cancel`] 附带一个
//! 「取消回调」；`kill` 在落地 Killed 后触发它，取消动作因此仍经同一控制面
//! （`job_kill`）发出，无需工具层直连各执行器。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::types::{JobId, JobOutcome, JobSpec, JobStatus, JobView, KillResult, SessionId};
use crate::OutputRing;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 取消回调（kill 时触发；必须可重入注册表——注册表在调用前已释放内部锁）。
pub type CancelHook = Arc<dyn Fn() + Send + Sync>;

/// 输出尾部预览上限（字节）。settle 时自输出环导出，随 [`SettledEvent`] 带出。
pub const OUTPUT_TAIL_LIMIT: usize = 1500;

/// 终态落地事件（[`JobRegistry::settle_with_event`] 返回，完成通知的唯一依据）。
///
/// `awaited` 对齐 Ava `SettledEvent`：settle 时确有前台 waiter 正在等待
/// （`job_output(wait=true)`）——终态已随工具结果交付，再发通知会让同一结果
/// 被模型看到两次。
///
/// 模型主动 `job_kill` 的情形无需额外抑制位：`kill` 在 [`JobRegistry::kill`]
/// 内 first-wins 落地 Killed，随后执行器的 `settle_with_event` 直接返回 None，
/// 根本不产生事件（与 Ava 因为 kill 走异步 SIGTERM、终态稍后才到而需要
/// `killed_by_model` 抑制不同）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettledEvent {
    pub id: JobId,
    pub owner: SessionId,
    /// 任务命令原文（通知展示用）。
    pub command: String,
    pub outcome: JobOutcome,
    /// settle 时刻是否有 waiter 正在等待（见 [`JobRegistry::begin_wait`]）。
    pub awaited: bool,
    /// 输出尾部预览（≤ [`OUTPUT_TAIL_LIMIT`] 字节，截断时带 `…` 前缀）；无输出为 None。
    pub output_tail: Option<String>,
}

/// 裁取输出尾部预览：空输出返回 None；超限按字节截断并对齐 char 边界。
pub(crate) fn output_tail(text: &str) -> Option<String> {
    let text = text.trim_end_matches('\n');
    if text.is_empty() {
        return None;
    }
    if text.len() <= OUTPUT_TAIL_LIMIT {
        return Some(text.to_string());
    }
    let mut start = text.len() - OUTPUT_TAIL_LIMIT;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    Some(format!("…{}", &text[start..]))
}

/// waiter 登记守卫：`Drop` 时递减计数（超时 / panic / 提前 return 都不会漏减）。
pub struct WaitGuard {
    registry: Arc<JobRegistry>,
    id: String,
}

impl Drop for WaitGuard {
    fn drop(&mut self) {
        let mut jobs = lock(&self.registry.jobs);
        if let Some(entry) = jobs.get_mut(&self.id) {
            entry.waiting = entry.waiting.saturating_sub(1);
        }
    }
}

/// 任务注册表（进程级单例，按 owner 隔离视图）。
pub struct JobRegistry {
    jobs: Mutex<HashMap<String, Entry>>,
    /// 在飞任务的取消回调（与 `jobs` 分锁：回调内可能重入注册表，不得持锁调用）。
    cancels: Mutex<HashMap<String, CancelHook>>,
}

struct Entry {
    spec: JobSpec,
    status: JobStatus,
    output: OutputRing,
    /// 正在等待终态的 waiter 数（settle 时决定 `awaited`，通知防重）。
    waiting: usize,
}

impl JobRegistry {
    pub fn new() -> Self {
        Self { jobs: Mutex::new(HashMap::new()), cancels: Mutex::new(HashMap::new()) }
    }

    /// 注册任务（spawn 后调用，进入 Running）。
    pub fn register(&self, spec: JobSpec, ring: OutputRing) {
        let mut jobs = lock(&self.jobs);
        jobs.insert(
            spec.id.0.clone(),
            Entry {
                spec,
                status: JobStatus::Running,
                output: ring,
                waiting: 0,
            },
        );
    }

    /// 注册任务并附带取消回调（非进程型执行器用：kill 时回调取消其内部执行）。
    pub fn register_with_cancel(&self, spec: JobSpec, ring: OutputRing, cancel: CancelHook) {
        let id = spec.id.0.clone();
        self.register(spec, ring);
        lock(&self.cancels).insert(id, cancel);
    }

    /// 落地终态（first-wins）。返回 true 表示本次落地，false 表示已被先前终态占用。
    pub fn settle(&self, id: &str, outcome: JobOutcome) -> bool {
        self.settle_with_event(id, outcome).is_some()
    }

    /// 落地终态并返回投递事件（first-wins；非首次返回 None）。
    ///
    /// `awaited` 在**同一把锁内**取快照：与 [`Self::begin_wait`] 原子互斥，
    /// 避免「waiter 刚登记但 settle 已读过计数」的竞态漏判。
    pub fn settle_with_event(&self, id: &str, outcome: JobOutcome) -> Option<SettledEvent> {
        let event = {
            let mut jobs = lock(&self.jobs);
            let entry = jobs.get_mut(id)?;
            if !entry.status.is_running() {
                return None;
            }
            entry.status = JobStatus::Settled(outcome.clone());
            SettledEvent {
                id: entry.spec.id.clone(),
                owner: entry.spec.owner.clone(),
                command: entry.spec.command.clone(),
                outcome,
                awaited: entry.waiting > 0,
                output_tail: output_tail(&entry.output.tail(OUTPUT_TAIL_LIMIT)),
            }
        };
        // 任务已终态，取消回调不再有意义。
        lock(&self.cancels).remove(id);
        Some(event)
    }

    /// 登记一个正在等待终态的 waiter（返回的守卫在 drop 时自动注销）。
    ///
    /// 前台等待型收集（`job_output(wait=true)` / 后台晋升前的同步等待）必须先
    /// 登记再检查是否已终态，否则 settle 读不到计数会把已交付结果的事件
    /// 误判为「未收集」并重复通知。
    pub fn begin_wait(self: &Arc<Self>, id: &str) -> WaitGuard {
        {
            let mut jobs = lock(&self.jobs);
            if let Some(entry) = jobs.get_mut(id) {
                entry.waiting += 1;
            }
        }
        WaitGuard { registry: self.clone(), id: id.to_string() }
    }

    /// 请求取消：在飞任务标记 Killed 并触发取消回调；已结束任务不覆盖。
    ///
    /// 模型主动 `job_kill` 走此路径：Killed 在此 first-wins 落地，执行器随后的
    /// `settle_with_event` 返回 None（无事件即无通知），故无需额外的
    /// `killed_by_model` 抑制位。
    pub fn kill(&self, id: &str) -> KillResult {
        let result = {
            let mut jobs = lock(&self.jobs);
            let Some(entry) = jobs.get_mut(id) else {
                return KillResult::NotFound;
            };
            if !entry.status.is_running() {
                return KillResult::AlreadySettled;
            }
            entry.status = JobStatus::Settled(JobOutcome::Killed);
            KillResult::Requested
        };
        // 回调在释放 `jobs` 锁之后触发：回调实现可能重入注册表（push_output 等）。
        if let Some(cancel) = lock(&self.cancels).remove(id) {
            cancel();
        }
        result
    }

    /// 读取任务视图（不存在返回 None）。
    pub fn get(&self, id: &str) -> Option<JobView> {
        let jobs = lock(&self.jobs);
        jobs.get(id).map(|entry| JobView { spec: entry.spec.clone(), status: entry.status.clone() })
    }

    /// 列出某会话的任务（按 id 排序，保证列表确定性）。
    pub fn list(&self, owner: &SessionId) -> Vec<JobView> {
        let jobs = lock(&self.jobs);
        let mut views: Vec<JobView> = jobs
            .values()
            .filter(|entry| &entry.spec.owner == owner)
            .map(|entry| JobView { spec: entry.spec.clone(), status: entry.status.clone() })
            .collect();
        views.sort_by(|a, b| a.spec.id.cmp(&b.spec.id));
        views
    }

    /// 追加输出到任务输出环。
    pub fn push_output(&self, id: &str, chunk: &str) {
        let mut jobs = lock(&self.jobs);
        if let Some(entry) = jobs.get_mut(id) {
            entry.output.push(chunk);
        }
    }

    /// 读取输出窗口（尾部 `limit` 行）。
    pub fn read_output(&self, id: &str, limit: usize) -> Option<String> {
        let jobs = lock(&self.jobs);
        jobs.get(id).map(|entry| entry.output.tail(limit))
    }

    /// 读取输出窗口 + 缺口标记：返回 `(尾窗文本, 窗口之前被丢弃的行数)`。
    ///
    /// `gap_before > 0` 表示本次窗口之前还有内容未展示（内存环已丢弃），
    /// 控制面据此提示模型「完整日志见 spill 路径」。
    pub fn read_output_with_gap(&self, id: &str, limit: usize) -> Option<(String, u64)> {
        let jobs = lock(&self.jobs);
        jobs.get(id).map(|entry| (entry.output.tail(limit), entry.output.dropped()))
    }

    /// owner 清理：会话结束连带删除其全部任务。
    pub fn cleanup_owner(&self, owner: &SessionId) -> usize {
        let removed: Vec<String> = {
            let mut jobs = lock(&self.jobs);
            let before = jobs.len();
            let removed: Vec<String> = jobs
                .iter()
                .filter(|(_, entry)| &entry.spec.owner == owner)
                .map(|(id, _)| id.clone())
                .collect();
            jobs.retain(|_, entry| &entry.spec.owner != owner);
            if jobs.len() == before {
                return 0;
            }
            removed
        };
        let mut cancels = lock(&self.cancels);
        for id in &removed {
            cancels.remove(id);
        }
        removed.len()
    }
}

impl Default for JobRegistry {
    fn default() -> Self {
        Self::new()
    }
}
