//! `init` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。

use super::{prompt, resolve, InitTarget, INSTRUCTION_FILE};

/// 建临时目录（可选带 `.git` 标记）。
fn temp_dir(name: &str, with_git: bool) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("onion_init_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    if with_git {
        std::fs::create_dir_all(dir.join(".git")).expect("mkdir .git");
    }
    dir
}

#[test]
fn missing_file_targets_project_root() {
    let dir = temp_dir("missing", true);
    let (path, target) = resolve(&dir);
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(path, dir.join(INSTRUCTION_FILE));
    assert_eq!(target, InitTarget::Missing);
}

#[test]
fn existing_file_is_detected() {
    let dir = temp_dir("exists", true);
    std::fs::write(dir.join(INSTRUCTION_FILE), "既有内容").expect("write");
    let (path, target) = resolve(&dir);
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(path, dir.join(INSTRUCTION_FILE));
    assert_eq!(target, InitTarget::Exists);
}

#[test]
fn nested_cwd_walks_up_to_git_root() {
    let dir = temp_dir("nested", true);
    let nested = dir.join("a").join("b");
    std::fs::create_dir_all(&nested).expect("mkdir");
    let (path, _) = resolve(&nested);
    let _ = std::fs::remove_dir_all(&dir);

    // 目标落在项目根，不是当前子目录。
    assert_eq!(path, dir.join(INSTRUCTION_FILE));
}

#[test]
fn without_git_falls_back_to_cwd() {
    let dir = temp_dir("nogit", false);
    let (path, _) = resolve(&dir);
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(path, dir.join(INSTRUCTION_FILE));
}

#[test]
fn missing_prompt_asks_to_create() {
    let text = prompt(InitTarget::Missing);
    assert!(text.contains("创建 AGENTS.md"), "{text}");
    assert!(text.contains("若已存在，不要覆盖"), "{text}");
    assert!(text.contains("Repository Guidelines"), "{text}");
    assert!(text.contains("200-400 字"), "{text}");
}

#[test]
fn exists_prompt_forbids_overwrite() {
    let text = prompt(InitTarget::Exists);
    assert!(text.contains("已存在"), "{text}");
    assert!(text.contains("只提出改进建议"), "{text}");
    assert!(text.contains("不要覆盖"), "{text}");
    // 已存在分支不应再要求「创建」。
    assert!(!text.contains("创建 AGENTS.md"), "{text}");
}

#[test]
fn prompts_share_structure_requirements() {
    for target in [InitTarget::Missing, InitTarget::Exists] {
        let text = prompt(target);
        assert!(text.contains("构建、测试、本地运行命令"), "{target:?}: {text}");
        assert!(text.contains("代码风格与命名约定"), "{target:?}: {text}");
        assert!(text.contains("不要编造仓库里没有的信息"), "{target:?}: {text}");
    }
}
