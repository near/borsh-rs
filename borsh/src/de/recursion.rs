//! Bounds how deeply nested values may be while they are deserialized.
//!
//! A Rust type can only refer to itself through indirection, and every
//! collection and smart pointer in this crate deserializes through
//! `Box<T>` or the element loop of `Vec<T>`. Each of those enters a
//! `RecursionGuard` for the duration of its inner deserialization, so the
//! number of live guards on a thread is the current nesting depth. Exceeding
//! the limit returns an error. The limit counts levels, not stack bytes; see
//! [`DEFAULT_RECURSION_LIMIT`]. Hand-written impls that recurse some other way
//! enter a guard through [`with_nesting_level`](super::with_nesting_level).
//!
//! The counter is thread-local, so it needs `std`. Without `std`, and on
//! Solana (SBF), the guard is a no-op: SBF programs can't have writable
//! statics, and the SBF VM already fails a program that nests calls too deeply.

/// Default limit on nesting depth for [`BorshDeserialize`](super::BorshDeserialize).
///
/// Every `Box<T>` and every non-empty `Vec<T>` (and the collections built on
/// it, such as `VecDeque`, `BTreeMap` or `HashSet`) that is being
/// deserialized counts as one level, so `Vec<Box<T>>` uses two levels per
/// level of nesting. That includes `Vec<u8>` and the types decoded through
/// it, such as a non-empty `String`, so a value at the limit can be accepted
/// with an empty string in its innermost level and rejected with a non-empty
/// one. Use `from_slice_with_recursion_limit`, `from_reader_with_recursion_limit`
/// or `with_recursion_limit` to deserialize with a different limit. A
/// hand-written impl that recurses without going through `Box<T>` or `Vec<T>`
/// can count its own levels with [`with_nesting_level`](super::with_nesting_level).
///
/// The limit counts levels, not bytes of stack. The stack used per level
/// grows with the inline size of the value being built at that level, so a
/// type that is large inline (for example one holding a big array next to its
/// `Box`) can still overflow the stack before it reaches the limit, especially
/// on threads with small stacks or in debug builds. Use a lower limit for such
/// types, or deserialize them on a thread with a larger stack.
///
/// The limit only applies when borsh is built with the `std` feature, and not
/// on Solana (`target_os = "solana"`), where the VM limits call depth itself.
pub const DEFAULT_RECURSION_LIMIT: usize = 1024;

#[cfg(recursion_guard)]
pub(crate) use imp::*;
#[cfg(not(recursion_guard))]
pub(crate) use noop::*;

#[cfg(recursion_guard)]
mod imp {
    use core::cell::Cell;

    use super::DEFAULT_RECURSION_LIMIT;
    use crate::io::{Error, ErrorKind, Result};

    const ERROR_RECURSION_LIMIT_EXCEEDED: &str = "Recursion limit exceeded";

    struct State {
        depth: Cell<usize>,
        limit: Cell<usize>,
        /// Whether `limit` was set by an enclosing `with_limit` call, rather
        /// than being the default.
        explicit: Cell<bool>,
    }

    std::thread_local! {
        static STATE: State = const {
            State {
                depth: Cell::new(0),
                limit: Cell::new(DEFAULT_RECURSION_LIMIT),
                explicit: Cell::new(false),
            }
        };
    }

    /// One level of nesting. Releases the level when dropped, including on
    /// early return and unwinding.
    pub(crate) struct RecursionGuard {
        // Thread-local state: keep the guard on the thread that created it.
        _not_send: core::marker::PhantomData<*const ()>,
    }

    impl RecursionGuard {
        #[inline]
        pub(crate) fn enter() -> Result<Self> {
            STATE.with(|state| {
                let depth = state.depth.get();
                if depth >= state.limit.get() {
                    return Err(Error::new(
                        ErrorKind::InvalidData,
                        ERROR_RECURSION_LIMIT_EXCEEDED,
                    ));
                }
                state.depth.set(depth + 1);
                Ok(RecursionGuard {
                    _not_send: core::marker::PhantomData,
                })
            })
        }
    }

    impl Drop for RecursionGuard {
        #[inline]
        fn drop(&mut self) {
            STATE.with(|state| state.depth.set(state.depth.get() - 1));
        }
    }

    /// Runs `f` with the nesting limit set to `limit`, restoring the previous
    /// limit afterwards. Depth already in use by an enclosing call still counts.
    ///
    /// Inside another `with_limit` call, or while a decode is already nested,
    /// the lower of the two limits applies, so an inner call can tighten the
    /// limit but not raise it. Otherwise `limit` replaces the default and may
    /// be higher than it.
    pub(crate) fn with_limit<T>(limit: usize, f: impl FnOnce() -> Result<T>) -> Result<T> {
        struct Restore {
            limit: usize,
            explicit: bool,
        }
        impl Drop for Restore {
            fn drop(&mut self) {
                STATE.with(|state| {
                    state.limit.set(self.limit);
                    state.explicit.set(self.explicit);
                });
            }
        }
        let _restore = STATE.with(|state| {
            let prev = Restore {
                limit: state.limit.get(),
                explicit: state.explicit.get(),
            };
            state.limit.set(if prev.explicit || state.depth.get() > 0 {
                prev.limit.min(limit)
            } else {
                limit
            });
            state.explicit.set(true);
            prev
        });
        f()
    }
}

#[cfg(not(recursion_guard))]
mod noop {
    use crate::io::Result;

    pub(crate) struct RecursionGuard;

    impl RecursionGuard {
        #[inline(always)]
        pub(crate) fn enter() -> Result<Self> {
            Ok(RecursionGuard)
        }
    }

    /// With `std` but no guard (Solana), the `*_with_recursion_limit`
    /// functions still exist and just run `f`.
    #[cfg(feature = "std")]
    pub(crate) fn with_limit<T>(_limit: usize, f: impl FnOnce() -> Result<T>) -> Result<T> {
        f()
    }
}
