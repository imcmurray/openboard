//! The CI workflows run third-party GitHub Actions only from full commit SHAs, one pin per action.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The value of a `uses:` line that names a third-party action; None for any other line.
fn third_party(line: &str) -> Option<&str> {
    let step = line.trim_start();
    let step = step.strip_prefix("- ").unwrap_or(step);
    let value = step.strip_prefix("uses:")?.trim_start();
    (!value.starts_with("./")).then_some(value)
}

/// Splits `OWNER/REPO[/PATH]@SHA # vX.Y.Z` into (action, sha, version), or says what is wrong.
fn parse_pin(value: &str) -> Result<(&str, &str, &str), String> {
    if value.starts_with("docker://") {
        return Err("a docker:// image is not a pinned action".into());
    }
    if value.starts_with(['"', '\'']) {
        return Err("the value must not be quoted".into());
    }
    let (action, reference) = value.split_once('@').ok_or("there is no `@SHA`")?;
    if action.is_empty() {
        return Err("there is no action before `@`".into());
    }
    let (sha, comment) = reference.split_once(' ').unwrap_or((reference, ""));
    let lowercase_hex = |c: char| matches!(c, '0'..='9' | 'a'..='f');
    if sha.len() != 40 || !sha.chars().all(lowercase_hex) {
        return Err("the reference is not a 40-character lowercase SHA".into());
    }
    let version = comment
        .strip_prefix("# ")
        .filter(|version| is_full_version(version))
        .ok_or("the SHA must be followed by ` # vX.Y.Z`")?;
    Ok((action, sha, version))
}

/// Whether `version` is `v` and three dot-separated numbers.
fn is_full_version(version: &str) -> bool {
    let number = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    version.strip_prefix('v').is_some_and(|numbers| numbers.split('.').count() == 3 && numbers.split('.').all(number))
}

/// Every problem in a set of (file name, contents) workflows; empty when all pins are good.
fn problems(workflows: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    // The first good pin of each action: (sha, version, where it was seen).
    let mut pins = BTreeMap::new();
    for (name, contents) in workflows {
        for (index, line) in contents.lines().enumerate() {
            let Some(value) = third_party(line) else {
                continue;
            };
            let place = format!("{name}:{}", index + 1);
            match parse_pin(value) {
                Err(wrong) => found.push(format!("{place}: {wrong}: {line}")),
                Ok((action, sha, version)) => {
                    let (first_sha, first_version, first_place) =
                        pins.entry(action).or_insert_with(|| (sha, version, place.clone()));
                    if (*first_sha, *first_version) != (sha, version) {
                        found.push(format!("{place}: {action} is pinned differently at {first_place}: {line}"));
                    }
                }
            }
        }
    }
    found
}

/// The repository's workflows as (file name, contents), sorted by name.
fn repository_workflows() -> Vec<(String, String)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows");
    let mut paths: Vec<_> = fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("{}: {error}", directory.display()))
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "yml" || extension == "yaml"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| {
            let contents = fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let name = path.file_name().expect("a file name").to_string_lossy();
            (name.into_owned(), contents)
        })
        .collect()
}

/// A made-up SHA: `digit` forty times.
fn sample_sha(digit: &str) -> String {
    digit.repeat(40)
}

/// A made-up workflow holding `lines`.
fn workflow(name: &str, lines: &[String]) -> (String, String) {
    (name.to_string(), lines.join("\n"))
}

#[test]
fn should_pin_every_third_party_action_in_the_repository() {
    let workflows = repository_workflows();

    let uses = workflows.iter().flat_map(|(_, contents)| contents.lines()).filter_map(third_party).count();
    assert!(uses > 0, "no third-party `uses:` line was found");

    let found = problems(&workflows);
    assert!(found.is_empty(), "\n{}", found.join("\n"));
}

#[test]
fn should_report_references_that_are_not_a_full_sha_with_a_full_version() {
    let sha = sample_sha("a");
    let bad = [
        "owner/action@v7".to_string(),
        "owner/action@main".to_string(),
        format!("owner/action@{} # v1.2.3", "a".repeat(39)),
        format!("owner/action@{} # v1.2.3", "a".repeat(41)),
        format!("owner/action@{} # v1.2.3", sample_sha("g")),
        format!("owner/action@{sha}"),
        format!("owner/action@{sha} # v7"),
        format!("owner/action@{sha} # latest"),
    ];
    for value in bad {
        let lines = [format!("      - uses: {value}")];
        let found = problems(&[workflow("sample.yml", &lines)]);
        assert_eq!(found.len(), 1, "{value}: {found:?}");
        assert!(found[0].starts_with("sample.yml:1: "), "{}", found[0]);
        assert!(found[0].ends_with(&lines[0]), "{}", found[0]);
    }
}

#[test]
fn should_report_one_action_pinned_two_ways_across_workflows() {
    let first = format!("- uses: owner/action@{} # v1.2.3", sample_sha("a"));
    let other_sha = format!("- uses: owner/action@{} # v1.2.3", sample_sha("b"));
    let other_version = format!("- uses: owner/action@{} # v1.2.4", sample_sha("a"));
    for second in [other_sha, other_version] {
        let found = problems(&[
            workflow("one.yml", std::slice::from_ref(&first)),
            workflow("two.yml", std::slice::from_ref(&second)),
        ]);
        assert_eq!(found.len(), 1, "{second}: {found:?}");
        assert!(found[0].starts_with("two.yml:1: "), "{}", found[0]);
    }
}

#[test]
fn should_report_other_values_that_are_not_a_pin() {
    let sha = sample_sha("a");
    let bad = [
        "owner/action".to_string(),
        "docker://alpine:3".to_string(),
        format!("\"owner/action@{sha}\" # v1.2.3"),
        format!("'owner/action@{sha}' # v1.2.3"),
        format!("@{sha} # v1.2.3"),
        format!("owner/action@{} # v1.2.3", sample_sha("A")),
        format!("owner/action@{sha}  # v1.2.3"),
        format!("owner/action@{sha} #v1.2.3"),
        format!("owner/action@{sha} # 1.2.3"),
        format!("owner/action@{sha} # v1.2"),
        format!("owner/action@{sha} # v1..3"),
        format!("owner/action@{sha} # v1.2.3.4"),
        format!("owner/action@{sha} # v1.2.3-rc1"),
        format!("owner/action@{sha} # v1.2.3 and more"),
    ];
    for value in bad {
        let lines = [format!("    uses: {value}")];
        let found = problems(&[workflow("sample.yml", &lines)]);
        assert_eq!(found.len(), 1, "{value}: {found:?}");
    }
}

#[test]
fn should_report_every_problem_with_its_own_line_number() {
    let sha = sample_sha("a");
    let lines = [
        format!("    uses: owner/repo/.github/workflows/reusable.yml@{sha} # v10.20.30"),
        "      - uses: owner/action@v1".to_string(),
        "      - uses: owner/other@main".to_string(),
    ];
    let found = problems(&[workflow("sample.yaml", &lines)]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("sample.yaml:2: "), "{}", found[0]);
    assert!(found[1].starts_with("sample.yaml:3: "), "{}", found[1]);
}

#[test]
fn should_accept_good_pins_and_ignore_local_actions_and_comments() {
    let sha = sample_sha("a");
    let lines = [
        format!("      - uses: owner/action@{sha} # v1.2.3"),
        "      - name: Again".to_string(),
        format!("        uses: owner/action@{sha} # v1.2.3"),
        "      - uses: ./.github/actions/local".to_string(),
        "      # - uses: owner/action@v1".to_string(),
        "      - run: echo 'uses: owner/action@v1'".to_string(),
    ];
    let found = problems(&[workflow("sample.yml", &lines)]);
    assert!(found.is_empty(), "{found:?}");
}
