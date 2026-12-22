// SPDX-License-Identifier: AGPL-3.0-or-later

//! `gh` falso para testes: os mesmos subcomandos que o Aidle usa, com os PRs guardados em
//! `fake-gh.json` no `.git` do repositório. O "remoto" é o `origin` local do teste.
//! Cada chamada `pr ...` é anotada, uma por linha, em `fake-gh-calls.log` no mesmo lugar, para
//! os testes contarem as idas ao GitHub.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, exit};

use serde_json::{Value, json};

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    exit(1);
}

fn git(args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .output()
        .unwrap_or_else(|e| fail(&e.to_string()));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn git_dir() -> PathBuf {
    PathBuf::from(git(&["rev-parse", "--git-common-dir"]))
}

fn state_file() -> PathBuf {
    git_dir().join("fake-gh.json")
}

fn log_call(words: &[&str]) {
    use std::io::Write;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(git_dir().join("fake-gh-calls.log"));
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{}", words.join(" "));
    }
}

fn load() -> Vec<Value> {
    std::fs::read_to_string(state_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(prs: &[Value]) {
    std::fs::write(state_file(), json!(prs).to_string()).unwrap_or_else(|e| fail(&e.to_string()));
}

/// Commit que está no remoto para a branch (vazio se nunca foi enviada).
fn remote_head(branch: &str) -> String {
    git(&["ls-remote", "origin", &format!("refs/heads/{branch}")])
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string()
}

fn option(args: &[String], name: &str) -> String {
    let prefix = format!("{name}=");
    args.iter()
        .find_map(|a| a.strip_prefix(&prefix))
        .map(String::from)
        .unwrap_or_default()
}

/// O PR como o `gh` o mostraria agora.
fn view(pr: &Value) -> Value {
    let mut pr = pr.clone();
    let branch = pr["headRefName"].as_str().unwrap_or_default().to_string();
    let head = remote_head(&branch);
    let subject = git(&["log", "-1", "--format=%s", &head]);
    pr["headRefOid"] = json!(head);
    pr["commits"] = json!([{ "oid": head, "messageHeadline": subject }]);
    pr
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if words.first() == Some(&"pr") {
        log_call(&words);
    }
    match words.as_slice() {
        ["auth", "status", ..] => {
            println!("github.com\n  ✓ Logged in to github.com account octo-test (keyring)");
        }
        ["pr", "list", ..] => {
            let head = option(&args, "--head");
            let found: Vec<Value> = load()
                .iter()
                .filter(|p| p["state"] == "OPEN" && p["headRefName"] == head.as_str())
                .map(view)
                .collect();
            println!("{}", json!(found));
        }
        ["pr", "view", number, ..] => {
            match load()
                .iter()
                .find(|p| p["number"].as_u64() == number.parse().ok())
            {
                Some(pr) => println!("{}", view(pr)),
                None => fail("no pull requests found"),
            }
        }
        ["pr", "create", ..] => {
            let head = option(&args, "--head");
            if remote_head(&head).is_empty() {
                fail("head ref must be pushed before opening a pull request");
            }
            let mut body = String::new();
            let _ = std::io::stdin().read_to_string(&mut body);
            let mut prs = load();
            let number = prs.len() + 1;
            let url = format!("https://github.example/o/r/pull/{number}");
            prs.push(json!({
                "number": number,
                "url": url,
                "title": option(&args, "--title"),
                "body": body,
                "state": "OPEN",
                "isDraft": words.contains(&"--draft"),
                "headRefName": head,
                "baseRefName": option(&args, "--base"),
                "reviewDecision": "",
                "mergeable": "MERGEABLE",
                "mergeStateStatus": "CLEAN",
                "statusCheckRollup": [
                    { "__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS" }
                ],
                "reviewRequests": [],
            }));
            save(&prs);
            println!("{url}");
        }
        ["pr", "merge", number, ..] => {
            let mut prs = load();
            let Some(pr) = prs
                .iter_mut()
                .find(|p| p["number"].as_u64() == number.parse().ok())
            else {
                fail("no pull requests found");
            };
            let head = remote_head(pr["headRefName"].as_str().unwrap_or_default());
            if option(&args, "--match-head-commit") != head {
                fail("head branch was modified, review and try the merge again");
            }
            pr["state"] = json!("MERGED");
            save(&prs);
        }
        _ => fail(&format!("unknown command: {}", words.join(" "))),
    }
}
