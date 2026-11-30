use alloc::{boxed::Box, string::ToString, vec, vec::Vec};
use core::mem::size_of;

use borsh::de::Budget;
use borsh::io::{Read, Result};
use borsh::{from_reader_bounded, from_slice_bounded, to_vec, BorshDeserializeBounded};

use crate::common_macro::{assert_bounded_parity, limit_exceeded};

#[test]
fn test_box_parity() {
    assert_bounded_parity::<Box<u64>>(&to_vec(&Box::new(7u64)).unwrap());
    assert_bounded_parity::<Box<str>>(&to_vec(&Box::<str>::from("borsh")).unwrap());
    assert_bounded_parity::<Box<[u64]>>(&to_vec(&Box::<[u64]>::from(&[1, 2, 3][..])).unwrap());
    assert_bounded_parity::<Box<Vec<u64>>>(&to_vec(&Box::new(vec![1u64, 2, 3])).unwrap());
    assert_bounded_parity::<Vec<Box<u64>>>(&to_vec(&vec![Box::new(1u64), Box::new(2)]).unwrap());
}

#[test]
fn test_vec_of_boxed_units_fails_like_plain_decoding() {
    // `Box<()>` encodes to zero bytes, so the collection is rejected before its length is read.
    let input = [0, 0, 0, 8, 1, 2, 3];
    let mut reader = &input[..];
    let err = from_reader_bounded::<_, Vec<Box<()>>>(&mut reader, &mut Budget::from_bytes(64))
        .unwrap_err();
    let plain = borsh::from_slice::<Vec<Box<()>>>(&input).unwrap_err();
    assert_eq!(
        (err.kind(), err.to_string()),
        (plain.kind(), plain.to_string())
    );
    assert_eq!(reader.len(), input.len());
}

#[allow(unused)]
#[derive(Clone)]
enum Chain {
    End,
    Link(Box<Chain>),
}

impl BorshDeserializeBounded for Chain {
    fn deserialize_bounded_alloc<R: Read>(reader: &mut R, budget: &mut Budget) -> Result<Self> {
        match u8::deserialize_bounded_alloc(reader, budget)? {
            0 => Ok(Chain::End),
            _ => Ok(Chain::Link(Box::deserialize_bounded_alloc(reader, budget)?)),
        }
    }
}

#[test]
fn test_deep_box_chain_fails_on_the_way_down() {
    let limit = 10 * size_of::<Chain>();
    let input = vec![1u8; 1_000_000];
    let err = from_slice_bounded::<Chain>(&input, &mut Budget::from_bytes(limit))
        .err()
        .expect("the chain never ends");
    // The root and 9 boxes fit.
    assert_eq!(limit_exceeded(&err), Some((limit, size_of::<Chain>(), 0)));
}

#[cfg(feature = "std")]
#[test]
fn test_deep_box_chain_hits_the_recursion_limit() {
    let input = vec![1u8; 1_000_000];
    let err = from_slice_bounded::<Chain>(&input, &mut Budget::from_bytes(usize::MAX))
        .err()
        .expect("the chain never ends");
    assert_eq!(err.to_string(), "Recursion limit exceeded");
}

#[cfg(feature = "std")]
#[test]
fn test_recursion_limit_matches_plain_decoding() {
    use borsh::de::with_recursion_limit;
    use borsh::BorshDeserialize;

    fn both<T: BorshDeserialize + BorshDeserializeBounded>(
        input: &[u8],
        limit: usize,
    ) -> [core::result::Result<(), alloc::string::String>; 2] {
        let plain = with_recursion_limit(limit, || borsh::from_slice::<T>(input));
        let bounded = with_recursion_limit(limit, || {
            from_slice_bounded::<T>(input, &mut Budget::from_bytes(usize::MAX))
        });
        [plain, bounded].map(|result| result.map(drop).map_err(|err| err.to_string()))
    }
    let exceeded = Err("Recursion limit exceeded".to_string());

    // Every `Box` is a level.
    let three = to_vec(&Box::new(Box::new(Box::new(7u8)))).unwrap();
    assert_eq!(both::<Box<Box<Box<u8>>>>(&three, 3), [Ok(()), Ok(())]);
    assert_eq!(
        both::<Box<Box<Box<u8>>>>(&three, 2),
        [exceeded.clone(), exceeded.clone()]
    );
    // So is every non-empty `Vec`, also one decoded in one go.
    let nested = to_vec(&vec![vec![1u8, 2], vec![]]).unwrap();
    assert_eq!(both::<Vec<Vec<u8>>>(&nested, 2), [Ok(()), Ok(())]);
    assert_eq!(
        both::<Vec<Vec<u8>>>(&nested, 1),
        [exceeded.clone(), exceeded.clone()]
    );
    // Collections and pointers with their own bounded impls count like their plain twins.
    {
        use alloc::collections::{BTreeMap, LinkedList, VecDeque};

        type Maps = BTreeMap<u8, BTreeMap<u8, u8>>;
        let maps = to_vec(&Maps::from([(1, BTreeMap::from([(2, 3)]))])).unwrap();
        assert_eq!(both::<Maps>(&maps, 2), [Ok(()), Ok(())]);
        assert_eq!(both::<Maps>(&maps, 1), [exceeded.clone(), exceeded.clone()]);

        type Lists = LinkedList<VecDeque<u8>>;
        let lists = to_vec(&Lists::from([VecDeque::from([1])])).unwrap();
        assert_eq!(both::<Lists>(&lists, 2), [Ok(()), Ok(())]);
        assert_eq!(both::<Lists>(&lists, 1), [exceeded.clone(), exceeded.clone()]);

        #[cfg(feature = "rc")]
        {
            type Pointers = alloc::rc::Rc<alloc::sync::Arc<u8>>;
            let pointers = to_vec(&Pointers::new(alloc::sync::Arc::new(7))).unwrap();
            assert_eq!(both::<Pointers>(&pointers, 2), [Ok(()), Ok(())]);
            assert_eq!(
                both::<Pointers>(&pointers, 1),
                [exceeded.clone(), exceeded.clone()]
            );
        }
    }
    let empty = to_vec(&Vec::<u64>::new()).unwrap();
    assert_eq!(both::<Vec<u64>>(&empty, 0), [Ok(()), Ok(())]);
    let numbers = to_vec(&vec![1u64]).unwrap();
    assert_eq!(both::<Vec<u64>>(&numbers, 0), [exceeded.clone(), exceeded]);
}
