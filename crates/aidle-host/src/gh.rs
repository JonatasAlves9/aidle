// SPDX-License-Identifier: AGPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::{
    Check, CheckState, Commit, GitHost, HostError, HostStatus, MergeMethod, NewPullRequest,
    PrState, PullRequest, Result,
};

const TIMEOUT: Duration = Duration::from_secs(60);

const FIELDS: &str = "number,url,title,body,state,isDraft,reviewDecision,mergeable,\
                      mergeStateStatus,statusCheckRollup,reviewRequests,commits,headRefOid";

/// [`GitHost`] pelo `gh`.
#[derive(Debug, Clone, Default)]
pub struct GhCli {
    program: Option<PathBuf>,
}

struct Output {
    ok: bool,
    stdout: String,
    stderr: String,
}

impl GhCli {
    /// `program` troca o executável (configuração do usuário e testes); sem ele, procura `gh`
    /// no PATH a cada chamada, para valer uma instalação feita com o daemon já rodando.
    pub fn new(program: Option<PathBuf>) -> Self {
        Self { program }
    }

    fn program(&self) -> Result<PathBuf> {
        match &self.program {
            Some(p) => Ok(p.clone()),
            None => which::which("gh").map_err(|_| HostError::NotInstalled),
        }
    }

    async fn run(&self, dir: Option<&Path>, args: &[&str], input: Option<&str>) -> Result<Output> {
        let mut cmd = Command::new(self.program()?);
        cmd.args(args)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("NO_COLOR", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(dir) = dir {
            cmd.current_dir(dir);
        }
        let work = async {
            let mut child = cmd.spawn().map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => HostError::NotInstalled,
                _ => HostError::Command(e.to_string()),
            })?;
            if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
                // se o `gh` sair antes de ler, o erro dele vem pelo status
                let _ = stdin.write_all(text.as_bytes()).await;
            }
            child
                .wait_with_output()
                .await
                .map_err(|e| HostError::Command(e.to_string()))
        };
        let out = tokio::time::timeout(TIMEOUT, work)
            .await
            .map_err(|_| HostError::Command("gh took too long to answer".into()))??;
        Ok(Output {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).trim().to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        })
    }

    async fn checked(&self, dir: &Path, args: &[&str], input: Option<&str>) -> Result<String> {
        let out = self.run(Some(dir), args, input).await?;
        if out.ok {
            Ok(out.stdout)
        } else {
            Err(HostError::Command(out.stderr))
        }
    }
}

/// A conta ativa, no texto de `gh auth status` ("Logged in to github.com account NOME").
fn account(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.contains("Logged in to"))?;
    let mut words = line.split_whitespace();
    words.find(|w| *w == "account" || *w == "as")?;
    words.next().map(String::from)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPr {
    number: u64,
    url: String,
    title: String,
    #[serde(default)]
    body: String,
    state: String,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    review_decision: Option<String>,
    #[serde(default)]
    mergeable: Option<String>,
    #[serde(default)]
    merge_state_status: Option<String>,
    #[serde(default)]
    status_check_rollup: Option<Vec<RawCheck>>,
    #[serde(default)]
    review_requests: Vec<RawReviewer>,
    #[serde(default)]
    commits: Vec<RawCommit>,
    #[serde(default)]
    head_ref_oid: String,
}

/// `CheckRun` (Actions) ou `StatusContext` (status antigos), misturados na mesma lista.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCheck {
    name: Option<String>,
    status: Option<String>,
    conclusion: Option<String>,
    details_url: Option<String>,
    context: Option<String>,
    state: Option<String>,
    target_url: Option<String>,
}

#[derive(Deserialize)]
struct RawReviewer {
    login: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCommit {
    oid: String,
    #[serde(default)]
    message_headline: String,
}

impl From<RawCheck> for Check {
    fn from(c: RawCheck) -> Self {
        let state = match (c.status.as_deref(), c.state.as_deref()) {
            (Some("COMPLETED"), _) => match c.conclusion.as_deref() {
                Some("SUCCESS" | "NEUTRAL") => CheckState::Success,
                Some("SKIPPED") => CheckState::Skipped,
                _ => CheckState::Failure,
            },
            (Some(_), _) => CheckState::Pending,
            (None, Some("SUCCESS")) => CheckState::Success,
            (None, Some("FAILURE" | "ERROR")) => CheckState::Failure,
            (None, _) => CheckState::Pending,
        };
        Check {
            name: c.name.or(c.context).unwrap_or_else(|| "check".into()),
            state,
            url: c.details_url.or(c.target_url),
        }
    }
}

impl From<RawPr> for PullRequest {
    fn from(p: RawPr) -> Self {
        let lower = |v: Option<String>| v.filter(|s| !s.is_empty()).map(|s| s.to_lowercase());
        PullRequest {
            number: p.number,
            url: p.url,
            title: p.title,
            body: p.body,
            state: pr_state(&p.state),
            draft: p.is_draft,
            review: lower(p.review_decision),
            conflicts: p.mergeable.as_deref() == Some("CONFLICTING"),
            merge_state: lower(p.merge_state_status).unwrap_or_else(|| "unknown".into()),
            checks: p
                .status_check_rollup
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect(),
            reviewers: p
                .review_requests
                .into_iter()
                .filter_map(|r| r.login.or(r.name))
                .collect(),
            commits: p
                .commits
                .into_iter()
                .map(|c| Commit {
                    oid: c.oid,
                    title: c.message_headline,
                })
                .collect(),
            head_oid: p.head_ref_oid,
        }
    }
}

fn pr_state(state: &str) -> PrState {
    match state {
        "MERGED" => PrState::Merged,
        "CLOSED" => PrState::Closed,
        _ => PrState::Open,
    }
}

#[derive(Deserialize)]
struct RawState {
    state: String,
}

fn parse<T: for<'de> Deserialize<'de>>(json: &str) -> Result<T> {
    serde_json::from_str(json).map_err(|e| HostError::Parse(e.to_string()))
}

#[async_trait]
impl GitHost for GhCli {
    async fn status(&self) -> HostStatus {
        match self.run(None, &["auth", "status", "--active"], None).await {
            Err(HostError::NotInstalled) => HostStatus::default(),
            Err(_) => HostStatus {
                installed: true,
                account: None,
            },
            // versões antigas do `gh` escrevem no stderr
            Ok(out) => HostStatus {
                installed: true,
                account: account(&out.stdout).or_else(|| account(&out.stderr)),
            },
        }
    }

    async fn find_open(&self, dir: &Path, branch: &str) -> Result<Option<PullRequest>> {
        let head = format!("--head={branch}");
        let args = [
            "pr", "list", &head, "--state", "open", "--limit", "1", "--json", FIELDS,
        ];
        let list: Vec<RawPr> = parse(&self.checked(dir, &args, None).await?)?;
        Ok(list.into_iter().next().map(Into::into))
    }

    async fn view(&self, dir: &Path, number: u64) -> Result<PullRequest> {
        let n = number.to_string();
        let out = self
            .checked(dir, &["pr", "view", &n, "--json", FIELDS], None)
            .await?;
        parse::<RawPr>(&out).map(Into::into)
    }

    async fn state(&self, dir: &Path, number: u64) -> Result<PrState> {
        let n = number.to_string();
        let out = self
            .checked(dir, &["pr", "view", &n, "--json", "state"], None)
            .await?;
        parse::<RawState>(&out).map(|r| pr_state(&r.state))
    }

    async fn create(&self, dir: &Path, pr: NewPullRequest<'_>) -> Result<String> {
        // `--opção=valor` para um título começando com `-` não virar opção.
        let base = format!("--base={}", pr.base);
        let head = format!("--head={}", pr.head);
        let title = format!("--title={}", pr.title);
        let mut args = vec!["pr", "create", &base, &head, &title, "--body-file", "-"];
        if pr.draft {
            args.push("--draft");
        }
        let out = self.checked(dir, &args, Some(pr.body)).await?;
        out.lines()
            .rev()
            .find(|l| l.starts_with("http"))
            .map(String::from)
            .ok_or_else(|| HostError::Parse(format!("no pull request URL in {out:?}")))
    }

    async fn merge(
        &self,
        dir: &Path,
        number: u64,
        method: MergeMethod,
        head_oid: &str,
    ) -> Result<()> {
        let n = number.to_string();
        let method = match method {
            MergeMethod::Squash => "--squash",
            MergeMethod::Merge => "--merge",
            MergeMethod::Rebase => "--rebase",
        };
        let head = format!("--match-head-commit={head_oid}");
        self.checked(dir, &["pr", "merge", &n, method, &head], None)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_account_from_auth_status() {
        let text = "github.com\n  ✓ Logged in to github.com account octo-cat (keyring)\n  - Active account: true";
        assert_eq!(account(text).as_deref(), Some("octo-cat"));
        assert_eq!(account("You are not logged into any GitHub hosts."), None);
    }

    #[test]
    fn maps_both_kinds_of_check() {
        let json = r#"{
          "number": 7, "url": "https://github.com/o/r/pull/7", "title": "t", "state": "OPEN",
          "reviewDecision": "", "mergeable": "CONFLICTING", "mergeStateStatus": "DIRTY",
          "statusCheckRollup": [
            {"__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS"},
            {"__typename": "CheckRun", "name": "e2e", "status": "IN_PROGRESS", "conclusion": ""},
            {"__typename": "CheckRun", "name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED"},
            {"__typename": "StatusContext", "context": "ci/lint", "state": "ERROR", "targetUrl": "https://x"}
          ],
          "reviewRequests": [{"__typename": "User", "login": "ana"}, {"__typename": "Team", "name": "core"}]
        }"#;
        let pr: PullRequest = parse::<RawPr>(json).unwrap().into();
        let states: Vec<_> = pr
            .checks
            .iter()
            .map(|c| (c.name.as_str(), c.state))
            .collect();
        assert_eq!(
            states,
            [
                ("build", CheckState::Success),
                ("e2e", CheckState::Pending),
                ("docs", CheckState::Skipped),
                ("ci/lint", CheckState::Failure),
            ]
        );
        assert_eq!(pr.review, None);
        assert!(pr.conflicts);
        assert_eq!(pr.merge_state, "dirty");
        assert_eq!(pr.reviewers, ["ana", "core"]);
    }
}
