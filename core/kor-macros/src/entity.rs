use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Error, Fields, ItemStruct, Meta, Result, Token, parse_quote, punctuated::Punctuated};

pub(super) fn expand(mut item: ItemStruct) -> Result<TokenStream> {
    if !item.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &item.generics,
            "declare a concrete entity so its local rules can be bound",
        ));
    }
    let name = &item.ident;
    let vis = &item.vis;
    let Fields::Named(fields) = &mut item.fields else {
        return Err(Error::new_spanned(name, "an entity needs named fields"));
    };

    let mut declared = false;
    for field in &mut fields.named {
        declared |= field.ident.as_ref().is_some_and(|id| id == "id");
        let mut unique = false;
        for attr in &mut field.attrs {
            if attr.path().is_ident("key") {
                if !matches!(attr.meta, Meta::Path(_)) {
                    return Err(Error::new_spanned(attr, "use #[key] on each key field"));
                }
                *attr = parse_quote!(#[linqr(key)]);
                declared = true;
            } else if attr.path().is_ident("unique") {
                if unique {
                    return Err(Error::new_spanned(
                        attr,
                        "use #[unique] once on a required field",
                    ));
                }
                unique = true;
                let axis = if matches!(attr.meta, Meta::Path(_)) {
                    String::new()
                } else {
                    let axis = attr.parse_args::<syn::LitStr>()?;
                    if axis.value().is_empty() {
                        return Err(Error::new_spanned(
                            axis,
                            "name a scope key or use #[unique]",
                        ));
                    }
                    axis.value()
                };
                *attr = parse_quote!(#[linqr(note("kor.data", "unique", #axis))]);
            } else if attr.path().is_ident("linqr") {
                let args = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                declared |= args.iter().any(|meta| meta.path().is_ident("key"));
            }
        }
    }

    let identity = if declared {
        TokenStream::new()
    } else {
        let key = format_ident!("{name}Id");
        fields.named.insert(0, parse_quote!(pub id: #key));
        quote! {
            #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, ::kor::linqr::Queryable)]
            #[linqr(transparent, crate = ::kor::linqr)]
            #[repr(transparent)]
            #vis struct #key(pub ::kor::linqr::Uuid);

            impl #key {
                /// Reserve an identity before either side of a link is saved.
                pub fn fresh() -> Self {
                    Self(::kor::__fresh_id())
                }
            }

            impl ::core::fmt::Display for #key {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    ::core::fmt::Display::fmt(&self.0, f)
                }
            }

            impl ::core::str::FromStr for #key {
                type Err = ::kor::linqr::DecodeError;

                fn from_str(text: &str) -> ::core::result::Result<Self, Self::Err> {
                    ::kor::linqr::Uuid::parse_str(text).map(Self)
                        .ok_or_else(|| ::kor::linqr::DecodeError::new(
                            concat!("invalid UUID for ", stringify!(#key))
                        ))
                }
            }

            impl ::kor::GeneratedIdentity for #name {
                fn fresh_id() -> Self::Key {
                    #key::fresh()
                }
            }
        }
    };

    let (paths, protection) = declarations(fields)?;
    let declared_fields = fields
        .named
        .iter()
        .map(|field| {
            let name = field.ident.as_ref().expect("named field").to_string();
            let name = name.trim_start_matches("r#");
            let cfg = field.attrs.iter().filter(|a| a.path().is_ident("cfg"));
            quote!(#(#cfg)* #name)
        })
        .collect::<Vec<_>>();

    Ok(quote! {
        #identity
        #[derive(::kor::linqr::Queryable)]
        #[linqr(crate = ::kor::linqr)]
        #item

        impl ::kor::Entity for #name {
            const DECLARED_FIELDS: &'static [&'static str] = &[#(#declared_fields),*];
            fn model_policy() -> ::core::result::Result<::kor::linqr::policy::Policy<Self>, ::kor::linqr::policy::RuleError> {
                use ::kor::declared::PolicySource as _;
                (&&::kor::declared::field::<#name>()).local_policy()
            }
            fn is_protected(path: &[&str]) -> bool { (#protection).unwrap_or(false) }
            fn declared_paths() -> ::std::vec::Vec<::std::vec::Vec<&'static str>> { #paths }
        }
    })
}

// A hint follows the author's declared path, even when a query skips the
// field or a provider names it differently. Each value knows its own shape.
fn declarations(fields: &mut syn::FieldsNamed) -> Result<(TokenStream, TokenStream)> {
    let mut declarations = Vec::new();
    let mut arms = Vec::new();
    for field in &mut fields.named {
        let mut marked = false;
        for attr in std::mem::take(&mut field.attrs) {
            if !attr.path().is_ident("protected") {
                field.attrs.push(attr);
            } else if marked || !matches!(attr.meta, Meta::Path(_)) {
                return Err(Error::new_spanned(attr, "use #[protected] once on a field"));
            } else {
                marked = true;
            }
        }
        let name = field.ident.as_ref().expect("named field").to_string();
        let name = name.trim_start_matches("r#");
        let ty = &field.ty;
        let cfg = field
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("cfg"))
            .collect::<Vec<_>>();
        declarations.push(quote! {
            #(#cfg)*
            (&&::kor::declared::field::<#ty>()).declare(#name, &mut paths);
        });
        arms.push(quote! {
            #(#cfg)*
            [#name, tail @ ..] => {
                use ::kor::declared::Declare as _;
                (&&::kor::declared::field::<#ty>()).protection(tail, #marked)
            }
        });
    }
    let paths = quote! {
        use ::kor::declared::Declare as _;
        let mut paths = ::std::vec::Vec::new();
        #(#declarations)*
        paths
    };
    let protection = quote!(match path { #(#arms)* _ => ::core::option::Option::None });
    Ok((paths, protection))
}

pub(super) fn value(item: syn::Item) -> Result<TokenStream> {
    if let syn::Item::Enum(mut item) = item {
        let mut defaults: Vec<syn::Path> = vec![
            parse_quote!(Clone),
            parse_quote!(Copy),
            parse_quote!(Debug),
            parse_quote!(PartialEq),
            parse_quote!(Eq),
            parse_quote!(::kor::linqr::Queryable),
        ];
        for attr in item.attrs.iter().filter(|a| a.path().is_ident("derive")) {
            let supplied =
                attr.parse_args_with(Punctuated::<syn::Path, Token![,]>::parse_terminated)?;
            defaults.retain(|d| {
                !supplied
                    .iter()
                    .any(|s| s.segments.last().unwrap().ident == d.segments.last().unwrap().ident)
            });
        }
        item.attrs
            .push(parse_quote!(#[linqr(crate = ::kor::linqr)]));
        return Ok(quote! {
            #[derive(#(#defaults),*)]
            #item
        });
    }
    let syn::Item::Struct(mut item) = item else {
        return Err(Error::new_spanned(
            item,
            "expected a named struct or a unit enum",
        ));
    };
    let Fields::Named(fields) = &mut item.fields else {
        return Err(Error::new_spanned(
            &item,
            "an embedded value needs named fields",
        ));
    };
    let (paths, protection) = declarations(fields)?;
    let name = &item.ident;
    Ok(quote! {
        #[derive(::kor::linqr::Queryable)]
        #[linqr(crate = ::kor::linqr)]
        #item
        impl ::kor::declared::Embedded for #name {
            fn protection(path: &[&str]) -> ::core::option::Option<bool> { #protection }
            fn paths() -> ::std::vec::Vec<::std::vec::Vec<&'static str>> { #paths }
        }
    })
}
