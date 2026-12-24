//! Device values passed into the core by the app.

/// A thread-safe way to interrupt a platform's blocking event wait.
#[derive(Clone)]
pub struct Waker(std::sync::Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(std::sync::Arc::new(wake))
    }
    pub fn wake(&self) {
        (self.0)();
    }
}

/// Keeps the device awake until dropped. What does it is the app's own guard.
pub struct AwakeGuard(#[allow(dead_code)] Box<dyn std::any::Any>);

impl AwakeGuard {
    pub fn new(guard: impl std::any::Any) -> Self {
        Self(Box::new(guard))
    }
}

/// Starts keeping the device awake; None where the app doesn't.
pub type KeepAwake = Box<dyn Fn() -> Option<AwakeGuard> + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}
