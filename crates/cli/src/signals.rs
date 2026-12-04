//! Ctrl+C, SIGTERM, and SIGHUP. The OS allows one handler per process, so commands register what
//! to do through [`on_interrupt`] instead of installing their own.

use std::sync::{Mutex, Once};

use miette::{IntoDiagnostic, Result};

type Handler = Box<dyn Fn() + Send>;

static HANDLER: Mutex<Option<Handler>> = Mutex::new(None);
static INSTALL: Once = Once::new();

/// Runs `handler` on the next interrupt instead of exiting, until [`clear`] is called.
pub fn on_interrupt(handler: impl Fn() + Send + 'static) -> Result<()> {
    let mut installed = Ok(());
    INSTALL.call_once(|| {
        installed = ctrlc::set_handler(|| match HANDLER.lock().ok().as_deref() {
            Some(Some(handler)) => handler(),
            _ => std::process::exit(130),
        });
    });
    installed.into_diagnostic()?;
    *HANDLER.lock().expect("the handler lock is never poisoned") = Some(Box::new(handler));
    Ok(())
}

/// Restores the default: an interrupt exits.
pub fn clear() {
    *HANDLER.lock().expect("the handler lock is never poisoned") = None;
}
