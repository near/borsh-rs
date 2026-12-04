use syn::{Attribute, Path};

pub mod field;
pub mod item;
pub mod parsing;

/// first field is attr name
/// second field is its expected value format representation for error printing
#[derive(Copy, Clone, PartialEq, PartialOrd, Eq, Ord)]
pub struct Symbol(pub &'static str, pub &'static str);

/// borsh - top level prefix in nested meta attribute
pub const BORSH: Symbol = Symbol("borsh", "borsh(...)");
/// bound - sub-borsh nested meta, field-level only, `BorshSerialize` and `BorshDeserialize` contexts
pub const BOUND: Symbol = Symbol("bound", "bound(...)");
//  use_discriminant - sub-borsh nested meta, item-level only, enums only, `BorshSerialize` and `BorshDeserialize` contexts
pub const USE_DISCRIMINANT: Symbol = Symbol("use_discriminant", "use_discriminant = ...");
/// serialize - sub-bound nested meta attribute
pub const SERIALIZE: Symbol = Symbol("serialize", "serialize = ...");
/// deserialize - sub-bound nested meta attribute
pub const DESERIALIZE: Symbol = Symbol("deserialize", "deserialize = ...");
/// Nested in `bound(...)`.
pub const DESERIALIZE_BOUNDED: Symbol = Symbol("deserialize_bounded", "deserialize_bounded = ...");
/// skip - sub-borsh nested meta, field-level only attribute, `BorshSerialize`, `BorshDeserialize`, `BorshSchema` contexts
pub const SKIP: Symbol = Symbol("skip", "skip");
/// init - sub-borsh nested meta, item-level only attribute  `BorshDeserialize` context
pub const INIT: Symbol = Symbol("init", "init = ...");
/// Item-level hook for `BorshDeserializeBounded`.
pub const INIT_BOUNDED: Symbol = Symbol("init_bounded", "init_bounded = ...");
/// serialize_with - sub-borsh nested meta, field-level only, `BorshSerialize` context
pub const SERIALIZE_WITH: Symbol = Symbol("serialize_with", "serialize_with = ...");
/// deserialize_with - sub-borsh nested meta, field-level only, `BorshDeserialize` context
pub const DESERIALIZE_WITH: Symbol = Symbol("deserialize_with", "deserialize_with = ...");
/// Field-level custom decoder for `BorshDeserializeBounded`.
pub const DESERIALIZE_WITH_BOUNDED: Symbol =
    Symbol("deserialize_with_bounded", "deserialize_with_bounded = ...");
/// crate - sub-borsh nested meta, item-level only, `BorshSerialize`, `BorshDeserialize`, `BorshSchema` contexts
pub const CRATE: Symbol = Symbol("crate", "crate = ...");

#[cfg(feature = "schema")]
pub mod schema_keys {
    use super::Symbol;

    /// schema - sub-borsh nested meta, `BorshSchema` context
    pub const SCHEMA: Symbol = Symbol("schema", "schema(...)");
    /// params - sub-schema nested meta, field-level only attribute
    pub const PARAMS: Symbol = Symbol("params", "params = ...");
    /// serialize_with - sub-borsh nested meta, field-level only, `BorshSerialize` context
    /// with_funcs - sub-schema nested meta, field-level only attribute
    pub const WITH_FUNCS: Symbol = Symbol("with_funcs", "with_funcs(...)");
    /// declaration - sub-with_funcs nested meta, field-level only attribute
    pub const DECLARATION: Symbol = Symbol("declaration", "declaration = ...");
    /// definitions - sub-with_funcs nested meta, field-level only attribute
    pub const DEFINITIONS: Symbol = Symbol("definitions", "definitions = ...");
}

#[derive(Clone, Copy)]
pub enum BoundType {
    Serialize,
    Deserialize,
    DeserializeBounded,
}
impl PartialEq<Symbol> for Path {
    fn eq(&self, word: &Symbol) -> bool {
        self.is_ident(word.0)
    }
}

impl<'a> PartialEq<Symbol> for &'a Path {
    fn eq(&self, word: &Symbol) -> bool {
        self.is_ident(word.0)
    }
}

/// Collects all `#[borsh(...)]` attributes present on a field or item.
///
/// Multiple `#[borsh(...)]` attributes are allowed and their contents are
/// merged by the callers. This makes it possible to split disjoint top-level
/// keys across several attributes, e.g. behind separate `#[cfg_attr(...)]`.
fn collect_borsh_attributes(attrs: &[Attribute]) -> Vec<&Attribute> {
    attrs.iter().filter(|attr| attr.path() == BORSH).collect()
}

/// Without the `bounded` feature, nothing reads these keys.
#[cfg(not(feature = "bounded"))]
fn reject_bounded_keys(input: &syn::DeriveInput) -> syn::Result<()> {
    fn error(tokens: impl quote::ToTokens, key: Symbol) -> syn::Error {
        syn::Error::new_spanned(
            tokens,
            format!(
                "`{}` needs the `unstable__bounded` feature of `borsh`",
                key.0
            ),
        )
    }
    if let Some(path) = item::contains_initialize_bounded_with(&input.attrs)? {
        return Err(error(path, INIT_BOUNDED));
    }
    let fields: Vec<&syn::Field> = match &input.data {
        syn::Data::Struct(data) => data.fields.iter().collect(),
        syn::Data::Enum(data) => data.variants.iter().flat_map(|v| v.fields.iter()).collect(),
        syn::Data::Union(_) => vec![],
    };
    for field in fields {
        // The derive reports malformed attributes, in its usual order.
        let Ok(parsed) = field::Attributes::parse(&field.attrs) else {
            continue;
        };
        if let Some(path) = parsed.deserialize_with_bounded {
            return Err(error(path, DESERIALIZE_WITH_BOUNDED));
        }
        if parsed.bounds.and_then(|b| b.deserialize_bounded).is_some() {
            return Err(error(field, DESERIALIZE_BOUNDED));
        }
    }
    Ok(())
}

#[cfg(all(test, not(feature = "bounded")))]
mod tests {
    use quote::quote;

    use super::item::check_attributes;

    fn check(input: proc_macro2::TokenStream) -> Result<(), String> {
        let input = syn::parse2(input).unwrap();
        check_attributes(&input).map_err(|err| err.to_string())
    }

    #[test]
    fn rejects_init_bounded() {
        let err = check(quote! {
            #[borsh(init = init)]
            #[borsh(init_bounded = init_bounded)]
            struct A {
                x: u64,
            }
        })
        .unwrap_err();
        assert_eq!(
            err,
            "`init_bounded` needs the `unstable__bounded` feature of `borsh`"
        );
    }

    #[test]
    fn rejects_deserialize_with_bounded() {
        let err = check(quote! {
            struct A {
                #[borsh(deserialize_with = "f", deserialize_with_bounded = "f_bounded")]
                x: u64,
            }
        })
        .unwrap_err();
        assert_eq!(
            err,
            "`deserialize_with_bounded` needs the `unstable__bounded` feature of `borsh`"
        );
    }

    #[test]
    fn rejects_deserialize_bounded_on_variant_field() {
        let err = check(quote! {
            enum A<T> {
                B,
                C(u64, #[borsh(bound(deserialize = "", deserialize_bounded = ""))] T),
            }
        })
        .unwrap_err();
        assert_eq!(
            err,
            "`deserialize_bounded` needs the `unstable__bounded` feature of `borsh`"
        );
    }

    #[test]
    fn accepts_plain_keys() {
        check(quote! {
            #[borsh(init = init, crate = "borsh")]
            enum A<T> {
                B {
                    #[borsh(skip, bound(deserialize = ""))]
                    x: T,
                },
                C(#[borsh(deserialize_with = "f", serialize_with = "g")] u64),
            }
        })
        .unwrap();
    }

    #[test]
    fn leaves_malformed_field_attrs_to_the_derive() {
        check(quote! {
            #[borsh(use_discriminant = 1)]
            enum A {
                B(#[borsh(nope)] u64),
            }
        })
        .unwrap();
    }
}
