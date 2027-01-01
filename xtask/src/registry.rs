//! Registry parsing and shape checks over `docs/TASKS.md`.

pub const ALLOWED_STATUSES: &[&str] = &["TODO", "DOING", "DONE", "DROPPED"];
const EXPECTED_HEADER: [&str; 4] = ["ID", "Task", "Status", "Notes/PR"];

#[derive(Debug, Clone)]
pub struct Row {
    pub id: String,
    pub status: String,
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn is_separator(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|cell| {
            !cell.is_empty()
                && cell
                    .chars()
                    .all(|ch| ch == '-' || ch == ':' || ch.is_ascii_whitespace())
        })
}

fn has_pr_reference(notes: &str) -> bool {
    if let Some((_, tail)) = notes.split_once("PR #") {
        let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() {
            return true;
        }
    }
    if let Some((_, tail)) = notes.split_once('@') {
        let sha: String = tail
            .trim()
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect();
        return sha.len() >= 7;
    }
    false
}

pub fn violations(text: &str) -> Vec<String> {
    let mut findings = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut table_started = false;
    let mut header_seen = false;

    for (number, line) in text.lines().enumerate() {
        let line_number = number + 1;
        if !line.trim().starts_with('|') {
            continue;
        }
        let row = cells(line);
        if !header_seen {
            if row != EXPECTED_HEADER {
                findings.push(format!(
                    "line {line_number}: registry header must be `ID | Task | Status | Notes/PR`, found `{}`",
                    row.join(" | ")
                ));
            }
            header_seen = true;
            continue;
        }
        if !table_started && is_separator(&row) {
            table_started = true;
            continue;
        }
        table_started = true;
        if row.len() != EXPECTED_HEADER.len() {
            findings.push(format!(
                "line {line_number}: column misalignment, expected {} cells, found {}",
                EXPECTED_HEADER.len(),
                row.len()
            ));
            continue;
        }
        let id = row[0].clone();
        let status = row[2].clone();
        let notes = row[3].clone();
        if id.is_empty() {
            findings.push(format!("line {line_number}: row without an ID"));
            continue;
        }
        if seen.contains(&id) {
            findings.push(format!("line {line_number}: duplicate id {id}"));
        }
        seen.push(id);
        if !ALLOWED_STATUSES.contains(&status.as_str()) {
            findings.push(format!(
                "line {line_number}: status `{status}` is outside {{{}}}",
                ALLOWED_STATUSES.join(", ")
            ));
        }
        if status == "DONE" && !has_pr_reference(&notes) {
            findings.push(format!(
                "line {line_number}: DONE row needs `PR #N` or `@ <sha>` in Notes/PR"
            ));
        }
    }

    if !header_seen {
        findings.push("registry table has no header row".to_string());
    } else if !table_started {
        findings.push("registry table has no separator row under the header".to_string());
    }
    findings
}

pub fn rows(text: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let mut past_header = false;
    for line in text.lines() {
        if !line.trim().starts_with('|') {
            continue;
        }
        let row = cells(line);
        if !past_header {
            past_header = true;
            continue;
        }
        if is_separator(&row) {
            continue;
        }
        if row.len() != EXPECTED_HEADER.len() {
            continue;
        }
        out.push(Row {
            id: row[0].clone(),
            status: row[2].clone(),
        });
    }
    out
}

pub fn status_of(text: &str, id: &str) -> Option<String> {
    rows(text)
        .into_iter()
        .find(|row| row.id == id)
        .map(|row| row.status)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = concat!(
        "| ID | Task | Status | Notes/PR |\n",
        "|---|---|---|---|\n",
        "| T001 | scaffold | DONE | PR #1 |\n",
        "| T002 | gate | DOING |  |\n",
    );

    #[test]
    fn well_formed_table_passes() {
        assert!(violations(GOOD).is_empty());
        assert_eq!(status_of(GOOD, "T001").as_deref(), Some("DONE"));
        assert_eq!(status_of(GOOD, "T002").as_deref(), Some("DOING"));
        assert_eq!(status_of(GOOD, "T999"), None);
    }

    #[test]
    fn status_outside_the_set_is_reported() {
        let text = "| ID | Task | Status | Notes/PR |\n|---|---|---|---|\n| T002 | gate | IN PROGRESS |  |\n";
        let findings = violations(text);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].contains("outside"));
    }

    #[test]
    fn misaligned_row_is_reported() {
        let text = "| ID | Task | Status | Notes/PR |\n|---|---|---|---|\n| T002 | gate | DONE\n";
        let findings = violations(text);
        assert!(findings.iter().any(|f| f.contains("column misalignment")));
    }

    #[test]
    fn header_must_carry_the_four_columns() {
        let text = "| ID | Task | Status |\n|---|---|---|\n| T002 | gate | TODO |\n";
        let findings = violations(text);
        assert!(findings.iter().any(|f| f.contains("header")));
    }

    #[test]
    fn done_rows_need_a_reference_and_duplicates_are_reported() {
        let text = concat!(
            "| ID | Task | Status | Notes/PR |\n",
            "|---|---|---|---|\n",
            "| T002 | gate | DONE |  |\n",
            "| T002 | gate again | DONE | merged |\n",
        );
        let findings = violations(text);
        assert!(findings.iter().any(|f| f.contains("needs `PR #N`")));
        assert!(findings.iter().any(|f| f.contains("duplicate id")));
    }

    #[test]
    fn commit_sha_reference_is_accepted() {
        assert!(has_pr_reference(
            "main @ 3ef3c3169f4b00bff965fb11775109586341a273"
        ));
        assert!(has_pr_reference("PR #12"));
        assert!(!has_pr_reference("merged"));
        assert!(!has_pr_reference("PR #"));
        assert!(!has_pr_reference("@ abc"));
    }
}
