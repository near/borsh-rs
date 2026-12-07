#!/usr/bin/env bash

# NOTE: `cargo test [TESTNAME]` is used to filter only the submodule with tests to test a 
# specific feature or features' combination 
# e.g. `cargo test --features rc,unstable__schema 'schema::test_rc'` is used to test `BorshSchema`
# implementation of `std::rc::Rc` and `std::sync::Arc`, 
# where `[TESTNAME]` argument is set to `schema::test_rc`, which includes tests from `schema::test_rc`
# submodule of `borsh/tests/tests.rs` to be run. 
set -e
set -x
export INSTA_UPDATE=no
pushd borsh
############################ borsh `default-features = true` group #########################
########## general group
cargo test --no-run
cargo test
cargo test --features derive
cargo test --features unstable__schema
########## features = ["ascii"] group
cargo test --features ascii 'roundtrip::test_ascii_strings'
cargo test --features ascii 'deserialization_errors::test_ascii_strings'
cargo test --features ascii,unstable__schema 'schema::test_ascii_strings'
########## features = ["rc"] group
cargo test --features rc 'roundtrip::test_rc'
cargo test --features rc,unstable__schema 'schema::test_rc'
########## zero-sized and zero-encoded types, with every optional collection and wrapper
cargo test --features rc,indexmap,derive 'zero_sized_types'
########## features = ["indexmap"] group
cargo test --features indexmap 'roundtrip::test_indexmap'
# checking with `derive` too just for the sake of redundancy https://github.com/near/borsh-rs/pull/346
cargo test --features indexmap,derive 'roundtrip::test_indexmap'
########## features = ["de_strict_order"] group
cargo test --features de_strict_order 'roundtrip::test_hash_map'
cargo test --features de_strict_order 'roundtrip::test_btree_map'
cargo test --features indexmap,de_strict_order 'roundtrip::test_indexmap'
########## features = ["bson"] group
cargo test --features bson,derive 'roundtrip::requires_derive_category::test_bson_object_ids'
########## features = ["bytes"] group
cargo test --features bytes,derive 'roundtrip::requires_derive_category::test_ultimate_many_features_combined'
cargo test --features bytes,unstable__schema 'schema::test_bytes'
########## features = ["uuid"] group
cargo test --features uuid,derive 'roundtrip::test_uuid'
########## bounded decoding (`BorshDeserializeBounded`) group
cargo test --features unstable__bounded
cargo test --features unstable__bounded,rc,derive
cargo test --features unstable__bounded,de_strict_order,derive
cargo test --features unstable__bounded,unstable__schema 'bounded'
cargo test --features unstable__bounded,indexmap,de_strict_order,derive
cargo test --features unstable__bounded,ascii,bytes,indexmap,uuid,bson,rc,derive

############################ borsh `default-features = false` group #########################
########## general group
cargo test --no-default-features
cargo test --no-default-features --features derive
cargo test --no-default-features --features unstable__schema
########## features = ["ascii"] group
cargo test --no-default-features --features ascii 'roundtrip::test_ascii_strings'
cargo test --no-default-features --features ascii 'deserialization_errors::test_ascii_strings'
cargo test --no-default-features --features ascii,unstable__schema 'schema::test_ascii_strings'
########## features = ["rc"] group
cargo test --no-default-features --features rc 'roundtrip::test_rc'
cargo test --no-default-features --features rc,unstable__schema 'schema::test_rc'
########## zero-sized and zero-encoded types, with every optional collection and wrapper
cargo test --no-default-features --features rc,indexmap,derive 'zero_sized_types'
cargo test --no-default-features --features hashbrown,rc,indexmap,derive 'zero_sized_types'
########## features = ["indexmap"] group
cargo test --no-default-features --features indexmap 'roundtrip::test_indexmap'
# checking with `derive` too just for the sake of redundancy https://github.com/near/borsh-rs/pull/346
cargo test --no-default-features --features indexmap,derive 'roundtrip::test_indexmap'
cargo test --no-default-features --features indexmap,de_strict_order 'roundtrip::test_indexmap'
########## features = ["hashbrown"] group
cargo test --no-default-features --features hashbrown
cargo test --no-default-features --features hashbrown,derive
cargo test --no-default-features --features hashbrown,unstable__schema
########## features = ["bson"] group
cargo test --no-default-features --features bson,derive 'roundtrip::requires_derive_category::test_bson_object_ids'
########## features = ["bytes"] group
cargo test --no-default-features --features bytes,derive 'roundtrip::requires_derive_category::test_ultimate_many_features_combined'
cargo test --no-default-features --features bytes,unstable__schema 'schema::test_bytes'
########## features = ["uuid"] group
cargo test --no-default-features --features uuid,derive 'roundtrip::test_uuid'
########## bounded decoding (`BorshDeserializeBounded`) group
cargo test --no-default-features --features unstable__bounded
cargo test --no-default-features --features unstable__bounded,hashbrown,rc,derive
cargo test --no-default-features --features unstable__bounded,hashbrown,de_strict_order
cargo test --no-default-features --features unstable__bounded,ascii,bytes,indexmap,uuid,rc,derive
popd
pushd borsh-derive
############################ borsh-derive group #########################
cargo test --features schema
cargo test --features schema,bounded
