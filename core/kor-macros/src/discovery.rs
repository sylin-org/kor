use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Error, LitStr, Result, Token, bracketed};
use toml_edit::{Document, Item, TableLike};

pub(super) fn app(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let args = syn::parse_macro_input!(input as Options);
    expand(args)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

struct Options {
    kor: Ident,
    without: BTreeSet<String>,
    using: Vec<TokenTree>,
}

impl Parse for Options {
    fn parse(input: ParseStream) -> Result<Self> {
        let kor = input.parse()?;
        input.parse::<Token![;]>()?;
        let mut without = BTreeSet::new();
        let mut using = Vec::new();
        let mut seen = BTreeSet::new();
        while !input.is_empty() {
            let key = input.parse::<Ident>()?;
            if !seen.insert(key.to_string()) {
                return Err(Error::new(key.span(), "duplicate discovery option"));
            }
            input.parse::<Token![=]>()?;
            let list;
            bracketed!(list in input);
            if key == "using" {
                using.extend(list.parse_terminated(<TokenTree as Parse>::parse, Token![,])?);
            } else if key == "without" {
                for key in list.parse_terminated(<LitStr as Parse>::parse, Token![,])? {
                    if !without.insert(key.value()) {
                        return Err(Error::new(key.span(), "duplicate contributor name"));
                    }
                }
            } else {
                return Err(Error::new(key.span(), "expected `using` or `without`"));
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(Self {
            kor,
            without,
            using,
        })
    }
}

fn expand(args: Options) -> Result<TokenStream> {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR").ok_or_else(|| {
        Error::new(
            Span::call_site(),
            "use Cargo or compose with App::builder()",
        )
    })?;
    let source =
        std::fs::read_to_string(PathBuf::from(dir).join("Cargo.toml")).map_err(|error| {
            Error::new(
                Span::call_site(),
                format!("cannot read Cargo.toml: {error}"),
            )
        })?;
    compose(&source, args)
}

fn matches_key(key: &str) -> bool {
    let mut segments = key.split('-').peekable();
    while let Some(part) = segments.next() {
        if part == "kor" && segments.peek().is_some_and(|name| !name.is_empty()) {
            return true;
        }
    }
    false
}

fn unsupported(key: &str, reason: &str) -> Error {
    Error::new(
        Span::call_site(),
        format!(
            "{reason} for `{key}`. Use `kor::app!(without = [\"{key}\"])` or a plain Cargo alias and compose it explicitly."
        ),
    )
}

fn compose(source: &str, args: Options) -> Result<TokenStream> {
    let manifest = Document::parse(source)
        .map_err(|_| Error::new(Span::call_site(), "cannot parse application Cargo.toml"))?;
    let root = manifest.as_table();
    let features = root.get("features").and_then(Item::as_table_like);
    let mut entries = BTreeMap::<&str, Vec<TokenStream>>::new();
    let targets = root.get("target").and_then(Item::as_table_like);
    let tables = targets
        .into_iter()
        .flat_map(TableLike::iter)
        .filter_map(|(key, value)| Some((Some(key), value.as_table_like()?)));
    for (target, table) in std::iter::once((None, root as &dyn TableLike)).chain(tables) {
        let Some(deps) = table.get("dependencies").and_then(Item::as_table_like) else {
            continue;
        };
        for (key, spec) in deps.iter().filter(|(key, _)| matches_key(key)) {
            let conditions = entries.entry(key).or_default();
            if args.without.contains(key) {
                continue;
            }
            let target = target.map(|t| target_predicate(key, t)).transpose()?;
            let optional = spec.get("optional").and_then(Item::as_bool) == Some(true);
            let feature = optional.then(|| feature_predicate(key, features));
            let gates = target.into_iter().chain(feature);
            conditions.push(quote!(all(#(#gates),*)));
        }
    }
    for key in args.without {
        if entries.remove(key.as_str()).is_none() {
            return Err(Error::new(
                Span::call_site(),
                format!("`{key}` is not a direct contributor. Check its local key in Cargo.toml."),
            ));
        }
    }
    let kor = args.kor;
    let values = args.using;
    let setups: Vec<_> = (0..values.len())
        .map(|i| format_ident!("__kor_setup_{i}", span = Span::mixed_site()))
        .collect();
    let mut calls = Vec::new();
    for (key, conditions) in entries {
        let path = syn::parse_str::<Ident>(&key.replace('-', "_"))
            .map_err(|_| unsupported(key, "invalid Rust crate name"))?;
        calls.push(quote! {
            #[cfg(any(#(#conditions),*))]
            let app = {
                let contributor = ::#path::module();
                #(#setups.accept(&contributor);)*
                let module = ::core::convert::Into::<#kor::Module>::into(contributor);
                app.with_named(#key, #kor::Module::from_dependency(#key, module))?
            };
        });
    }
    Ok(quote!({
        // Make manifest-only edits visible to incremental compilation.
        const _: &[u8] = ::core::include_bytes!(::core::concat!(::core::env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
        // Evaluate outside the closure so `?` and `.await` belong to the caller.
        let (#(mut #setups,)*) = (#(#values,)*);
        (move || -> ::core::result::Result<#kor::AppBuilder, #kor::CompositionError> {
            let app = #kor::App::builder();
            #(#calls)*
            #(let app = #setups.install(app);)*
            ::core::result::Result::Ok(app)
        })()
    }))
}

// Leave target evaluation to the caller's rustc, including during cross-builds.
fn target_predicate(key: &str, target: &str) -> Result<TokenStream> {
    let predicate: TokenStream = target
        .strip_prefix("cfg(")
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|predicate| predicate.parse().ok())
        .ok_or_else(|| unsupported(key, "expected a cfg(...) target instead of a target triple"))?;
    // Crate-local cfg values may be true in rustc even though Cargo did not
    // include the dependency when evaluating the target table.
    fn crate_local(token: TokenTree) -> bool {
        match token {
            TokenTree::Group(group) => group.stream().into_iter().any(crate_local),
            TokenTree::Ident(key) => {
                matches!(
                    key.to_string().as_str(),
                    "feature" | "test" | "debug_assertions" | "proc_macro"
                )
            }
            _ => false,
        }
    }
    if predicate.clone().into_iter().any(crate_local) {
        return Err(unsupported(
            key,
            "expected a target cfg, found a crate-local cfg",
        ));
    }
    Ok(predicate)
}

// Cargo sets cfg(feature) for every enabled feature, including those reached
// transitively. A dep:key entry disables the implicit feature. A key/feature
// edge also enables the dependency, while key?/feature only forwards to it.
fn feature_predicate(key: &str, features: Option<&dyn TableLike>) -> TokenStream {
    let mut implicit = true;
    let mut enabled_by = Vec::new();
    for (name, entries) in features.into_iter().flat_map(TableLike::iter) {
        for item in entries
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
        {
            if item.strip_prefix("dep:") == Some(key) {
                implicit = false;
                enabled_by.push(name);
            } else if item.split_once('/').is_some_and(|(dep, _)| dep == key) {
                enabled_by.push(name);
            }
        }
    }
    if implicit {
        enabled_by.push(key);
    }
    quote!(any(#(feature = #enabled_by),*))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_the_manifest_key_before_converting_to_a_rust_identifier() {
        for key in ["kor-counter", "acme-kor-counter", "acme-europe-kor-counter"] {
            assert!(matches_key(key), "{key}");
        }
        for key in [
            "kor",
            "kor-",
            "kor--",
            "KOR-counter",
            "mykor-counter",
            "acme-kor",
            "korcounter",
            "acme_kor_counter",
        ] {
            assert!(!matches_key(key), "{key}");
        }
    }

    #[test]
    fn a_local_key_with_overlapping_target_conditions_has_one_factory_call() {
        let source = r#"
            [target.'cfg(windows)'.dependencies]
            vendor-kor-counter.workspace = true
            [target.'cfg(target_arch = "x86_64")'.dependencies]
            vendor-kor-counter.workspace = true
        "#;
        let code = compose(source, syn::parse_str("engine;").unwrap())
            .unwrap()
            .to_string();
        assert!(code.contains("windows"));
        assert!(code.contains("target_arch"));
        assert_eq!(code.matches("from_dependency").count(), 1);
    }

    #[test]
    fn unsupported_target_can_be_excluded_before_expansion() {
        assert!(target_predicate("kor-reader", "cfg(not(test))").is_err());
        assert!(target_predicate("kor-reader", "cfg(target_feature = \"sse2\")").is_ok());
        let source = "[target.wasm32-unknown-unknown.dependencies]\nkor-reader = '1'";
        let error = compose(source, syn::parse_str("engine;").unwrap()).unwrap_err();
        assert!(error.to_string().contains("without = [\"kor-reader\"]"));
        let args = syn::parse_str(r#"engine; without = ["kor-reader"]"#).unwrap();
        assert!(
            !compose(source, args)
                .unwrap()
                .to_string()
                .contains("kor_reader")
        );
    }

    #[test]
    fn setup_and_exclusions_each_have_one_list() {
        for duplicates in ["using = [], using = [x]", "without = [], without = []"] {
            assert!(syn::parse_str::<Options>(&format!("engine; {duplicates}")).is_err());
        }
    }

    #[test]
    fn misspelled_exclusions_do_not_silently_include_a_contributor() {
        let source = "[dependencies]\nkor-reader = '1'";
        let args = syn::parse_str(r#"engine; without = ["kor-reder"]"#).unwrap();
        assert!(
            compose(source, args)
                .unwrap_err()
                .to_string()
                .contains("kor-reder")
        );
        assert!(
            syn::parse_str::<Options>(r#"engine; without = ["kor-reader", "kor-reader"]"#).is_err()
        );
    }
}
