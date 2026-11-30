use proc_macro2::{Span, TokenStream as TokenStream2, TokenTree};
use quote::{format_ident, quote, ToTokens};
use std::collections::HashSet;
use syn::{
    ext::IdentExt, parse_quote, Fields, Generics, Ident, ItemEnum, ItemStruct, Path, Variant,
    Visibility,
};

use crate::internals::{
    attributes::{field, item},
    enum_discriminant::Discriminants,
    generics, schema,
};

fn transform_variant_fields(mut input: Fields) -> Fields {
    match input {
        Fields::Named(ref mut named) => {
            for field in &mut named.named {
                let field_attrs = field::filter_attrs(field.attrs.drain(..)).collect::<Vec<_>>();
                field.attrs = field_attrs;
            }
        }
        Fields::Unnamed(ref mut unnamed) => {
            for field in &mut unnamed.unnamed {
                let field_attrs = field::filter_attrs(field.attrs.drain(..)).collect::<Vec<_>>();
                field.attrs = field_attrs;
            }
        }
        _ => {}
    }
    input
}

/// Replaces `Self` before enum variant fields are moved into a helper struct.
///
/// Every `Self` in type position is rewritten, including the self type of a qualified path
/// (`<Self as Trait>::Assoc` becomes `<Enum as Trait>::Assoc`), while `Self::Assoc` is left
/// alone, because there `Self` is a path segment rather than a type. `Self` in a macro is left
/// alone too, since the macro may match the token itself; `check_unresolved_self` rejects it.
struct ReplaceSelf {
    concrete: syn::Type,
}

impl syn::fold::Fold for ReplaceSelf {
    // `Self` inside a nested item (a local `impl` in an array length, say) names that item.
    fn fold_item(&mut self, item: syn::Item) -> syn::Item {
        item
    }

    fn fold_type(&mut self, ty: syn::Type) -> syn::Type {
        if let syn::Type::Path(ref type_path) = ty {
            if type_path.qself.is_none() && type_path.path.is_ident("Self") {
                return self.concrete.clone();
            }
        }
        syn::fold::fold_type(self, ty)
    }
}

/// Rejects `Self` that `ReplaceSelf` doesn't rewrite, in a macro or in a `schema` attribute
/// string, because in the helper struct it would name the helper instead of the enum. `Self`
/// inside a nested item, such as a local `impl` inside an array length, names that item and
/// keeps its meaning in the helper struct.
///
/// A derive only sees a macro's input, so a macro whose expansion contains `Self` without taking
/// it as input (`macro_rules! me { () => { Vec<Self> } }`) still names the helper struct.
fn check_unresolved_self(fields: &Fields, enum_name: &str) -> syn::Result<()> {
    fn mentions_self(tokens: TokenStream2) -> bool {
        tokens.into_iter().any(|token| match token {
            TokenTree::Ident(ident) => ident == "Self",
            TokenTree::Group(group) => mentions_self(group.stream()),
            _ => false,
        })
    }

    /// Finds `Self` in a macro or, with `paths`, in any path, outside nested items.
    struct FindSelf {
        paths: bool,
        found: bool,
    }
    impl syn::fold::Fold for FindSelf {
        fn fold_item(&mut self, item: syn::Item) -> syn::Item {
            item
        }

        fn fold_macro(&mut self, mac: syn::Macro) -> syn::Macro {
            self.found |= mentions_self(mac.tokens.clone());
            mac
        }

        fn fold_path(&mut self, path: syn::Path) -> syn::Path {
            if self.paths && path.segments.iter().any(|segment| segment.ident == "Self") {
                self.found = true;
            }
            syn::fold::fold_path(self, path)
        }
    }

    for field in fields {
        let attrs = field::Attributes::parse(&field.attrs)?;
        if attrs.skip {
            continue;
        }
        let mut in_field = FindSelf {
            paths: false,
            found: false,
        };
        syn::fold::Fold::fold_type(&mut in_field, field.ty.clone());
        let schema = attrs.schema.unwrap_or_default();
        let mut in_params = FindSelf {
            paths: true,
            found: false,
        };
        for param in schema.params.unwrap_or_default() {
            syn::fold::Fold::fold_type(&mut in_params, param.override_type);
        }
        let funcs = schema
            .with_funcs
            .into_iter()
            .flat_map(|f| [f.declaration, f.definitions]);
        if in_field.found || in_params.found || mentions_self(quote! { #(#funcs)* }) {
            return Err(syn::Error::new_spanned(
                field,
                format!(
                    "`BorshSchema` can't resolve `Self` in a macro or a `schema` attribute \
                     of an enum variant, use `{enum_name}` instead"
                ),
            ));
        }
    }
    Ok(())
}

pub fn process(input: &ItemEnum, cratename: Path) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let enum_name = name.to_token_stream().to_string();
    let generics = generics::without_defaults(&input.generics);
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    // Concrete type a bare `Self` in a variant field resolves to (`ERecD`, `Enum<T>`, ...).
    let self_ty: syn::Type = syn::parse2(quote! { #name #ty_generics })?;
    let mut where_clause = generics::default_where(where_clause);
    let mut generics_output = schema::GenericsOutput::new(&generics);
    let use_discriminant = item::contains_use_discriminant(input)?;
    let discriminants = Discriminants::new(input);

    // Generate functions that return the schema for variants.
    let mut variants_defs = vec![];
    let mut inner_defs = TokenStream2::new();
    let mut add_recursive_defs = TokenStream2::new();
    for (variant_idx, variant) in input.variants.iter().enumerate() {
        let discriminant_info = DiscriminantInfo {
            variant_idx,
            discriminants: &discriminants,
            use_discriminant,
        };
        let variant_output = process_variant(
            variant,
            discriminant_info,
            &cratename,
            &enum_name,
            &self_ty,
            &generics,
            &mut generics_output,
        )?;
        inner_defs.extend(variant_output.inner_struct);
        add_recursive_defs.extend(variant_output.add_definitions_recursively_call);
        variants_defs.push(variant_output.variant_entry);
    }

    let type_definitions = quote! {
        fn add_definitions_recursively(definitions: &mut #cratename::__private::maybestd::collections::BTreeMap<#cratename::schema::Declaration, #cratename::schema::Definition>) {
            #inner_defs
            #add_recursive_defs
            let definition = #cratename::schema::Definition::Enum {
                tag_width: 1,
                variants: #cratename::__private::maybestd::vec![#(#variants_defs),*],
            };
            #cratename::schema::add_definition(<Self as #cratename::BorshSchema>::declaration(), definition, definitions);
        }
    };

    let (predicates, declaration) = generics_output.result(&enum_name, &cratename);
    where_clause.predicates.extend(predicates);
    let check_fit_in_u8 = discriminants.check_fit_in_u8(input, use_discriminant);
    Ok(quote! {
        #check_fit_in_u8
        #[automatically_derived]
        impl #impl_generics #cratename::BorshSchema for #name #ty_generics #where_clause {
            fn declaration() -> #cratename::schema::Declaration {
                #declaration
            }
            #type_definitions
        }
    })
}

struct VariantOutput {
    /// rust definition of the inner struct used in variant.
    inner_struct: TokenStream2,
    /// call to `add_definitions_recursively`.
    add_definitions_recursively_call: TokenStream2,
    /// entry with a variant's declaration, element in vector of whole enum's definition
    variant_entry: TokenStream2,
}

struct DiscriminantInfo<'a> {
    variant_idx: usize,
    discriminants: &'a Discriminants,
    use_discriminant: bool,
}

fn process_discriminant(
    variant_ident: &Ident,
    info: DiscriminantInfo<'_>,
) -> syn::Result<TokenStream2> {
    info.discriminants
        .get(variant_ident, info.use_discriminant, info.variant_idx)
}

fn process_variant(
    variant: &Variant,
    discriminant_info: DiscriminantInfo,
    cratename: &Path,
    enum_name: &str,
    self_ty: &syn::Type,
    enum_generics: &Generics,
    generics_output: &mut schema::GenericsOutput,
) -> syn::Result<VariantOutput> {
    let variant_name = variant.ident.to_token_stream().to_string();
    let full_variant_name = format!("{}__{}", enum_name, variant_name);
    let full_variant_ident = Ident::new(&full_variant_name, Span::call_site());

    // The rewritten fields, not `variant.fields`, feed generic parameter discovery below, so
    // a param reached only through `Vec<Self>` stays used and the inner struct stays generic.
    let mut replace_self = ReplaceSelf {
        concrete: self_ty.clone(),
    };
    let variant_fields = syn::fold::fold_fields(&mut replace_self, variant.fields.clone());
    check_unresolved_self(&variant_fields, enum_name)?;

    schema::visit_struct_fields(&variant_fields, &mut generics_output.params_visitor)?;
    let (inner_struct, inner_struct_generics) = inner_struct_definition(
        &variant_fields,
        cratename,
        &full_variant_ident,
        enum_generics,
    );
    let (_ig, inner_struct_ty_generics, _wc) = inner_struct_generics.split_for_impl();

    let variant_type = quote! {
        <#full_variant_ident #inner_struct_ty_generics as #cratename::BorshSchema>
    };
    let discriminant_value = process_discriminant(&variant.ident, discriminant_info)?;

    Ok(VariantOutput {
        inner_struct,
        add_definitions_recursively_call: quote! {
            #variant_type::add_definitions_recursively(definitions);
        },
        variant_entry: quote! {
            (u8::from(#discriminant_value) as i64,
             ::core::convert::Into::into(#variant_name),
             #variant_type::declaration())
        },
    })
}

/// The inner struct keeps all of the enum's lifetimes, as bounds may name them, but its fields
/// may not use them all (E0392). A skipped `PhantomData` field uses them and leaves the schema
/// as it is.
fn add_lifetimes_marker(fields: &mut Fields, generics: &Generics) {
    let lifetimes: Vec<_> = generics.lifetimes().map(|param| &param.lifetime).collect();
    if lifetimes.is_empty() {
        return;
    }
    let marker = quote! { ::core::marker::PhantomData<(#(&#lifetimes (),)*)> };
    match fields {
        Fields::Named(fields) => {
            // A name no field has, so the marker never clashes with a user field.
            let mut name = format_ident!("__borsh_lifetimes");
            while fields
                .named
                .iter()
                .any(|field| field.ident.as_ref().map(IdentExt::unraw).as_ref() == Some(&name))
            {
                name = format_ident!("{}_", name);
            }
            fields
                .named
                .push(parse_quote! { #[borsh(skip)] #name: #marker });
        }
        Fields::Unnamed(fields) => fields.unnamed.push(parse_quote! { #[borsh(skip)] #marker }),
        Fields::Unit => *fields = Fields::Unnamed(parse_quote! { (#[borsh(skip)] #marker) }),
    }
}

fn inner_struct_definition(
    fields: &Fields,
    cratename: &Path,
    inner_struct_ident: &Ident,
    enum_generics: &Generics,
) -> (TokenStream2, Generics) {
    let mut transformed_fields = transform_variant_fields(fields.clone());

    let mut variant_schema_params_visitor =
        generics::FindTyParams::new_including_phantom_data(enum_generics);
    schema::visit_struct_fields_unconditional(fields, &mut variant_schema_params_visitor);
    let variant_not_skipped_params = variant_schema_params_visitor
        .process_for_params()
        .into_iter()
        .collect::<HashSet<_>>();
    let inner_struct_generics =
        schema::filter_used_params(enum_generics, variant_not_skipped_params);
    add_lifetimes_marker(&mut transformed_fields, &inner_struct_generics);

    let inner_struct = ItemStruct {
        attrs: vec![],
        vis: Visibility::Inherited,
        struct_token: Default::default(),
        ident: inner_struct_ident.clone(),
        generics: inner_struct_generics.clone(),
        fields: transformed_fields,
        semi_token: Some(Default::default()),
    };
    let crate_str = syn::LitStr::new(&cratename.to_token_stream().to_string(), Span::call_site());
    let inner_struct = quote! {
        #[allow(dead_code)]
        #[allow(non_camel_case_types)]
        #[derive(#cratename::BorshSchema)]
        #[borsh(crate = #crate_str)]
        #inner_struct
    };
    (inner_struct, inner_struct_generics)
}

#[cfg(test)]
mod tests {
    use crate::internals::test_helpers::{
        default_cratename, local_insta_assert_debug_snapshot, local_insta_assert_snapshot,
        pretty_print_syn_str,
    };

    use super::*;

    #[test]
    fn simple_enum() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum A {
                Bacon,
                Eggs
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn simple_enum_with_custom_crate() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum A {
                Bacon,
                Eggs
            }
        })
        .unwrap();

        let crate_: Path = syn::parse2(quote! { reexporter::borsh }).unwrap();
        let actual = process(&item_enum, crate_).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn borsh_discriminant_false() {
        let item_enum: ItemEnum = syn::parse2(quote! {
           #[borsh(use_discriminant = false)]
            enum X {
                A,
                B = 20,
                C,
                D,
                E = 10,
                F,
            }
        })
        .unwrap();
        let actual = process(&item_enum, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }
    #[test]
    fn borsh_discriminant_true() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            #[borsh(use_discriminant = true)]
            enum X {
                A,
                B = 20,
                C,
                D,
                E = 10,
                F,
            }
        })
        .unwrap();
        let actual = process(&item_enum, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn single_field_enum() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum A {
                Bacon,
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn lifetime_unused_by_variants() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum A<'a, T: 'a> {
                Text(Cow<'a, str>),
                Pair { x: T, y: u8 },
                Empty,
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn complex_enum() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum A {
                Bacon,
                Eggs,
                Salad(Tomatoes, Cucumber, Oil),
                Sausage{wrapper: Wrapper, filling: Filling},
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn complex_enum_generics() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum A<C, W> {
                Bacon,
                Eggs,
                Salad(Tomatoes, C, Oil),
                Sausage{wrapper: W, filling: Filling},
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn trailing_comma_generics() {
        let item_struct: ItemEnum = syn::parse2(quote! {
            enum Side<B, A>
            where
                A: Display + Debug,
                B: Display + Debug,
            {
                Left(A),
                Right(B),
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn test_filter_foreign_attrs() {
        let item_struct: ItemEnum = syn::parse2(quote! {
            enum A {
                #[serde(rename = "ab")]
                B {
                    #[serde(rename = "abc")]
                    c: i32,
                    #[borsh(skip)]
                    d: u32,
                    l: u64,
                },
                Negative {
                    beta: String,
                }
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn complex_enum_generics_borsh_skip_tuple_field() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum A<C: Eq, W> where W: Hash {
                Bacon,
                Eggs,
                Salad(Tomatoes, #[borsh(skip)] C, Oil),
                Sausage{wrapper: W, filling: Filling},
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn complex_enum_generics_borsh_skip_named_field() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum A<W, U, C> {
                Bacon,
                Eggs,
                Salad(Tomatoes, C, Oil),
                Sausage{
                    #[borsh(skip)]
                    wrapper: W,
                    filling: Filling,
                    unexpected: U,
                },
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename()).unwrap();
        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn recursive_enum() {
        let item_struct: ItemEnum = syn::parse2(quote! {
            enum A<K: Key, V> where V: Value {
                B {
                    x: HashMap<K, V>,
                    y: String,
                },
                C(K, Vec<A>),
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn generic_associated_type() {
        let item_struct: ItemEnum = syn::parse2(quote! {
            enum EnumParametrized<T, K, V>
            where
                K: TraitName,
                K: core::cmp::Ord,
                V: core::cmp::Ord,
                T: Eq + Hash,
            {
                B {
                    x: BTreeMap<K, V>,
                    y: String,
                    z: K::Associated,
                },
                C(T, u16),
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }
    #[test]
    fn generic_associated_type_param_override() {
        let item_struct: ItemEnum = syn::parse2(quote! {
            enum EnumParametrized<T, K, V>
            where
                K: TraitName,
                K: core::cmp::Ord,
                V: core::cmp::Ord,
                T: Eq + Hash,
            {
                B {
                    x: BTreeMap<K, V>,
                    y: String,
                    #[borsh(schema(params = "K => <K as TraitName>::Associated"))]
                    z: <K as TraitName>::Associated,
                },
                C(T, u16),
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn generic_associated_type_param_override_conflict() {
        let item_struct: ItemEnum = syn::parse2(quote! {
            enum EnumParametrized<T, K, V>
            where
                K: TraitName,
            {
                B {
                    x: Vec<V>,
                    #[borsh(skip,schema(params = "K => <K as TraitName>::Associated"))]
                    z: <K as TraitName>::Associated,
                },
                C(T, u16),
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename());

        local_insta_assert_debug_snapshot!(actual.unwrap_err());
    }

    #[test]
    fn check_with_funcs_skip_conflict() {
        let item_struct: ItemEnum = syn::parse2(quote! {
            enum C<K, V> {
                C3(u64, u64),
                C4(
                    u64,
                    #[borsh(skip,schema(with_funcs(
                        declaration = "third_party_impl::declaration::<K, V>",
                        definitions = "third_party_impl::add_definitions_recursively::<K, V>"
                    )))]
                    ThirdParty<K, V>,
                ),
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename());

        local_insta_assert_debug_snapshot!(actual.unwrap_err());
    }

    #[test]
    fn with_funcs_attr() {
        let item_struct: ItemEnum = syn::parse2(quote! {
            enum C<K, V> {
                C3(u64, u64),
                C4(
                    u64,
                    #[borsh(schema(with_funcs(
                        declaration = "third_party_impl::declaration::<K, V>",
                        definitions = "third_party_impl::add_definitions_recursively::<K, V>"
                    )))]
                    ThirdParty<K, V>,
                ),
            }
        })
        .unwrap();

        let actual = process(&item_struct, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn self_in_macro_err() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum Tree {
                Leaf(u8),
                Node(list!(Self)),
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename());

        local_insta_assert_debug_snapshot!(actual.unwrap_err());
    }

    #[test]
    fn self_in_with_funcs_err() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum Tree {
                Leaf(u8),
                Node(
                    #[borsh(schema(with_funcs(
                        declaration = "children::declaration::<Self>",
                        definitions = "children::add_definitions_recursively::<Self>"
                    )))]
                    Children,
                ),
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename());

        local_insta_assert_debug_snapshot!(actual.unwrap_err());
    }

    #[test]
    fn self_in_serialize_with() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum E<T> {
                Data(T),
                Flag(#[borsh(serialize_with = "write_flag::<Self, _>")] u8),
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename()).unwrap();

        local_insta_assert_snapshot!(pretty_print_syn_str(&actual).unwrap());
    }

    #[test]
    fn self_in_local_impl_of_array_len() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum E {
                V([u8; {
                    struct Size;
                    impl Size {
                        const N: usize = 1;
                        const M: usize = Self::N;
                    }
                    Size::M
                }]),
            }
        })
        .unwrap();

        assert!(process(&item_enum, default_cratename()).is_ok());
    }

    #[test]
    fn self_in_nested_items_ok() {
        // Every `Self` here names a local item, not the enum.
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum E {
                Macro([u8; {
                    struct Size;
                    impl Size {
                        const N: usize = 1;
                        const M: usize = ident!(Self::N);
                        fn get() -> Self { Size }
                    }
                    Size::M
                }]),
                Param(
                    #[borsh(schema(params = "T => [T; { trait Len { const N: usize = 1; fn n() -> usize { Self::N } } 1 }]"))]
                    Wrapper<T>,
                ),
            }
        })
        .unwrap();

        let actual = process(&item_enum, default_cratename())
            .unwrap()
            .to_string();
        // `ReplaceSelf` leaves the local impl's `Self` alone.
        assert!(actual.contains("fn get () -> Self"), "{}", actual);
    }

    #[test]
    fn self_in_params_err() {
        let item_enum: ItemEnum = syn::parse2(quote! {
            enum Tree<T> {
                Leaf(T),
                Node(#[borsh(schema(params = "T => Vec<Self>"))] Wrapper<T>),
            }
        })
        .unwrap();

        let err = process(&item_enum, default_cratename()).unwrap_err();
        assert!(err.to_string().contains("can't resolve `Self`"), "{}", err);
    }
}
