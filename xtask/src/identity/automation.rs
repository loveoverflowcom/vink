//! #1279 automation tokens with the real `vink-identity` binary: the operator CLI under the
//! runtime role, verification over the private socket, revocation and disable on the next call,
//! and no token in the database or any log.

use std::ffi::OsStr;

use super::{Run, request, sql};

const VERIFY: &str = "/identity/v1/verify-credential";

impl Run<'_> {
    /// One operator command. Its stdout may carry a token, so it is returned and never written
    /// to the evidence directory.
    fn automation_cli(&self, args: &[&str]) -> Result<(Option<i32>, String, String), String> {
        let output = self
            .binary()
            .arg("automation")
            .args(args)
            .env("VINK_IDENTITY_DATABASE_URL", &self.scratch.identity_runtime)
            .output()
            .map_err(|e| format!("vink-identity automation: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let issue = output.status.success() && args.starts_with(&["token", "issue"]);
        if stderr.contains("vink_a1_") || (!issue && stdout.contains("vink_a1_")) {
            return Err("automation CLI exposed a token outside token issue stdout".into());
        }
        Ok((output.status.code(), stdout, stderr))
    }

    pub(super) fn automation_ok(&self, args: &[&str]) -> Result<String, String> {
        match self.automation_cli(args)? {
            (Some(0), stdout, _) => Ok(stdout),
            // The arguments never hold a token; stdout of a failed command is not printed.
            (code, _, stderr) => Err(format!("automation {args:?}: {code:?}: {stderr}")),
        }
    }

    /// `(token id, token, expiry)` from the one output that carries it.
    pub(super) fn issue_token(
        &self,
        subject: &str,
        label: &str,
    ) -> Result<(String, String, String), String> {
        let stdout = self.automation_ok(&["token", "issue", subject, label])?;
        let id = stdout
            .lines()
            .find_map(|line| line.strip_prefix("token id: "));
        let token = stdout.lines().last();
        let expiry = stdout
            .lines()
            .find_map(|line| line.strip_prefix("expires at: "));
        match (id, token, expiry) {
            (Some(id), Some(token), Some(expiry))
                if token.starts_with("vink_a1_") && stdout.matches("vink_a1_").count() == 1 =>
            {
                Ok((id.to_owned(), token.to_owned(), expiry.to_owned()))
            }
            _ => Err("token issue did not print one id and one token".into()),
        }
    }

    pub(super) fn automation(&self) -> Result<(), String> {
        let uid = self.uid()?;
        let server = self.start_with(
            "automation",
            &self.scratch.identity_runtime,
            Some(uid),
            &[("VINK_IDENTITY_AUTHORITY", OsStr::new("password"))],
        )?;
        let checked = self.automation_answers();
        self.stop(server)?;
        checked
    }

    fn automation_answers(&self) -> Result<(), String> {
        let subject = self
            .automation_ok(&["subject", "create", "bot verify"])?
            .split(':')
            .next()
            .unwrap_or_default()
            .to_owned();
        let (first_id, first, _) = self.issue_token(&subject, "máy A")?;
        let (second_id, second, _) = self.issue_token(&subject, "máy B")?;
        let (code, stdout, stderr) = self.automation_cli(&["token", "issue", &subject, "máy C"])?;
        if code != Some(2) || !stdout.is_empty() || !stderr.contains("active tokens") {
            return Err(format!("a third active token: {code:?}: {stderr}"));
        }

        let verify = |what: &str, token: &str, purpose: &str, needle: &str| {
            let body = format!(r#"{{"credential":"{token}"{purpose}}}"#);
            let (status, answer) = request(&self.socket, "POST", VERIFY, &[], body.as_bytes())
                .map_err(|_| format!("{what}: verification failed"))?;
            // Even a failing check must never print a response that echoed a credential.
            if status != 200 || !answer.contains(needle) || answer.contains("vink_a1_") {
                return Err(format!(
                    "{what}: unexpected verification response ({status})"
                ));
            }
            Ok(())
        };
        const AUTOMATION: &str = r#","purpose":"automation""#;
        verify(
            "automation token",
            &first,
            AUTOMATION,
            r#""authority":"vink-automation""#,
        )?;
        verify("token id and purpose", &first, AUTOMATION, &first_id)?;
        verify(
            "token as product",
            &first,
            "",
            r#""reason":"wrong_purpose""#,
        )?;
        verify(
            "token as staff",
            &first,
            r#","purpose":"staff""#,
            r#""reason":"wrong_purpose""#,
        )?;

        self.automation_ok(&["token", "revoke", &first_id])?;
        verify("revoked token", &first, AUTOMATION, r#""reason":"revoked""#)?;
        verify("the other token", &second, AUTOMATION, &second_id)?;
        let listed = self.automation_ok(&["token", "list", &subject])?;
        if listed.contains("vink_a1_") || !listed.contains("2 token(s)") {
            return Err("token list shows a token or misses one".into());
        }
        self.automation_ok(&["subject", "disable", &subject])?;
        verify(
            "disabled subject",
            &second,
            AUTOMATION,
            r#""reason":"account_disabled""#,
        )?;

        let stored = sql(
            &self.scratch.admin_identity,
            "SELECT (SELECT count(*) FROM automation_tokens t WHERE strpos(row_to_json(t)::text, 'vink_a1_') > 0)
                  + (SELECT count(*) FROM automation_subjects s WHERE strpos(row_to_json(s)::text, 'vink_a1_') > 0)",
        )?;
        if stored != 0 {
            return Err("a token is stored in the database".into());
        }
        let served = std::fs::read_to_string(self.log("automation")).map_err(|e| e.to_string())?;
        if !served.contains(&first_id) {
            return Err("the serve log does not name the verified token ID".into());
        }
        self.no_token_in_logs()?;
        println!("==> identity automation: issued once, purpose-bound, revocable, never logged");
        Ok(())
    }

    pub(super) fn no_token_in_logs(&self) -> Result<(), String> {
        for entry in std::fs::read_dir(&self.dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|ext| ext == "log")
                && std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())?
                    .contains("vink_a1_")
            {
                return Err(format!("{} contains an automation token", path.display()));
            }
        }
        Ok(())
    }
}
