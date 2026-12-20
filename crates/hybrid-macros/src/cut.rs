//! `#[derive(CutTracked)]`: the journal cut's check of a struct or enum of game state over all
//! its fields (`hybrid_game::state::cut`).

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields};

pub(crate) fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let (dirty, clean) = match &input.data {
        Data::Struct(s) => {
            let fields = tracked_fields(&s.fields)?;
            let access: Vec<TokenStream> = fields
                .iter()
                .map(|f| match f {
                    Member::Named(ident) => quote!(self.#ident),
                    Member::Index(i) => {
                        let i = syn::Index::from(*i);
                        quote!(self.#i)
                    }
                })
                .collect();
            (
                quote!(false #( || (&&&CutField(&#access)).field_dirty() )*),
                quote!(#( (&mut CutFieldMut(&mut #access)).field_clean(); )*),
            )
        }
        Data::Enum(e) => {
            let mut dirty_arms = Vec::new();
            let mut clean_arms = Vec::new();
            for variant in &e.variants {
                let ident = &variant.ident;
                let fields = tracked_fields(&variant.fields)?;
                let bound: Vec<_> = fields
                    .iter()
                    .map(|f| match f {
                        Member::Named(ident) => format_ident!("__{}", ident),
                        Member::Index(i) => format_ident!("__f{}", i),
                    })
                    .collect();
                let pattern = match &variant.fields {
                    Fields::Unit => quote!(Self::#ident),
                    Fields::Named(_) => {
                        let names = fields.iter().map(|f| match f {
                            Member::Named(n) => n.clone(),
                            Member::Index(_) => unreachable!("named fields"),
                        });
                        quote!(Self::#ident { #( #names: #bound, )* .. })
                    }
                    Fields::Unnamed(u) => {
                        let slots = (0..u.unnamed.len()).map(|i| {
                            let at = fields
                                .iter()
                                .position(|f| matches!(f, Member::Index(j) if *j == i));
                            if let Some(k) = at {
                                let b = &bound[k];
                                quote!(#b)
                            } else {
                                quote!(_)
                            }
                        });
                        quote!(Self::#ident( #( #slots ),* ))
                    }
                };
                dirty_arms
                    .push(quote!(#pattern => false #( || (&&&CutField(#bound)).field_dirty() )*));
                clean_arms
                    .push(quote!(#pattern => { #( (&mut CutFieldMut(#bound)).field_clean(); )* }));
            }
            (
                quote!(match self { #( #dirty_arms, )* }),
                quote!(match self { #( #clean_arms, )* }),
            )
        }
        Data::Union(u) => {
            return Err(syn::Error::new(
                u.union_token.span,
                "CutTracked cannot be derived for unions",
            ));
        }
    };
    Ok(quote! {
        impl #impl_generics crate::state::cut::CutTracked for #name #ty_generics #where_clause {
            #[allow(unused_imports, clippy::needless_borrow, reason = "generated field dispatch")]
            fn cut_dirty(&self) -> bool {
                use crate::state::cut::{CutField, CutFieldCopy as _, CutFieldState as _, CutFieldTracked as _};
                #dirty
            }

            #[allow(unused_imports, unused_variables, clippy::needless_borrow, reason = "generated field dispatch")]
            fn cut_clean(&mut self) {
                use crate::state::cut::{CutFieldMut, CutFieldStateMut as _, CutFieldTrackedMut as _};
                #clean
            }
        }
    })
}

enum Member {
    Named(syn::Ident),
    Index(usize),
}

/// The fields the check looks at: all but those named `#[cut(state = "why")]`.
fn tracked_fields(fields: &Fields) -> syn::Result<Vec<Member>> {
    let mut out = Vec::new();
    for (i, field) in fields.iter().enumerate() {
        if is_state(field)? {
            continue;
        }
        out.push(match &field.ident {
            Some(ident) => Member::Named(ident.clone()),
            None => Member::Index(i),
        });
    }
    Ok(out)
}

/// Whether the field carries `#[cut(state = "why")]`; the reason is required.
fn is_state(field: &syn::Field) -> syn::Result<bool> {
    let mut state = false;
    for attr in &field.attrs {
        if !attr.path().is_ident("cut") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("state") {
                let why: syn::LitStr = meta.value()?.parse()?;
                if why.value().trim().is_empty() {
                    return Err(meta.error("`state` needs the reason the field holds no items"));
                }
                state = true;
                Ok(())
            } else {
                Err(meta.error("expected `state = \"why\"`"))
            }
        })?;
    }
    Ok(state)
}
