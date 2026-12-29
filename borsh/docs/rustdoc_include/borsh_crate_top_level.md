# Crate features

### Ecosystem features

* **std** -
  When enabled, `borsh` uses the standard library. Disabling this feature will
  result in building the crate in `no_std` environment.

  To carter such builds, Borsh offers [`io`] module which includes a items which
  are used in [`BorshSerialize`] and [`BorshDeserialize`] traits.  Most notably
  `io::Read`, `io::Write` and `io::Result`.

  When **std** feature is enabled, those items are re-exports of corresponding
  `std::io` items.  Otherwise they are borsh-specific types which mimic
  behaviour of corresponding standard types.

### Default features

* **std** - enabled by default.

### Other features

* **derive** -
  Gates derive macros of [BorshSerialize] and
  [BorshDeserialize] traits.
* **unstable__schema** -
  Gates [BorshSchema] trait and its derive macro.
  Gates [schema] module.
  This feature requires **derive** to be enabled too.
* **unstable__bounded** -
  Gates `BorshDeserializeBounded` trait and the `from_slice_bounded`/`from_reader_bounded`
  functions, which decode untrusted input with a memory limit.
  Its derive macro requires **derive** to be enabled too.
  Without it, the derives reject the bounded `#[borsh(...)]` keys.
* **rc** -
  Gates implementation of [BorshSerialize] and [BorshDeserialize]
  for [`Rc<T>`](std::rc::Rc)/[`Arc<T>`](std::sync::Arc) respectively.
  In `no_std` setting `Rc`/`Arc` are pulled from `alloc` crate.
  Serializing and deserializing these types
  does not preserve identity and may result in multiple copies of the same data.
  Be sure that this is what you want before enabling this feature.
* **hashbrown** -
  Pulls in [HashMap](std::collections::HashMap)/[HashSet](std::collections::HashSet) when no `std` is available.
  This feature is set to be mutually exclusive with **std** feature.
* **bytes** -
  Gates implementation of [BorshSerialize], [BorshDeserialize], [BorshSchema]
  for [Bytes](https://docs.rs/bytes/1.5.0/bytes/struct.Bytes.html) and [BytesMut](https://docs.rs/bytes/1.5.0/bytes/struct.BytesMut.html).
  In `no_std` builds this keeps `bytes` in `no_std` mode; when **std** is enabled,
  `bytes/std` is enabled as well.
* **bson** -
  Gates implementation of [BorshSerialize] and [BorshDeserialize]
  for [ObjectId](https://docs.rs/bson/2.9.0/bson/oid/struct.ObjectId.html).
* **indexmap** -
  Gates implementation of [BorshSerialize] and [BorshDeserialize]
  for [indexmap::IndexMap](https://docs.rs/indexmap/2.8.0/indexmap/map/struct.IndexMap.html) and [IndexSet](https://docs.rs/indexmap/2.8.0/indexmap/set/struct.IndexSet.html).

  Unlike the other map/set implementations, these are serialized in insertion
  (iteration) order, which is restored on deserialization. Their encoding is
  therefore **not canonical**: two `IndexMap`s/`IndexSet`s which are equal with
  respect to [PartialEq] (which ignores order) serialize to different bytes if
  their entries were inserted in a different order. Sort them first
  (`sort_keys`/`sort`), or use a [BTreeMap](std::collections::BTreeMap)/[BTreeSet](std::collections::BTreeSet),
  if the serialized bytes are hashed, signed or compared.
* **ascii** -
  Gates implementation of [BorshSerialize], [BorshDeserialize], [BorshSchema] for
  types from [ascii](https://docs.rs/ascii/1.1.0/ascii/) crate.
* **de_strict_order** -
  Enables check that keys, parsed during deserialization of
  [HashMap](std::collections::HashMap)/[HashSet](std::collections::HashSet) and
  [BTreeSet](std::collections::BTreeSet)/[BTreeMap](std::collections::BTreeMap)
  are encountered in ascending order with respect to [PartialOrd] for hash collections,
  and [Ord] for btree ones. Deserialization emits error otherwise.

  If this feature is not enabled, it is possible that two different byte slices could deserialize into the same `HashMap`/`HashSet` object.

  When combined with **indexmap**, this feature also makes deserialization of
  `IndexMap`/`IndexSet` reject input containing duplicate keys. Their key order is
  not checked, as insertion order is part of their value (see **indexmap** above),
  so different byte slices can still deserialize into `IndexMap`s/`IndexSet`s which are
  equal with respect to [PartialEq].

### Config aliases

* **hash_collections** -
  This is a feature alias, set up in `build.rs` to be equivalent to (**std** OR **hashbrown**).
  Gates implementation of [BorshSerialize], [BorshDeserialize]
  and [BorshSchema]
  for [HashMap](std::collections::HashMap)/[HashSet](std::collections::HashSet).

# Lossy encodings

* [`SocketAddrV6`](core::net::SocketAddrV6) (and the `V6` variant of
  [`SocketAddr`](core::net::SocketAddr)) is encoded as address octets and port only.
  `flowinfo` and `scope_id` are dropped on serialization and decode as `0`, so a value such as
  the link-local `[fe80::1%2]:8080` does not round-trip. Serialize those fields separately if
  they matter to you.

# Collections of zero-sized types

Collections with a length prefix, such as `Vec`, `VecDeque`, `LinkedList`, `BTreeMap`,
`BTreeSet`, `HashMap`, `HashSet` and the `indexmap` types, return an error
([`ERROR_ZST_FORBIDDEN`](crate::error::ERROR_ZST_FORBIDDEN)) when their element or key type
is zero-sized or is known to Borsh to encode to zero bytes, for example `Vec<()>` or
`Vec<Box<()>>`. This happens on serialization as well as on deserialization.

Borsh knows this for its own implementations (such as `Box<()>`) and for derived structs whose
encoded fields all encode to zero bytes. A hand-written implementation for a type that is not
zero-sized, such as `struct Empty(Box<()>)` that writes and reads no bytes, is not detected, so
collections of it are accepted.

Deserialization rejects them because such an element takes up no bytes in the input: a 4-byte length
prefix of `u32::MAX` would make the reader build about 4 billion elements without consuming any
more input, which makes an easy denial-of-service.

Serialization rejects them too, even though writing them is harmless on its own. Borsh is designed
for round trips, where a value of type `A` is serialized and later deserialized back into `A`.
Failing at serialization time reports the problem when the data is written, instead of producing
bytes that can never be read back as the same type.

Fixed-size arrays such as `[(); 3]` are not affected, because their length is part of the type and
is not encoded.

# Shortcuts

Following pages are highlighted here just to give reader a chance at learning that
they exist.  

- [Derive Macro `BorshSerialize`](macro@crate::BorshSerialize)
- [Derive Macro `BorshDeserialize`](macro@crate::BorshDeserialize)
- [Derive Macro `BorshSchema`](macro@crate::BorshSchema)

