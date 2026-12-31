use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{Error, Fields, Ident, ItemStruct, Path, Result, Token, punctuated::Punctuated};

pub(super) fn expand(model: Path, mut item: ItemStruct) -> Result<TokenStream> {
    let name = &item.ident;
    let vis = &item.vis;
    let Fields::Named(fields) = &mut item.fields else {
        return Err(Error::new_spanned(name, "a view needs named fields"));
    };
    let mut assignments = Vec::new();
    for field in &mut fields.named {
        let target = field.ident.as_ref().expect("named field");
        let ty = &field.ty;
        let mut selected = None;
        for attr in std::mem::take(&mut field.attrs) {
            if !attr.path().is_ident("select") {
                field.attrs.push(attr);
            } else if selected.is_some() {
                return Err(Error::new_spanned(attr, "select one source field"));
            } else {
                selected = Some(
                    attr.parse_args_with(Punctuated::<Ident, Token![.]>::parse_separated_nonempty)?,
                );
            }
        }
        let path = selected.map_or_else(|| quote!(#target), |path| quote!(#path));
        let cfg = field.attrs.iter().filter(|a| a.path().is_ident("cfg"));
        assignments.push(quote_spanned!(target.span()=> #(#cfg)* #target: leaf::<#ty>(row.#path)));
    }

    // LinqR checks each named leaf's output type and captures its source column.
    // Keep the result independent of the proxy borrow for Fn(&Proxy) -> P.
    let projection = format_ident!("{name}Proj");
    Ok(quote! {
        #[derive(::kor::linqr::Projection)]
        #[linqr(crate = ::kor::linqr)]
        #item

        impl ::kor::Projection for #name {}

        impl #name {
            /// Select these fields in a LinqR query.
            #vis fn project(row: &<#model as ::kor::linqr::Queryable>::Proxy)
                -> impl ::kor::linqr::query::SelectShape<Out = Self> + use<>
            {
                // Point a type mismatch at the selected field, before the
                // combined projection would report an unsatisfied trait.
                fn leaf<T>(value: impl ::kor::linqr::capture::Leaf<Out = T>)
                    -> impl ::kor::linqr::capture::Leaf<Out = T> { value }
                #projection { #(#assignments,)* }
            }
        }
    })
}
