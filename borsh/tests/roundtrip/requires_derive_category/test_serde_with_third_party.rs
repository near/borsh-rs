use alloc::{
    collections::BTreeMap,
    string::{String, ToString},
};
use borsh::{from_slice, to_vec, BorshDeserialize, BorshSerialize};

use crate::common_macro::assert_bounded_parity;

#[derive(Debug, PartialEq, Eq)]
struct ThirdParty<K, V>(pub BTreeMap<K, V>);

mod third_party_impl {
    use super::ThirdParty;

    pub(super) fn serialize_third_party<
        K: borsh::ser::BorshSerialize,
        V: borsh::ser::BorshSerialize,
        W: borsh::io::Write,
    >(
        obj: &ThirdParty<K, V>,
        writer: &mut W,
    ) -> ::core::result::Result<(), borsh::io::Error> {
        borsh::BorshSerialize::serialize(&obj.0, writer)?;
        Ok(())
    }

    pub(super) fn deserialize_third_party<
        R: borsh::io::Read,
        K: borsh::de::BorshDeserialize + Ord,
        V: borsh::de::BorshDeserialize,
    >(
        reader: &mut R,
    ) -> ::core::result::Result<ThirdParty<K, V>, borsh::io::Error> {
        Ok(ThirdParty(borsh::BorshDeserialize::deserialize_reader(
            reader,
        )?))
    }

    #[cfg(feature = "unstable__bounded")]
    pub(super) fn deserialize_third_party_bounded<
        R: borsh::io::Read,
        K: borsh::de::BorshDeserializeBounded + Ord,
        V: borsh::de::BorshDeserializeBounded,
    >(
        reader: &mut R,
        budget: &mut borsh::de::Budget,
    ) -> ::core::result::Result<ThirdParty<K, V>, borsh::io::Error> {
        Ok(ThirdParty(
            borsh::BorshDeserializeBounded::deserialize_bounded_alloc(reader, budget)?,
        ))
    }
}

#[derive(BorshSerialize, BorshDeserialize, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "unstable__bounded", derive(borsh::BorshDeserializeBounded))]
struct A<K, V> {
    #[borsh(
        deserialize_with = "third_party_impl::deserialize_third_party",
        serialize_with = "third_party_impl::serialize_third_party"
    )]
    #[cfg_attr(
        not(feature = "unstable__bounded"),
        borsh(bound(
            deserialize = "K: borsh::de::BorshDeserialize + Ord, V: borsh::de::BorshDeserialize"
        ))
    )]
    #[cfg_attr(
        feature = "unstable__bounded",
        borsh(
            deserialize_with_bounded = "third_party_impl::deserialize_third_party_bounded",
            bound(
                deserialize = "K: borsh::de::BorshDeserialize + Ord, V: borsh::de::BorshDeserialize",
                deserialize_bounded = "K: borsh::de::BorshDeserializeBounded + Ord, V: borsh::de::BorshDeserializeBounded",
            )
        )
    )]
    x: ThirdParty<K, V>,
    y: u64,
}

#[allow(unused)]
#[derive(BorshSerialize, BorshDeserialize, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "unstable__bounded", derive(borsh::BorshDeserializeBounded))]
enum C<K, V> {
    C3(u64, u64),
    C4(
        u64,
        #[borsh(
            deserialize_with = "third_party_impl::deserialize_third_party",
            serialize_with = "third_party_impl::serialize_third_party"
        )]
        #[cfg_attr(
            not(feature = "unstable__bounded"),
            borsh(bound(
                deserialize = "K: borsh::de::BorshDeserialize + Ord, V: borsh::de::BorshDeserialize"
            ))
        )]
        #[cfg_attr(
            feature = "unstable__bounded",
            borsh(
                deserialize_with_bounded = "third_party_impl::deserialize_third_party_bounded",
                bound(
                    deserialize = "K: borsh::de::BorshDeserialize + Ord, V: borsh::de::BorshDeserialize",
                    deserialize_bounded = "K: borsh::de::BorshDeserializeBounded + Ord, V: borsh::de::BorshDeserializeBounded",
                )
            )
        )]
        ThirdParty<K, V>,
    ),
}

#[test]
fn test_overriden_struct() {
    let mut m = BTreeMap::<u64, String>::new();
    m.insert(0, "0th element".to_string());
    m.insert(1, "1st element".to_string());
    let th_p = ThirdParty(m);
    let a = A { x: th_p, y: 42 };

    let data = to_vec(&a).unwrap();

    #[cfg(feature = "std")]
    insta::assert_debug_snapshot!(data);
    let actual_a = from_slice::<A<u64, String>>(&data).unwrap();
    assert_bounded_parity::<A<u64, String>>(&data);
    assert_eq!(a, actual_a);
}

#[test]
fn test_overriden_enum() {
    let mut m = BTreeMap::<u64, String>::new();
    m.insert(0, "0th element".to_string());
    m.insert(1, "1st element".to_string());
    let th_p = ThirdParty(m);
    let c = C::C4(42, th_p);

    let data = to_vec(&c).unwrap();

    #[cfg(feature = "std")]
    insta::assert_debug_snapshot!(data);
    let actual_c = from_slice::<C<u64, String>>(&data).unwrap();
    assert_bounded_parity::<C<u64, String>>(&data);
    assert_eq!(c, actual_c);
}
