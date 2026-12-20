use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, LitInt, LitStr, Type};

struct PacketAttr {
    state: syn::Ident,
    dir: syn::Ident,
    name: LitStr,
    cost: LitInt,
    bucket: LitStr,
}

#[derive(Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one flag per independent word of a `#[packet(...)]` field attribute"
)]
struct FieldAttr {
    varint: bool,
    varlong: bool,
    rest: bool,
    max_len: Option<syn::Expr>,
    finite: bool,
    range: Option<syn::ExprRange>,
    registry: Option<syn::Expr>,
    form: Option<syn::Path>,
    alias: Option<LitStr>,
}

/// Types that carry an unbounded amount of data and therefore need `max_len`.
const LIMITED: &[&str] = &[
    "String",
    "Vec",
    "Identifier",
    "RawBytes",
    "Nbt",
    "RawNbt",
    "Component",
    "BitSet",
];

fn last_segment(ty: &Type) -> Option<&syn::PathSegment> {
    match ty {
        Type::Path(p) => p.path.segments.last(),
        _ => None,
    }
}

/// Whether the type (or the type inside an `Option`) needs a length limit.
fn needs_limit(ty: &Type) -> bool {
    let Some(seg) = last_segment(ty) else {
        return false;
    };
    if seg.ident == "Option" {
        if let syn::PathArguments::AngleBracketed(args) = &seg.arguments
            && let Some(syn::GenericArgument::Type(inner)) = args.args.first()
        {
            return needs_limit(inner);
        }
        return false;
    }
    // Identifiers have a fixed Vanilla limit and decode without an explicit one.
    seg.ident != "Identifier" && LIMITED.iter().any(|l| seg.ident == l)
}

fn parse_packet_attr(input: &DeriveInput) -> syn::Result<PacketAttr> {
    let mut state = None;
    let mut dir = None;
    let mut name = None;
    let mut cost = LitInt::new("1", Span::call_site());
    let mut bucket = LitStr::new("default", Span::call_site());
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("packet")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("state") {
                state = Some(meta.value()?.parse::<syn::Ident>()?);
            } else if meta.path.is_ident("dir") {
                dir = Some(meta.value()?.parse::<syn::Ident>()?);
            } else if meta.path.is_ident("name") {
                name = Some(meta.value()?.parse::<LitStr>()?);
            } else if meta.path.is_ident("cost") {
                cost = meta.value()?.parse()?;
            } else if meta.path.is_ident("bucket") {
                bucket = meta.value()?.parse()?;
            } else {
                return Err(meta.error("unknown packet attribute"));
            }
            Ok(())
        })?;
    }
    let span = input.ident.span();
    Ok(PacketAttr {
        state: state.ok_or_else(|| syn::Error::new(span, "missing `state` in #[packet(...)]"))?,
        dir: dir.ok_or_else(|| syn::Error::new(span, "missing `dir` in #[packet(...)]"))?,
        name: name.ok_or_else(|| syn::Error::new(span, "missing `name` in #[packet(...)]"))?,
        cost,
        bucket,
    })
}

fn parse_field_attr(field: &syn::Field) -> syn::Result<FieldAttr> {
    let mut fa = FieldAttr::default();
    for attr in field.attrs.iter().filter(|a| a.path().is_ident("field")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("varint") {
                fa.varint = true;
            } else if meta.path.is_ident("varlong") {
                fa.varlong = true;
            } else if meta.path.is_ident("rest") {
                fa.rest = true;
            } else if meta.path.is_ident("finite") {
                fa.finite = true;
            } else if meta.path.is_ident("max_len") {
                fa.max_len = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("alias") {
                fa.alias = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("form") {
                let lit: LitStr = meta.value()?.parse()?;
                fa.form = Some(lit.parse()?);
            } else if meta.path.is_ident("registry") {
                fa.registry = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("range") {
                let lit: LitStr = meta.value()?.parse()?;
                fa.range = Some(lit.parse()?);
            } else {
                return Err(meta.error("unknown field attribute"));
            }
            Ok(())
        })?;
    }
    Ok(fa)
}

fn to_camel(s: &str) -> String {
    s.split(['_', '/'])
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// The value form of one field ([`hybrid_protocol::value`]): how it is written, read and
/// whether it is kept as wire bytes.
fn field_value(
    krate: &TokenStream,
    ty: &Type,
    name: &syn::Ident,
    access: &TokenStream,
    fa: &FieldAttr,
    enc: &TokenStream,
    dec: &TokenStream,
) -> (TokenStream, TokenStream, Option<TokenStream>) {
    let key = name.to_string().trim_start_matches("r#").to_owned();
    let missing = format!("missing field {key}");
    // A renamed field is still read under its old name.
    let read_key = fa.alias.as_ref().map_or_else(
        || quote!(#key),
        |alias| {
            quote! {
                if c.get(#key).is_none() && c.get(#alias).is_some() { #alias } else { #key }
            }
        },
    );
    if let Some(form) = &fa.form {
        return (
            quote! {
                c.insert(#key, #form::to_tag(&#access, names));
            },
            quote! {
                let #name: #ty = #form::from_tag(
                    c.get(#read_key).ok_or(#krate::codec::Error::Invalid(#missing))?,
                    names,
                )?;
            },
            None,
        );
    }
    if let Some(registry) = &fa.registry {
        return (
            quote! {
                #krate::value::put_registry(&mut c, #key, #registry, #access, names);
            },
            quote! {
                let #name: #ty = #krate::value::get_registry(c, #read_key, #registry, #missing, names)?;
            },
            None,
        );
    }
    (
        quote! {
            (&&#krate::value::Field::<#ty>::new()).put_field(
                &mut c, #key, &#access, names,
                |out: &mut ::std::vec::Vec<u8>| { #enc },
            );
        },
        quote! {
            let #name: #ty = (&&#krate::value::Field::<#ty>::new()).get_field(
                c, #read_key, #missing, names,
                |r: &mut #krate::codec::Reader<'_>| -> #krate::codec::Result<#ty> { Ok(#dec) },
            )?;
        },
        Some(quote! {
            if !(&&#krate::value::Field::<#ty>::new()).structured() {
                v.push(#key);
            }
        }),
    )
}

/// The `PacketFields` impl of a packet from its fields' parts ([`field_value`]).
fn fields_impl(
    krate: &TokenStream,
    input: &DeriveInput,
    value_puts: &[TokenStream],
    value_gets: &[TokenStream],
    value_wire: &[TokenStream],
    construct: &TokenStream,
) -> TokenStream {
    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    // A newtype packet's value is its one field's compound itself.
    let newtype = matches!(&input.data, Data::Struct(d) if matches!(&d.fields, Fields::Unnamed(f) if f.unnamed.len() == 1));
    let (flatten, wrap) = if newtype {
        (
            quote!(let c = #krate::value::flatten_newtype(c);),
            quote!(let c = &*#krate::value::wrap_newtype(c);),
        )
    } else {
        (TokenStream::new(), TokenStream::new())
    };
    quote! {
        #[allow(
            unused_imports,
            unused_variables,
            clippy::needless_question_mark,
            reason = "a packet without fields does not use its arguments; the wire closure \
                      reuses the decoder's expression"
        )]
        impl #impl_generics #krate::value::PacketFields for #ident #ty_generics #where_clause {
            fn to_value(&self, names: #krate::value::Names<'_>) -> #krate::value::Compound {
                use #krate::value::{Structured as _, Wire as _};
                let mut c = #krate::value::Compound::new();
                #(#value_puts)*
                #flatten
                c
            }

            fn from_value(
                c: &#krate::value::Compound,
                names: #krate::value::Names<'_>,
            ) -> #krate::codec::Result<Self> {
                use #krate::value::{Structured as _, Wire as _};
                #wrap
                #(#value_gets)*
                Ok(#construct)
            }

            fn wire_fields() -> ::std::vec::Vec<&'static str> {
                use #krate::value::{Structured as _, Wire as _};
                #[allow(unused_mut, reason = "a packet without wire fields adds none")]
                let mut v = ::std::vec::Vec::new();
                #(#value_wire)*
                v
            }
        }
    }
}

pub fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
    let attr = parse_packet_attr(input)?;
    let ident = &input.ident;
    let krate = quote!(::hybrid_protocol);

    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new(
            ident.span(),
            "#[derive(Packet)] supports structs only",
        ));
    };

    let mut encodes = Vec::new();
    let mut decodes = Vec::new();
    let mut names = Vec::new();
    let mut value_puts = Vec::new();
    let mut value_gets = Vec::new();
    let mut value_wire = Vec::new();
    for (i, field) in data.fields.iter().enumerate() {
        let fa = parse_field_attr(field)?;
        let ty = &field.ty;
        let name = field.ident.clone().unwrap_or_else(|| format_ident!("f{i}"));
        let access = if let Some(id) = &field.ident {
            quote!(self.#id)
        } else {
            let idx = syn::Index::from(i);
            quote!(self.#idx)
        };
        if needs_limit(ty) && fa.max_len.is_none() {
            return Err(syn::Error::new_spanned(
                ty,
                "strings, lists, byte arrays, NBT and components need #[field(max_len = N)] (SEC-02)",
            ));
        }
        let (enc, dec) = if fa.varint {
            (
                quote!(#krate::codec::write_varint(out, #access);),
                quote!(r.varint()?),
            )
        } else if fa.varlong {
            (
                quote!(#krate::codec::write_varlong(out, #access);),
                quote!(r.varlong()?),
            )
        } else if fa.rest {
            let Some(max) = &fa.max_len else {
                return Err(syn::Error::new_spanned(ty, "#[field(rest)] needs max_len"));
            };
            (
                quote!(#krate::codec::Rest::encode_rest(&#access, out);),
                quote!(<#ty as #krate::codec::Rest>::decode_rest(r, #max)?),
            )
        } else if let Some(max) = &fa.max_len {
            (
                quote!(#krate::codec::Encode::encode(&#access, out);),
                quote!(<#ty as #krate::codec::DecodeLimited>::decode_limited(r, #max)?),
            )
        } else {
            (
                quote!(#krate::codec::Encode::encode(&#access, out);),
                quote!(<#ty as #krate::codec::Decode>::decode(r)?),
            )
        };
        let mut checks = Vec::new();
        if fa.finite {
            checks.push(quote! {
                if !#name.is_finite() {
                    return Err(#krate::codec::Error::Invalid(concat!(stringify!(#ident), ".", stringify!(#name), " is not finite")));
                }
            });
        }
        if let Some(range) = &fa.range {
            checks.push(quote! {
                if !(#range).contains(&#name) {
                    return Err(#krate::codec::Error::Invalid(concat!(stringify!(#ident), ".", stringify!(#name), " out of range")));
                }
            });
        }
        let (put, get, wire) = field_value(&krate, ty, &name, &access, &fa, &enc, &dec);
        value_puts.push(put);
        value_gets.push(get);
        value_wire.extend(wire);
        encodes.push(enc);
        decodes.push(quote! {
            let #name: #ty = #dec;
            #(#checks)*
        });
        names.push(name);
    }

    let construct = match &data.fields {
        Fields::Named(_) => quote!(Self { #(#names),* }),
        Fields::Unnamed(_) => quote!(Self(#(#names),*)),
        Fields::Unit => quote!(Self),
    };

    let state = &attr.state;
    let dir = &attr.dir;
    let state_mod = format_ident!("{}", state.to_string().to_lowercase());
    let dir_mod = format_ident!("{}", dir.to_string().to_lowercase());
    let name = attr.name.value();
    let const_name = format_ident!("{}", name.replace('/', "_").to_uppercase());
    let cost = &attr.cost;
    let bucket = format_ident!("{}", to_camel(&attr.bucket.value()));
    let name_lit = &attr.name;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let fields_impl = fields_impl(
        &krate,
        input,
        &value_puts,
        &value_gets,
        &value_wire,
        &construct,
    );

    Ok(quote! {
        impl #impl_generics #krate::codec::Encode for #ident #ty_generics #where_clause {
            #[allow(unused_variables, reason = "a packet without fields does not use its arguments")]
            fn encode(&self, out: &mut ::std::vec::Vec<u8>) {
                #(#encodes)*
            }
        }

        impl #impl_generics #krate::codec::Decode for #ident #ty_generics #where_clause {
            #[allow(unused_variables, reason = "a packet without fields does not use its arguments")]
            fn decode(r: &mut #krate::codec::Reader<'_>) -> #krate::codec::Result<Self> {
                #(#decodes)*
                Ok(#construct)
            }
        }

        #fields_impl

        impl #impl_generics #krate::Packet for #ident #ty_generics #where_clause {
            const ID: i32 = #krate::ids::#state_mod::#dir_mod::#const_name;
            const NAME: &'static str = #name_lit;
            const STATE: #krate::State = #krate::State::#state;
            const DIRECTION: #krate::Direction = #krate::Direction::#dir;
            const COST: u16 = #cost;
            const BUCKET: #krate::Bucket = #krate::Bucket::#bucket;
        }
    })
}
