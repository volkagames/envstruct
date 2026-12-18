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

use darling::{ast, util::SpannedValue, FromDeriveInput, FromField};
use default_attr::*;
use normalize_type_path::*;
use proc_macro::TokenStream;
use quote::*;
use syn::spanned::Spanned;

/// Derives reading from environment variables. A struct gets the `EnvStruct` trait (`from_env`,
/// `from_vars`, `parse`), each field read from its own variables; an enum is read from one
/// variable through its `FromStr`, as the field of a struct.
///
/// # Switches and checks
///
/// ## A switch: `#[env(gate)]`
///
/// `#[env(gate)]` marks a field as the switch of its struct: a `bool`, or an `Option<bool>`
/// where unset is on. While the switch is off nothing reads the section, so what is recorded
/// while the section is parsed is switched off:
///
/// | Recorded while the section is parsed | While a switch is off |
/// |---|---|
/// | an unset variable | not reported |
/// | a default that does not parse | stays an error: a fault of the program |
/// | any other error, its own `refine`'s and the gates' included | a warning, whose `gate()` names the switch |
///
/// The usage table cannot know whether a switch is on: a field of a gated section without a
/// default shows REQUIRED `yes`, since the service needs it once the section is on.
///
/// ## The stand-ins of a section switched off
///
/// The struct of a section switched off is still built. A field that failed takes a stand-in:
///
/// | The field | Its stand-in |
/// |---|---|
/// | has a declared `default` or `default_value` | that default |
/// | has none | `Default::default()`, so a field of a gated struct without a default implements `Default` |
/// | has a declared default that cannot build the field | none: an error |
/// | holds a derived struct and has a `default` | none: a derived struct reads no default of its own, so the `default` fails the stand-in; leave it off such a field |
///
/// The checks (`refine`) of a struct a default builds report nothing: they would judge
/// defaults.
///
/// ## A check: `#[env(refine = path)]`
///
/// `#[env(refine = path)]` on a struct runs `fn(&Self, &mut RefineCtx<'_>)` once every field
/// of the struct parsed, on every parse: checks across fields, which record their issues
/// through `RefineCtx::push`. A value that parsed but that the check refuses is
/// `Code::Rejected`.
///
/// | When | The check |
/// |---|---|
/// | a field of the struct's own failed | does not run, in a section switched off too |
/// | a section below is switched off | still runs, and that section may hold stand-ins: a check that reads it looks at its switch first, or it judges stand-ins and reports a false error |
///
/// `ctx.var` takes a field, or a dotted path for a field of a nested struct (`"ftps.port"`),
/// and gives the variable it reads, following `name`, `flatten` and nested structs; for a
/// nested struct or a map it gives the prefix it reads under. It gives `None` for a name the
/// struct does not have: a mistake in the code, which `expect` turns into a panic the check's
/// first run shows.
///
/// ## When a check's error becomes a warning
///
/// An error the check records becomes a warning when what it names is read only by sections
/// switched off:
///
/// | An error the check records about … | While that section is off |
/// |---|---|
/// | a variable that only sections switched off read | a warning |
/// | a variable a field still on reads | stays an error |
/// | the prefix `ctx.var` gives for a map or a nested struct, every name under it switched off | a warning |
/// | the prefix of a section switched off (`ctx.var("mail")`): the section's switch counts as off for it, so a check that rejects the section as a whole reports a warning | a warning |
/// | the switch's own variable (`ctx.var("mail.enabled")`) | stays an error |
/// | the prefix of a section whose switch is flattened: that prefix is the switch's variable | stays an error |
#[proc_macro_derive(EnvStruct, attributes(env))]
pub fn derive(input: TokenStream) -> TokenStream {
    let derive_input = syn::parse_macro_input!(input as syn::DeriveInput);
    match EnvStructInputReceiver::from_derive_input(&derive_input) {
        Ok(mut receiver) => {
            let conflicts = check_fields(&receiver);
            let errors = expand_from_str(&mut receiver);
            quote! { #conflicts #errors #receiver }.into()
        }
        Err(err) => err.write_errors().into(),
    }
}

/// The source text of `expr` as the usage table shows it: the tokens' text without the spaces
/// `quote` puts around paths, calls and punctuation (`Duration::from_secs(30)`, not
/// `Duration :: from_secs (30)`).
fn source_text(expr: &syn::Expr) -> String {
    const TIGHT: [(&str, &str); 7] = [
        (" :: ", "::"),
        (" (", "("),
        ("( ", "("),
        (" )", ")"),
        (" ,", ","),
        (" . ", "."),
        ("& ", "&"),
    ];
    let mut text = quote!(#expr).to_string();
    for (spaced, tight) in TIGHT {
        text = text.replace(spaced, tight);
    }
    text
}

/// The field's description for the usage table, from its `#[doc = "..."]` attributes (what `///`
/// produces): the lines up to the first empty one after the text starts — the first paragraph —
/// each trimmed, joined by one space; a `/** */` comment's lines lose their leading `*`. `None`
/// when the field has no comment or the paragraph is empty.
fn doc_description(attrs: &[syn::Attribute]) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("doc")) {
        let syn::Meta::NameValue(value) = &attr.meta else {
            continue;
        };
        let syn::Expr::Lit(literal) = &value.value else {
            continue;
        };
        let syn::Lit::Str(text) = &literal.lit else {
            continue;
        };
        // a block comment arrives raw, as one attribute holding several lines, each usually led
        // by `*`; an empty `///` line is an attribute of no text at all, so split on newlines
        // rather than iterate them, and skip the empty lines before the text starts
        let text = text.value();
        let block = text.contains('\n');
        for line in text.split('\n') {
            let line = line.trim();
            let line = match line.strip_prefix('*') {
                Some(rest) if block => rest.trim(),
                _ => line,
            };
            if line.is_empty() && !lines.is_empty() {
                return make_description(lines);
            }
            if !line.is_empty() {
                lines.push(line.to_owned());
            }
        }
    }
    make_description(lines)
}

/// The joined paragraph, or `None` when no line was collected.
fn make_description(lines: Vec<String>) -> Option<String> {
    (!lines.is_empty()).then(|| lines.join(" "))
}

/// The name of the hidden function that holds field `index`'s `default_value` expression.
fn default_value_fn(index: usize) -> syn::Ident {
    format_ident!("__envstruct_default_value_{}", index)
}

/// The attribute pairs a field cannot hold together, each an error at the attribute. The field's
/// tokens still expand, one of the pair winning, so the `compile_error` alone fails the build.
fn check_fields(receiver: &EnvStructInputReceiver) -> proc_macro2::TokenStream {
    let mut errors = proc_macro2::TokenStream::new();
    let ast::Data::Struct(fields) = &receiver.data else {
        return errors;
    };
    let mut refuse = |span: proc_macro2::Span, message: &str| {
        let tokens = syn::Error::new(span, message).to_compile_error();
        errors.extend(tokens);
    };
    for field in fields.iter() {
        if let Some(var) = &field.var {
            if var.is_empty() {
                refuse(var.span(), "`var` is empty: name the variable");
            }
            if field.name.is_some() {
                refuse(var.span(), "`var` names the variable in full: drop `name`");
            }
            if field.flatten {
                refuse(
                    var.span(),
                    "`var` names the variable in full: drop `flatten`",
                );
            }
        }
        if let (Some(DefaultValueAttr(expr)), true) = (&field.default_value, field.skip) {
            refuse(
                expr.span(),
                "a `skip` field reads nothing and takes `Default::default()`: drop `default_value`",
            );
        }
        if let (Some(DefaultValueAttr(expr)), Some(_)) = (&field.default_value, &field.default) {
            refuse(
                expr.span(),
                "`default` and `default_value` both give the field's default: keep one",
            );
        }
        if let Some(path) = &field.parse_with {
            if field.with.is_some() {
                refuse(
                    path.span(),
                    "`parse_with` and `with` both name the field's parser: keep one",
                );
            }
            if field.from_str {
                refuse(
                    path.span(),
                    "`parse_with` and `from_str` both name the field's parser: keep one",
                );
            }
        }
        if let Some(sep) = &field.sep {
            if sep.is_empty() {
                refuse(
                    sep.span(),
                    "`sep` is empty: name the text between two items",
                );
            }
            if field.with.is_some() || field.from_str || field.parse_with.is_some() {
                refuse(
                    sep.span(),
                    "`sep` splits the value for the field's own type: drop `with`, `from_str` or `parse_with`",
                );
            }
        }
    }
    errors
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
#[darling(attributes(env), forward_attrs(doc))]
struct EnvStructFieldReceiver {
    ident: Option<syn::Ident>,
    ty: syn::Type,
    /// The field's attributes outside `#[env(...)]`, its `#[doc = "..."]` among them: the first
    /// paragraph of its `///` comment becomes the entry's description.
    attrs: Vec<syn::Attribute>,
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
    /// The field reads a variable another field reads too, on purpose: its variables count
    /// towards no `shared` warning.
    #[darling(default)]
    shared: bool,
    /// The variable's whole name, read as written: no prefix, the case kept. On a nested struct or
    /// a map, the prefix its variables are read under.
    var: Option<SpannedValue<String>>,
    /// A typed default, evaluated only while none of the field's variables is set.
    default_value: Option<DefaultValueAttr>,
    /// A function `fn(&str) -> Result<FieldType, E>` the field's one variable is parsed with.
    parse_with: Option<syn::Path>,
    /// The separator between a list's items or a map's entries.
    sep: Option<SpannedValue<String>>,
}

/// Whether `ty` is written `Secret<..>`, or a wrapper of one value around it (`Option`, `Box`,
/// `Arc`, `Rc`, `Cell`, `RefCell`), so the derive hides a field its own parser reads too. A
/// collection is not looked into: its value is the list's, not the item's. An alias hides what
/// it names.
fn names_secret(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    let Some(segment) = path.path.segments.last() else {
        return false;
    };
    if segment.ident == "Secret" {
        return true;
    }
    let wraps_one = ["Option", "Box", "Arc", "Rc", "Cell", "RefCell"]
        .iter()
        .any(|wrapper| segment.ident == wrapper);
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return false;
    };
    let mut types = args.args.iter().filter_map(|arg| match arg {
        syn::GenericArgument::Type(inner) => Some(inner),
        _ => None,
    });
    match (wraps_one, types.next(), types.next()) {
        (true, Some(inner), None) => names_secret(inner),
        _ => false,
    }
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

    /// The default the usage table shows: the declared one, or the source text of a
    /// `default_value` expression.
    pub fn shown_default_expr(&self) -> proc_macro2::TokenStream {
        match &self.default_value {
            Some(DefaultValueAttr(expr)) => {
                let text = source_text(expr);
                quote!(::core::option::Option::Some(#text))
            }
            None => self.default_expr(),
        }
    }

    /// Whether the field's variables are hidden: it is marked `#[env(secret)]`, or its type is
    /// written `Secret<..>`. What the derive records about such a field runs in a secret scope;
    /// see [`Self::derive_hides`] for whether that scope keeps a parser's cause.
    pub fn is_secret(&self) -> bool {
        self.secret || names_secret(&self.ty)
    }

    /// Whether the derive's secret scope hides a parser's cause too. A field marked
    /// `#[env(secret)]` always; a field typed `Secret<..>` where another parser reads it (`with`,
    /// `parse_with`, `sep`) too. Read by its own type, a `Secret` field's scope keeps the cause,
    /// and `Secret` itself hides it unless its inner type says it never quotes the value
    /// (`EnvParsePrimitive::QUOTES_VALUE`).
    pub fn derive_hides(&self) -> bool {
        let read_by_type = self.with.is_none() && !self.reads_one_var();
        self.secret || (self.is_secret() && !read_by_type)
    }

    /// Whether the field is read from its one variable by the derive itself, through
    /// `parse_with` or `sep`, rather than by its type or a `with` parser.
    pub fn reads_one_var(&self) -> bool {
        self.parse_with.is_some() || self.sep.is_some()
    }

    /// The field's entries for the usage table, with the field's doc comment as the description
    /// of every entry that has none of its own, a secret's default hidden.
    pub fn entries_expr(&self) -> proc_macro2::TokenStream {
        let var_default = self.shown_default_expr();
        let var_name_expr = self.var_name_expr();
        // set on each entry the field lists that has no description: a nested struct's own
        // documented fields keep theirs
        let description = match doc_description(&self.attrs) {
            Some(text) => quote!(::core::option::Option::Some(::std::string::String::from(#text))),
            None => quote!(::core::option::Option::None),
        };
        let entries = if self.reads_one_var() {
            let ty = &self.ty;
            quote_spanned! {ty.span() => {
                let mut __envstruct_entry = ::envstruct::EnvEntry::new(
                    ::core::convert::AsRef::<str>::as_ref(&#var_name_expr),
                    ::std::any::type_name::<#ty>(),
                    #var_default,
                );
                __envstruct_entry.description = #description;
                ::std::vec![__envstruct_entry]
            }}
        } else {
            let field_type = self.type_expr();
            quote_spanned! {self.ty.span() => {
                let mut __envstruct_entries =
                    #field_type::get_env_entries(#var_name_expr, #var_default);
                for __envstruct_entry in __envstruct_entries.iter_mut() {
                    if __envstruct_entry.description.is_none() {
                        __envstruct_entry.description = #description;
                    }
                }
                __envstruct_entries
            }}
        };
        let entries = if self.is_secret() {
            quote_spanned! {self.ty.span() =>
                ::envstruct::secret_entries(#entries)
            }
        } else {
            entries
        };
        if self.shared {
            quote_spanned! {self.ty.span() =>
                ::envstruct::shared_entries(#entries)
            }
        } else {
            entries
        }
    }

    /// Generates a token stream for the environment variable name.
    pub fn var_name_expr(&self) -> proc_macro2::TokenStream {
        if let Some(var) = &self.var {
            let var = var.as_str();
            return quote!(#var);
        }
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
                let inspect_exprs: Vec<_> = fields
                    .iter()
                    .filter(|field| !field.skip)
                    .map(EnvStructFieldReceiver::entries_expr)
                    .collect();

                let collect_fn = collect_fn(fields, refine.as_ref());
                let env_var_fn = env_var_fn(fields);
                let secret_at_fn = secret_at_fn(fields);
                // A `default_value` expression lives in a function of its own, so it sees the
                // user's items, not the parse's locals (`vars`, `prefix`, `default`, `sink`).
                let default_value_fns: Vec<_> = fields
                    .iter()
                    .enumerate()
                    .filter(|(_, field)| !field.skip)
                    .filter_map(|(index, field)| {
                        let DefaultValueAttr(expr) = field.default_value.as_ref()?;
                        let default_fn = default_value_fn(index);
                        let field_ty = &field.ty;
                        Some(quote_spanned! {expr.span() =>
                            #[doc(hidden)]
                            fn #default_fn() -> #field_ty {
                                #expr
                            }
                        })
                    })
                    .collect();
                let default_value_impl = (!default_value_fns.is_empty()).then(|| {
                    quote! {
                        impl #imp #ident #ty #where_clause {
                            #( #default_value_fns )*
                        }
                    }
                });

                quote! {
                    #default_value_impl

                    #[allow(clippy::useless_conversion)]
                    impl #imp ::envstruct::EnvParseNested for #ident #ty #where_clause {
                        fn get_env_entries(
                            prefix: impl ::core::convert::AsRef<str>,
                            default: ::core::option::Option<&str>,
                        ) -> ::std::vec::Vec<::envstruct::EnvEntry> {
                            // typed, so a struct whose every field is skipped lists nothing
                            let __envstruct_entries: ::std::vec::Vec<
                                ::std::vec::Vec<::envstruct::EnvEntry>,
                            > = ::std::vec![#( #inspect_exprs, )*];
                            __envstruct_entries.into_iter().flatten().collect()
                        }

                        #collect_fn

                        #env_var_fn

                        #secret_at_fn
                    }
                }
            }
        };

        // The generated code calls trait functions on the field types
        // (`u16::collect_from_env_vars`), which resolve only with the traits in scope. A
        // user who imports just the derive has the prelude nowhere, so the impl shares a
        // block with the trait imports; `as _` binds no name, shadowing nothing of the
        // user's. `EnvParseNested` is in scope inside its own impl already; it is imported
        // too, so the block does not lean on that rule.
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
    // `body` run in a secret field's scope: whatever it records into `sink` is hidden, the
    // stand-in's own `invalid_default` included; the cause too, unless the field is a `Secret`
    // read by its own type, which decides about the cause itself
    let secretly = |field: &EnvStructFieldReceiver,
                    sink: &proc_macro2::TokenStream,
                    body: proc_macro2::TokenStream| {
        if !field.is_secret() {
            return body;
        }
        let enter = if field.derive_hides() {
            quote!(#sink.enter_secret();)
        } else {
            quote!(#sink.enter_secret_keeping_cause();)
        };
        quote! {
            {
                #enter
                let __envstruct_value = #body;
                #sink.leave_secret();
                __envstruct_value
            }
        }
    };
    // The parse of `field` from the variables `vars` into the sink `sink`, an `Option` of the type
    // it reads; the field's own parse and the stand-in of its declared default share it.
    let parse_expr = |field: &EnvStructFieldReceiver,
                      vars: proc_macro2::TokenStream,
                      sink: proc_macro2::TokenStream| {
        let var_default = field.default_expr();
        let var_name_expr = field.var_name_expr();
        let ty = &field.ty;
        let parse = match (&field.parse_with, &field.sep, &field.with) {
            (Some(parse_with), _, _) => quote_spanned! {parse_with.span() =>
                ::envstruct::collected(
                    ::envstruct::read_var(
                        #vars,
                        ::core::convert::AsRef::<str>::as_ref(&#var_name_expr),
                        #var_default,
                        |__envstruct_text: &str| -> ::core::result::Result<#ty, ::envstruct::BoxError> {
                            ::core::result::Result::map_err(#parse_with(__envstruct_text), ::core::convert::Into::into)
                        },
                    ),
                    #sink,
                )
            },
            (None, Some(sep), _) => {
                let sep = sep.as_str();
                quote_spanned! {ty.span() =>
                    ::envstruct::collected(
                        ::envstruct::read_var(
                            #vars,
                            ::core::convert::AsRef::<str>::as_ref(&#var_name_expr),
                            #var_default,
                            |__envstruct_text: &str| {
                                <#ty as ::envstruct::EnvParseSeparated>::parse_separated(__envstruct_text, #sep)
                            },
                        ),
                        #sink,
                    )
                }
            }
            (None, None, Some(with)) => quote_spanned! {with.span() =>
                ::envstruct::collected(#with::parse_from_env_vars(#vars, #var_name_expr, #var_default), #sink)
            },
            (None, None, None) => {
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
        match &field.default_value {
            // the default is evaluated only while none of the field's variables is set; once one
            // is, the field parses as if it had no default
            Some(DefaultValueAttr(_)) => {
                let default_fn = default_value_fn(index);
                let entries = field.entries_expr();
                quote_spanned! {field.ty.span() =>
                    let #local: ::core::option::Option<#ty> = {
                        let __envstruct_set = ::envstruct::any_var_set(vars, &#entries);
                        if __envstruct_set {
                            let __envstruct_read: ::core::option::Option<#ty> =
                                #parse.map(::core::convert::Into::into);
                            __envstruct_read
                        } else {
                            ::core::option::Option::Some(Self::#default_fn())
                        }
                    };
                }
            }
            None => quote_spanned! {field.ty.span() =>
                let #local: ::core::option::Option<#ty> = #parse.map(::core::convert::Into::into);
            },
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
                let stand_in = if field.default_value.is_some() {
                    let default_fn = default_value_fn(*index);
                    quote_spanned! {field.ty.span() =>
                        ::core::option::Option::Some(Self::#default_fn())
                    }
                } else if field.default.is_some() {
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
        // built stays an error; one that parsed, after its `refine`, which then ran.
        let switch_off = |when: proc_macro2::TokenStream| {
            quote! {
                if let (true, ::core::option::Option::Some(__envstruct_gate)) = (#when, &__envstruct_off) {
                    let __envstruct_entries = <Self as ::envstruct::EnvParseNested>::get_env_entries(__envstruct_prefix, default);
                    sink.switch_off(__envstruct_mark, __envstruct_entries, &__envstruct_gates, __envstruct_gate);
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
                    <Self as ::envstruct::EnvParseNested>::secret_at,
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
            // the outermost struct notes every secret variable below it before any is read, so a
            // `refine` anywhere hides an issue about one, whatever parses first and whoever
            // drives the sink
            let __envstruct_outermost = sink.enter_struct();
            if __envstruct_outermost {
                let __envstruct_listing =
                    <Self as ::envstruct::EnvParseNested>::get_env_entries(__envstruct_prefix, default);
                sink.note_secrets(&__envstruct_listing);
            }
            #( #gate_stmts )*
            #off_stmts
            #( #field_stmts )*
            let __envstruct_parsed = true #( && #locals.is_some() )*;
            #switch_off_failed
            let __envstruct_this: ::core::option::Option<Self> = #this;
            #refine_call
            #switch_off_parsed
            sink.leave_struct();
            __envstruct_this
        }
    }
}

/// Generates `secret_at`: the head of the path names a non-skipped field as in `env_var`. A field
/// marked secret, or typed `Secret<..>`, is secret along with everything below it; any other asks
/// its type, which tells a `Secret` behind an alias or an `Option`, and a secret field below. The
/// struct's own value is not secret: whether it is, its parent's field says.
fn secret_at_fn(fields: &ast::Fields<EnvStructFieldReceiver>) -> proc_macro2::TokenStream {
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
            if field.is_secret() {
                quote!((#key, _) => true,)
            } else if field.with.is_some() || field.reads_one_var() {
                quote!((#key, ::core::option::Option::None) => false,)
            } else {
                let field_type = field.type_expr();
                quote_spanned! {field.ty.span() =>
                    (#key, __envstruct_rest) => #field_type::secret_at(__envstruct_rest),
                }
            }
        });

    quote! {
        fn secret_at(field: ::core::option::Option<&str>) -> bool {
            let ::core::option::Option::Some(field) = field else {
                return false;
            };
            let (__envstruct_head, __envstruct_rest) = match field.split_once('.') {
                ::core::option::Option::Some((__envstruct_head, __envstruct_rest)) => (__envstruct_head, ::core::option::Option::Some(__envstruct_rest)),
                ::core::option::Option::None => (field, ::core::option::Option::None),
            };
            match (__envstruct_head, __envstruct_rest) {
                #( #arms )*
                _ => false,
            }
        }
    }
}

/// Generates `env_var`: the head of the path, up to the first `.`, names a non-skipped field by its
/// identifier (a tuple field by its index); alone it gives the name the parse reads, and with a
/// rest it asks the field's type. A field read `with` a parser of its own, `parse_with` a function
/// or split on a `sep` has no fields to ask.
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
            if field.with.is_some() || field.reads_one_var() {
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
