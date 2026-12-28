//! Which [`MailService`] the app talks to, and running its calls off the UI thread.

use std::path::Path;
use std::sync::Arc;

use bemail_engine::{Error, MailService, Result};
use gpui_kit::{App, AsyncApp, Task};

use crate::demo::{self, DemoService};

pub type Service = Arc<dyn MailService>;

/// The real engine. When `bemail_engine::Engine` exists, this becomes:
///
/// ```ignore
/// Ok(Arc::new(bemail_engine::Engine::open(data_dir, secrets)?))
/// ```
///
/// with `secrets` a `SecretStore` backed by the system keychain.
pub fn engine(_data_dir: &Path) -> Result<Service> {
    Err(Error::Unsupported("The mail engine"))
}

pub fn demo(options: demo::Options) -> Arc<DemoService> {
    Arc::new(DemoService::new(options))
}

/// For calls that only touch the disk: the background executor.
pub fn disk<T: Send + 'static>(
    service: &Service,
    cx: &App,
    work: impl FnOnce(&dyn MailService) -> T + Send + 'static,
) -> Task<T> {
    let service = service.clone();
    cx.background_executor()
        .spawn(async move { work(service.as_ref()) })
}

/// For calls that may wait on the network: a thread of their own, so a slow server cannot
/// hold up the background executor. `None` if the thread died.
pub async fn network<T: Send + 'static>(
    service: Service,
    cx: &mut AsyncApp,
    work: impl FnOnce(&dyn MailService) -> T + Send + 'static,
) -> Result<T> {
    let (done, result) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("bemail-network".into())
        .spawn(move || {
            let _ = done.send_blocking(work(service.as_ref()));
        })
        .map_err(|e| Error::Storage(e.to_string()))?;
    let _ = cx;
    result
        .recv()
        .await
        .map_err(|_| Error::Server("the request stopped unexpectedly".into()))
}
