// `unreachable` is left out: darling's generated `FromField` code uses it
#![cfg_attr(
    not(test),
    deny(
        clippy::disallowed_methods,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unwrap_used
    )
)]

mod default_attr;
mod normalize_type_path;

use darling::{ast, FromDeriveInput, FromField};
use default_attr::*;
use normalize_type_path::*;
use proc_macro::TokenStream;
use quote::*;
use syn::spanned::Spanned;

/// Derives the `EnvStruct` trait for a struct or enum.
#[proc_macro_derive(EnvStruct, attributes(env))]
pub fn derive(input: TokenStream) -> TokenStream {
    let derive_input = syn::parse_macro_input!(input as syn::DeriveInput);
    match EnvStructInputReceiver::from_derive_input(&derive_input) {
        Ok(mut receiver) => {
            let errors = expand_from_str(&mut receiver);
            quote! { #errors #receiver }.into()
        }
        Err(err) => err.write_errors().into(),
    }
}

/// Folds `#[env(from_str)]` into the field's `with` as `::envstruct::WithFromStr::<FieldType>`, so
/// every place the derive reads a parser sees one expression. A field naming both parsers is an
/// error at the field; its own tokens still expand, the `compile_error` alone fails the build.
fn expand_from_str(receiver: &mut EnvStructInputReceiver) -> proc_macro2::TokenStream {
    let mut errors = proc_macro2::TokenStream::new();
    if let ast::Data::Struct(fields) = &mut receiver.data {
        for field in fields.fields.iter_mut() {
            if !field.from_str {
                continue;
            }
            let ty = &field.ty;
            if field.with.is_some() {
                let err = syn::Error::new_spanned(
                    ty,
                    "`from_str` and `with` both name the field's parser: keep one",
                );
                let tokens = err.to_compile_error();
                errors.extend(tokens);
            } else {
                let span = ty.span();
                field.with = Some(syn::parse_quote_spanned! { span =>
                    ::envstruct::WithFromStr::<#ty>
                });
            }
        }
    }
    errors
}

/// Receiver for the `EnvStruct` derive input.
#[derive(Debug, FromDeriveInput)]
#[darling(attributes(env), supports(any))]
struct EnvStructInputReceiver {
    ident: syn::Ident,
    generics: syn::Generics,
    data: ast::Data<(), EnvStructFieldReceiver>,
    /// A check across the struct's fields, `fn(&Self, &mut envstruct::RefineCtx<'_>)`, run by
    /// `collect_from_env_vars` once the struct is built.
    refine: Option<syn::Path>,
}

/// Receiver for the fields of the `EnvStruct`.
#[derive(Debug, FromField)]
#[darling(attributes(env))]
struct EnvStructFieldReceiver {
    ident: Option<syn::Ident>,
    ty: syn::Type,
    name: Option<String>,
    default: Option<DefaultAttr>,
    /// Reads the field through its own `std::str::FromStr`, as if it were written
    /// `with = ::envstruct::WithFromStr::<FieldType>`; together with `with`, a compile error.
    #[darling(default)]
    from_str: bool,
    with: Option<syn::Expr>,
    #[darling(default)]
    flatten: bool,
    #[darling(default)]
    skip: bool,
    /// The field is a switch (`envstruct::Gate`): while it is off, what was recorded while the
    /// struct was parsed is switched off (`envstruct::IssueSink::switch_off`), and a field that
    /// failed takes its declared default, else `Default::default()`.
    #[darling(default)]
    gate: bool,
    /// The field's variables hold secrets: their values are shown nowhere, in an error, an issue
    /// or the usage table.
    #[darling(default)]
    secret: bool,
}

impl EnvStructFieldReceiver {
    /// Generates a token stream for the field name or index.
    pub fn name_exr(&self, index: usize) -> proc_macro2::TokenStream {
        self.ident
            .as_ref()
            .map(quote::ToTokens::to_token_stream)
            .unwrap_or_else(|| {
                let index = syn::Index::from(index);
                quote!(#index)
            })
    }

    /// Generates a token stream for the field type.
    pub fn type_expr(&self) -> proc_macro2::TokenStream {
        self.with
            .as_ref()
            .map(|ty| quote_spanned! { ty.span() => #ty })
            .unwrap_or({
                let ty = normalize_type_path(&self.ty);
                quote_spanned! { ty.span() => #ty }
            })
    }

    /// Generates a token stream for the default value of the field.
    pub fn default_expr(&self) -> proc_macro2::TokenStream {
        self.default
            .as_ref()
            .map(|default| match default {
                DefaultAttr::String(str) => {
                    quote!(::core::option::Option::Some(#str))
                }
                DefaultAttr::Type(typ) => {
                    quote!(::core::option::Option::Some(&::std::string::ToString::to_string(&#typ)))
                }
                DefaultAttr::Default => {
                    let ty = &self.ty;
                    quote!(::core::option::Option::Some(&::std::string::ToString::to_string(
                        &<#ty as ::core::default::Default>::default()
                    )))
                }
            })
            .unwrap_or_else(|| quote!(::core::option::Option::None))
    }

    /// Generates a token stream for the environment variable name.
    pub fn var_name_expr(&self) -> proc_macro2::TokenStream {
        let var_name = self.name.clone().unwrap_or_else(|| {
            self.ident
                .as_ref()
                .map(|v| syn::ext::IdentExt::unraw(v).to_string())
                .unwrap_or_default()
        });

        if self.flatten {
            quote!(&prefix)
        } else {
            quote!(::envstruct::concat_env_name(&prefix, #var_name))
        }
    }
}

impl ToTokens for EnvStructInputReceiver {
    fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
        let EnvStructInputReceiver {
            ident,
            generics,
            data,
            refine,
        } = self;
        let (imp, ty, where_clause) = generics.split_for_impl();

        let impl_block = match data {
            ast::Data::Enum(_) if refine.is_some() => {
                quote! { ::core::compile_error!("`#[env(refine = ...)]` applies to a struct, not an enum"); }
            }
            ast::Data::Enum(_) => {
                quote_spanned! {ty.span() =>
                    impl #imp ::envstruct::EnvParsePrimitive for #ident #ty #where_clause {
                        fn parse(val: &str) -> ::core::result::Result<Self, ::envstruct::BoxError> {
                            ::core::result::Result::Ok(val.parse::<#ident>()?)
                        }
                    }
                }
            }
            ast::Data::Struct(fields) => {
                let field_exprs: Vec<_> = fields
                    .iter()
                    .enumerate()
                    .map(|(index, field)| {
                        let field_name = field.name_exr(index);
                        let field_type = field.type_expr();
                        let var_default = field.default_expr();
                        let var_name_expr = field.var_name_expr();

                        if field.skip {
                             quote_spanned! {field.ty.span() =>
                                #field_name: ::core::default::Default::default()
                            }
                        } else if field.secret {
                            quote_spanned! {field.ty.span() =>
                                #field_name: ::core::convert::Into::into(
                                    #field_type::parse_from_env_vars(vars, #var_name_expr, #var_default)
                                        .map_err(::envstruct::EnvStructError::into_secret)?
                                )
                            }
                        } else {
                            quote_spanned! {field.ty.span() =>
                                #field_name: ::core::convert::Into::into(#field_type::parse_from_env_vars(vars, #var_name_expr, #var_default)?)
                            }
                        }

                    })
                    .collect();

                let inspect_exprs: Vec<_> = fields
                    .iter()
                    .filter(|field| !field.skip)
                    .map(|field| {
                        let field_type = field.type_expr();
                        let var_default = field.default_expr();
                        let var_name_expr = field.var_name_expr();
                        if field.secret {
                            quote_spanned! {field.ty.span() =>
                                ::envstruct::secret_entries(
                                    #field_type::get_env_entries(#var_name_expr, #var_default)
                                        .map_err(::envstruct::EnvStructError::into_secret)?
                                )
                            }
                        } else {
                            quote_spanned! {field.ty.span() =>
                                #field_type::get_env_entries(#var_name_expr, #var_default)?
                            }
                        }
                    })
                    .collect();

                let collect_fn = collect_fn(fields, refine.as_ref());
                let env_var_fn = env_var_fn(fields);

                quote! {
                    #[allow(clippy::useless_conversion)]
                    impl #imp ::envstruct::EnvParseNested for #ident #ty #where_clause {
                        fn parse_from_env_var(
                            prefix: impl ::core::convert::AsRef<str>,
                            default: ::core::option::Option<&str>,
                        ) -> ::core::result::Result<Self, ::envstruct::EnvStructError> {
                            <Self as ::envstruct::EnvParseNested>::parse_from_env_vars(&::envstruct::EnvVars::process(), prefix, default)
                        }

                        fn parse_from_env_vars(
                            vars: &::envstruct::EnvVars,
                            prefix: impl ::core::convert::AsRef<str>,
                            default: ::core::option::Option<&str>,
                        ) -> ::core::result::Result<Self, ::envstruct::EnvStructError> {
                            ::core::result::Result::Ok(Self {
                                #( #field_exprs, )*
                            })
                        }

                        fn get_env_entries(
                            prefix: impl ::core::convert::AsRef<str>,
                            default: ::core::option::Option<&str>,
                        ) -> ::core::result::Result<::std::vec::Vec<::envstruct::EnvEntry>, ::envstruct::EnvStructError> {
                            ::core::result::Result::Ok(
                                ::std::vec![#( #inspect_exprs, )*]
                                    .into_iter()
                                    .flatten()
                                    .collect(),
                            )
                        }

                        #collect_fn

                        #env_var_fn
                    }
                }
            }
        };

        // The generated code calls trait functions on the field types (`u16::parse_from_env_vars`),
        // which resolve only with the traits in scope. A user who imports just the derive has the
        // prelude nowhere, so the impl shares a block with the trait imports; `as _` binds no name,
        // shadowing nothing of the user's. `EnvParseNested` is in scope inside its own impl
        // already; it is imported too, so the block does not lean on that rule.
        tokens.extend(quote! {
            const _: () = {
                use ::envstruct::{EnvParseNested as _, EnvParsePrimitive as _};

                #impl_block
            };
        });
    }
}

/// Generates `collect_from_env_vars`: the gates are parsed first and decide whether the section is
/// off; every other field is parsed with its issues recorded; the struct is built when every field
/// parsed, or, while the section is off, with a stand-in for a field that failed: its declared
/// default, else `Default::default()`; `refine` runs when every field of its own parsed. A section
/// off is then switched off in the sink: everything recorded since its parse started.
fn collect_fn(
    fields: &ast::Fields<EnvStructFieldReceiver>,
    refine: Option<&syn::Path>,
) -> proc_macro2::TokenStream {
    if let Some(field) = fields.iter().find(|field| field.skip && field.gate) {
        return quote_spanned! {field.ty.span() =>
            ::core::compile_error!("a `#[env(skip)]` field cannot be a `#[env(gate)]`");
        };
    }

    let local = |index: usize| format_ident!("__envstruct_field_{}", index);
    let parsed: Vec<_> = fields
        .iter()
        .enumerate()
        .filter(|(_, field)| !field.skip)
        .collect();
    // `body` run as a `#[env(secret)]` field's parse: whatever it records into `sink` is hidden.
    let secretly = |field: &EnvStructFieldReceiver,
                    sink: &proc_macro2::TokenStream,
                    body: proc_macro2::TokenStream| {
        if field.secret {
            quote! {
                {
                    #sink.enter_secret();
                    let __envstruct_value = #body;
                    #sink.leave_secret();
                    __envstruct_value
                }
            }
        } else {
            body
        }
    };
    // The parse of `field` from the variables `vars` into the sink `sink`, an `Option` of the type
    // it reads; the field's own parse and the stand-in of its declared default share it.
    let parse_expr = |field: &EnvStructFieldReceiver,
                      vars: proc_macro2::TokenStream,
                      sink: proc_macro2::TokenStream| {
        let var_default = field.default_expr();
        let var_name_expr = field.var_name_expr();
        let parse = match &field.with {
            Some(with) => quote_spanned! {with.span() =>
                ::envstruct::collected(#with::parse_from_env_vars(#vars, #var_name_expr, #var_default), #sink)
            },
            None => {
                let field_type = field.type_expr();
                quote_spanned! {field.ty.span() =>
                    #field_type::collect_from_env_vars(#vars, #var_name_expr, #var_default, #sink)
                }
            }
        };
        secretly(field, &sink, parse)
    };
    let parse_stmt = |index: usize, field: &EnvStructFieldReceiver| {
        let local = local(index);
        let ty = &field.ty;
        let parse = parse_expr(field, quote!(vars), quote!(sink));
        quote_spanned! {field.ty.span() =>
            let #local: ::core::option::Option<#ty> = #parse.map(::core::convert::Into::into);
        }
    };

    let gate_stmts: Vec<_> = parsed
        .iter()
        .filter(|(_, field)| field.gate)
        .map(|(index, field)| parse_stmt(*index, field))
        .collect();
    let field_stmts: Vec<_> = parsed
        .iter()
        .filter(|(_, field)| !field.gate)
        .map(|(index, field)| parse_stmt(*index, field))
        .collect();

    let names: Vec<_> = parsed
        .iter()
        .map(|(index, field)| field.name_exr(*index))
        .collect();
    let locals: Vec<_> = parsed.iter().map(|(index, _)| local(*index)).collect();
    let skipped: Vec<_> = fields
        .iter()
        .enumerate()
        .filter(|(_, field)| field.skip)
        .map(|(index, field)| field.name_exr(index))
        .collect();

    let built = if locals.is_empty() {
        quote! { ::core::option::Option::Some(Self { #( #skipped: ::core::default::Default::default(), )* }) }
    } else {
        quote! {
            match ( #( #locals, )* ) {
                ( #( ::core::option::Option::Some(#locals), )* ) => ::core::option::Option::Some(Self {
                    #( #names: #locals, )*
                    #( #skipped: ::core::default::Default::default(), )*
                }),
                _ => ::core::option::Option::None,
            }
        }
    };

    let gates: Vec<_> = parsed.iter().filter(|(_, field)| field.gate).collect();
    let (off_stmts, this, switch_off_failed, switch_off_parsed) = if gates.is_empty() {
        (quote! {}, built, quote! {}, quote! {})
    } else {
        let gate_checks: Vec<_> = gates
            .iter()
            .map(|(index, field)| {
                let local = local(*index);
                let var_name_expr = field.var_name_expr();
                quote! {
                    let __envstruct_name: ::std::string::String =
                        ::core::convert::AsRef::<str>::as_ref(&#var_name_expr).to_owned();
                    if __envstruct_off.is_none() && #local.as_ref().is_some_and(::envstruct::Gate::is_off) {
                        __envstruct_off = ::core::option::Option::Some(__envstruct_name.clone());
                    }
                    __envstruct_gates.push(__envstruct_name);
                }
            })
            .collect();
        let off_stmts = quote! {
            let mut __envstruct_gates: ::std::vec::Vec<::std::string::String> = ::std::vec::Vec::new();
            let mut __envstruct_off: ::core::option::Option<::std::string::String> = ::core::option::Option::None;
            #( #gate_checks )*
        };
        // A field that failed takes its declared default, else its type's default. The default is
        // parsed with no variable set into a sink of its own: of what that records, only a default
        // that does not parse is about the program; the rest is about variables nobody set and
        // checks run on defaults.
        let stand_ins: Vec<_> = parsed
            .iter()
            .map(|(index, field)| {
                let local = local(*index);
                let ty = &field.ty;
                let stand_in = if field.default.is_some() {
                    let parse = parse_expr(
                        field,
                        quote!(&__envstruct_no_vars),
                        quote!((&mut __envstruct_stand_in)),
                    );
                    let var_name_expr = field.var_name_expr();
                    let var_default = field.default_expr();
                    let keep = secretly(
                        field,
                        &quote!(sink),
                        quote! {
                            sink.keep_stand_in(
                                __envstruct_stand_in,
                                ::core::convert::AsRef::<str>::as_ref(&#var_name_expr),
                                #var_default,
                                __envstruct_value.is_some(),
                            )
                        },
                    );
                    quote_spanned! {field.ty.span() =>
                        {
                            let mut __envstruct_stand_in = ::envstruct::IssueSink::new();
                            let __envstruct_value: ::core::option::Option<#ty> =
                                #parse.map(::core::convert::Into::into);
                            #keep;
                            __envstruct_value
                        }
                    }
                } else {
                    quote_spanned! {field.ty.span() =>
                        ::core::option::Option::Some(::core::default::Default::default())
                    }
                };
                quote! {
                    let #local: ::core::option::Option<#ty> = match #local {
                        ::core::option::Option::Some(__envstruct_value) => ::core::option::Option::Some(__envstruct_value),
                        ::core::option::Option::None => #stand_in,
                    };
                }
            })
            .collect();
        let this = quote! {
            if __envstruct_off.is_some() {
                let __envstruct_no_vars = <::envstruct::EnvVars as ::core::iter::FromIterator<(
                    ::std::string::String,
                    ::std::string::String,
                )>>::from_iter(::core::iter::empty());
                let __envstruct_stand_ins = sink.mark();
                #( #stand_ins )*
                // a stand-in parsing a default the field already failed on repeats its error
                sink.drop_repeats(__envstruct_mark, __envstruct_stand_ins);
                #built
            } else {
                #built
            }
        };
        // Switches off what the section recorded since its mark. A section with a field that failed
        // is switched off before its stand-ins are built, so a stand-in that cannot be
        // built stays an error; one that parsed, after its `refine`, which then ran. An
        // error listing the section's variables is recorded after the switch, so it stays
        // an error too.
        let switch_off = |when: proc_macro2::TokenStream| {
            quote! {
                if let (true, ::core::option::Option::Some(__envstruct_gate)) = (#when, &__envstruct_off) {
                    let __envstruct_entries = <Self as ::envstruct::EnvParseNested>::get_env_entries(__envstruct_prefix, default);
                    match __envstruct_entries {
                        ::core::result::Result::Ok(__envstruct_entries) => {
                            sink.switch_off(__envstruct_mark, __envstruct_entries, &__envstruct_gates, __envstruct_gate);
                        }
                        ::core::result::Result::Err(__envstruct_err) => {
                            sink.switch_off(__envstruct_mark, ::std::vec::Vec::new(), &__envstruct_gates, __envstruct_gate);
                            sink.push(::envstruct::BasicIssue::from(__envstruct_err));
                        }
                    }
                }
            }
        };
        (
            off_stmts,
            this,
            switch_off(quote!(!__envstruct_parsed)),
            switch_off(quote!(__envstruct_parsed)),
        )
    };

    // On a section switched off the struct is built even with a field that failed; the check judges
    // its own fields' parsed values, so it runs only when each parsed. A section below that is off
    // may hold stand-ins: the check still runs, since skipping it would drop its checks of the
    // fields that are on without a word.
    let refine_call = refine.map(|refine| {
        quote_spanned! {refine.span() =>
            if let (true, ::core::option::Option::Some(__envstruct_value)) = (__envstruct_parsed, &__envstruct_this) {
                #refine(__envstruct_value, &mut ::envstruct::RefineCtx::new(
                    __envstruct_prefix,
                    sink,
                    <Self as ::envstruct::EnvParseNested>::env_var,
                ));
            }
        }
    });

    quote! {
        fn collect_from_env_vars(
            vars: &::envstruct::EnvVars,
            prefix: impl ::core::convert::AsRef<str>,
            default: ::core::option::Option<&str>,
            sink: &mut ::envstruct::IssueSink,
        ) -> ::core::option::Option<Self> {
            let __envstruct_mark = sink.mark();
            let __envstruct_prefix: &str = ::core::convert::AsRef::<str>::as_ref(&prefix);
            let _ = default;
            #( #gate_stmts )*
            #off_stmts
            #( #field_stmts )*
            let __envstruct_parsed = true #( && #locals.is_some() )*;
            #switch_off_failed
            let __envstruct_this: ::core::option::Option<Self> = #this;
            #refine_call
            #switch_off_parsed
            __envstruct_this
        }
    }
}

/// Generates `env_var`: the head of the path, up to the first `.`, names a non-skipped field by its
/// identifier (a tuple field by its index); alone it gives the name the parse reads, and with a
/// rest it asks the field's type. A field read `with` a parser of its own has no fields to ask.
fn env_var_fn(fields: &ast::Fields<EnvStructFieldReceiver>) -> proc_macro2::TokenStream {
    let arms = fields
        .iter()
        .enumerate()
        .filter(|(_, field)| !field.skip)
        .map(|(index, field)| {
            let key = field
                .ident
                .as_ref()
                .map(|ident| syn::ext::IdentExt::unraw(ident).to_string())
                .unwrap_or_else(|| index.to_string());
            let var_name_expr = field.var_name_expr();
            let name = quote! {
                ::core::convert::AsRef::<str>::as_ref(&#var_name_expr).to_owned()
            };
            if field.with.is_some() {
                quote! {
                    (#key, ::core::option::Option::None) => ::core::option::Option::Some(#name),
                }
            } else {
                let field_type = field.type_expr();
                let nested = quote_spanned! {field.ty.span() =>
                    #field_type::env_var(&__envstruct_name, __envstruct_rest)
                };
                quote! {
                    (#key, __envstruct_rest) => {
                        let __envstruct_name = #name;
                        match __envstruct_rest {
                            ::core::option::Option::None => ::core::option::Option::Some(__envstruct_name),
                            ::core::option::Option::Some(__envstruct_rest) => #nested,
                        }
                    }
                }
            }
        });

    quote! {
        fn env_var(prefix: &str, field: &str) -> ::core::option::Option<::std::string::String> {
            let (__envstruct_head, __envstruct_rest) = match field.split_once('.') {
                ::core::option::Option::Some((__envstruct_head, __envstruct_rest)) => (__envstruct_head, ::core::option::Option::Some(__envstruct_rest)),
                ::core::option::Option::None => (field, ::core::option::Option::None),
            };
            match (__envstruct_head, __envstruct_rest) {
                #( #arms )*
                _ => ::core::option::Option::None,
            }
        }
    }
}
