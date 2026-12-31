#![forbid(unsafe_code)]

//! Expand domain declarations independently of Cargo-based host discovery.

#[cfg(feature = "discovery")]
mod discovery;
#[cfg(feature = "entity")]
mod entity;
#[cfg(feature = "entity")]
mod view;

#[cfg(feature = "discovery")]
/// Compose the active direct contributors of the invoking package.
///
/// Returns `Result<AppBuilder, CompositionError>`. Names are the local Cargo
/// keys, including aliases. Installation follows sorted key order. The host
/// still decides which offer to use when several can supply the same input.
///
/// Each matching dependency must export `pub fn module() -> kor::Module`.
/// Use `kor::app!(without = ["vendor-kor-tools"])` or rename the dependency
/// to a plain key if it should remain a library in this application.
#[proc_macro]
pub fn app(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    discovery::app(input)
}

/// Declare a model on a struct, or its queryable predicates on an inherent impl.
#[cfg(feature = "entity")]
#[proc_macro_attribute]
pub fn entity(
    options: proc_macro::TokenStream,
    input: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    syn::parse_macro_input!(options as syn::parse::Nothing);
    match syn::parse_macro_input!(input as syn::Item) {
        syn::Item::Struct(item) => entity::expand(item),
        syn::Item::Impl(item) => Ok(quote::quote! {
            #[::kor::linqr::rules(crate = ::kor::linqr)]
            #item
        }),
        item => Err(syn::Error::new_spanned(
            item,
            "expected a named struct or inherent impl",
        )),
    }
    .unwrap_or_else(syn::Error::into_compile_error)
    .into()
}

/// Describe a unit enum or an embedded value, including fields excluded from queries.
#[cfg(feature = "entity")]
#[proc_macro_attribute]
pub fn value(
    options: proc_macro::TokenStream,
    input: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    syn::parse_macro_input!(options as syn::parse::Nothing);
    let item = syn::parse_macro_input!(input as syn::Item);
    entity::value(item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Project named fields from one model's query proxy.
#[cfg(feature = "entity")]
#[proc_macro_attribute]
pub fn view(
    model: proc_macro::TokenStream,
    input: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    let model = syn::parse_macro_input!(model as syn::Path);
    let item = syn::parse_macro_input!(input as syn::ItemStruct);
    view::expand(model, item)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
