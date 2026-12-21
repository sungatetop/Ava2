//! 技能运维（`onion-cli skills list|get|enable|disable`）。
//!
//! **复用内核同一套发现口径**：列表 / 查看走
//! [`onion::skill::registry::SkillRegistry`] + [`onion::skill::filesystem`]
//! provider（与运行时装配同一 provider，分层决胜、rank、禁用策略全部同源），
//! 启停走 [`onion::skill::disable`] 的 `skills-manager.json`（随仓库走）。
//! CLI 不另写扫描器，也不自建禁用清单。

use std::path::Path;
use std::sync::{Arc, Mutex};

use onion::skill::disable::{read_disabled_names, write_disabled_names};
use onion::skill::registry::SkillRegistry;
use onion::skill::{filesystem, is_skill_name};
use serde_json::json;

use crate::cli::{exit_code, SkillsAction};

/// `skills` 子命令入口。
pub fn run(action: &SkillsAction, root: &Path) -> i32 {
    match action {
        SkillsAction::List(args) => list(args.json, root),
        SkillsAction::Get(args) => get(&args.name, args.json, root),
        SkillsAction::Enable(args) => toggle(&args.name, root, Toggle::Enable),
        SkillsAction::Disable(args) => toggle(&args.name, root, Toggle::Disable),
    }
}

/// 启停方向。
enum Toggle {
    Enable,
    Disable,
}

/// 构造与运行时同源的注册表（filesystem provider + 文件禁用策略）。
fn registry() -> Result<Arc<Mutex<SkillRegistry>>, String> {
    let mut registry = SkillRegistry::new()
        .with_disable_policy(Arc::new(onion::skill::FileDisablePolicy));
    registry
        .register_provider(filesystem::filesystem_provider())
        .map_err(|error| format!("filesystem provider 注册失败: {error}"))?;
    Ok(Arc::new(Mutex::new(registry)))
}

fn list(json_out: bool, root: &Path) -> i32 {
    let registry = match registry() {
        Ok(registry) => registry,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::TURN_FAILED;
        }
    };
    let mut guard = match registry.lock() {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("error: 技能注册表加锁失败: {error}");
            return exit_code::TURN_FAILED;
        }
    };
    let skills = guard.list(Some(root));
    drop(guard);

    if json_out {
        let items: Vec<_> = skills.iter().map(|skill| json!(skill)).collect();
        println!("{}", json!({ "skills": items }));
        return exit_code::SUCCESS;
    }
    if skills.is_empty() {
        println!("（未发现技能）");
        return exit_code::SUCCESS;
    }
    for skill in &skills {
        println!(
            "{}\t{}\t{}",
            skill.name,
            skill.source.as_str(),
            first_line(&skill.description)
        );
    }
    exit_code::SUCCESS
}

fn get(name: &str, json_out: bool, root: &Path) -> i32 {
    if !is_skill_name(name) {
        eprintln!("error: 技能名须为 kebab-case（如 my-skill），收到 \"{name}\"");
        return exit_code::BAD_ARGS;
    }
    let registry = match registry() {
        Ok(registry) => registry,
        Err(error) => {
            eprintln!("error: {error}");
            return exit_code::TURN_FAILED;
        }
    };
    let mut guard = match registry.lock() {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("error: 技能注册表加锁失败: {error}");
            return exit_code::TURN_FAILED;
        }
    };
    let Some(skill) = guard.get(name, Some(root)) else {
        eprintln!("error: 未找到技能 \"{name}\"");
        return exit_code::BAD_ARGS;
    };
    drop(guard);

    if json_out {
        println!("{}", json!(skill));
        return exit_code::SUCCESS;
    }
    println!("name: {}", skill.name);
    println!("source: {}", skill.source.as_str());
    println!("provider: {}", skill.provider);
    println!(
        "path: {}",
        skill.path.as_ref().map_or("（虚拟技能）".to_string(), |path| path.display().to_string())
    );
    println!("description: {}", skill.description);
    if let Some(when) = &skill.when_to_use {
        println!("whenToUse: {when}");
    }
    println!(
        "invocation: model={} user={}",
        skill.invocation.model_invocable, skill.invocation.user_invocable
    );
    println!("\n{}", skill.content);
    exit_code::SUCCESS
}

fn toggle(name: &str, root: &Path, direction: Toggle) -> i32 {
    if !is_skill_name(name) {
        eprintln!("error: 技能名须为 kebab-case（如 my-skill），收到 \"{name}\"");
        return exit_code::BAD_ARGS;
    }
    let path = match onion::skill::manager_file_path(Some(root)) {
        Some(path) => path,
        None => {
            eprintln!("error: 无法定位工作区（skills-manager.json）");
            return exit_code::BAD_ARGS;
        }
    };
    // 「确认技能存在」只在 enable 时要求：disable 也允许预先把将来才装的技能拉黑。
    if matches!(direction, Toggle::Enable) && !skill_exists(name, root) {
        eprintln!("error: 未找到技能 \"{name}\"");
        return exit_code::BAD_ARGS;
    }
    let mut names: Vec<String> = read_disabled_names(&path).into_iter().collect();
    let before = names.len();
    match direction {
        Toggle::Disable => {
            names.push(name.to_string());
            names.sort();
            names.dedup();
        }
        Toggle::Enable => names.retain(|candidate| candidate != name),
    }
    if names.len() == before && matches!(direction, Toggle::Enable) {
        println!("技能 \"{name}\" 本就处于启用状态，无需改动");
        return exit_code::SUCCESS;
    }
    match write_disabled_names(root, &names) {
        Ok(path) => {
            let verb = match direction {
                Toggle::Disable => "已禁用",
                Toggle::Enable => "已启用",
            };
            println!("{verb} {name}（{}）", path.display());
            exit_code::SUCCESS
        }
        Err(error) => {
            eprintln!("error: 写入禁用清单失败: {error}");
            exit_code::TURN_FAILED
        }
    }
}

/// 技能是否可被发现（含被禁用者：禁用也要能再次启用回来）。
fn skill_exists(name: &str, root: &Path) -> bool {
    let Ok(registry) = registry() else {
        return false;
    };
    let Ok(mut guard) = registry.lock() else {
        return false;
    };
    guard.list_all(Some(root)).iter().any(|skill| skill.name == name)
}

/// 描述首行（列表输出用，避免多行描述撑破表格）。
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("").trim()
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
