//! The tokio ↔ GPUI bridge (docs/gpui.md §5.2).
//!
//! One multi-thread tokio runtime for the whole app, created at startup. Views hand it a `cano-core` future and get a
//! oneshot receiver back; the GPUI side awaits the receiver inside `cx.spawn` and applies the result with
//! `this.update(cx, …)` + `cx.notify()`. Never create a second runtime.

use std::future::Future;
use std::sync::OnceLock;

use futures::channel::oneshot;
use tokio::runtime::Runtime;

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

pub fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("create the tokio runtime")
    })
}

/// Runs `fut` (a `cano-core` operation) on the shared tokio runtime and returns a receiver for its result.
///
/// The caller awaits the receiver in a `cx.spawn` task and folds the `Ok`/`Err` into its entity. Dropping the
/// receiver (e.g. the view's task is cancelled) abandons the send; the tokio future itself runs to completion —
/// operations that must stop early (AI generation) cancel through `cano-core`'s own handles (`AiCalls`).
pub fn core_task<T, F>(fut: F) -> oneshot::Receiver<Result<T, String>>
where
    T: Send + 'static,
    F: Future<Output = Result<T, String>> + Send + 'static,
{
    let (tx, rx) = oneshot::channel();
    runtime().spawn(async move {
        let result = fut.await;
        let _ = tx.send(result);
    });
    rx
}
