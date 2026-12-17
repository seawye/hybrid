//! The server list status through the [`crate::StatusHook`] (plugins' server list ping).

use std::sync::Arc;

/// The status after the [`crate::StatusHook`] (`request`: the client's address, protocol, host
/// and port), on a blocking thread when it wants the request; `None` when it refuses to
/// answer.
pub(super) async fn status_hook(
    hook: Option<Arc<dyn crate::StatusHook>>,
    (address, protocol, host, port): (std::net::SocketAddr, i32, String, u16),
    json: Arc<str>,
) -> Option<Arc<str>> {
    let Some(hook) = hook.filter(|h| h.wants()) else {
        return Some(json);
    };
    let cached = Arc::clone(&json);
    let answer = tokio::task::spawn_blocking(move || {
        let request = crate::StatusRequest {
            address,
            host: &host,
            port,
            protocol,
        };
        hook.answer(request, &cached)
    })
    .await
    .unwrap_or(crate::StatusAnswer::Cached);
    match answer {
        crate::StatusAnswer::Cached => Some(json),
        crate::StatusAnswer::Json(new) => Some(Arc::from(new)),
        crate::StatusAnswer::Refuse => None,
    }
}
