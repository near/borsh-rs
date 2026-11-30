use std::collections::HashMap;
use std::convert::TryFrom;

use proc_macro2::{Ident, TokenStream};
use quote::{quote, quote_spanned};
use syn::{ext::IdentExt, punctuated::Punctuated, ItemEnum, Meta, Token};

pub struct Discriminants {
    map: HashMap<Ident, TokenStream>,
    /// The type rustc evaluates discriminants in: the primitive `#[repr]`, or `isize`.
    repr: Ident,
}
impl Discriminants {
    /// Calculates the discriminant that will be assigned by the compiler.
    /// See: https://doc.rust-lang.org/reference/items/enumerations.html#assigning-discriminant-values
    pub fn new(input: &ItemEnum) -> Self {
        let mut map = HashMap::new();
        let mut next_discriminant_if_not_specified = quote! {0};

        for variant in &input.variants {
            // Parenthesize an explicit discriminant, so that it stays one expression wherever it
            // is pasted: `A = 1 | 2, B` gives `(1 | 2) + 1`, and `A = { 1 } << 4` is a valid match
            // arm value.
            let this_discriminant = variant.discriminant.clone().map_or_else(
                || quote! { #next_discriminant_if_not_specified },
                |(_, e)| quote! { (#e) },
            );

            next_discriminant_if_not_specified = quote! { #this_discriminant + 1 };
            map.insert(variant.ident.clone(), this_discriminant);
        }

        let repr = input
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("repr"))
            .filter_map(|attr| {
                attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                    .ok()
            })
            .flatten()
            // `#[repr(r#u8)]` is `#[repr(u8)]`.
            .filter_map(|meta| meta.path().get_ident().map(IdentExt::unraw))
            .find(|ident| {
                const INTS: [&str; 12] = [
                    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128",
                    "isize",
                ];
                INTS.iter().any(|int| ident == int)
            })
            .unwrap_or_else(|| Ident::new("isize", proc_macro2::Span::call_site()));

        Self { map, repr }
    }

    /// The discriminant as an expression of the repr type, evaluated in that type like rustc
    /// does, so that `B = 16 << 4` is 256 rather than a `u8` shift that drops the high bit.
    ///
    /// `identity` gives the expression its type without a `let` binding, whose name a constant
    /// in scope could turn into a pattern, and the primitive path can't be shadowed by a type
    /// alias such as `type isize = u8`.
    fn value(&self, variant_ident: &Ident) -> TokenStream {
        let repr = &self.repr;
        let discriminant = &self.map[variant_ident];
        quote! { ::core::convert::identity::<::core::primitive::#repr>(#discriminant) }
    }

    /// The tag of a variant as a `u8` expression.
    fn tag(&self, variant_ident: &Ident) -> TokenStream {
        let value = self.value(variant_ident);
        quote! { (#value as ::core::primitive::u8) }
    }

    /// Evaluates every tag in a constant, so that a tag outside `0..=255`, such as the implicit
    /// one in `A = 255, B`, is a hard error (E0080) rather than a wrong or colliding tag at run
    /// time. Lints can't do this, as they are capped in dependencies.
    pub fn check_fit_in_u8(&self, input: &ItemEnum, use_discriminant: bool) -> TokenStream {
        if !use_discriminant {
            return TokenStream::new();
        }
        let name = &input.ident;
        let tags = input.variants.iter().map(|variant| {
            let value = self.value(&variant.ident);
            let tag = self.tag(&variant.ident);
            let message = format!(
                "borsh: the discriminant of `{}::{}` doesn't fit in a u8 tag (0..=255)",
                name, variant.ident
            );
            let panic = quote_spanned!(variant.ident.span()=> ::core::panic!(#message));
            quote! {{
                if (#value as ::core::primitive::i128) < 0
                    || (#value as ::core::primitive::i128) > 255
                {
                    #panic;
                }
                #tag
            }}
        });
        if input.generics.params.is_empty() {
            // Evaluated in an impl for the enum, where discriminants referring to `Self` resolve.
            // The reserved names keep the helper trait from shadowing the enum or making a
            // `Self::NAME` in a discriminant ambiguous. Each derive emits its own copy, so this
            // can't be an inherent impl.
            quote! {
                const _: () = {
                    trait __BorshTags {
                        const __BORSH_TAGS: &'static [::core::primitive::u8];
                    }
                    impl __BorshTags for #name {
                        const __BORSH_TAGS: &'static [::core::primitive::u8] = &[#(#tags),*];
                    }
                    let _ = <#name as __BorshTags>::__BORSH_TAGS;
                };
            }
        } else {
            // Discriminants of a generic enum can't refer to `Self`.
            quote! {
                const _: &[::core::primitive::u8] = &[#(#tags),*];
            }
        }
    }

    pub fn get(
        &self,
        variant_ident: &Ident,
        use_discriminant: bool,
        variant_idx: usize,
    ) -> syn::Result<TokenStream> {
        let variant_idx = u8::try_from(variant_idx).map_err(|err| {
            syn::Error::new(
                variant_ident.span(),
                format!("up to 256 enum variants are supported: {}", err),
            )
        })?;
        let result = if use_discriminant {
            self.tag(variant_ident)
        } else {
            quote! { #variant_idx }
        };
        Ok(result)
    }
}
