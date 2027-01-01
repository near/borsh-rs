#![cfg_attr(not(feature = "std"), no_std)]
#![doc = include_str!("../docs/rustdoc_include/borsh_crate_top_level.md")]
#![cfg_attr(
    feature = "unstable__bounded",
    doc = include_str!("../docs/rustdoc_include/borsh_crate_bounded.md")
)]

#[cfg(not(feature = "std"))]
extern crate alloc;

#[doc = include_str!("../docs/rustdoc_include/borsh_schema.md")]
#[cfg(feature = "unstable__schema")]
pub use borsh_derive::BorshSchema;

#[doc = include_str!("../docs/rustdoc_include/borsh_deserialize.md")]
#[cfg(feature = "derive")]
pub use borsh_derive::BorshDeserialize;

#[doc = include_str!("../docs/rustdoc_include/borsh_deserialize_bounded.md")]
#[cfg(all(feature = "derive", feature = "unstable__bounded"))]
pub use borsh_derive::BorshDeserializeBounded;

#[doc = include_str!("../docs/rustdoc_include/borsh_serialize.md")]
#[cfg(feature = "derive")]
pub use borsh_derive::BorshSerialize;

pub mod de;

// See `hash_collections` alias definition in build.rs
/// Module is available if borsh is built with `features = ["unstable__schema"]`.
#[cfg(feature = "unstable__schema")]
pub mod schema;
#[cfg(feature = "unstable__schema")]
pub(crate) mod schema_helpers;
pub mod ser;

pub use de::BorshDeserialize;
pub use de::{from_reader, from_slice};
#[cfg(feature = "unstable__bounded")]
pub use de::{from_reader_bounded, from_slice_bounded, BorshDeserializeBounded, Budget};
#[cfg(feature = "unstable__schema")]
pub use schema::BorshSchema;
#[cfg(feature = "unstable__schema")]
pub use schema_helpers::{
    max_serialized_size, schema_container_of, try_from_slice_with_schema, try_to_vec_with_schema,
};
pub use ser::helpers::{object_length, to_vec, to_writer};
pub use ser::BorshSerialize;
pub mod error;

#[cfg(doctest)]
mod discriminant_tag_checks;

#[cfg(all(feature = "std", feature = "hashbrown"))]
compile_error!("feature \"std\" and feature \"hashbrown\" don't make sense at the same time");

#[cfg(feature = "std")]
use std::io as io_impl;
#[cfg(not(feature = "std"))]
mod nostd_io;
#[cfg(not(feature = "std"))]
use nostd_io as io_impl;

/// Subset of `std::io` which is used as part of borsh public API.
///
/// When crate is built with `std` feature disabled (it’s enabled by default),
/// the exported types are custom borsh types which try to mimic behaviour of
/// corresponding standard types usually offering subset of features.
pub mod io {
    pub use super::io_impl::{Error, ErrorKind, Read, Result, Write};
}

#[doc(hidden)]
pub mod __private {
    // NOTE: forwarding `ENCODES_TO_ZERO_BYTES` through a `const fn` call, instead of reading
    // the inner constant directly, defers the read until the constant is evaluated. Then
    // `N == 0 || ...` and `... && ...` short-circuit. A recursive type with finite values
    // recurses through a type that doesn't forward the constant (`Option`, `Vec`, an enum) or
    // through an empty array, such as `struct A([Box<A>; 0], u8)`, so its constant isn't cyclic.
    //
    // A type that always contains itself, such as `struct B(Box<B>, u8)`, has no finite
    // encoding, and its constant can be cyclic: a collection of it then fails to build with
    // E0391 where the collection is (de)serialized. Derived structs read fields in declaration
    // order and stop at the first one that encodes bytes, so `struct C(u8, Box<C>)` does
    // build, but a collection of it can only be empty.

    /// `<T as BorshDeserialize>::ENCODES_TO_ZERO_BYTES`, read lazily
    pub const fn encodes_to_zero_bytes_de<T: crate::BorshDeserialize>() -> bool {
        T::ENCODES_TO_ZERO_BYTES
    }

    /// `<T as BorshSerialize>::ENCODES_TO_ZERO_BYTES`, read lazily
    pub const fn encodes_to_zero_bytes_ser<T: crate::BorshSerialize + ?Sized>() -> bool {
        T::ENCODES_TO_ZERO_BYTES
    }

    /// `ENCODES_TO_ZERO_BYTES` of a field's type, read lazily; the derives pass an accessor of
    /// the field, `|s: &Self| addr_of!(s.field)`, so that they don't have to paste the field's type
    pub const fn field_encodes_to_zero_bytes_de<S: ?Sized, T: crate::BorshDeserialize>(
        _field: fn(&S) -> *const T,
    ) -> bool {
        T::ENCODES_TO_ZERO_BYTES
    }

    /// `ENCODES_TO_ZERO_BYTES` of a field's type, read lazily; the derives pass an accessor of
    /// the field, `|s: &Self| addr_of!(s.field)`, so that they don't have to paste the field's type
    pub const fn field_encodes_to_zero_bytes_ser<S: ?Sized, T: crate::BorshSerialize + ?Sized>(
        _field: fn(&S) -> *const T,
    ) -> bool {
        T::ENCODES_TO_ZERO_BYTES
    }

    /// Bounded twin of `field_encodes_to_zero_bytes_de`
    #[cfg(feature = "unstable__bounded")]
    pub const fn field_encodes_to_zero_bytes_bounded<
        S: ?Sized,
        T: crate::BorshDeserializeBounded,
    >(
        _field: fn(&S) -> *const T,
    ) -> bool {
        T::ENCODES_TO_ZERO_BYTES
    }

    /// A facade around all the types we need from the `std`, and `alloc`
    /// crates. This avoids elaborate import wrangling having to happen in every
    /// module.
    #[cfg(feature = "std")]
    pub mod maybestd {
        pub use std::{borrow, boxed, collections, format, string, vec};

        #[cfg(feature = "rc")]
        pub use std::{rc, sync};
    }
    #[cfg(not(feature = "std"))]
    pub mod maybestd {
        pub use alloc::{borrow, boxed, format, string, vec};

        #[cfg(feature = "rc")]
        pub use alloc::{rc, sync};

        pub mod collections {
            pub use alloc::collections::{btree_map, BTreeMap, BTreeSet, LinkedList, VecDeque};
            #[cfg(feature = "hashbrown")]
            pub use hashbrown::*;
        }
    }
}
