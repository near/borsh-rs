//! Each impl here is its plain twin from `de/mod.rs` plus a charge before each allocation the
//! value keeps, with the same reads, checks and constructors. Keep the twins in sync;
//! `assert_bounded_parity` in the tests catches drift.

use core::convert::TryFrom;
use core::marker::PhantomData;
use core::mem::{size_of, MaybeUninit};

use crate::__private::maybestd::{
    borrow::{Borrow, Cow, ToOwned},
    boxed::Box,
    collections::{BTreeMap, BTreeSet, LinkedList, VecDeque},
    format,
    string::{String, ToString},
    vec::Vec,
};
use crate::error::check_zst_bounded;
use crate::io::{Error, ErrorKind, Read, Result};

use super::{ArrayDropGuard, BorshDeserialize, ERROR_NOT_ALL_BYTES_READ};

mod budget;
#[cfg(hash_collections)]
mod hashes;
#[cfg(feature = "rc")]
mod rc;
mod size;

pub use budget::{Budget, LimitExceeded};

#[doc = include_str!("../../../docs/rustdoc_include/borsh_bounded_charges.md")]
pub trait BorshDeserializeBounded: Sized {
    /// Deserializes this instance from a reader, charging `budget` before each allocation it keeps.
    /// `size_of::<Self>()` is charged by the entry points, or by the allocation that holds it.
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self>;

    /// Same as [`from_slice_bounded`].
    fn try_from_slice_bounded(v: &[u8], budget: &mut Budget) -> Result<Self> {
        from_slice_bounded(v, budget)
    }

    /// Same as [`from_reader_bounded`].
    fn try_from_reader_bounded<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        from_reader_bounded(reader, budget)
    }

    /// Reads `len` elements in one go into a vector, after the caller has charged for them.
    /// `None` must leave the reader untouched.
    #[inline]
    #[doc(hidden)]
    fn vec_from_reader_uncharged<R: Read>(len: u32, reader: &mut R) -> Result<Option<Vec<Self>>> {
        let _ = (len, reader);
        Ok(None)
    }

    /// Reads an array in one go. `None` must leave the reader untouched.
    #[inline]
    #[doc(hidden)]
    fn array_from_reader_uncharged<R: Read, const N: usize>(
        reader: &mut R,
    ) -> Result<Option<[Self; N]>> {
        let _ = reader;
        Ok(None)
    }

    /// Whether deserializing this type always consumes zero bytes of input, as in
    /// [`BorshDeserialize`](crate::BorshDeserialize). Collections reject such element types.
    #[doc(hidden)]
    const ENCODES_TO_ZERO_BYTES: bool = false;
}

/// Bounded counterpart of [`EnumExt`](crate::de::EnumExt). Implemented for enums by
/// `#[derive(BorshDeserializeBounded)]`.
pub trait EnumExtBounded: BorshDeserializeBounded {
    /// Decodes the variant for an already read `tag`, charging `budget` like
    /// [`deserialize_bounded_alloc`](BorshDeserializeBounded::deserialize_bounded_alloc). Like
    /// [`EnumExt::deserialize_variant`](crate::de::EnumExt::deserialize_variant), it lets an
    /// impl check the tag before the fields are decoded.
    fn deserialize_variant_bounded_alloc<R: Read>(
        reader: &mut R,
        tag: u8,
        budget: &mut Budget,
    ) -> Result<Self>;
}

/// `<T as BorshDeserializeBounded>::ENCODES_TO_ZERO_BYTES`, read lazily like
/// [`encodes_to_zero_bytes_de`](crate::__private::encodes_to_zero_bytes_de).
const fn zero_bytes<T: BorshDeserializeBounded>() -> bool {
    T::ENCODES_TO_ZERO_BYTES
}

/// Charges `kept(n)`, the bytes the collection keeps, before reading any element.
fn decode_seq<T, R>(
    reader: &mut R,
    budget: &mut Budget,
    kept: impl FnOnce(usize) -> Option<usize>,
) -> Result<Vec<T>>
where
    T: BorshDeserializeBounded,
    R: Read,
{
    check_zst_bounded::<T>()?;

    let len = u32::deserialize_bounded_alloc(reader, budget)?;
    if len == 0 {
        return Ok(Vec::new());
    }
    let n = charge_seq::<T>(budget, len, kept)?;
    if let Some(vec) = T::vec_from_reader_uncharged(len, reader)? {
        return Ok(vec);
    }
    let mut result = Vec::with_capacity(super::hint::cautious::<T>(len));
    for _ in 0..len {
        push_capped(
            &mut result,
            T::deserialize_bounded_alloc(reader, budget)?,
            n,
        );
    }
    Ok(result)
}

/// Charges `kept(n)` for `len` values of `T`; returns `len` as a `usize`.
fn charge_seq<T>(
    budget: &mut Budget,
    len: u32,
    kept: impl FnOnce(usize) -> Option<usize>,
) -> Result<usize> {
    // Only fails on 16-bit targets.
    let n = usize::try_from(len).map_err(|_| budget.exceeded(usize::MAX))?;
    // A vector too large to allocate fails even when `kept(n)` fits.
    budget.charge_checked(size::vec::<T>(n).and_then(|_| kept(n)))?;
    Ok(n)
}

/// Grows like plain decoding but stops at `n`: a false length allocates no more than plain.
fn push_capped<T>(vec: &mut Vec<T>, value: T, n: usize) {
    if vec.len() == vec.capacity() {
        vec.reserve_exact(vec.capacity().min(n - vec.len()));
    }
    vec.push(value);
}

#[cfg(feature = "de_strict_order")]
fn check_strict_order<E>(
    items: &[E],
    mut cmp: impl FnMut(&E, &E) -> core::cmp::Ordering,
) -> Result<()> {
    for pair in items.windows(2) {
        if !cmp(&pair[0], &pair[1]).is_lt() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                super::ERROR_WRONG_ORDER_OF_KEYS,
            ));
        }
    }
    Ok(())
}

/// Only for types whose plain decoder never allocates.
macro_rules! impl_bounded_via_plain {
    ($($type:ty),+ $(,)?) => {
        $(
            impl $crate::de::BorshDeserializeBounded for $type {
                const ENCODES_TO_ZERO_BYTES: bool =
                    <$type as $crate::de::BorshDeserialize>::ENCODES_TO_ZERO_BYTES;

                #[inline]
                fn deserialize_bounded_alloc<R: $crate::io::Read>(
                    reader: &mut R,
                    _budget: &mut $crate::de::Budget,
                ) -> $crate::io::Result<Self> {
                    <$type as $crate::de::BorshDeserialize>::deserialize_reader(reader)
                }
            }
        )+
    };
}

impl_bounded_via_plain!(
    i8,
    i16,
    i32,
    i64,
    i128,
    u16,
    u32,
    u64,
    u128,
    isize,
    usize,
    f32,
    f64,
    bool,
    core::num::NonZeroI8,
    core::num::NonZeroI16,
    core::num::NonZeroI32,
    core::num::NonZeroI64,
    core::num::NonZeroI128,
    core::num::NonZeroU8,
    core::num::NonZeroU16,
    core::num::NonZeroU32,
    core::num::NonZeroU64,
    core::num::NonZeroU128,
    core::num::NonZeroUsize,
    (),
    core::ops::RangeFull,
    core::net::SocketAddr,
    core::net::IpAddr,
    core::net::SocketAddrV4,
    core::net::SocketAddrV6,
    core::net::Ipv4Addr,
    core::net::Ipv6Addr,
);

// After `impl_bounded_via_plain!`, which it uses.
#[cfg(any(
    feature = "ascii",
    feature = "bson",
    feature = "bytes",
    feature = "indexmap",
    feature = "uuid"
))]
mod ext;

impl BorshDeserializeBounded for u8 {
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, _budget: &mut Budget) -> Result<Self> {
        <u8 as BorshDeserialize>::deserialize_reader(reader)
    }

    #[inline]
    #[doc(hidden)]
    fn vec_from_reader_uncharged<R: Read>(len: u32, reader: &mut R) -> Result<Option<Vec<Self>>> {
        <u8 as BorshDeserialize>::vec_from_reader(len, reader)
    }

    #[inline]
    #[doc(hidden)]
    fn array_from_reader_uncharged<R: Read, const N: usize>(
        reader: &mut R,
    ) -> Result<Option<[Self; N]>> {
        <u8 as BorshDeserialize>::array_from_reader(reader)
    }
}

impl<T> BorshDeserializeBounded for Option<T>
where
    T: BorshDeserializeBounded,
{
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        let flag = u8::deserialize_bounded_alloc(reader, budget)?;
        if flag == 0 {
            Ok(None)
        } else if flag == 1 {
            Ok(Some(T::deserialize_bounded_alloc(reader, budget)?))
        } else {
            let msg = format!(
                "Invalid Option representation: {}. The first byte must be 0 or 1",
                flag
            );

            Err(Error::new(ErrorKind::InvalidData, msg))
        }
    }
}

impl<T, E> BorshDeserializeBounded for core::result::Result<T, E>
where
    T: BorshDeserializeBounded,
    E: BorshDeserializeBounded,
{
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        let flag = u8::deserialize_bounded_alloc(reader, budget)?;
        if flag == 0 {
            Ok(Err(E::deserialize_bounded_alloc(reader, budget)?))
        } else if flag == 1 {
            Ok(Ok(T::deserialize_bounded_alloc(reader, budget)?))
        } else {
            let msg = format!(
                "Invalid Result representation: {}. The first byte must be 0 or 1",
                flag
            );

            Err(Error::new(ErrorKind::InvalidData, msg))
        }
    }
}

impl BorshDeserializeBounded for String {
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        String::from_utf8(Vec::<u8>::deserialize_bounded_alloc(reader, budget)?).map_err(|err| {
            let msg = err.to_string();
            Error::new(ErrorKind::InvalidData, msg)
        })
    }
}
impl<T> BorshDeserializeBounded for Vec<T>
where
    T: BorshDeserializeBounded,
{
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        decode_seq(reader, budget, size::vec::<T>)
    }
}

impl<T> BorshDeserializeBounded for Cow<'_, T>
where
    T: ToOwned + ?Sized,
    T::Owned: BorshDeserializeBounded,
{
    const ENCODES_TO_ZERO_BYTES: bool = zero_bytes::<T::Owned>();

    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        Ok(Cow::Owned(
            BorshDeserializeBounded::deserialize_bounded_alloc(reader, budget)?,
        ))
    }
}

impl<T> BorshDeserializeBounded for VecDeque<T>
where
    T: BorshDeserializeBounded,
{
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        let vec = <Vec<T>>::deserialize_bounded_alloc(reader, budget)?;
        Ok(vec.into())
    }
}

impl<T> BorshDeserializeBounded for LinkedList<T>
where
    T: BorshDeserializeBounded,
{
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        let vec = decode_seq::<T, _>(reader, budget, size::linked_list::<T>)?;
        Ok(vec.into_iter().collect::<LinkedList<T>>())
    }
}

impl<T> BorshDeserializeBounded for BTreeSet<T>
where
    T: BorshDeserializeBounded + Ord,
{
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        let vec = decode_seq::<T, _>(reader, budget, size::btree::<T, ()>)?;

        #[cfg(feature = "de_strict_order")]
        check_strict_order(&vec, |a, b| a.cmp(b))?;

        Ok(vec.into_iter().collect::<BTreeSet<T>>())
    }
}

impl<K, V> BorshDeserializeBounded for BTreeMap<K, V>
where
    K: BorshDeserializeBounded + Ord,
    V: BorshDeserializeBounded,
{
    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        check_zst_bounded::<K>()?;
        let vec = decode_seq::<(K, V), _>(reader, budget, size::btree::<K, V>)?;

        #[cfg(feature = "de_strict_order")]
        check_strict_order(&vec, |(a, _), (b, _)| a.cmp(b))?;

        Ok(vec.into_iter().collect::<BTreeMap<K, V>>())
    }
}

impl<T, U> BorshDeserializeBounded for Box<T>
where
    U: Into<Box<T>> + Borrow<T>,
    T: ToOwned<Owned = U> + ?Sized,
    T::Owned: BorshDeserializeBounded,
{
    const ENCODES_TO_ZERO_BYTES: bool = <U as BorshDeserializeBounded>::ENCODES_TO_ZERO_BYTES;

    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        // Charge first so recursion pays as it goes. On stable Rust only sized types have thin
        // pointers; an unsized `T` reuses the buffer `T::Owned` charged.
        if size_of::<*const T>() == size_of::<*const ()>() {
            budget.charge_bytes(size_of::<U>())?;
        }
        Ok(T::Owned::deserialize_bounded_alloc(reader, budget)?.into())
    }
}

impl<T, const N: usize> BorshDeserializeBounded for [T; N]
where
    T: BorshDeserializeBounded,
{
    const ENCODES_TO_ZERO_BYTES: bool = N == 0 || zero_bytes::<T>();

    #[inline]
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        if let Some(arr) = T::array_from_reader_uncharged(reader)? {
            Ok(arr)
        } else {
            let mut result = ArrayDropGuard {
                buffer: unsafe { MaybeUninit::uninit().assume_init() },
                init_count: 0,
            };

            result.fill_buffer(|| T::deserialize_bounded_alloc(reader, budget))?;

            // SAFETY: `fill_buffer` returned `Ok`, so all `N` elements are initialized.
            Ok(unsafe { result.transmute_to_array() })
        }
    }
}

macro_rules! impl_tuple {
    ($($name:ident)+) => {
      impl<$($name),+> BorshDeserializeBounded for ($($name,)+)
      where $($name: BorshDeserializeBounded,)+
      {
        const ENCODES_TO_ZERO_BYTES: bool = $(zero_bytes::<$name>())&&+;

        #[inline]
        fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {

            Ok(($($name::deserialize_bounded_alloc(reader, budget)?,)+))
        }
      }
    };
}

impl_tuple!(T0);
impl_tuple!(T0 T1);
impl_tuple!(T0 T1 T2);
impl_tuple!(T0 T1 T2 T3);
impl_tuple!(T0 T1 T2 T3 T4);
impl_tuple!(T0 T1 T2 T3 T4 T5);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14 T15);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14 T15 T16);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14 T15 T16 T17);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14 T15 T16 T17 T18);
impl_tuple!(T0 T1 T2 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14 T15 T16 T17 T18 T19);

macro_rules! impl_range {
    ($type:ident, $make:expr, $($side:ident),*) => {
        impl<T: BorshDeserializeBounded> BorshDeserializeBounded for core::ops::$type<T> {
            const ENCODES_TO_ZERO_BYTES: bool = zero_bytes::<T>();

            #[inline]
            fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
                let ($($side,)*) = <_>::deserialize_bounded_alloc(reader, budget)?;
                Ok($make)
            }
        }
    };
}

impl_range!(Range, start..end, start, end);
impl_range!(RangeInclusive, start..=end, start, end);
impl_range!(RangeFrom, start.., start);
impl_range!(RangeTo, ..end, end);
impl_range!(RangeToInclusive, ..=end, end);

impl<T: ?Sized> BorshDeserializeBounded for PhantomData<T> {
    const ENCODES_TO_ZERO_BYTES: bool = true;

    fn deserialize_bounded_alloc<R: Read>(_: &mut R, _: &mut Budget) -> Result<Self> {
        Ok(PhantomData)
    }
}

impl<T> BorshDeserializeBounded for core::cell::Cell<T>
where
    T: BorshDeserializeBounded + Copy,
{
    const ENCODES_TO_ZERO_BYTES: bool = zero_bytes::<T>();

    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        <T as BorshDeserializeBounded>::deserialize_bounded_alloc(reader, budget)
            .map(core::cell::Cell::new)
    }
}

impl<T> BorshDeserializeBounded for core::cell::RefCell<T>
where
    T: BorshDeserializeBounded,
{
    const ENCODES_TO_ZERO_BYTES: bool = zero_bytes::<T>();

    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        <T as BorshDeserializeBounded>::deserialize_bounded_alloc(reader, budget)
            .map(core::cell::RefCell::new)
    }
}

/// Deserializes an object from a slice of bytes, charging `budget` as described on
/// [`BorshDeserializeBounded`](crate::BorshDeserializeBounded).
///
/// Charges `size_of::<T>()` first, before reading anything, then the allocations.
///
/// # Example
/// ```
/// use borsh::{from_slice_bounded, to_vec, Budget};
/// use core::mem::size_of;
///
/// let encoded = to_vec(&vec![1u64, 2, 3]).unwrap();
/// // The `Vec` itself, plus 24 bytes for three `u64`s.
/// let mut budget = Budget::from_bytes(size_of::<Vec<u64>>() + 24);
/// let decoded = from_slice_bounded::<Vec<u64>>(&encoded, &mut budget).unwrap();
/// assert_eq!(decoded, [1, 2, 3]);
/// ```
/// # Errors
/// Returns an error if the data is invalid or not fully consumed, and an error of kind
/// `OutOfMemory` (see [`LimitExceeded`](crate::error::LimitExceeded)) if it does not fit
/// `budget`.
pub fn from_slice_bounded<T: BorshDeserializeBounded>(v: &[u8], budget: &mut Budget) -> Result<T> {
    budget.charge_bytes(size_of::<T>())?;
    let mut v_mut = v;
    let object = T::deserialize_bounded_alloc(&mut v_mut, budget)?;
    if !v_mut.is_empty() {
        return Err(Error::new(ErrorKind::InvalidData, ERROR_NOT_ALL_BYTES_READ));
    }
    Ok(object)
}

/// Deserializes an object from a reader, charging `budget`; see [`from_slice_bounded`].
///
/// # Example
/// ```
/// use borsh::{from_reader_bounded, to_vec, Budget};
/// use core::mem::size_of;
///
/// let encoded = to_vec(&String::from("hello")).unwrap();
/// // The `String` itself, plus its 5 bytes.
/// let mut budget = Budget::from_bytes(size_of::<String>() + 5);
/// let decoded = from_reader_bounded::<_, String>(&mut encoded.as_slice(), &mut budget).unwrap();
/// assert_eq!(decoded, "hello");
/// ```
pub fn from_reader_bounded<R: Read, T: BorshDeserializeBounded>(
    reader: &mut R,
    budget: &mut Budget,
) -> Result<T> {
    budget.charge_bytes(size_of::<T>())?;
    let result = T::deserialize_bounded_alloc(reader, budget)?;
    // As in `from_reader`: end of input is `Ok(0)` or an `UnexpectedEof` error from the
    // reader itself, and other errors are returned as they are.
    let mut buf = [0u8; 1];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return Ok(result),
            Ok(_) => return Err(Error::new(ErrorKind::InvalidData, ERROR_NOT_ALL_BYTES_READ)),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(result),
            Err(e) => return Err(e),
        }
    }
}

#[test]
fn array_deserialization_doesnt_leak() {
    use core::sync::atomic::{AtomicUsize, Ordering};

    static DESERIALIZE_COUNT: AtomicUsize = AtomicUsize::new(0);
    static DROP_COUNT: AtomicUsize = AtomicUsize::new(0);

    #[allow(unused)]
    struct MyType(u8);
    impl BorshDeserializeBounded for MyType {
        fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
            let val = u8::deserialize_bounded_alloc(reader, budget)?;
            let v = DESERIALIZE_COUNT.fetch_add(1, Ordering::SeqCst);
            if v >= 7 {
                panic!("panic in deserialize");
            }
            Ok(MyType(val))
        }
    }
    impl Drop for MyType {
        fn drop(&mut self) {
            DROP_COUNT.fetch_add(1, Ordering::SeqCst);
        }
    }

    let budget = &mut Budget::from_bytes(0);
    assert!(<[MyType; 5]>::deserialize_bounded_alloc(&mut &[0u8; 3][..], budget).is_err());
    assert_eq!(DESERIALIZE_COUNT.load(Ordering::SeqCst), 3);
    assert_eq!(DROP_COUNT.load(Ordering::SeqCst), 3);

    assert!(<[MyType; 2]>::deserialize_bounded_alloc(&mut &[0u8; 2][..], budget).is_ok());
    assert_eq!(DESERIALIZE_COUNT.load(Ordering::SeqCst), 5);
    assert_eq!(DROP_COUNT.load(Ordering::SeqCst), 5);

    #[cfg(feature = "std")]
    {
        let result = std::panic::catch_unwind(|| {
            <[MyType; 3]>::deserialize_bounded_alloc(
                &mut &[0u8; 3][..],
                &mut Budget::from_bytes(0),
            )
            .unwrap();
        });
        assert!(result.is_err());
        assert_eq!(DESERIALIZE_COUNT.load(Ordering::SeqCst), 8);
        assert_eq!(DROP_COUNT.load(Ordering::SeqCst), 7);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    pub(super) fn assert_exceeded(
        result: Result<()>,
        limit: usize,
        requested: usize,
        remaining: usize,
    ) {
        let err = result.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::OutOfMemory);
        let expected = LimitExceeded {
            limit,
            requested,
            remaining,
        };
        #[cfg(feature = "std")]
        assert_eq!(LimitExceeded::from_io_error(&err), Some(&expected));
        #[cfg(not(feature = "std"))]
        assert_eq!(err.to_string(), expected.to_string());
    }

    #[test]
    fn entry_points_charge_the_budget_they_are_given() {
        let input = [3, 0, 0, 0, 1, 2, 3, 0];
        let (exact, trailing) = (&input[..7], &input[..]);
        // Every call charges `root` first.
        let root = size_of::<Vec<u8>>();
        let limit = 20 + 5 * root;
        let mut budget = Budget::from_bytes(limit);
        assert_eq!(
            from_slice_bounded::<Vec<u8>>(exact, &mut budget).unwrap(),
            [1, 2, 3]
        );
        assert_eq!(
            from_reader_bounded::<_, Vec<u8>>(&mut &exact[..], &mut budget).unwrap(),
            [1, 2, 3]
        );
        assert_eq!(budget.used_bytes(), 2 * (root + 3));
        // Each call still rejects trailing bytes, and keeps the charge made before.
        let err = from_slice_bounded::<Vec<u8>>(trailing, &mut budget).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        let err = from_reader_bounded::<_, Vec<u8>>(&mut &trailing[..], &mut budget).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        assert_eq!(budget.used_bytes(), 4 * (root + 3));
        let claims_100 = 100u32.to_le_bytes();
        let result = from_slice_bounded::<Vec<u8>>(&claims_100, &mut budget);
        assert_exceeded(result.map(drop), limit, 100, 8);
        assert_eq!(budget.used_bytes(), 4 * (root + 3) + root);
    }

    #[test]
    fn trait_methods_match_the_entry_points() {
        type Outcome = (core::result::Result<Vec<u8>, (ErrorKind, String)>, usize);
        fn run(decode: impl FnOnce(&mut Budget) -> Result<Vec<u8>>) -> Outcome {
            let mut budget = Budget::from_bytes(size_of::<Vec<u8>>() + 10);
            let result = decode(&mut budget).map_err(|err| (err.kind(), err.to_string()));
            (result, budget.used_bytes())
        }
        let input = [3, 0, 0, 0, 1, 2, 3, 0];
        let claims_100 = 100u32.to_le_bytes();
        // Exact input, trailing bytes, and a length over the limit.
        for input in [&input[..7], &input[..], &claims_100[..]] {
            assert_eq!(
                run(|budget| Vec::<u8>::try_from_slice_bounded(input, budget)),
                run(|budget| from_slice_bounded::<Vec<u8>>(input, budget))
            );
            assert_eq!(
                run(|budget| Vec::<u8>::try_from_reader_bounded(&mut &input[..], budget)),
                run(|budget| from_reader_bounded::<_, Vec<u8>>(&mut &input[..], budget))
            );
        }
    }

    #[test]
    fn vectors_end_at_their_charged_capacity() {
        fn encoded(len: usize, element_size: usize) -> Vec<u8> {
            let mut input = Vec::from((len as u32).to_le_bytes());
            input.resize(4 + len * element_size, 7);
            input
        }
        // Past the cautious start of 512 `u64`s, and past two 1 MiB steps of bytes.
        let mut budget = Budget::from_bytes(usize::MAX);
        let numbers = from_slice_bounded::<Vec<u64>>(&encoded(1000, 8), &mut budget).unwrap();
        assert_eq!((numbers.len(), numbers.capacity()), (1000, 1000));
        assert_eq!(budget.used_bytes(), size_of::<Vec<u64>>() + 8000);

        let len = 2 * 1024 * 1024 + 1;
        let mut budget = Budget::from_bytes(usize::MAX);
        let bytes = from_slice_bounded::<Vec<u8>>(&encoded(len, 1), &mut budget).unwrap();
        assert_eq!((bytes.len(), bytes.capacity()), (len, len));
        assert_eq!(budget.used_bytes(), size_of::<Vec<u8>>() + len);
    }

    #[test]
    fn root_charge_fails_before_anything_is_read() {
        let root = size_of::<Vec<u8>>();
        let input = [3, 0, 0, 0, 1, 2, 3];
        let mut reader = &input[..];
        let result =
            from_reader_bounded::<_, Vec<u8>>(&mut reader, &mut Budget::from_bytes(root - 1));
        assert_exceeded(result.map(drop), root - 1, root, root - 1);
        assert_eq!(reader.len(), input.len());
        // The limit error wins over malformed input.
        let result = from_slice_bounded::<Vec<u8>>(&[], &mut Budget::from_bytes(root - 1));
        assert_exceeded(result.map(drop), root - 1, root, root - 1);
    }
}
