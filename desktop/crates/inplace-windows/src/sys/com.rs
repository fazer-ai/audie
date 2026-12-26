#![allow(
    unsafe_code,
    reason = "COM apartments, and its pointers from one thread to another"
)]

use std::ops::Deref;
use std::sync::Arc;

use windows::Win32::System::Com::{CO_MTA_USAGE_COOKIE, CoDecrementMTAUsage, CoIncrementMTAUsage};

/// Keeps the multithreaded apartment of the process open. While it is, a thread that never set COM
/// up is in it: that is the case of the threads of the highlight, which own no window that a call
/// could wait for.
#[derive(Debug)]
pub(super) struct Apartment(CO_MTA_USAGE_COOKIE);

// SAFETY: the cookie is a number to give back, from any thread.
unsafe impl Send for Apartment {}
// SAFETY: as above, and nothing here changes it.
unsafe impl Sync for Apartment {}

impl Apartment {
    pub(super) fn open() -> windows::core::Result<Arc<Self>> {
        // SAFETY: it takes nothing, and the cookie is given back once, in `drop`.
        let cookie = unsafe { CoIncrementMTAUsage() }?;
        Ok(Arc::new(Self(cookie)))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the cookie came from the call that pairs with this one.
        if let Err(error) = unsafe { CoDecrementMTAUsage(self.0) } {
            tracing::debug!(%error, "the apartment was not given back");
        }
    }
}

/// An object made in the multithreaded apartment, which outlives it.
#[derive(Clone)]
pub(super) struct Shared<T> {
    // Before the apartment: fields are dropped in this order.
    object: T,
    apartment: Arc<Apartment>,
}

// SAFETY: an object of the multithreaded apartment can be used from any of its threads, and the
// threads of the highlight are in it while `apartment` is there.
unsafe impl<T> Send for Shared<T> {}

impl<T> Shared<T> {
    /// `object` has to come from a thread of the multithreaded apartment.
    pub(super) fn new(object: T, apartment: &Arc<Apartment>) -> Self {
        Self {
            object,
            apartment: Arc::clone(apartment),
        }
    }

    /// An object that this one gave.
    pub(super) fn with<U>(&self, object: U) -> Shared<U> {
        Shared::new(object, &self.apartment)
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.object
    }
}
