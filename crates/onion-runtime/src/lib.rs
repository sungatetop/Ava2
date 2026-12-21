//! onion 会话装配层：唯一 `assemble_session` 入口。
//!
//! 职责边界（见 `docs/solutions/onion-unified-rpc-and-headless-plan.md` §1.2）：
//! - **本 crate（L1.5 装配层）**：把内核组件拼成一个可运行会话——工具注册、
//!   listener 链、prompt 段、审批 gate、压缩 listener、hooks 桥接；
//! - **不感知传输**：不依赖 axum / stdio / WS，任何入口（CLI / TUI / server /
//!   SDK）都经本 crate 装配；
//! - **不实现宿主能力**：App 仓库 / 定时任务 / webhook / 跨实例桥等由应用层
//!   实现 [`HostCapabilities`] 后经 [`AssemblyOptions::host`] 注入。
//!
//! 装配期间的说明性输出（如会话日志目录）通过 [`Assembled::notes`] 传递，
//! 由各 front door 自行决定如何呈现（打印 / 渲染到 TUI 面板），避免装配层
//! 与显示层耦合。

pub mod assemble;

pub use assemble::{
    assemble_runtime, assemble_session, build_approval_config, Assembled, AssemblyOptions,
    FrontDoor, HostCapabilities,
};
