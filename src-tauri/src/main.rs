// Prevents an additional console window on Windows in release builds — do not remove.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // git runs this same binary as the interactive-rebase editor (`GIT_SEQUENCE_EDITOR` / `GIT_EDITOR`): handle that and exit
    // before any window or runtime starts.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(git_cano_lib::REBASE_EDITOR_FLAG) {
        std::process::exit(git_cano_lib::run_rebase_editor(args.get(2).map(String::as_str)));
    }
    git_cano_lib::run();
}
