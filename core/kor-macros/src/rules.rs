//! LinqR 0.4.1's attribute expects policy construction to succeed. Keep
//! predicate lowering there, but use its fallible builders for model rules.
use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Attribute, Error, Expr, ExprLit, ImplItem, ItemImpl, Lit, LitStr, Meta, Result, Token,
    punctuated::Punctuated,
};

pub(super) fn expand(mut item: ItemImpl) -> Result<TokenStream> {
    let mut checks = Vec::new();
    for member in &mut item.items {
        let ImplItem::Fn(method) = member else {
            continue;
        };
        let mut marker = None;
        for attr in std::mem::take(&mut method.attrs) {
            if attr.path().is_ident("must") || attr.path().is_ident("should") {
                if marker.is_some() {
                    return Err(Error::new_spanned(
                        attr,
                        "choose one of #[must] or #[should]",
                    ));
                }
                marker = Some(attr);
            } else {
                method.attrs.push(attr);
            }
        }
        let Some(attr) = marker else { continue };
        let name = &method.sig.ident;
        let builder = if attr.path().is_ident("must") {
            quote!(must)
        } else {
            quote!(warn)
        };
        let args = if matches!(attr.meta, Meta::Path(_)) {
            vec![LitStr::new(
                name.to_string().trim_start_matches("r#"),
                name.span(),
            )]
        } else {
            attr.parse_args_with(Punctuated::<LitStr, Token![,]>::parse_terminated)?
                .into_iter()
                .collect()
        };
        let (code, description) = match args.as_slice() {
            [code] => (
                code,
                summary(&method.attrs).unwrap_or_else(|| format!("Rule {}", code.value())),
            ),
            [code, description] => (code, description.value()),
            _ => {
                return Err(Error::new_spanned(
                    attr,
                    "use a bare marker or supply a code and optional description",
                ));
            }
        };
        let cfg = method.attrs.iter().filter(|a| a.path().is_ident("cfg"));
        checks.push(quote! {
            #(#cfg)*
            {
                let _: fn(&Self) -> bool = Self::#name;
                policy = policy.#builder(#code, #description, |row| row.#name())?;
            }
        });
    }
    let model = &item.self_ty;
    let declarations = (!checks.is_empty()).then(|| quote! {
        impl ::kor::declared::Invariants for #model {
            fn invariants() -> ::core::result::Result<::linqr::policy::Policy<Self>, ::linqr::policy::RuleError> {
                let mut policy = ::linqr::policy::Policy::<Self>::new();
                #(#checks)*
                Ok(policy)
            }
        }
    });
    Ok(quote! {
        #[::linqr::rules]
        #item
        #declarations
    })
}

fn summary(attrs: &[Attribute]) -> Option<String> {
    let mut lines = Vec::new();
    for attr in attrs {
        if attr.path().is_ident("doc")
            && let Meta::NameValue(pair) = &attr.meta
            && let Expr::Lit(ExprLit {
                lit: Lit::Str(s), ..
            }) = &pair.value
        {
            lines.push(s.value().trim().to_owned());
        }
    }
    (!lines.is_empty()).then(|| lines.join(" "))
}
