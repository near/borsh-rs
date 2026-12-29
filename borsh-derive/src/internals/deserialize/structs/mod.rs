use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Fields, ItemStruct, Path};

use crate::internals::{
    deserialize::{self, Flavor},
    generics, zero_bytes,
};

pub fn process(input: &ItemStruct, cratename: Path) -> syn::Result<TokenStream2> {
    process_flavor(input, cratename, Flavor::Plain)
}

#[cfg_attr(not(feature = "bounded"), allow(dead_code))]
pub fn process_bounded(input: &ItemStruct, cratename: Path) -> syn::Result<TokenStream2> {
    process_flavor(input, cratename, Flavor::Bounded)
}

fn process_flavor(
    input: &ItemStruct,
    cratename: Path,
    flavor: Flavor,
) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let generics = generics::without_defaults(&input.generics);
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let mut where_clause = generics::default_where(where_clause);
    let mut body = TokenStream2::new();
    let mut generics_output = deserialize::GenericsOutput::new(&generics, flavor);

    let return_value = match &input.fields {
        Fields::Named(fields) => {
            for field in &fields.named {
                deserialize::process_field(field, &cratename, &mut body, &mut generics_output)?;
            }
            quote! {
                Self { #body }
            }
        }
        Fields::Unnamed(fields) => {
            for field in fields.unnamed.iter() {
                deserialize::process_field(field, &cratename, &mut body, &mut generics_output)?;
            }
            quote! {
                Self( #body )
            }
        }
        Fields::Unit => {
            quote! {
                Self {}
            }
        }
    };
    generics_output.extend(&mut where_clause, &cratename);
    let encodes_to_zero_bytes =
        zero_bytes::encodes_to_zero_bytes_const(&input.fields, &cratename, flavor.bound_type())?;

    let body = match flavor.init_call(&input.attrs)? {
        Some(init) => quote! {
            let mut return_value = #return_value;
            #init
            ::core::result::Result::Ok(return_value)
        },
        None => quote! { ::core::result::Result::Ok(#return_value) },
    };
    let budget = deserialize::budget_ident();
    match flavor {
        Flavor::Plain => Ok(quote! {
            #[automatically_derived]
            impl #impl_generics #cratename::de::BorshDeserialize for #name #ty_generics #where_clause {
                #encodes_to_zero_bytes

                fn deserialize_reader<__R: #cratename::io::Read>(reader: &mut __R) -> ::core::result::Result<Self, #cratename::io::Error> {
                    #body
                }
            }
        }),
        Flavor::Bounded => Ok(quote! {
            #[automatically_derived]
            impl #impl_generics #cratename::de::BorshDeserializeBounded for #name #ty_generics #where_clause {
                #encodes_to_zero_bytes

                fn deserialize_bounded_alloc<__R: #cratename::io::Read>(
                    reader: &mut __R,
                    #budget: &mut #cratename::de::Budget,
                ) -> ::core::result::Result<Self, #cratename::io::Error> {
                    #body
                }
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use crate::internals::test_helpers::{
        default_cratename, local_insta_assert_debug_snapshot, local_insta_assert_snapshot,
        pretty_print_bounded, pretty_print_syn_str,
    };

    use super::*;

    #[test]
    fn simple_struct() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A {
                x: u64,
                y: String,
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
        let bounded = process_bounded(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!("bounded_simple_struct", pretty_print_bounded(&bounded));
    }

    #[test]
    fn simple_struct_with_custom_crate() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A {
                x: u64,
                y: String,
            }
        })
        .unwrap();

        let crate_: Path = syn::parse2(quote! { reexporter::borsh }).unwrap();
        let actual = process(&item_struct, crate_.clone()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
        let bounded = process_bounded(&item_struct, crate_).unwrap();
        local_insta_assert_snapshot!(
            "bounded_simple_struct_with_custom_crate",
            pretty_print_bounded(&bounded)
        );
    }

    #[test]
    fn simple_generics() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A<K, V> {
                x: HashMap<K, V>,
                y: String,
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn simple_generic_tuple_struct() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct TupleA<T>(T, u32);
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn bound_generics() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A<K: Key, V> where V: Value {
                x: HashMap<K, V>,
                y: String,
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn recursive_struct() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct CRecC {
                a: String,
                b: HashMap<String, CRecC>,
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn generic_tuple_struct_borsh_skip1() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct G<K, V, U> (
                #[borsh(skip)]
                HashMap<K, V>,
                U,
            );
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn generic_tuple_struct_borsh_skip2() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct G<K, V, U> (
                HashMap<K, V>,
                #[borsh(skip)]
                U,
            );
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn generic_named_fields_struct_borsh_skip() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct G<K, V, U> {
                #[borsh(skip)]
                x: HashMap<K, V>,
                y: U,
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn generic_deserialize_bound() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct C<T: Debug, U> {
                a: String,
                #[borsh(bound(deserialize =
                    "T: PartialOrd + Hash + Eq + borsh::de::BorshDeserialize,
                     U: borsh::de::BorshDeserialize",
                    deserialize_bounded =
                    "T: PartialOrd + Hash + Eq + borsh::de::BorshDeserializeBounded,
                     U: borsh::de::BorshDeserializeBounded"
                ))]
                b: HashMap<T, U>,
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
        let bounded = process_bounded(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(
            "bounded_generic_deserialize_bound",
            pretty_print_bounded(&bounded)
        );
    }

    #[test]
    fn test_override_automatically_added_default_trait() {
        let item_struct: ItemStruct = syn::parse2(quote! {
              struct G1<K, V, U>(
                #[borsh(skip,bound(deserialize = "", deserialize_bounded = ""))]
                HashMap<K, V>,
                U
            );
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn check_deserialize_with_attr() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A<K: Ord, V> {
                #[borsh(
                    deserialize_with = "third_party_impl::deserialize_third_party",
                    deserialize_with_bounded = "third_party_impl::deserialize_third_party_bounded",
                )]
                x: ThirdParty<K, V>,
                y: u64,
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
        let bounded = process_bounded(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(
            "bounded_check_deserialize_with_attr",
            pretty_print_bounded(&bounded)
        );
    }
    #[test]
    fn borsh_init_func() {
        let item_enum: ItemStruct = syn::parse2(quote! {
            #[borsh(init=initialization_method, init_bounded=initialization_bounded)]
            struct A {
                x: u64,
                y: String,
            }
        })
        .unwrap();
        let actual = process(&item_enum, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
        let bounded = process_bounded(&item_enum, default_cratename()).unwrap();
        local_insta_assert_snapshot!("bounded_borsh_init_func", pretty_print_bounded(&bounded));
    }

    #[test]
    fn bounded_rejects_init_alone() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            #[borsh(init=initialization_method)]
            struct A {
                x: u64,
            }
        })
        .unwrap();

        process(&item_struct, default_cratename()).unwrap();
        let err = match process_bounded(&item_struct, default_cratename()) {
            Ok(..) => unreachable!("expecting error here"),
            Err(err) => err,
        };
        local_insta_assert_debug_snapshot!(err);
    }

    #[test]
    fn plain_rejects_init_bounded_alone() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            #[borsh(init_bounded=initialization_bounded)]
            struct A {
                x: u64,
            }
        })
        .unwrap();

        process_bounded(&item_struct, default_cratename()).unwrap();
        let err = match process(&item_struct, default_cratename()) {
            Ok(..) => unreachable!("expecting error here"),
            Err(err) => err,
        };
        local_insta_assert_debug_snapshot!(err);
    }

    #[test]
    fn bounded_rejects_deserialize_with_alone() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A<K, V> {
                #[borsh(deserialize_with = "third_party_impl::deserialize_third_party")]
                x: ThirdParty<K, V>,
                y: u64,
            }
        })
        .unwrap();

        // Plain decoding accepts it; only the bounded derive needs the counterpart.
        process(&item_struct, default_cratename()).unwrap();
        let err = match process_bounded(&item_struct, default_cratename()) {
            Ok(..) => unreachable!("expecting error here"),
            Err(err) => err,
        };
        local_insta_assert_debug_snapshot!(err);
    }

    #[test]
    fn zero_bytes_unit_struct() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A;
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn zero_bytes_all_fields_skipped() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A {
                #[borsh(skip)]
                x: u64,
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn zero_bytes_recursive_through_empty_array() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A {
                x: Box<()>,
                y: [Box<A>; 0],
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn zero_bytes_recursive_through_self() {
        let item_struct: ItemStruct = syn::parse2(quote! {
            struct A(Box<()>, Option<Box<Self>>);
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }
}
