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
        // core.autocrlf=false: Windows runners default to true, which would rewrite line endings under the assertions.
        for (k, v) in [
            ("user.name", "Test"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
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
    repo.git(&["merge", "--no-ff", "-m", "merge side", "side"])
        .await;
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
    assert_eq!(
        get_solo_log(repo.path(), "  ", 0, 10).await.unwrap_err(),
        "A branch is required"
    );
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

    changes::stage(repo.path(), &["a.txt".into(), "new.txt".into()])
        .await
        .unwrap();
    let journal = UndoJournal::default();
    let hash = commit_message(repo.path(), "second", false, &journal)
        .await
        .unwrap();
    assert_eq!(hash.len(), 7);
    let details = commit_details(repo.path(), "HEAD").await.unwrap();
    assert_eq!(details.message, "second");
    assert_eq!(details.files.len(), 2);
    assert_eq!(
        commit_message(repo.path(), "again", false, &journal)
            .await
            .unwrap_err(),
        "Nothing to commit — stage changes first"
    );

    let undo = journal.peek(repo.path()).unwrap();
    assert_eq!(undo.label, "commit");
    assert_eq!(
        journal.undo(repo.path(), undo.id).await.unwrap(),
        "Commit undone"
    );
    // Soft reset: the changes are staged again.
    let status = status_for(repo.path()).await.unwrap();
    assert!(status.files.iter().all(|f| f.staged != " "));
}

#[tokio::test]
async fn non_ascii_paths_are_not_octal_quoted() {
    use super::commits::commit_details;
    let repo = TempRepo::new("thai");
    repo.init().await;
    repo.commit("ภาษาไทย.txt", "สวัสดี\n").await;
    let details = commit_details(repo.path(), "HEAD").await.unwrap();
    assert_eq!(
        details
            .files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        vec!["ภาษาไทย.txt"]
    );
}

#[tokio::test]
async fn checkout_with_stash_and_stash_list_round_trip() {
    use super::branches::{
        apply_stash, checkout_with_options, create_branch_with_options, create_stash, drop_stash,
    };
    use super::commits::UndoJournal;
    use super::refs::list_stashes;
    let repo = TempRepo::new("stash");
    repo.init().await;
    repo.commit("a.txt", "base\n").await;
    create_branch_with_options(repo.path(), "other", false, "keep", None)
        .await
        .unwrap();
    repo.git(&["switch", "other"]).await;
    repo.commit("a.txt", "other\n").await;
    repo.git(&["switch", "main"]).await;

    // A local edit that conflicts with `other` → stashed, reapply fails, the entry is kept.
    repo.write("a.txt", "local\n");
    let result = checkout_with_options(repo.path(), "other", "stash")
        .await
        .unwrap();
    assert!(result.stash_kept);
    assert_eq!(status_for(repo.path()).await.unwrap().branch, "other");
    repo.git(&["reset", "--hard"]).await;
    repo.git(&["stash", "drop"]).await;

    // A non-conflicting edit survives the switch cleanly.
    repo.write("b.txt", "untracked\n");
    let result = checkout_with_options(repo.path(), "main", "stash")
        .await
        .unwrap();
    assert!(!result.stash_kept);
    assert!(std::path::Path::new(repo.path()).join("b.txt").exists());

    create_stash(repo.path(), "mine").await.unwrap();
    let stashes = list_stashes(repo.path()).await.unwrap();
    assert!(stashes.iter().any(|s| s.message.ends_with("mine")));
    let journal = UndoJournal::default();
    drop_stash(repo.path(), 0, &journal).await.unwrap();
    let undo = journal.peek(repo.path()).unwrap();
    assert_eq!(
        journal.undo(repo.path(), undo.id).await.unwrap(),
        "Stash restored"
    );
    assert!(
        list_stashes(repo.path())
            .await
            .unwrap()
            .iter()
            .any(|s| s.message.ends_with("mine"))
    );
    assert!(!apply_stash(repo.path(), 0, true).await.unwrap().conflicted);
}

#[tokio::test]
async fn clone_push_fetch_pull_and_remote_refs() {
    use super::remotes::{
        AuthEnv, clone, delete_remote_branch, delete_remote_tag, fetch_all, list_remotes, pull,
        pull_branch, push, push_branch, push_tag, remote_tags,
    };
    let auth: AuthEnv = Vec::new();
    let root = TempRepo::new("net");
    let bare = root.0.join("remote.git");
    git(
        &root.0,
        &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
    )
    .await
    .unwrap();

    // Seed the remote from a first clone.
    let a = root.0.join("a");
    clone(bare.to_str().unwrap(), &a, &auth).await.unwrap();
    let a = TempRepo(a);
    for (k, v) in [
        ("user.name", "A"),
        ("user.email", "a@x"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        a.git(&["config", k, v]).await;
    }
    a.commit("one.txt", "one").await;
    assert_eq!(
        push(a.path(), false, &auth).await.unwrap(),
        "Pushed successfully"
    );
    assert_eq!(list_remotes(a.path()).await.unwrap()[0].name, "origin");

    // Second clone pushes a commit; the first pulls it.
    let b = TempRepo(root.0.join("b"));
    clone(bare.to_str().unwrap(), &b.0, &auth).await.unwrap();
    for (k, v) in [
        ("user.name", "B"),
        ("user.email", "b@x"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        b.git(&["config", k, v]).await;
    }
    b.commit("two.txt", "two").await;
    push(b.path(), false, &auth).await.unwrap();
    assert_eq!(fetch_all(a.path(), &auth).await.unwrap(), "Fetch completed");
    assert_eq!(status_for(a.path()).await.unwrap().behind, 1);
    assert_eq!(
        pull(a.path(), false, &auth).await.unwrap(),
        "Pulled (1 changes)"
    );

    // Branch push / remote delete, branch pull fast-forward without checkout.
    a.git(&["branch", "feature"]).await;
    assert_eq!(
        push_branch(a.path(), "feature", false, &auth)
            .await
            .unwrap(),
        "feature pushed"
    );
    b.git(&["fetch"]).await;
    b.git(&["branch", "--track", "feature", "origin/feature"])
        .await;
    a.git(&["switch", "feature"]).await;
    a.commit("f.txt", "f").await;
    push_branch(a.path(), "feature", false, &auth)
        .await
        .unwrap();
    assert_eq!(
        pull_branch(b.path(), "feature", &auth).await.unwrap(),
        "Pulled feature (fast-forwarded)"
    );
    assert_eq!(
        delete_remote_branch(a.path(), "origin/feature", &auth)
            .await
            .unwrap(),
        "Remote branch feature deleted"
    );

    // Tags.
    a.git(&["tag", "v1"]).await;
    push_tag(a.path(), "v1", &auth).await.unwrap();
    assert_eq!(remote_tags(a.path(), &auth).await, vec!["v1"]);
    delete_remote_tag(a.path(), "v1", &auth).await.unwrap();
    assert!(remote_tags(a.path(), &auth).await.is_empty());

    // Force push with a lease: rejected while the remote holds unseen commits, then allowed after a fetch.
    a.git(&["switch", "main"]).await;
    b.commit("three.txt", "three").await;
    push(b.path(), false, &auth).await.unwrap();
    a.git(&["commit", "--amend", "-m", "rewritten"]).await;
    a.git(&["fetch"]).await;
    a.git(&["update-ref", "refs/remotes/origin/main", "HEAD~1"])
        .await;
    let err = push(a.path(), true, &auth).await.unwrap_err();
    assert!(
        err.starts_with("error: Could not force push \"main\""),
        "{err}"
    );
}

#[tokio::test]
async fn merge_into_cherry_pick_reset_and_undo() {
    use super::commits::UndoJournal;
    use super::merge::{cherry_pick, merge_check, merge_into, reset_to};
    let repo = TempRepo::new("merge");
    repo.init().await;
    repo.commit("a.txt", "base\n").await;
    repo.git(&["branch", "release"]).await;
    repo.git(&["switch", "-c", "topic"]).await;
    repo.commit("t.txt", "topic\n").await;
    repo.git(&["switch", "main"]).await;
    let journal = UndoJournal::default();

    // Fast-forward a non-current branch without checking it out, then undo via the branch-tip CAS.
    let check = merge_check(repo.path(), "topic", "release").await.unwrap();
    assert!(check.fast_forward);
    assert_eq!(check.commits, Some(1));
    assert_eq!(
        merge_into(repo.path(), "topic", "release", "default", &journal)
            .await
            .unwrap(),
        "Fast-forwarded release to topic"
    );
    assert_eq!(status_for(repo.path()).await.unwrap().branch, "main");
    let undo = journal.peek(repo.path()).unwrap();
    journal.undo(repo.path(), undo.id).await.unwrap();
    assert_eq!(
        repo.git(&["rev-parse", "release"]).await,
        repo.git(&["rev-parse", "main"]).await
    );

    // Diverged: merged in a temporary worktree, current branch untouched.
    repo.git(&["switch", "release"]).await;
    repo.commit("r.txt", "release\n").await;
    repo.git(&["switch", "main"]).await;
    assert_eq!(
        merge_into(repo.path(), "topic", "release", "default", &journal)
            .await
            .unwrap(),
        "Merged"
    );
    assert_eq!(status_for(repo.path()).await.unwrap().branch, "main");
    let parents = git(
        Path::new(repo.path()),
        &["show", "-s", "--format=%P", "release"],
    )
    .await
    .unwrap();
    assert_eq!(parents.split_whitespace().count(), 2);

    // Cherry-pick onto main + undo.
    let topic_tip = repo.git(&["rev-parse", "topic"]).await.trim().to_string();
    cherry_pick(repo.path(), &topic_tip, &journal)
        .await
        .unwrap();
    assert!(Path::new(repo.path()).join("t.txt").exists());
    let undo = journal.peek(repo.path()).unwrap();
    assert_eq!(
        journal.undo(repo.path(), undo.id).await.unwrap(),
        "Cherry-pick undone"
    );
    assert!(!Path::new(repo.path()).join("t.txt").exists());

    // Mixed reset is undoable, hard reset is not journaled.
    repo.commit("b.txt", "b\n").await;
    reset_to(repo.path(), "HEAD~1", "mixed", &journal)
        .await
        .unwrap();
    assert_eq!(journal.peek(repo.path()).unwrap().label, "reset (mixed)");
}

#[tokio::test]
async fn merge_conflict_and_interactive_rebase() {
    use super::commits::UndoJournal;
    use super::merge::{
        InteractiveRebases, RebaseEntry, abort_merge, merge_into, rebase_plan,
        start_interactive_rebase,
    };
    use super::refs::repo_state;
    let repo = TempRepo::new("rebase");
    repo.init().await;
    repo.commit("a.txt", "base\n").await;
    repo.git(&["switch", "-c", "clash"]).await;
    repo.commit("a.txt", "clash\n").await;
    repo.git(&["switch", "main"]).await;
    repo.commit("a.txt", "main\n").await;
    let journal = UndoJournal::default();

    // Merging into the current branch with a conflict fails with simple-git's CONFLICTS text and leaves the merge open.
    let err = merge_into(repo.path(), "clash", "main", "default", &journal)
        .await
        .unwrap_err();
    assert!(err.starts_with("CONFLICTS: a.txt:content"), "{err}");
    let state = repo_state(repo.path());
    assert!(state.merging);
    assert_eq!(state.merge_source.as_deref(), Some("clash"));
    abort_merge(repo.path()).await.unwrap();

    // Interactive rebase: squash two commits into the first with a new message, reword another.
    repo.commit("b.txt", "1\n").await;
    repo.commit("c.txt", "2\n").await;
    repo.commit("d.txt", "3\n").await;
    let plan = rebase_plan(repo.path(), "HEAD~3").await.unwrap();
    assert_eq!(
        plan.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(),
        vec!["1", "2", "3"]
    );
    let entries = vec![
        RebaseEntry {
            command: "pick".into(),
            hash: plan[0].hash.clone(),
            message: None,
        },
        RebaseEntry {
            command: "squash".into(),
            hash: plan[1].hash.clone(),
            message: Some("one and two".into()),
        },
        RebaseEntry {
            command: "reword".into(),
            hash: plan[2].hash.clone(),
            message: Some("three, reworded".into()),
        },
    ];
    // git runs the app binary as its rebase editor; `cargo test` alone does not build it.
    let editor = super::merge::editor_exe_for_tests();
    assert!(
        editor.is_file(),
        "the app binary is missing at {} — run `cargo build` before `cargo test`",
        editor.display()
    );
    let rebases = InteractiveRebases::default();
    let outcome = start_interactive_rebase(repo.path(), "HEAD~3", &entries, &rebases, &journal)
        .await
        .unwrap_or_else(|e| panic!("interactive rebase failed: {e}"));
    assert!(outcome.completed, "{}", outcome.message);
    let log = git(Path::new(repo.path()), &["log", "--format=%s", "-3"])
        .await
        .unwrap();
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        vec!["three, reworded", "one and two", "main"]
    );
    assert_eq!(journal.peek(repo.path()).unwrap().label, "rebase");
}

#[tokio::test]
async fn stash_files_ignore_rules_and_hunk_staging() {
    use super::branches::create_stash;
    use super::files::{
        add_ignore_rule, ignore_source, list_files, list_ignored, stage_hunks, stash_file_diff,
        stash_files,
    };
    let repo = TempRepo::new("files");
    repo.init().await;
    let original: String = (1..=20).map(|i| format!("line {i}\n")).collect();
    repo.commit("a.txt", &original).await;

    // A stash with a tracked edit and an untracked file (3rd parent).
    repo.write("a.txt", &original.replace("line 2\n", "line two\n"));
    repo.write("new.txt", "fresh\n");
    create_stash(repo.path(), "wip").await.unwrap();
    let stash = repo
        .git(&["rev-parse", "stash@{0}"])
        .await
        .trim()
        .to_string();
    let mut files: Vec<_> = stash_files(repo.path(), &stash)
        .await
        .unwrap()
        .into_iter()
        .map(|f| (f.path, f.status))
        .collect();
    files.sort();
    assert_eq!(
        files,
        vec![
            ("a.txt".to_string(), "M".to_string()),
            ("new.txt".to_string(), "A".to_string())
        ]
    );
    let untracked = stash_file_diff(repo.path(), &stash, "new.txt", None, false).await;
    assert_eq!(untracked.last().unwrap().text, "+fresh");
    repo.git(&["stash", "drop"]).await;

    // Ignore rules: append once, report the source, keep the folder as one entry.
    std::fs::create_dir_all(std::path::Path::new(repo.path()).join("build/out")).unwrap();
    repo.write("build/out/x.o", "x");
    repo.write("debug.log", "x");
    assert!(add_ignore_rule(repo.path(), "*.log").await.unwrap().added);
    assert!(!add_ignore_rule(repo.path(), "*.log").await.unwrap().added);
    assert_eq!(
        add_ignore_rule(repo.path(), "build/").await.unwrap().rule,
        "/build/"
    );
    // An ignored file inside an untracked (not itself ignored) folder must be listed too — `ls-files --directory` missed it
    // entirely once the folder also held a non-ignored file (`code.py`); `git status --ignored` reports the file itself.
    std::fs::create_dir_all(std::path::Path::new(repo.path()).join("new-pkg")).unwrap();
    repo.write("new-pkg/debug.log", "x");
    repo.write("new-pkg/code.py", "x");
    let mut ignored = list_ignored(repo.path()).await.unwrap();
    ignored.sort();
    assert_eq!(ignored, vec!["build/", "debug.log", "new-pkg/debug.log"]);
    let source = ignore_source(repo.path(), "debug.log")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (source.source.as_str(), source.pattern.as_str()),
        (".gitignore", "*.log")
    );
    assert!(
        list_files(repo.path(), None)
            .await
            .unwrap()
            .contains(&".gitignore".to_string())
    );

    // Stage only the second of two hunks.
    let edited = original
        .replace("line 1\n", "LINE 1\n")
        .replace("line 20\n", "LINE 20\n");
    repo.write("a.txt", &edited);
    stage_hunks(repo.path(), "a.txt", false, &[1], false)
        .await
        .unwrap();
    let cached = repo.git(&["diff", "--cached"]).await;
    assert!(cached.contains("+LINE 20") && !cached.contains("+LINE 1\n"));
}
