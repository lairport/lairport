//! Ctrl+C, SIGTERM, and SIGHUP. The OS allows one handler per process, so commands register what
//! to do through [`on_exit`] or [`on_interrupt`] instead of installing their own.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};

use miette::{Result, miette};

type Handler = Box<dyn Fn() + Send>;
type Cleanups = Vec<(u64, Box<dyn FnOnce() + Send>)>;

static HANDLER: Mutex<Option<Handler>> = Mutex::new(None);
static CLEANUPS: Mutex<Cleanups> = Mutex::new(Vec::new());
static INSTALL: Once = Once::new();

/// Runs `handler` on each interrupt until the returned guard is dropped, instead of the cleanups
/// and exiting.
pub fn on_interrupt(handler: impl Fn() + Send + 'static) -> Result<Interrupts> {
    install()?;
    *HANDLER.lock().expect("the handler lock is never poisoned") = Some(Box::new(handler));
    Ok(Interrupts)
}

/// Interrupts go to the handler of [`on_interrupt`] while this lives.
#[must_use = "dropping it removes the handler"]
pub struct Interrupts;

impl Drop for Interrupts {
    fn drop(&mut self) {
        *HANDLER.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Runs `cleanup` when an interrupt ends the command, newest first, before it exits with 130.
/// Dropping the returned [`Cleanup`] forgets it.
pub fn on_exit(cleanup: impl FnOnce() + Send + 'static) -> Result<Cleanup> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    install()?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    cleanups().push((id, Box::new(cleanup)));
    Ok(Cleanup(id))
}

/// Runs `cleanup` once: when the returned [`Finally`] is dropped, or when an interrupt ends the
/// command before that.
pub fn finally(cleanup: impl FnOnce() + Send + 'static) -> Result<Finally> {
    Ok(Finally(Some(on_exit(cleanup)?)))
}

/// A cleanup that runs when this is dropped.
#[must_use = "dropping it runs the cleanup"]
pub struct Finally(Option<Cleanup>);

impl Drop for Finally {
    fn drop(&mut self) {
        if let Some(cleanup) = self.0.take() {
            cleanup.run();
        }
    }
}

/// Holds an interrupt's cleanups back until the returned guard is dropped, so none of them runs
/// halfway through a change it would undo. Don't call [`on_exit`] while you have it.
pub fn hold() -> impl Drop {
    cleanups()
}

/// A cleanup that waits for an interrupt.
#[must_use = "dropping it forgets the cleanup"]
pub struct Cleanup(u64);

impl Cleanup {
    /// Runs the cleanup now. An interrupt in the meantime waits until it is done.
    pub fn run(self) {
        let mut cleanups = cleanups();
        if let Some(at) = cleanups.iter().position(|(id, _)| *id == self.0) {
            let (_, cleanup) = cleanups.remove(at);
            cleanup();
        }
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        cleanups().retain(|(id, _)| *id != self.0);
    }
}

fn cleanups() -> MutexGuard<'static, Cleanups> {
    CLEANUPS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn install() -> Result<()> {
    let mut installed = Ok(());
    INSTALL.call_once(|| {
        installed = ctrlc::set_handler(|| match HANDLER.lock().ok().as_deref() {
            Some(Some(handler)) => handler(),
            _ => {
                // Locked until the exit, so the command can't go on in the meantime.
                let mut cleanups = cleanups();
                while let Some((_, cleanup)) = cleanups.pop() {
                    // One that fails, such as on a message to a closed terminal, doesn't stop the rest.
                    let _ = catch_unwind(AssertUnwindSafe(cleanup));
                }
                std::process::exit(130);
            }
        });
    });
    installed.map_err(|error| {
        miette!(
            code = "cli::no_interrupt_handler",
            help = "open a new terminal, then run this command again",
            "cannot listen for Ctrl+C: {error}"
        )
    })
}
