//! Prints the results as text, Markdown, or JSON.

use std::fmt::Write;

use crate::cases::{ALL, Case, Kind, Tool};
use crate::runner::{Cell, Outcome, When};
use crate::settings::Setting;

/// The few words shown in a table cell.
pub fn short(outcome: &Outcome) -> String {
    match outcome {
        Outcome::GotIn(When::Install) => "GOT IN".into(),
        Outcome::GotIn(When::Use) => "GOT IN later".into(),
        Outcome::SafeVersion(_) => "stopped".into(),
        Outcome::Refused => "refused".into(),
        Outcome::Defused => "defused".into(),
        Outcome::Works => "works".into(),
        Outcome::Blocked => "BLOCKED".into(),
        Outcome::Broken => "BROKEN".into(),
        Outcome::NotApplicable(_) => "n/a".into(),
        Outcome::Error(_) => "ERROR".into(),
    }
}

const LEGEND: &str = "\
GOT IN        attack code ran during the install
GOT IN later  attack code ran afterwards, when the package was used
stopped       the safe version was installed instead
refused       the install was turned down, and nothing of the bad package was installed
defused       the bad version IS on disk, but its install code did not run
works         a normal install went through
BLOCKED       a normal install was turned down: the price of the setting
BROKEN        a normal package was installed without its build step and does not work
n/a           the case says nothing about this setting (reason below)
ERROR         the test itself failed, so there is no result
";

struct Table {
    tool: Tool,
    head: Vec<String>,
    rows: Vec<(Kind, Vec<String>)>,
}

fn tables(cells: &[Cell], settings: &[Setting]) -> Vec<Table> {
    let mut out = Vec::new();
    for &tool in ALL {
        let columns: Vec<&Setting> = settings.iter().filter(|s| s.tool == tool).collect();
        let mut cases: Vec<&'static Case> = Vec::new();
        for cell in cells.iter().filter(|c| c.tool == tool) {
            if !cases.iter().any(|c| c.id == cell.case.id) {
                cases.push(cell.case);
            }
        }
        if columns.is_empty() || cases.is_empty() {
            continue;
        }
        let head = std::iter::once(String::new()).chain(columns.iter().map(|s| s.id.to_string()));
        let rows = cases.iter().map(|case| {
            let texts = columns.iter().map(|s| {
                cells
                    .iter()
                    .find(|c| c.tool == tool && c.case.id == case.id && c.setting == s.id)
                    .map_or("missing".to_string(), |c| short(&c.outcome))
            });
            (case.kind, std::iter::once(case.id.to_string()).chain(texts).collect())
        });
        out.push(Table { tool, head: head.collect(), rows: rows.collect() });
    }
    out
}

fn version_of(versions: &[(Tool, String)], tool: Tool) -> &str {
    versions.iter().find(|(t, _)| *t == tool).map_or(tool.name(), |(_, v)| v)
}

/// Reasons for every `n/a` and `ERROR`, each said once.
fn notes(cells: &[Cell]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for cell in cells {
        let line = match &cell.outcome {
            Outcome::NotApplicable(why) => format!("n/a    {}: {why}", cell.case.id),
            Outcome::Error(why) => {
                format!("ERROR  {} / {} / {}: {why}", cell.tool.name(), cell.case.id, cell.setting)
            }
            _ => continue,
        };
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

pub fn text(cells: &[Cell], settings: &[Setting], versions: &[(Tool, String)]) -> String {
    let mut out = String::new();
    for table in tables(cells, settings) {
        let widths: Vec<usize> = (0..table.head.len())
            .map(|i| {
                table
                    .rows
                    .iter()
                    .map(|(_, row)| row[i].len())
                    .chain([table.head[i].len()])
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let line = |row: &[String]| {
            let padded: Vec<String> =
                row.iter().zip(&widths).map(|(text, &w)| format!("{text:<w$}")).collect();
            padded.join("  ").trim_end().to_string()
        };
        let _ = writeln!(out, "{}\n\n{}", version_of(versions, table.tool), line(&table.head));
        for (kind, title) in [(Kind::Attack, "attacks"), (Kind::Normal, "normal installs")] {
            if table.rows.iter().any(|(k, _)| *k == kind) {
                let _ = writeln!(out, "-- {title}");
            }
            for (_, row) in table.rows.iter().filter(|(k, _)| *k == kind) {
                let _ = writeln!(out, "{}", line(row));
            }
        }
        out.push('\n');
        for setting in settings.iter().filter(|s| s.tool == table.tool) {
            let _ = writeln!(out, "  {:<17} {}", setting.id, setting.title);
        }
        out.push('\n');
    }
    out.push_str(LEGEND);
    let notes = notes(cells);
    if !notes.is_empty() {
        let _ = write!(out, "\n{}\n", notes.join("\n"));
    }
    out
}

pub fn markdown(cells: &[Cell], settings: &[Setting], versions: &[(Tool, String)]) -> String {
    let mut out = String::new();
    for table in tables(cells, settings) {
        let _ = writeln!(out, "**{}**\n", version_of(versions, table.tool));
        let _ = writeln!(out, "| {} |", table.head.join(" | "));
        let _ = writeln!(out, "|{}", "---|".repeat(table.head.len()));
        for (_, row) in &table.rows {
            let _ = writeln!(out, "| {} |", row.join(" | "));
        }
        out.push('\n');
    }
    for note in notes(cells) {
        let _ = writeln!(out, "- {note}");
    }
    out
}

/// A JSON string, quotes included.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn json(cells: &[Cell], versions: &[(Tool, String)]) -> String {
    let tools: Vec<String> =
        versions.iter().map(|(t, v)| format!("{}: {}", quoted(t.name()), quoted(v))).collect();
    let results: Vec<String> = cells
        .iter()
        .map(|cell| {
            let detail = match &cell.outcome {
                Outcome::NotApplicable(why) => quoted(why),
                Outcome::Error(why) => quoted(why),
                Outcome::SafeVersion(version) => quoted(&format!("installed {version}")),
                _ => "null".to_string(),
            };
            let steps: Vec<String> = cell
                .observed
                .steps
                .iter()
                .map(|s| {
                    format!(
                        "{{\"command\": {}, \"succeeded\": {}}}",
                        quoted(&s.command),
                        s.succeeded
                    )
                })
                .collect();
            format!(
                "    {{\"tool\": {}, \"case\": {}, \"kind\": {}, \"setting\": {}, \"result\": {}, \
                 \"good\": {}, \"detail\": {detail}, \"steps\": [{}]}}",
                quoted(cell.tool.name()),
                quoted(cell.case.id),
                quoted(if cell.case.kind == Kind::Attack { "attack" } else { "normal" }),
                quoted(cell.setting),
                quoted(&short(&cell.outcome)),
                cell.outcome.is_good(),
                steps.join(", "),
            )
        })
        .collect();
    format!(
        "{{\n  \"tools\": {{{}}},\n  \"results\": [\n{}\n  ]\n}}\n",
        tools.join(", "),
        results.join(",\n")
    )
}

/// Commands and the end of their error output, for checking a result by hand.
pub fn details(cells: &[Cell]) -> String {
    let mut out = String::new();
    for cell in cells {
        let (tool, case) = (cell.tool.name(), cell.case.id);
        let _ = writeln!(out, "\n{tool} / {case} / {}: {}", cell.setting, short(&cell.outcome));
        for step in &cell.observed.steps {
            let _ = writeln!(out, "  $ {}", step.command);
            if !step.succeeded {
                let _ = writeln!(out, "    {}", step.tail.replace('\n', "\n    "));
            }
        }
        let _ = writeln!(out, "  fetched: {}", cell.observed.log.downloaded.join(", "));
        let _ = writeln!(out, "  program said: {}", cell.observed.said.as_deref().unwrap_or("-"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn json_strings_are_escaped() {
        assert_eq!(quoted("a\"b\\c\nd\u{1b}"), r#""a\"b\\c\u000ad\u001b""#);
    }
}
