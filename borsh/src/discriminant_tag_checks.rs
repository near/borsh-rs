//! Compile-fail checks that every derive rejects a `#[borsh(use_discriminant = true)]` tag
//! outside `0..=255` that would only fit in a `u8` if it were evaluated in `u8` instead of the
//! enum's repr type: one for the `< 0` bound and one for the `> 255` bound.
//! Built only for doctests.

/// `!0` is -1 in `isize`, but 255 if evaluated in `u8`.
///
/// ```compile_fail,E0080
/// use borsh::BorshSerialize;
///
/// #[derive(BorshSerialize)]
/// #[borsh(use_discriminant = true)]
/// enum X {
///     A = !0,
///     B,
/// }
/// ```
#[cfg(feature = "derive")]
pub struct SerializeNegative;

/// `16 << 4` is 256 in `isize`, but 0 if evaluated in `u8`.
///
/// ```compile_fail,E0080
/// use borsh::BorshSerialize;
///
/// #[derive(BorshSerialize)]
/// #[borsh(use_discriminant = true)]
/// enum X {
///     A,
///     B = 16 << 4,
/// }
/// ```
#[cfg(feature = "derive")]
pub struct SerializeAboveU8;

/// `!0` is -1 in `isize`, but 255 if evaluated in `u8`.
///
/// ```compile_fail,E0080
/// use borsh::BorshDeserialize;
///
/// #[derive(BorshDeserialize)]
/// #[borsh(use_discriminant = true)]
/// enum X {
///     A = !0,
///     B,
/// }
/// ```
#[cfg(feature = "derive")]
pub struct DeserializeNegative;

/// `16 << 4` is 256 in `isize`, but 0 if evaluated in `u8`.
///
/// ```compile_fail,E0080
/// use borsh::BorshDeserialize;
///
/// #[derive(BorshDeserialize)]
/// #[borsh(use_discriminant = true)]
/// enum X {
///     A,
///     B = 16 << 4,
/// }
/// ```
#[cfg(feature = "derive")]
pub struct DeserializeAboveU8;

/// `!0` is -1 in `isize`, but 255 if evaluated in `u8`.
///
/// ```compile_fail,E0080
/// use borsh::BorshDeserializeBounded;
///
/// #[derive(BorshDeserializeBounded)]
/// #[borsh(use_discriminant = true)]
/// enum X {
///     A = !0,
///     B,
/// }
/// ```
#[cfg(all(feature = "derive", feature = "unstable__bounded"))]
pub struct DeserializeBoundedNegative;

/// `16 << 4` is 256 in `isize`, but 0 if evaluated in `u8`.
///
/// ```compile_fail,E0080
/// use borsh::BorshDeserializeBounded;
///
/// #[derive(BorshDeserializeBounded)]
/// #[borsh(use_discriminant = true)]
/// enum X {
///     A,
///     B = 16 << 4,
/// }
/// ```
#[cfg(all(feature = "derive", feature = "unstable__bounded"))]
pub struct DeserializeBoundedAboveU8;

/// `!0` is -1 in `isize`, but 255 if evaluated in `u8`.
///
/// ```compile_fail,E0080
/// use borsh::BorshSchema;
///
/// #[derive(BorshSchema)]
/// #[borsh(use_discriminant = true)]
/// enum X {
///     A = !0,
///     B,
/// }
/// ```
#[cfg(feature = "unstable__schema")]
pub struct SchemaNegative;

/// `16 << 4` is 256 in `isize`, but 0 if evaluated in `u8`.
///
/// ```compile_fail,E0080
/// use borsh::BorshSchema;
///
/// #[derive(BorshSchema)]
/// #[borsh(use_discriminant = true)]
/// enum X {
///     A,
///     B = 16 << 4,
/// }
/// ```
#[cfg(feature = "unstable__schema")]
pub struct SchemaAboveU8;
