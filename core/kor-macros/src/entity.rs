use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Error, Fields, ItemStruct, Meta, Result, Token, parse_quote, punctuated::Punctuated};

pub(super) fn expand(mut item: ItemStruct) -> Result<TokenStream> {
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
                if unique || !matches!(attr.meta, Meta::Path(_)) {
                    return Err(Error::new_spanned(
                        attr,
                        "use #[unique] once on a required field",
                    ));
                }
                unique = true;
                *attr = parse_quote!(#[linqr(note("kor.data", "unique", "tenant"))]);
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
            #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, ::linqr::Queryable)]
            #[linqr(transparent)]
            #[repr(transparent)]
            #vis struct #key(pub ::linqr::Uuid);

            impl #key {
                /// Reserve an identity before either side of a link is saved.
                pub fn fresh() -> Self {
                    Self(::kor::__fresh_id())
                }
            }

            impl ::kor::GeneratedIdentity for #name {
                fn fresh_id() -> Self::Key {
                    #key::fresh()
                }
            }
        }
    };

    let paths = paths(fields);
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
        #[derive(::linqr::Queryable)]
        #item

        impl ::kor::Entity for #name {
            const DECLARED_FIELDS: &'static [&'static str] = &[#(#declared_fields),*];
            fn declared_paths() -> ::std::vec::Vec<::std::vec::Vec<&'static str>> { #paths }
        }
    })
}

fn paths(fields: &syn::FieldsNamed) -> TokenStream {
    let declarations = fields.named.iter().map(|field| {
        let name = field.ident.as_ref().expect("named field").to_string();
        let name = name.trim_start_matches("r#");
        let cfg = field.attrs.iter().filter(|a| a.path().is_ident("cfg"));
        let ty = &field.ty;
        quote! {
            #(#cfg)*
            (&&::kor::declared::field::<#ty>()).declare(#name,&mut paths);
        }
    });
    quote! {
        use ::kor::declared::Declare as _;
        let mut paths=::std::vec::Vec::new();
        #(#declarations)*
        paths
    }
}

pub(super) fn value(item: ItemStruct) -> Result<TokenStream> {
    let Fields::Named(fields) = &item.fields else {
        return Err(Error::new_spanned(
            &item,
            "an embedded value needs named fields",
        ));
    };
    let paths = paths(fields);
    let name = &item.ident;
    Ok(quote! {
        #[derive(::linqr::Queryable)]
        #item
        impl ::kor::declared::Embedded for #name {
            fn paths() -> ::std::vec::Vec<::std::vec::Vec<&'static str>> { #paths }
        }
    })
}
