use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, ToTokens};
use syn::{Attribute, ExprPath, Generics, Ident, Path};

use super::{
    attributes::{
        field, item, BoundType, Symbol, DESERIALIZE_WITH, DESERIALIZE_WITH_BOUNDED, INIT,
        INIT_BOUNDED,
    },
    generics,
};

pub mod enums;
pub mod structs;
pub mod unions;

#[derive(Clone, Copy)]
enum Flavor {
    /// `BorshDeserialize`
    Plain,
    Bounded,
}

impl Flavor {
    /// Errors if only `other` is set, since this flavor would skip that hook.
    fn own_or_reject<T: ToTokens>(
        self,
        own: Option<T>,
        other: Option<T>,
        own_key: Symbol,
        other_key: Symbol,
    ) -> syn::Result<Option<T>> {
        match (own, other) {
            (None, Some(other)) => Err(syn::Error::new_spanned(
                other,
                format!(
                    "`{}` has no {} counterpart; add `{}`",
                    other_key.0,
                    match self {
                        Flavor::Plain => "plain",
                        Flavor::Bounded => "bounded",
                    },
                    own_key.1
                ),
            )),
            (own, _) => Ok(own),
        }
    }

    fn bound_type(self) -> BoundType {
        match self {
            Flavor::Plain => BoundType::Deserialize,
            Flavor::Bounded => BoundType::DeserializeBounded,
        }
    }

    fn trait_path(self, cratename: &Path) -> Path {
        let path = match self {
            Flavor::Plain => quote! { #cratename::de::BorshDeserialize },
            Flavor::Bounded => quote! { #cratename::de::BorshDeserializeBounded },
        };
        syn::parse2(path).unwrap()
    }

    fn default_field_fn(self, cratename: &Path) -> ExprPath {
        let path = match self {
            Flavor::Plain => quote! { #cratename::BorshDeserialize::deserialize_reader },
            Flavor::Bounded => {
                quote! { #cratename::BorshDeserializeBounded::deserialize_bounded_alloc }
            }
        };
        syn::parse2(path).unwrap()
    }

    fn call_args(self) -> TokenStream2 {
        match self {
            Flavor::Plain => quote! { reader },
            Flavor::Bounded => {
                let budget = budget_ident();
                quote! { reader, #budget }
            }
        }
    }

    fn field_fn(self, parsed: &field::Attributes) -> syn::Result<Option<ExprPath>> {
        match self {
            // `deserialize_with_bounded` alone stands in for the field's plain impl.
            Flavor::Plain => Ok(parsed.deserialize_with.clone()),
            Flavor::Bounded => self.own_or_reject(
                parsed.deserialize_with_bounded.clone(),
                parsed.deserialize_with.clone(),
                DESERIALIZE_WITH_BOUNDED,
                DESERIALIZE_WITH,
            ),
        }
    }

    fn init_fn(self, attrs: &[Attribute]) -> syn::Result<Option<Path>> {
        let plain = item::contains_initialize_with(attrs)?;
        let bounded = item::contains_initialize_bounded_with(attrs)?;
        match self {
            Flavor::Plain => self.own_or_reject(plain, bounded, INIT, INIT_BOUNDED),
            Flavor::Bounded => self.own_or_reject(bounded, plain, INIT_BOUNDED, INIT),
        }
    }

    /// Calls the item's init function on `return_value`, if it has one.
    fn init_call(self, attrs: &[Attribute]) -> syn::Result<Option<TokenStream2>> {
        let budget = budget_ident();
        Ok(self.init_fn(attrs)?.map(|method| match self {
            Flavor::Plain => quote! { return_value.#method(); },
            Flavor::Bounded => quote! { return_value.#method(#budget)?; },
        }))
    }
}

/// Mixed-site, so user paths named `__budget` (a decoder function, a discriminant expression)
/// keep resolving to the user's item.
fn budget_ident() -> Ident {
    Ident::new("__budget", Span::mixed_site())
}

struct GenericsOutput {
    flavor: Flavor,
    overrides: Vec<syn::WherePredicate>,
    default_visitor: generics::FindTyParams,
    deserialize_visitor: generics::FindTyParams,
}

impl GenericsOutput {
    fn new(generics: &Generics, flavor: Flavor) -> Self {
        Self {
            flavor,
            overrides: vec![],
            deserialize_visitor: generics::FindTyParams::new(generics),
            default_visitor: generics::FindTyParams::new_for_default(generics),
        }
    }
    fn extend(self, where_clause: &mut syn::WhereClause, cratename: &Path) {
        let de_trait = self.flavor.trait_path(cratename);
        let default_trait: Path = syn::parse2(quote! { ::core::default::Default }).unwrap();
        let de_predicates =
            generics::compute_predicates(self.deserialize_visitor.process_for_bounds(), &de_trait);
        let default_predicates =
            generics::compute_predicates(self.default_visitor.process_for_bounds(), &default_trait);
        where_clause.predicates.extend(de_predicates);
        where_clause.predicates.extend(default_predicates);
        where_clause.predicates.extend(self.overrides);
    }
}

fn process_field(
    field: &syn::Field,
    cratename: &Path,
    body: &mut TokenStream2,
    generics: &mut GenericsOutput,
) -> syn::Result<()> {
    let parsed = field::Attributes::parse(&field.attrs)?;
    let flavor = generics.flavor;

    generics
        .overrides
        .extend(parsed.collect_bounds(flavor.bound_type()));
    let needs_bounds_derive = parsed.needs_bounds_derive(flavor.bound_type());

    let field_name = field.ident.as_ref();
    let delta = if parsed.skip {
        if needs_bounds_derive {
            generics.default_visitor.visit_field(field);
        }
        field_default_output(field_name)
    } else {
        if needs_bounds_derive {
            generics.deserialize_visitor.visit_field(field);
        }
        let with = flavor.field_fn(&parsed)?;
        field_output(field_name, cratename, with, flavor)
    };
    body.extend(delta);
    Ok(())
}

/// function which computes derive output [proc_macro2::TokenStream]
/// of code, which deserializes single field
fn field_output(
    field_name: Option<&Ident>,
    cratename: &Path,
    deserialize_with: Option<ExprPath>,
    flavor: Flavor,
) -> TokenStream2 {
    let path: ExprPath = deserialize_with.unwrap_or_else(|| flavor.default_field_fn(cratename));
    let args = flavor.call_args();
    if let Some(field_name) = field_name {
        quote! {
            #field_name: #path(#args)?,
        }
    } else {
        quote! {
            #path(#args)?,
        }
    }
}

/// function which computes derive output [proc_macro2::TokenStream]
/// of code, which deserializes single skipped field
fn field_default_output(field_name: Option<&Ident>) -> TokenStream2 {
    if let Some(field_name) = field_name {
        quote! {
            #field_name: ::core::default::Default::default(),
        }
    } else {
        quote! { ::core::default::Default::default(), }
    }
}
