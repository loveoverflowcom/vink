//! Static navigation literals in production Rust, including Leptos view! tokens.
use quote::ToTokens;
use std::path::Path;
use syn::buffer::{Cursor, TokenBuffer};

pub(super) fn matches_path(pattern: &str, path: &str) -> bool {
    let mut actual = path.split('/');
    pattern.split('/').all(|part| {
        actual.next().is_some_and(|value| match part {
            ":author" => value.starts_with('@'),
            ":lane" => matches!(value, "accounts" | "escalated" | "{}"),
            _ if part.starts_with(':') => !value.is_empty() && !value.starts_with(':'),
            _ => part == value,
        })
    }) && actual.next().is_none()
}

pub(super) fn check(root: &Path, approved: &[&str]) -> Result<(), String> {
    fn walk(root: &Path, dir: &Path, approved: &[&str]) -> Result<(), String> {
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                if !path.ends_with("generated") && !path.ends_with("tests") {
                    walk(root, &path, approved)?;
                }
            } else if path.extension().is_some_and(|ext| ext == "rs") && !path.ends_with("tests.rs")
            {
                let source = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                let owner = path.strip_prefix(root).unwrap().to_string_lossy();
                inspect(&owner, &source, approved)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        Ok(())
    }
    walk(root, root, approved)
}

// Count real macros only. Comments and string fixtures (including the Admin
// self-test that searches lib.rs for a path declaration) are not declarations.
pub(super) fn path_macros(source: &str) -> Result<usize, String> {
    fn count(mut cursor: Cursor<'_>) -> usize {
        let mut total = 0;
        while !cursor.eof() {
            if let Some((inside, _, _, next)) = cursor.any_group() {
                total += count(inside);
                cursor = next;
            } else {
                if let Some((id, rest)) = cursor.ident()
                    && id == "path"
                    && rest.punct().is_some_and(|(p, _)| p.as_char() == '!')
                {
                    total += 1;
                }
                cursor = cursor.token_tree().unwrap().1;
            }
        }
        total
    }
    let tokens = source.parse().map_err(|_| "invalid router tokens")?;
    Ok(count(TokenBuffer::new2(tokens).begin()))
}

fn test_only(attr: &syn::Attribute) -> bool {
    if attr.path().is_ident("test") {
        return true;
    }
    if !attr.path().is_ident("cfg") {
        return false;
    }
    match attr.parse_args::<syn::Meta>() {
        Ok(syn::Meta::List(list)) if list.path.is_ident("all") => {
            type Args = syn::punctuated::Punctuated<syn::Meta, syn::Token![,]>;
            list.parse_args_with(Args::parse_terminated)
                .is_ok_and(|args| args.iter().any(|arg| arg.path().is_ident("test")))
        }
        Ok(meta) => meta.path().is_ident("test"),
        _ => false,
    }
}

fn inspect(owner: &str, source: &str, approved: &[&str]) -> Result<(), String> {
    for item in syn::parse_file(source).map_err(|e| e.to_string())?.items {
        let attrs = match &item {
            syn::Item::Mod(m) => m.attrs.as_slice(),
            syn::Item::Fn(f) => f.attrs.as_slice(),
            _ => &[],
        };
        if attrs.iter().any(test_only) {
            continue;
        }
        literals(
            TokenBuffer::new2(item.into_token_stream()).begin(),
            owner,
            approved,
        )?;
    }
    Ok(())
}

fn literals(mut cursor: Cursor<'_>, owner: &str, approved: &[&str]) -> Result<(), String> {
    while !cursor.eof() {
        if let Some((inside, _, _, next)) = cursor.any_group() {
            literals(inside, owner, approved)?;
            cursor = next;
        } else if let Some((literal, next)) = cursor.literal() {
            if let Ok(value) = syn::parse2::<syn::LitStr>(literal.into_token_stream()) {
                let value = value.value();
                let path = value.split(['?', '#']).next().unwrap();
                if path.starts_with('/') && !allowed(owner, path, approved) {
                    return Err(format!("unreviewed navigation literal {value:?}"));
                }
            }
            cursor = next;
        } else {
            if let Some((id, rest)) = cursor.ident()
                && id == "concat"
                && let Some((bang, rest)) = rest.punct()
                && bang.as_char() == '!'
                && let Some((args, _, _, _)) = rest.any_group()
                && let Some((literal, _)) = args.literal()
                && syn::parse2::<syn::LitStr>(literal.into_token_stream())
                    .is_ok_and(|s| s.value().starts_with('/'))
            {
                return Err("use a reviewed route literal instead of concat!".into());
            }
            cursor = cursor.token_tree().unwrap().1;
        }
    }
    Ok(())
}

fn allowed(owner: &str, path: &str, approved: &[&str]) -> bool {
    if owner == "api.rs"
        || path.starts_with("/pkg/")
        || path.starts_with("/api/")
        || matches!(
            path,
            "/editor/bridge.js"
                | "/public-cache/indexeddb.js"
                | "/vink-service-worker.js"
                | "/vink-admin-web-brand-dark.svg"
                | "/vink-admin-web-brand-light.svg"
        )
        || path.contains(char::is_whitespace)
    {
        return true;
    }
    // Finite legacy parser inputs, transport suffixes and non-navigation data.
    if matches!(
        (owner, path),
        (
            "routes.rs",
            "/ban-viet" | "/ban-viet/" | "/ban/" | "/revisions/" | "//"
        ) | ("discovery.rs", "/the/{}")
            | (
                "profile_return/browser.rs",
                "/the/" | "/tac-pham/" | "/bo-suu-tap/"
            )
            | ("pages/saved_profile/browser.rs", "/{segment}/da-luu")
            | ("public_persistence.rs", "/payload/data/works")
            | ("contract/profile.rs", "/avatars/" | "/_h/")
            | ("profile_return/browser/saved.rs", "/w/{}/")
            | ("document/markdown.rs" | "profile_return.rs", "//")
            | ("lib.rs", "/last-seat" | "/_h/{digest}/{rest}")
    ) {
        return true;
    }
    approved.iter().any(|pattern| {
        if matches!(
            *pattern,
            "/the/:slug"
                | "/bo-suu-tap/:id"
                | "/tac-pham/:id"
                | "/:author/nguoi-theo-doi"
                | "/:author/dang-theo-doi"
                | "/:author/da-luu"
        ) {
            return owner == "lib.rs" && *pattern == path;
        }
        (owner == "lib.rs" && *pattern == path)
            || matches_path(pattern, path)
            || (matches!(owner, "lib.rs" | "routes.rs" | "profile_return/browser.rs")
                && path.ends_with('/')
                && pattern.starts_with(path))
            || (*pattern == "/:author/followers"
                && path.starts_with("/@")
                && matches!(
                    path.split_once('/').unwrap().1.split_once('/'),
                    Some((_, "{}" | "{segment}"))
                ))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{APPROVED_ROUTES, STAFF_ROUTES, inventory};
    use super::*;

    #[test]
    fn real_navigation_callers() {
        let apps = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("apps");
        check(&apps.join("vink-web/src"), APPROVED_ROUTES).unwrap();
        check(&apps.join("vink-admin-web/src"), STAFF_ROUTES).unwrap();
    }

    #[test]
    fn both_routers_reject_drift_and_shadowing() {
        for approved in [APPROVED_ROUTES, STAFF_ROUTES] {
            let source = approved
                .iter()
                .map(|p| format!("<Route path=path!(\"{p}\") view=Page />"))
                .collect::<String>();
            inventory(&source, approved).unwrap();
            for bad in [
                "/ban-viet",
                "/outside",
                "/Members",
                "/members/",
                "/members/:other",
                "/moderation/:kind/:id",
            ] {
                assert!(
                    inventory(
                        &source.replacen("\"/\"", &format!("\"{bad}\""), 1),
                        approved
                    )
                    .is_err()
                );
                assert!(
                    inspect(
                        "page.rs",
                        &format!("fn link() {{ href(\"{bad}\"); }}"),
                        approved
                    )
                    .is_err()
                );
            }
            assert!(inventory(&source, &approved[1..]).is_err());
            assert!(
                inventory(
                    &source.replace("path!(\"/\")", "concat!(\"/\", \"members\")"),
                    approved
                )
                .is_err()
            );
            inspect("page.rs", r#"fn link(){ fetch("/api/v1/staff/members"); } #[cfg(test)] mod tests { const BAD: &str = "/ban-viet"; }"#, approved).unwrap();
        }
        assert!(
            inventory(
                r#"<Route path=path!("/desk/:id") /><Route path=path!("/desk/collections") />"#,
                &["/desk/:id", "/desk/collections"]
            )
            .is_err()
        );
        for path in ["/", "/@tac-gia", "/desk/{id}", "/w/{id}/{slug}"] {
            assert!(allowed("page.rs", path, APPROVED_ROUTES));
        }
        assert!(
            inspect(
                "page.rs",
                r#"fn link() { concat!("/", "ban-viet"); }"#,
                APPROVED_ROUTES
            )
            .is_err()
        );
        assert!(allowed("routes.rs", "/ban-viet", APPROVED_ROUTES));
        assert!(!allowed("page.rs", "/feedback/unknown/{id}", STAFF_ROUTES));
        assert!(!allowed("page.rs", "/members", APPROVED_ROUTES));
    }
}
