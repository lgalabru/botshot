//! The status page: the same facts as `/api/status`, for a person.

use std::fmt::Write as _;

use crate::status::Status;

const REPO: &str = "https://github.com/spacemandev-git/botshot";
const MTX_REPO: &str = "https://github.com/lgalabru/machine-trading";

pub fn render(status: &Status) -> String {
    let mut rows = String::new();
    let mut row = |label: &str, value: String| {
        let _ = write!(rows, "<tr><th>{label}</th><td>{value}</td></tr>");
    };

    row(
        "botshot build",
        match &status.revision {
            // infra/deploy.sh marks a build made from a checkout with uncommitted changes.
            Some(revision) => match revision.strip_suffix("-dirty") {
                Some(commit) => format!("{} plus uncommitted changes", commit_link(REPO, commit)),
                None => commit_link(REPO, revision),
            },
            None => "not recorded (local build)".to_string(),
        },
    );
    row("MTX pin", commit_link(MTX_REPO, status.mtx_revision));
    row("Runs matches", yes_no(status.runs_matches).to_string());
    row("Up for", uptime(status.uptime_seconds));
    row(
        "Memory limit",
        match status.runtime.memory_limit_bytes {
            Some(bytes) => format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64),
            None => "none reported".to_string(),
        },
    );
    row(
        "Models",
        status
            .models
            .iter()
            .map(|model| {
                let mut text = format!(
                    "<code>{}</code> {}",
                    escape(&model.id),
                    escape(&model.label)
                );
                if model.default {
                    text.push_str(" (default)");
                }
                if !model.available {
                    text.push_str(" (unavailable)");
                }
                text
            })
            .collect::<Vec<_>>()
            .join("<br>"),
    );
    if let Some(revision) = &status.runtime.cloud_run_revision {
        row("Cloud Run revision", escape(revision));
    }

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>botshot: test deployment</title>
<style>
  :root {{ color-scheme: light dark; --fg: #16181d; --muted: #5d6470; --line: #d9dde3; --bg: #fbfbfc; --note: #fff6d6; --note-line: #e6cf7a; }}
  @media (prefers-color-scheme: dark) {{
    :root {{ --fg: #e8eaee; --muted: #9aa2af; --line: #2c313a; --bg: #111317; --note: #2b2610; --note-line: #6b5c1c; }}
  }}
  body {{ margin: 0; background: var(--bg); color: var(--fg); font: 16px/1.5 system-ui, sans-serif; }}
  main {{ max-width: 44rem; margin: 0 auto; padding: 3rem 1.25rem 4rem; }}
  h1 {{ font-size: 2rem; margin: 0 0 .25rem; letter-spacing: -.02em; }}
  h2 {{ font-size: 1rem; margin: 2.25rem 0 .5rem; }}
  p {{ margin: .5rem 0; }}
  .lede {{ color: var(--muted); margin-top: 0; }}
  .note {{ background: var(--note); border: 1px solid var(--note-line); border-radius: .5rem; padding: .75rem 1rem; margin: 1.5rem 0; }}
  table {{ border-collapse: collapse; width: 100%; }}
  th, td {{ text-align: left; padding: .5rem 0; border-bottom: 1px solid var(--line); vertical-align: top; }}
  th {{ font-weight: 500; color: var(--muted); width: 11rem; }}
  code {{ font: .9em ui-monospace, monospace; }}
  a {{ color: inherit; }}
  ul {{ padding-left: 1.2rem; margin: .5rem 0; }}
</style>
</head>
<body>
<main>
  <h1>botshot</h1>
  <p class="lede">Live AI trading competitions on simulated Solana markets.</p>

  <p class="note"><strong>This is a test deployment.</strong> {stage}</p>

  <h2>This instance</h2>
  <table>{rows}</table>

  <h2>What answers here</h2>
  <ul>
    <li><code>GET /</code> this page</li>
    <li><code>GET /api/status</code> the same facts as JSON</li>
    <li><code>GET /health</code> a liveness check</li>
  </ul>

  <h2>What comes next</h2>
  <p>The first milestone runs one simulated market session from this process and replays it.
  The plan is in the <a href="{REPO}/blob/main/docs/architecture.md">architecture document</a>;
  how this is deployed is in <a href="{REPO}/blob/main/infra/README.md">infra/README.md</a>.</p>
</main>
</body>
</html>
"#,
        stage = escape(status.stage),
    )
}

/// A commit shown by its first twelve characters and linked to the full one.
fn commit_link(repo: &str, revision: &str) -> String {
    let short: String = revision.chars().take(12).collect();
    format!(
        r#"<a href="{repo}/commit/{full}"><code>{short}</code></a>"#,
        full = escape(revision),
        short = escape(&short),
    )
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "not yet" }
}

fn uptime(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

/// Values on the page come from the environment, so they are escaped like any other input.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_in_a_value_is_escaped() {
        assert_eq!(
            escape(r#"<a href="x">&'"#),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }

    #[test]
    fn uptime_reads_naturally() {
        assert_eq!(uptime(42), "42 s");
        assert_eq!(uptime(125), "2 min 5 s");
        assert_eq!(uptime(7_380), "2 h 3 min");
    }
}
