//! `skills` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 验证列表 / 查看 / 启停走内核同一套发现与禁用口径。
//! 技能目录建在临时工作区内，不触碰真实 `ONION_HOME`。

use super::{first_line, list, get, run};
use crate::cli::{SkillsAction, SkillsGetArgs, SkillsListArgs, SkillsToggleArgs};

/// 独立临时工作区（按测试名区分，结束清理）。
struct Workspace(std::path::PathBuf);

impl Workspace {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "onion_cli_skills_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create workspace");
        Self(path)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }

    /// 在 `<ws>/.onion/skills/<name>/SKILL.md` 写入一个技能。
    fn add_skill(&self, name: &str, description: &str) {
        let dir = self.0.join(".onion").join("skills").join(name);
        std::fs::create_dir_all(&dir).expect("create skill dir");
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {description}\n---\n\n正文指令\n"),
        )
        .expect("write skill");
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn list_args() -> SkillsListArgs {
    SkillsListArgs { json: true }
}

fn get_args(name: &str) -> SkillsGetArgs {
    SkillsGetArgs { name: name.to_string(), json: true }
}

fn toggle_args(name: &str) -> SkillsToggleArgs {
    SkillsToggleArgs { name: name.to_string() }
}

#[test]
fn list_reports_project_skills() {
    let ws = Workspace::new("list");
    ws.add_skill("demo-skill", "演示技能");
    // `list` 走 stdout；此处直接断言动作分发返回成功码。
    assert_eq!(list(list_args().json, ws.path()), crate::cli::exit_code::SUCCESS);
    assert_eq!(
        run(&SkillsAction::List(list_args()), ws.path()),
        crate::cli::exit_code::SUCCESS
    );
}

#[test]
fn get_returns_skill_metadata_and_body() {
    let ws = Workspace::new("get");
    ws.add_skill("demo-skill", "演示技能");
    assert_eq!(
        run(&SkillsAction::Get(get_args("demo-skill")), ws.path()),
        crate::cli::exit_code::SUCCESS
    );
    // 不存在的技能按用法错误收场。
    assert_eq!(
        run(&SkillsAction::Get(get_args("absent-skill")), ws.path()),
        crate::cli::exit_code::BAD_ARGS
    );
    // 非法名（路径穿越形态）直接拒绝。
    assert_eq!(
        run(&SkillsAction::Get(get_args("../escape")), ws.path()),
        crate::cli::exit_code::BAD_ARGS
    );
}

#[test]
fn disable_then_enable_roundtrips_via_manager_file() {
    let ws = Workspace::new("toggle");
    ws.add_skill("demo-skill", "演示技能");

    assert_eq!(
        run(&SkillsAction::Disable(toggle_args("demo-skill")), ws.path()),
        crate::cli::exit_code::SUCCESS
    );
    let manager = onion::skill::manager_file_path(Some(ws.path())).expect("manager path");
    let disabled = onion::skill::read_disabled_names(&manager);
    assert!(disabled.contains("demo-skill"), "disabled: {disabled:?}");
    // 被禁用后不再出现在生效列表（与运行时同源过滤）。
    let registry = super::registry().expect("registry");
    let listed = registry.lock().expect("lock").list(Some(ws.path()));
    assert!(
        !listed.iter().any(|skill| skill.name == "demo-skill"),
        "禁用后不应出现在清单: {listed:?}"
    );

    assert_eq!(
        run(&SkillsAction::Enable(toggle_args("demo-skill")), ws.path()),
        crate::cli::exit_code::SUCCESS
    );
    let disabled = onion::skill::read_disabled_names(&manager);
    assert!(!disabled.contains("demo-skill"), "disabled: {disabled:?}");
}

#[test]
fn enable_unknown_skill_is_rejected() {
    let ws = Workspace::new("enable_unknown");
    assert_eq!(
        run(&SkillsAction::Enable(toggle_args("absent-skill")), ws.path()),
        crate::cli::exit_code::BAD_ARGS
    );
}

#[test]
fn disable_accepts_not_yet_installed_skill() {
    // 允许预先把将来才装的技能拉黑（与运行时 fail-open 语义一致）。
    let ws = Workspace::new("disable_future");
    assert_eq!(
        run(&SkillsAction::Disable(toggle_args("future-skill")), ws.path()),
        crate::cli::exit_code::SUCCESS
    );
    let manager = onion::skill::manager_file_path(Some(ws.path())).expect("manager path");
    assert!(onion::skill::read_disabled_names(&manager).contains("future-skill"));
}

#[test]
fn toggle_rejects_invalid_name() {
    let ws = Workspace::new("bad_name");
    assert_eq!(
        run(&SkillsAction::Disable(toggle_args("Not_Kebab")), ws.path()),
        crate::cli::exit_code::BAD_ARGS
    );
}

#[test]
fn get_on_plain_output_path_is_reachable() {
    // 覆盖非 JSON 分支（表格化输出），确保两条呈现路径都不 panic。
    let ws = Workspace::new("plain");
    ws.add_skill("demo-skill", "演示技能");
    assert_eq!(get("demo-skill", false, ws.path()), crate::cli::exit_code::SUCCESS);
    assert_eq!(first_line("描述\n第二行"), "描述");
}
