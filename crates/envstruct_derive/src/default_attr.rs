/// Represents the default value for a field in the `EnvStruct`.
#[derive(Debug)]
// proc-macro: размер enum неважен, экземпляры единичны и живут только во время компиляции
#[allow(clippy::large_enum_variant)]
pub enum DefaultAttr {
    /// A string literal default value.
    String(String),
    /// A type that provides a default value.
    Type(syn::Type),
    /// The default value provided by the type's `Default` implementation.
    Default,
}

impl darling::FromMeta for DefaultAttr {
    /// Parses a default value from a word.
    fn from_word() -> darling::Result<Self> {
        Ok(DefaultAttr::Default)
    }

    /// Parses a default value from a string.
    fn from_string(value: &str) -> darling::Result<Self> {
        Ok(DefaultAttr::String(value.to_string()))
    }

    /// Parses a default value from a boolean.
    fn from_bool(value: bool) -> darling::Result<Self> {
        Ok(DefaultAttr::String(value.to_string()))
    }

    /// Parses a default value from a literal. A number means its digits as written, without a
    /// type suffix: `8080u16` is `8080`, `1.5f32` is `1.5`.
    fn from_value(value: &syn::Lit) -> darling::Result<Self> {
        match value {
            syn::Lit::Str(lit_str) => Ok(DefaultAttr::String(lit_str.value())),
            syn::Lit::Int(lit_int) => Ok(DefaultAttr::String(lit_int.base10_digits().to_owned())),
            syn::Lit::Float(lit_float) => {
                Ok(DefaultAttr::String(lit_float.base10_digits().to_owned()))
            }
            syn::Lit::Bool(lit_bool) => Ok(DefaultAttr::String(lit_bool.value().to_string())),
            _ => Err(darling::Error::unexpected_lit_type(value)),
        }
    }

    /// Parses a default value from an expression.
    fn from_expr(expr: &syn::Expr) -> darling::Result<Self> {
        match expr {
            syn::Expr::Group(group) => Self::from_expr(&group.expr),
            // a negative number is a `-` before a literal: `-3`, `-0.25`
            syn::Expr::Unary(syn::ExprUnary {
                op: syn::UnOp::Neg(_),
                expr: operand,
                ..
            }) => match &**operand {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Int(lit_int),
                    ..
                }) => Ok(DefaultAttr::String(format!("-{}", lit_int.base10_digits()))),
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Float(lit_float),
                    ..
                }) => Ok(DefaultAttr::String(format!(
                    "-{}",
                    lit_float.base10_digits()
                ))),
                _ => Err(darling::Error::unsupported_format(
                    "Expected a string literal or type",
                )),
            },
            syn::Expr::Lit(expr_lit) => Self::from_value(&expr_lit.lit),
            syn::Expr::Path(expr_path) => {
                let ty: syn::Type = syn::parse_quote!(#expr_path);
                Ok(DefaultAttr::Type(ty))
            }
            _ => Err(darling::Error::unsupported_format(
                "Expected a string literal or type",
            )),
        }
    }
}

/// The expression of `#[env(default_value = expr)]`, taken as written: a string literal stays a
/// string literal, where darling's own `syn::Expr` would parse its contents as an expression.
#[derive(Debug)]
pub struct DefaultValueAttr(pub syn::Expr);

impl darling::FromMeta for DefaultValueAttr {
    fn from_expr(expr: &syn::Expr) -> darling::Result<Self> {
        match expr {
            syn::Expr::Group(group) => Self::from_expr(&group.expr),
            _ => Ok(DefaultValueAttr(expr.clone())),
        }
    }
}
