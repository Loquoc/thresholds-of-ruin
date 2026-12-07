//! Caches and witnesses that travel with authoritative state without being part
//! of it.
use std::{
    fmt,
    ops::{Deref, DerefMut},
    sync::{Mutex, MutexGuard, PoisonError},
};

/// A cache or witness derived from the state that owns it.
///
/// It is cloned with its owner but is never part of the owner's identity: any
/// two values compare equal and `Debug` names only the type. Owners also skip it
/// when serializing (`#[serde(skip)]`). Its contents must be recomputable from
/// the owner, so a missing or reset value can only cost work, never change a
/// result. How a clone relates to the original (shared, copy-on-write or
/// copied) is the wrapped type's choice.
///
/// ```
/// use tor_world::Derived;
/// let warm = Derived::new(vec![1, 2, 3]);
/// assert_eq!(warm, Derived::default(), "a cache never distinguishes its owners");
/// assert_eq!(warm.len(), 3);
/// assert_eq!(format!("{warm:?}"), "Derived<alloc::vec::Vec<i32>>");
/// ```
#[derive(Clone, Default)]
pub struct Derived<T>(T);

impl<T> Derived<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }
}

impl<T> Deref for Derived<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Derived<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T> PartialEq for Derived<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T> Eq for Derived<T> {}

impl<T> fmt::Debug for Derived<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Derived<{}>", std::any::type_name::<T>())
    }
}

/// A derived value updated through a shared reference, private to each copy of
/// its owner: cloning copies the current value.
///
/// A panic while the value is locked may leave it half updated. The next lock
/// then resets it to its default, so it is recomputed rather than trusted.
///
/// ```
/// use tor_world::CacheCell;
/// let cell = CacheCell::<Vec<u8>>::default();
/// cell.lock().push(1);
/// let copy = cell.clone();
/// copy.lock().push(2);
/// assert_eq!(*cell.lock(), [1]);
/// assert_eq!(*copy.lock(), [1, 2]);
/// ```
#[derive(Default)]
pub struct CacheCell<T>(Mutex<T>);

impl<T: Default> CacheCell<T> {
    pub fn lock(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(|poisoned| {
            let mut value = poisoned.into_inner();
            *value = T::default();
            self.0.clear_poison();
            value
        })
    }

    /// Exclusive access needs no lock, but resets a poisoned value likewise.
    pub fn get_mut(&mut self) -> &mut T {
        let poisoned = self.0.is_poisoned();
        self.0.clear_poison();
        let value = self.0.get_mut().unwrap_or_else(PoisonError::into_inner);
        if poisoned {
            *value = T::default();
        }
        value
    }
}

impl<T: Clone + Default> Clone for CacheCell<T> {
    fn clone(&self) -> Self {
        Self(Mutex::new(self.lock().clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_poisoned_mid_update_is_reset_not_trusted() {
        let cell = CacheCell::<Vec<u8>>::default();
        cell.lock().push(1);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut value = cell.lock();
            value.push(2);
            panic!("interrupted update");
        }));
        assert!(panicked.is_err());
        assert!(
            cell.lock().is_empty(),
            "the half-updated value is discarded"
        );
        cell.lock().push(3);
        assert_eq!(*cell.lock(), [3], "the cell is usable again");
        assert_eq!(*cell.clone().lock(), [3]);
    }

    #[test]
    fn exclusive_access_resets_a_poisoned_value_too() {
        let mut cell = CacheCell::<Vec<u8>>::default();
        cell.get_mut().push(1);
        assert_eq!(*cell.get_mut(), [1]);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _value = cell.lock();
            panic!("interrupted update");
        }));
        assert!(cell.get_mut().is_empty());
        cell.get_mut().push(2);
        assert_eq!(
            *cell.lock(),
            [2],
            "the poison is cleared, not reported again"
        );
    }
}
