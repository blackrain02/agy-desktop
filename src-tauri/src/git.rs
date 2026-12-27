use crate::state::AppState;
use crate::wsl;
use serde_json::{json, Value};

fn parse_branch_header(header: &str, out: &mut Value) {
    let rest = header.trim_start_matches("## ").trim();
    if let Some(branch) = rest.strip_prefix("No commits yet on ") {
        out["branch"] = json!(branch.trim());
    } else if rest.starts_with("HEAD (no branch)") {
        out["branch"] = json!("HEAD");
    } else {
        let name = rest.split("...").next().unwrap_or(rest);
        let name = name.split(" [").next().unwrap_or(name).trim();
        if !name.is_empty() {
            out["branch"] = json!(name);
        }
    }
    if let Some(start) = rest.find('[') {
        if let Some(end) = rest[start..].find(']') {
            let meta = &rest[start + 1..start + end];
            for part in meta.split(',') {
                let p = part.trim();
                if let Some(n) = p.strip_prefix("ahead ") {
                    if let Ok(v) = n.trim().parse::<u32>() {
                        out["ahead"] = json!(v);
                    }
                } else if let Some(n) = p.strip_prefix("behind ") {
                    if let Ok(v) = n.trim().parse::<u32>() {
                        out["behind"] = json!(v);
                    }
                }
            }
        }
    }
}

/// Parse the NUL-separated output of `git status --porcelain=v1 -z --branch`.
pub(crate) fn parse_status_z(raw: &str) -> Value {
    let mut out = json!({
        "isRepo": true,
        "branch": Value::Null,
        "ahead": 0,
        "behind": 0,
        "staged": [],
        "unstaged": [],
        "untracked": [],
        "total": 0,
    });
    let mut staged: Vec<Value> = Vec::new();
    let mut unstaged: Vec<Value> = Vec::new();
    let mut untracked: Vec<Value> = Vec::new();
    let mut parts = raw.split('\0').peekable();
    let mut first = true;
    while let Some(rec) = parts.next() {
        if rec.is_empty() {
            continue;
        }
        if first {
            first = false;
            if rec.starts_with("## ") {
                parse_branch_header(rec, &mut out);
                continue;
            }
        }
        if rec.len() < 3 {
            continue;
        }
        let bytes = rec.as_bytes();
        let x = bytes[0] as char;
        let y = bytes[1] as char;
        let path = rec[3..].to_string();
        let mut orig: Option<String> = None;
        if x == 'R' || x == 'C' || y == 'R' || y == 'C' {
            if let Some(next) = parts.peek() {
                if !next.is_empty() {
                    orig = Some(next.to_string());
                    parts.next();
                }
            }
        }
        if x == '?' && y == '?' {
            untracked.push(json!({"path": path, "status": "?"}));
            continue;
        }
        let conflict = x == 'U' || y == 'U' || (x == 'A' && y == 'A') || (x == 'D' && y == 'D');
        if conflict {
            unstaged.push(json!({"path": path, "status": "U"}));
            continue;
        }
        if x != ' ' && x != '?' {
            let mut item = json!({"path": path, "status": x.to_string()});
            if let Some(o) = &orig {
                item["origPath"] = json!(o);
            }
            staged.push(item);
        }
        if y != ' ' && y != '?' {
            let mut item = json!({"path": path, "status": y.to_string()});
            if let Some(o) = &orig {
                item["origPath"] = json!(o);
            }
            unstaged.push(item);
        }
    }
    out["total"] = json!(staged.len() + unstaged.len() + untracked.len());
    out["staged"] = json!(staged);
    out["unstaged"] = json!(unstaged);
    out["untracked"] = json!(untracked);
    out
}

fn validate_git_paths(paths: &[String]) -> Result<(), String> {
    for p in paths {
        if p.is_empty()
            || p.starts_with('/')
            || p.split('/').any(|c| c == ".." || c == "." || c.is_empty())
        {
            return Err(format!("invalid path: {p}"));
        }
    }
    Ok(())
}

impl AppState {
    pub async fn git_status(&self, cwd: &str) -> Result<Value, String> {
        let cwd = cwd.trim().to_string();
        if cwd.is_empty() {
            return Err("cwd is required".into());
        }
        let distro = self.distro.clone();
        let script = r#"set -e
cd "$1" 2>/dev/null || { printf 'NO_DIR'; exit 0; }
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || { printf 'NOT_REPO'; exit 0; }
git status --porcelain=v1 -z --branch
"#;
        let out = tokio::task::spawn_blocking(move || {
            wsl::run_bash_script(&distro, script, &[cwd])
        })
        .await
        .map_err(|e| e.to_string())??;
        if out.code != 0 && out.stdout.trim().is_empty() {
            let msg = if out.stderr.trim().is_empty() {
                format!("git status failed (code {})", out.code)
            } else {
                out.stderr.trim().to_string()
            };
            return Err(msg);
        }
        if out.stdout.trim() == "NOT_REPO" {
            return Ok(json!({
                "isRepo": false,
                "error": "Not a git repository",
                "branch": Value::Null,
                "ahead": 0,
                "behind": 0,
                "staged": [],
                "unstaged": [],
                "untracked": [],
                "total": 0,
            }));
        }
        if out.stdout.trim() == "NO_DIR" {
            return Err("Project folder does not exist inside WSL".into());
        }
        Ok(parse_status_z(&out.stdout))
    }

    pub async fn git_diff(&self, cwd: &str, path: &str, staged: bool) -> Result<Value, String> {
        let cwd = cwd.trim().to_string();
        let path = path.trim().to_string();
        if cwd.is_empty() {
            return Err("cwd is required".into());
        }
        if path.is_empty() {
            return Err("path is required".into());
        }
        validate_git_paths(&[path.clone()])?;
        let distro = self.distro.clone();
        let staged_flag = if staged { "1".to_string() } else { "0".to_string() };
        let script = r#"set -e
cd "$1" 2>/dev/null || exit 3
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || exit 4
if [ "$3" = "1" ]; then
  git diff --cached --no-ext-diff --no-color --unified=3 -- "$2"
else
  if git ls-files --error-unmatch -- "$2" >/dev/null 2>&1; then
    git diff --no-ext-diff --no-color --unified=3 -- "$2"
  else
    git diff --no-index --no-color --unified=3 -- /dev/null "$2" || true
  fi
fi
"#;
        let out = tokio::task::spawn_blocking(move || {
            wsl::run_bash_script(&distro, script, &[cwd, path, staged_flag])
        })
        .await
        .map_err(|e| e.to_string())??;
        if out.code != 0 {
            let msg = match out.code {
                3 => "Project folder does not exist".to_string(),
                4 => "Not a git repository".to_string(),
                _ if !out.stderr.trim().is_empty() => out.stderr.trim().to_string(),
                _ => format!("git diff failed (code {})", out.code),
            };
            return Err(msg);
        }
        const LIMIT: usize = 160_000;
        let mut diff = out.stdout;
        let truncated = diff.len() > LIMIT;
        if truncated {
            let mut end = LIMIT;
            while end > 0 && !diff.is_char_boundary(end) {
                end -= 1;
            }
            diff.truncate(end);
        }
        Ok(json!({"diff": diff, "truncated": truncated}))
    }
    pub async fn git_stage(&self, cwd: &str, paths: Vec<String>) -> Result<Value, String> {
        if paths.is_empty() {
            return Err("no files selected".into());
        }
        validate_git_paths(&paths)?;
        let distro = self.distro.clone();
        let cwd = cwd.trim().to_string();
        let script = r#"set -e
cwd="$1"; shift
cd "$cwd" 2>/dev/null || exit 3
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || exit 4
git add -- "$@"
"#;
        let mut args = vec![cwd];
        args.extend(paths);
        let out = tokio::task::spawn_blocking(move || wsl::run_bash_script(&distro, script, &args))
            .await
            .map_err(|e| e.to_string())??;
        if out.code != 0 {
            let msg = match out.code {
                3 => "Project folder does not exist".to_string(),
                4 => "Not a git repository".to_string(),
                _ if !out.stderr.trim().is_empty() => out.stderr.trim().to_string(),
                _ => format!("git add failed (code {})", out.code),
            };
            return Err(msg);
        }
        Ok(json!({"ok": true}))
    }

    pub async fn git_unstage(&self, cwd: &str, paths: Vec<String>) -> Result<Value, String> {
        if paths.is_empty() {
            return Err("no files selected".into());
        }
        validate_git_paths(&paths)?;
        let distro = self.distro.clone();
        let cwd = cwd.trim().to_string();
        let script = r#"set -e
cwd="$1"; shift
cd "$cwd" 2>/dev/null || exit 3
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || exit 4
if git rev-parse --verify HEAD >/dev/null 2>&1; then
  git reset -q HEAD -- "$@"
else
  git rm --cached -r -q -- "$@"
fi
"#;
        let mut args = vec![cwd];
        args.extend(paths);
        let out = tokio::task::spawn_blocking(move || wsl::run_bash_script(&distro, script, &args))
            .await
            .map_err(|e| e.to_string())??;
        if out.code != 0 {
            let msg = match out.code {
                3 => "Project folder does not exist".to_string(),
                4 => "Not a git repository".to_string(),
                _ if !out.stderr.trim().is_empty() => out.stderr.trim().to_string(),
                _ => format!("git unstage failed (code {})", out.code),
            };
            return Err(msg);
        }
        Ok(json!({"ok": true}))
    }

    pub async fn git_discard(
        &self,
        cwd: &str,
        paths: Vec<String>,
        untracked: bool,
    ) -> Result<Value, String> {
        if paths.is_empty() {
            return Err("no files selected".into());
        }
        validate_git_paths(&paths)?;
        let distro = self.distro.clone();
        let cwd = cwd.trim().to_string();
        let script = r#"set -e
cwd="$1"; flag="$2"; shift 2
cd "$cwd" 2>/dev/null || exit 3
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || exit 4
if [ "$flag" = "1" ]; then
  for p in "$@"; do
    case "$p" in
      /*|..|../*|*/../*) echo "invalid path: $p" >&2; exit 5 ;;
    esac
    rm -f -- "$p"
  done
else
  git checkout -- "$@"
fi
"#;
        let mut args = vec![cwd, if untracked { "1".to_string() } else { "0".to_string() }];
        args.extend(paths);
        let out = tokio::task::spawn_blocking(move || wsl::run_bash_script(&distro, script, &args))
            .await
            .map_err(|e| e.to_string())??;
        if out.code != 0 {
            let msg = match out.code {
                3 => "Project folder does not exist".to_string(),
                4 => "Not a git repository".to_string(),
                5 => out.stderr.trim().to_string(),
                _ if !out.stderr.trim().is_empty() => out.stderr.trim().to_string(),
                _ => format!("git discard failed (code {})", out.code),
            };
            return Err(msg);
        }
        Ok(json!({"ok": true}))
    }

    pub async fn git_commit(&self, cwd: &str, message: &str) -> Result<Value, String> {
        let msg = message.trim();
        if msg.is_empty() {
            return Err("Commit message is required".into());
        }
        let distro = self.distro.clone();
        let cwd = cwd.trim().to_string();
        let msg_owned = msg.to_string();
        let script = r#"cwd="$1"; msg="$2"
cd "$cwd" 2>/dev/null || exit 3
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || exit 4
git commit -m "$msg" 2>&1
"#;
        let args = vec![cwd, msg_owned];
        let out = tokio::task::spawn_blocking(move || wsl::run_bash_script(&distro, script, &args))
            .await
            .map_err(|e| e.to_string())??;
        let combined = if out.stderr.trim().is_empty() {
            out.stdout.trim().to_string()
        } else if out.stdout.trim().is_empty() {
            out.stderr.trim().to_string()
        } else {
            format!("{}\n{}", out.stdout.trim(), out.stderr.trim())
        };
        if out.code != 0 {
            let msg = match out.code {
                3 => "Project folder does not exist".to_string(),
                4 => "Not a git repository".to_string(),
                _ if !combined.is_empty() => combined,
                _ => format!("git commit failed (code {})", out.code),
            };
            return Err(msg);
        }
        Ok(json!({"ok": true, "output": combined}))
    }

    pub async fn worktree_create(
        &self,
        cwd: &str,
        branch: Option<&str>,
        name: Option<&str>,
    ) -> Result<Value, String> {
        let cwd = cwd.trim().to_string();
        if cwd.is_empty() {
            return Err("cwd is required".into());
        }
        let distro = self.distro.clone();
        let base = format!("{}/.agy-desktop/worktrees", self.home.trim_end_matches('/'));
        let branch = branch.unwrap_or("").trim().to_string();
        let name = name.unwrap_or("").trim().to_string();
        let script = r#"cwd="$1"; base="$2"; want_branch="$3"; want_name="$4"
cd "$cwd" 2>/dev/null || { printf 'NO_DIR'; exit 0; }
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || { printf 'NOT_REPO'; exit 0; }
root=$(git rev-parse --show-toplevel 2>/dev/null) || { printf 'NOT_REPO'; exit 0; }
mkdir -p "$base" || { printf 'NO_BASE'; exit 0; }
repo=$(basename "$root" | tr -cd 'A-Za-z0-9._-'); [ -n "$repo" ] || repo=repo
raw=$(printf '%s' "$want_name" | tr -cd 'A-Za-z0-9._-' | cut -c1-32)
if [ -z "$raw" ] && [ -n "$want_branch" ]; then raw=$(printf '%s' "$want_branch" | tr '/ ' '--' | tr -cd 'A-Za-z0-9._-' | cut -c1-32); fi
ts=$(date +%Y%m%d-%H%M%S)
slug="${raw:-wt}"
branch="$want_branch"
if [ -z "$branch" ]; then branch="agy/${slug}-${ts}"; fi
git check-ref-format --branch "$branch" >/dev/null 2>&1 || { printf 'BAD_BRANCH'; exit 0; }
if git show-ref --verify --quiet "refs/heads/$branch"; then printf 'BRANCH_EXISTS'; exit 0; fi
path="$base/${repo}-${slug}-${ts}"
i=1
while [ -e "$path" ]; do path="$base/${repo}-${slug}-${ts}-$i"; i=$((i+1)); done
if ! git worktree add -b "$branch" "$path" >/dev/null 2>&1; then printf 'CREATE_FAILED'; exit 0; fi
printf '%s\n%s\n%s\n' "$path" "$branch" "$root"
"#;
        let args = vec![cwd, base, branch, name];
        let out = tokio::task::spawn_blocking(move || wsl::run_bash_script(&distro, script, &args))
            .await
            .map_err(|e| e.to_string())??;
        let marker = out.stdout.trim();
        match marker {
            "NO_DIR" => return Err("Project folder does not exist".into()),
            "NOT_REPO" => return Err("Not a git repository".into()),
            "NO_BASE" => return Err("Cannot create worktrees folder".into()),
            "BAD_BRANCH" => return Err("Invalid branch name".into()),
            "BRANCH_EXISTS" => return Err("A branch with this name already exists".into()),
            "CREATE_FAILED" => return Err("git worktree add failed".into()),
            _ => {}
        }
        let lines: Vec<&str> = out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if lines.len() < 3 {
            return Err("Worktree creation returned unexpected output".into());
        }
        Ok(json!({
            "path": lines[0],
            "branch": lines[1],
            "repoRoot": lines[2],
        }))
    }

}

#[cfg(test)]
mod tests {
    use super::parse_status_z;
    use serde_json::json;

    #[test]
    fn parses_branch_and_file_groups() {
        let raw = "## main...origin/main [ahead 2, behind 1]\0M  src/a.rs\0 M src/b.rs\0A  src/c.rs\0R  src/new.rs\0src/old.rs\0?? notes/new file.txt\0MM both.rs\0UU conflict.rs\0";
        let out = parse_status_z(raw);
        assert_eq!(out["branch"], json!("main"));
        assert_eq!(out["ahead"], json!(2));
        assert_eq!(out["behind"], json!(1));
        assert_eq!(
            out["staged"],
            json!([
                {"path": "src/a.rs", "status": "M"},
                {"path": "src/c.rs", "status": "A"},
                {"path": "src/new.rs", "status": "R", "origPath": "src/old.rs"},
                {"path": "both.rs", "status": "M"}
            ])
        );
        assert_eq!(
            out["unstaged"],
            json!([
                {"path": "src/b.rs", "status": "M"},
                {"path": "both.rs", "status": "M"},
                {"path": "conflict.rs", "status": "U"}
            ])
        );
        assert_eq!(out["untracked"], json!([{"path": "notes/new file.txt", "status": "?"}]));
        assert_eq!(out["total"], json!(8));
    }

    #[test]
    fn rejects_unsafe_git_paths() {
        assert!(super::validate_git_paths(&["src/app.js".into(), "README.md".into()]).is_ok());
        assert!(super::validate_git_paths(&["../etc/passwd".into()]).is_err());
        assert!(super::validate_git_paths(&["src/..".into()]).is_err());
        assert!(super::validate_git_paths(&["/abs/path".into()]).is_err());
        assert!(super::validate_git_paths(&["".into()]).is_err());
    }

    #[test]
    fn parses_clean_repo_and_unborn_branch() {
        let clean = parse_status_z("## main...origin/main\0");
        assert_eq!(clean["total"], json!(0));
        assert_eq!(clean["branch"], json!("main"));
        let unborn = parse_status_z("## No commits yet on master\0?? a.txt\0");
        assert_eq!(unborn["branch"], json!("master"));
        assert_eq!(unborn["total"], json!(1));
        let detached = parse_status_z("## HEAD (no branch)\0");
        assert_eq!(detached["branch"], json!("HEAD"));
    }
}
