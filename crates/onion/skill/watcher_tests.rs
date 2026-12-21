//! `watcher` 模块单元测试（经 `#[path]` 挂载为兄弟测试模块）。
//! 用临时目录验证指纹变化检测与轮询回调；不依赖真实文件系统事件。

use std::path::PathBuf;

use super::{fingerprint, watch_roots, SkillWatcher};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "onion_skill_watch_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn fingerprint_changes_when_skill_added() {
    let root = temp_dir("add");
    let roots = vec![root.clone()];
    let before = fingerprint(&roots);
    let skill = root.join("demo");
    std::fs::create_dir_all(&skill).expect("skill dir");
    std::fs::write(skill.join("SKILL.md"), "---\nname: demo\ndescription: d\n---\nbody\n")
        .expect("write skill");
    let after = fingerprint(&roots);
    assert_ne!(before, after, "adding a skill must change the fingerprint");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fingerprint_is_stable_without_changes() {
    let root = temp_dir("stable");
    let skill = root.join("demo");
    std::fs::create_dir_all(&skill).expect("skill dir");
    std::fs::write(skill.join("SKILL.md"), "---\nname: demo\ndescription: d\n---\nbody\n")
        .expect("write skill");
    let roots = vec![root.clone()];
    assert_eq!(fingerprint(&roots), fingerprint(&roots));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fingerprint_ignores_missing_roots() {
    let roots = vec![PathBuf::from("/definitely/not/a/real/skill/root")];
    // 不 panic，返回稳定值。
    assert_eq!(fingerprint(&roots), fingerprint(&roots));
}

#[tokio::test]
async fn watcher_fires_on_change() {
    let root = temp_dir("fires");
    let roots = vec![root.clone()];
    let fired = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = fired.clone();
    let watcher = SkillWatcher::new(roots, 50).start(move || {
        counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    let watcher = watcher.expect("watcher starts");
    // 制造变更。
    let skill = root.join("demo");
    std::fs::create_dir_all(&skill).expect("skill dir");
    std::fs::write(skill.join("SKILL.md"), "---\nname: demo\ndescription: d\n---\nbody\n")
        .expect("write skill");
    // 轮询等待回调（最多 5s）。
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while fired.load(std::sync::atomic::Ordering::SeqCst) == 0
        && std::time::Instant::now() < deadline
    {
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    watcher.stop();
    assert!(fired.load(std::sync::atomic::Ordering::SeqCst) > 0, "watcher must fire");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn zero_interval_disables_watcher() {
    let watcher = SkillWatcher::new(Vec::new(), 0).start(|| {});
    assert!(watcher.is_none(), "interval 0 must not start a watcher");
}

#[test]
fn watch_roots_covers_project_and_user_buckets() {
    let project = PathBuf::from("/proj");
    let user = PathBuf::from("/user");
    let roots = watch_roots(Some(&project), &user);
    let joined: Vec<String> = roots.iter().map(|p| p.display().to_string()).collect();
    assert!(joined.iter().any(|p| p.contains(".onion")), "roots: {joined:?}");
    assert!(joined.iter().any(|p| p.contains(".claude")), "roots: {joined:?}");
    assert!(joined.iter().any(|p| p.contains("/user")), "roots: {joined:?}");
}
