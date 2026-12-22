//! #1241 AC-01/AC-03 on the real `vink-identity` binary with the provisioned runtime role: the
//! role can use but not own the Google sign-in tables, `account unlink google` refuses a wrong
//! pair without writing, unlinks the exact pair without printing the provider subject and leaves
//! Staff sessions alone, and `maintenance prune` clears expired sign-in secrets.
//!
//! No RPC writes a link yet, so this step seeds the rows itself.

use std::process::{Command, Stdio};

use super::super::{Run, sql};
use crate::lifecycle;

const SUBJECT: &str = "SubVanHanh1241";
const TABLES: &str = "ARRAY['account_external_identities', 'external_sign_ins', \
                      'external_link_proofs', 'external_identity_unlinks']";

impl Run<'_> {
    /// `account` has an open Product session and `other` exists without a link.
    pub(super) fn operator_unlink(&self, account: &str, other: &str) -> Result<(), String> {
        let s = self.scratch;
        let expect = |what: &str, url: &str, query: &str, want: i64| -> Result<(), String> {
            match sql(url, query)? {
                got if got == want => Ok(()),
                got => Err(format!("{what}: expected {want}, got {got}")),
            }
        };
        expect(
            "runtime data privileges on the Google sign-in tables",
            &s.identity_runtime,
            &format!(
                "SELECT count(*) FROM unnest({TABLES}) AS t, \
                 unnest(ARRAY['SELECT', 'INSERT', 'UPDATE', 'DELETE']) AS p \
                 WHERE has_table_privilege(t, p)"
            ),
            16,
        )?;
        expect(
            "runtime must not own or truncate them",
            &s.identity_runtime,
            &format!(
                "SELECT count(*) FROM pg_class WHERE relname = ANY({TABLES}) \
                 AND (pg_has_role(relowner, 'MEMBER') OR has_table_privilege(oid, 'TRUNCATE'))"
            ),
            0,
        )?;

        let admin = |statement: String| sql(&s.admin_identity, &statement).map(|_| ());
        admin(format!(
            "INSERT INTO account_external_identities (provider, provider_subject, account_id) \
             VALUES ('google', '{SUBJECT}', '{account}')"
        ))?;
        admin(format!(
            "INSERT INTO sessions (id, account_id, token_hash, expires_at, purpose) \
             VALUES (gen_random_uuid(), '{account}', sha256('staff-1241'), \
                     now() + interval '1 hour', 'staff')"
        ))?;
        // links, audit rows, open Product sessions, open Staff sessions: one decimal digit each.
        let state = format!(
            "SELECT (SELECT count(*) FROM account_external_identities) * 1000 \
                  + (SELECT count(*) FROM external_identity_unlinks) * 100 \
                  + (SELECT count(*) FROM sessions WHERE account_id = '{account}' \
                      AND purpose = 'product' AND revoked_at IS NULL) * 10 \
                  + (SELECT count(*) FROM sessions WHERE account_id = '{account}' \
                      AND purpose = 'staff' AND revoked_at IS NULL)"
        );
        expect("seeded link", &s.admin_identity, &state, 1011)?;

        let unknown = "01941f29-7c00-7000-8000-000000001241";
        for (account, subject) in [
            (account, "SubKhac1241"),
            (account, "subvanhanh1241"),
            (other, SUBJECT),
            (unknown, SUBJECT),
        ] {
            let (code, output) = self.unlink(account, subject)?;
            if code != Some(2) || !output.contains("no matching google link") {
                return Err(format!("unlink of a wrong pair: {code:?} {output}"));
            }
            expect(
                "a wrong pair changes nothing",
                &s.admin_identity,
                &state,
                1011,
            )?;
        }
        let (code, output) = self.unlink(account, SUBJECT)?;
        if code != Some(0)
            || !output.contains("unlinked google")
            || !output.contains("1 product session(s) revoked")
        {
            return Err(format!("unlink of the exact pair: {code:?} {output}"));
        }
        expect("unlinked pair", &s.admin_identity, &state, 101)?;
        let (code, _) = self.unlink(account, SUBJECT)?;
        if code != Some(2) {
            return Err(format!("a repeated unlink exited {code:?}"));
        }

        admin(
            "INSERT INTO external_sign_ins (id, provider, browser_hash, state_hash, nonce, \
                                            pkce_verifier, created_at, expires_at) \
             VALUES (gen_random_uuid(), 'google', sha256('browser'), sha256('state'), 'nonce', \
                     'verifier', now() - interval '20 minutes', now() - interval '10 minutes')"
                .into(),
        )?;
        let (code, output) = self.identity_operator(&["maintenance", "prune"])?;
        if code != Some(0) || !output.contains("external sign-in(s)") {
            return Err(format!("prune: {code:?} {output}"));
        }
        expect(
            "expired sign-in secrets after prune",
            &s.admin_identity,
            "SELECT count(*) FROM external_sign_ins \
             WHERE nonce IS NOT NULL OR pkce_verifier IS NOT NULL OR cancelled_at IS NULL",
            0,
        )?;
        // Later steps count open Staff sessions on this database.
        admin("DELETE FROM sessions WHERE token_hash = sha256('staff-1241')".into())
    }

    fn unlink(&self, account: &str, subject: &str) -> Result<(Option<i32>, String), String> {
        let (code, output) =
            self.identity_operator(&["account", "unlink", "google", account, subject])?;
        if output.contains(subject) {
            return Err("account unlink printed the provider subject".into());
        }
        Ok((code, output))
    }

    /// Exit code with stdout and stderr together, at the most verbose log level.
    fn identity_operator(&self, args: &[&str]) -> Result<(Option<i32>, String), String> {
        let output = Command::new(lifecycle::binary(self.scratch.root, "vink-identity"))
            .args(args)
            .current_dir(self.scratch.root)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("VINK_LOG_FORMAT", "text")
            .env("RUST_LOG", "trace")
            .env("VINK_IDENTITY_DATABASE_URL", &self.scratch.identity_runtime)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("vink-identity: {error}"))?;
        Ok((
            output.status.code(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        ))
    }
}
