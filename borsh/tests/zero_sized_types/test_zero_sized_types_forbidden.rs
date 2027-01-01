use alloc::{borrow::Cow, boxed::Box, string::ToString, vec, vec::Vec};

use crate::common_macro::assert_bounded_parity;

#[cfg(feature = "std")]
use std::collections::{HashMap, HashSet};

#[cfg(feature = "hashbrown")]
use hashbrown::{HashMap, HashSet};

use alloc::collections::{BTreeMap, BTreeSet, LinkedList, VecDeque};

use borsh::from_slice;
use borsh::to_vec;
use borsh::BorshDeserialize;
use borsh::BorshSerialize;

use borsh::error::ERROR_ZST_FORBIDDEN;
#[derive(BorshDeserialize, BorshSerialize, PartialEq, Debug, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "unstable__bounded", derive(borsh::BorshDeserializeBounded))]
struct A();

#[test]
fn test_deserialize_vec_of_zst() {
    let v = [0u8, 0u8, 0u8, 64u8];
    let res = from_slice::<Vec<A>>(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
    assert_bounded_parity::<Vec<A>>(&v);
}

#[test]
fn test_serialize_vec_of_zst() {
    let v = vec![A()];
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_serialize_vec_of_unit_type() {
    let v = vec![(), (), ()];
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_serialize_vec_of_vec_of_unit_type() {
    let v: Vec<Vec<()>> = vec![vec![(), (), ()]];
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_serialize_slice_of_zst() {
    let v = [A(), A()];
    let res = to_vec(&v[..]);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_serialize_slice_of_unit_type() {
    let v = [(); 5];
    let res = to_vec(&v[..]);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_serialize_empty_slice_of_unit_type() {
    let v: &[()] = &[];
    let res = to_vec(v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_serialize_boxed_slice_of_unit_type() {
    let v: Box<[()]> = vec![(), (), ()].into_boxed_slice();
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_serialize_slice_of_boxed_unit_type() {
    // `Box<()>` is pointer-sized in memory but encodes to zero bytes.
    let v = [Box::new(()), Box::new(())];
    let res = to_vec(&v[..]);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[cfg(feature = "rc")]
#[test]
fn test_serialize_rc_and_arc_slice_of_unit_type() {
    // `Rc<[T]>` and `Arc<[T]>` forward to the `[T]` impl.
    let rc: alloc::rc::Rc<[()]> = vec![(), ()].into();
    assert_eq!(to_vec(&rc).unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
    let arc: alloc::sync::Arc<[()]> = vec![(), ()].into();
    assert_eq!(to_vec(&arc).unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_serialize_cow_slice_of_unit_type() {
    let v: Cow<'_, [()]> = Cow::Borrowed(&[(), (), ()]);
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_deserialize_vec_deque_of_zst() {
    let v = [0u8, 0u8, 0u8, 64u8];
    let res = from_slice::<VecDeque<A>>(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
    assert_bounded_parity::<VecDeque<A>>(&v);
}

#[test]
fn test_serialize_vec_deque_of_zst() {
    let v: VecDeque<A> = vec![A()].into();
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_deserialize_linked_list_of_zst() {
    let v = [0u8, 0u8, 0u8, 64u8];
    let res = from_slice::<LinkedList<A>>(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
    assert_bounded_parity::<LinkedList<A>>(&v);
}

#[test]
fn test_serialize_linked_list_of_zst() {
    let v: LinkedList<A> = vec![A()].into_iter().collect();
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_deserialize_btreeset_of_zst() {
    let v = [0u8, 0u8, 0u8, 64u8];
    let res = from_slice::<BTreeSet<A>>(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
    assert_bounded_parity::<BTreeSet<A>>(&v);
}

#[test]
fn test_serialize_btreeset_of_zst() {
    let v: BTreeSet<A> = vec![A()].into_iter().collect();
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[cfg(hash_collections)]
#[test]
fn test_deserialize_hashset_of_zst() {
    let v = [0u8, 0u8, 0u8, 64u8];
    let res = from_slice::<HashSet<A>>(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
    assert_bounded_parity::<HashSet<A>>(&v);
}

#[cfg(hash_collections)]
#[test]
fn test_serialize_hashset_of_zst() {
    let v: HashSet<A> = vec![A()].into_iter().collect();
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[test]
fn test_deserialize_btreemap_of_zst() {
    let v = [0u8, 0u8, 0u8, 64u8];
    let res = from_slice::<BTreeMap<A, u64>>(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
    assert_bounded_parity::<BTreeMap<A, u64>>(&v);
}

#[test]
fn test_serialize_btreemap_of_zst() {
    let v: BTreeMap<A, u64> = vec![(A(), 42u64)].into_iter().collect();
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[cfg(hash_collections)]
#[test]
fn test_deserialize_hashmap_of_zst() {
    let v = [0u8, 0u8, 0u8, 64u8];
    let res = from_slice::<HashMap<A, u64>>(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
    assert_bounded_parity::<HashMap<A, u64>>(&v);
}

#[cfg(hash_collections)]
#[test]
fn test_serialize_hashmap_of_zst() {
    let v: HashMap<A, u64> = vec![(A(), 42u64)].into_iter().collect();
    let res = to_vec(&v);
    assert_eq!(res.unwrap_err().to_string(), ERROR_ZST_FORBIDDEN);
}

#[derive(BorshDeserialize, BorshSerialize, PartialEq, Debug)]
#[cfg_attr(feature = "unstable__bounded", derive(borsh::BorshDeserializeBounded))]
struct B(u32);
#[test]
fn test_deserialize_non_zst() {
    let v = [1, 0, 0, 0, 64, 0, 0, 0];
    let res = Vec::<B>::try_from_slice(&v);
    assert!(res.is_ok());
    assert_bounded_parity::<Vec<B>>(&v);
}

#[test]
fn test_serialize_non_zst() {
    let v = vec![B(1)];
    let res = to_vec(&v);
    assert!(res.is_ok());
}

#[test]
fn test_serialize_slice_of_non_zst() {
    let v = [B(1), B(2)];
    let res = to_vec(&v[..]);
    assert_eq!(res.unwrap(), vec![2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
}
