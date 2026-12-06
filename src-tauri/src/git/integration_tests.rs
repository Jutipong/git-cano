//! Runs the git slices against real throwaway repositories (needs `git` on PATH, like the app itself).

use std::path::{Path, PathBuf};

use super::log::{LogCache, get_log, get_solo_log};
use super::runner::{git, is_repo};
use super::status::status_for;

struct TempRepo(PathBuf);

impl TempRepo {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("git-cano-rs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempRepo(dir)
    }

    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.0.join(file), text).unwrap();
    }

    async fn git(&self, args: &[&str]) -> String {
        git(Path::new(self.path()), args)
            .await
            .unwrap_or_else(|e| panic!("git {args:?}: {e}"))
    }

    async fn init(&self) {
        self.git(&["init", "-b", "main"]).await;
        for (k, v) in [("user.name", "Test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
            self.git(&["config", k, v]).await;
        }
    }

    async fn commit(&self, file: &str, message: &str) {
        self.write(file, message);
        self.git(&["add", file]).await;
        self.git(&["commit", "-m", message]).await;
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn status_reports_branch_and_changes() {
    let repo = TempRepo::new("status");
    repo.init().await;
    repo.commit("a.txt", "first").await;
    repo.write("a.txt", "changed");
    repo.write("new.txt", "untracked");
    let status = status_for(repo.path()).await.unwrap();
    assert_eq!(status.branch, "main");
    assert_eq!(status.tracking, None);
    let files: Vec<_> = status
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.staged.as_str(), f.unstaged.as_str()))
        .collect();
    assert_eq!(files, vec![("new.txt", "A", "?"), ("a.txt", " ", "M")]);
}

#[tokio::test]
async fn unborn_branch_and_non_repo() {
    let repo = TempRepo::new("unborn");
    assert!(!is_repo(Path::new(repo.path())).await);
    assert!(status_for(repo.path()).await.is_err());
    repo.init().await;
    assert!(is_repo(Path::new(repo.path())).await);
    assert_eq!(status_for(repo.path()).await.unwrap().branch, "main");
}

#[tokio::test]
async fn log_parses_refs_lanes_and_caches() {
    let repo = TempRepo::new("log");
    repo.init().await;
    repo.commit("a.txt", "root").await;
    repo.git(&["switch", "-c", "side"]).await;
    repo.commit("b.txt", "side work").await;
    repo.git(&["switch", "main"]).await;
    repo.commit("c.txt", "main work").await;
    repo.git(&["merge", "--no-ff", "-m", "merge side", "side"]).await;
    repo.git(&["tag", "v1"]).await;

    let cache = LogCache::default();
    let commits = get_log(repo.path(), 500, &cache).await.unwrap();
    let subjects: Vec<_> = commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects.len(), 4);
    assert_eq!(subjects[0], "merge side");
    assert_eq!(*subjects.last().unwrap(), "root");
    assert_eq!(commits[0].refs, vec!["HEAD -> main", "tag: v1"]);
    assert_eq!(commits[0].parents.len(), 2);
    // Every parent sits below its child, and the side branch got its own lane.
    for (i, c) in commits.iter().enumerate() {
        for p in &c.parents {
            assert!(commits.iter().position(|x| &x.hash == p).unwrap() > i);
        }
    }
    assert!(commits.iter().any(|c| c.lane == 1));
    assert_eq!(cache.get(repo.path(), 100).unwrap().len(), 4);

    let solo = get_solo_log(repo.path(), "side", 0, 500).await.unwrap();
    assert_eq!(
        solo.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(),
        vec!["side work", "root"]
    );
    assert_eq!(get_solo_log(repo.path(), "  ", 0, 10).await.unwrap_err(), "A branch is required");
}

#[tokio::test]
async fn diff_stage_commit_and_undo() {
    use super::changes;
    use super::commits::{UndoJournal, commit_details, commit_message};
    let repo = TempRepo::new("commit");
    repo.init().await;
    repo.commit("a.txt", "one\n").await;
    repo.write("a.txt", "one\ntwo\n");
    repo.write("new.txt", "fresh\n");

    let diff = changes::diff(repo.path(), "a.txt", false, None, false).await;
    assert!(diff.iter().any(|l| l.kind == "add" && l.text == "+two"));
    let untracked = changes::diff(repo.path(), "new.txt", false, None, false).await;
    assert_eq!(untracked.last().unwrap().text, "+fresh");
    assert!(!changes::diff_meta(repo.path(), "a.txt", false).await.binary);

    changes::stage(repo.path(), &["a.txt".into(), "new.txt".into()]).await.unwrap();
    let journal = UndoJournal::default();
    let hash = commit_message(repo.path(), "second", false, &journal).await.unwrap();
    assert_eq!(hash.len(), 7);
    let details = commit_details(repo.path(), "HEAD").await.unwrap();
    assert_eq!(details.message, "second");
    assert_eq!(details.files.len(), 2);
    assert_eq!(
        commit_message(repo.path(), "again", false, &journal).await.unwrap_err(),
        "Nothing to commit — stage changes first"
    );

    let undo = journal.peek(repo.path()).unwrap();
    assert_eq!(undo.label, "commit");
    assert_eq!(journal.undo(repo.path(), undo.id).await.unwrap(), "Commit undone");
    // Soft reset: the changes are staged again.
    let status = status_for(repo.path()).await.unwrap();
    assert!(status.files.iter().all(|f| f.staged != " "));
}

#[tokio::test]
async fn checkout_with_stash_and_stash_list_round_trip() {
    use super::branches::{apply_stash, checkout_with_options, create_branch_with_options, create_stash, drop_stash};
    use super::commits::UndoJournal;
    use super::refs::list_stashes;
    let repo = TempRepo::new("stash");
    repo.init().await;
    repo.commit("a.txt", "base\n").await;
    create_branch_with_options(repo.path(), "other", false, "keep", None).await.unwrap();
    repo.git(&["switch", "other"]).await;
    repo.commit("a.txt", "other\n").await;
    repo.git(&["switch", "main"]).await;

    // A local edit that conflicts with `other` → stashed, reapply fails, the entry is kept.
    repo.write("a.txt", "local\n");
    let result = checkout_with_options(repo.path(), "other", "stash").await.unwrap();
    assert!(result.stash_kept);
    assert_eq!(status_for(repo.path()).await.unwrap().branch, "other");
    repo.git(&["reset", "--hard"]).await;
    repo.git(&["stash", "drop"]).await;

    // A non-conflicting edit survives the switch cleanly.
    repo.write("b.txt", "untracked\n");
    let result = checkout_with_options(repo.path(), "main", "stash").await.unwrap();
    assert!(!result.stash_kept);
    assert!(std::path::Path::new(repo.path()).join("b.txt").exists());

    create_stash(repo.path(), "mine").await.unwrap();
    let stashes = list_stashes(repo.path()).await.unwrap();
    assert!(stashes.iter().any(|s| s.message.ends_with("mine")));
    let journal = UndoJournal::default();
    drop_stash(repo.path(), 0, &journal).await.unwrap();
    let undo = journal.peek(repo.path()).unwrap();
    assert_eq!(journal.undo(repo.path(), undo.id).await.unwrap(), "Stash restored");
    assert!(list_stashes(repo.path()).await.unwrap().iter().any(|s| s.message.ends_with("mine")));
    assert!(!apply_stash(repo.path(), 0, true).await.unwrap().conflicted);
}
