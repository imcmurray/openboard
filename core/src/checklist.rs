//! ☑ Checklist lines in notes (`- [ ] Restore`, `1. [x] Backup`), ticked one at a time.
//!
//! Lines are counted from 0, split on `\n`. A checklist line is optional spaces and `>` quote marks, a
//! list marker (`-`, `*`, `+`, or digits then `.` or `)`), at least one space, then `[ ]`, `[x]`, or
//! `[X]`, followed by a space or the end of the line.

/// Where the box sits on a checklist line: the byte index of the character inside the brackets, and
/// whether it is ticked. None when the line isn't a checklist line.
fn find_box(line: &str) -> Option<(usize, bool)> {
    let bytes = line.as_bytes();
    let mut at = 0;
    loop {
        while at < bytes.len() && (bytes[at] == b' ' || bytes[at] == b'\t') {
            at += 1;
        }
        if at < bytes.len() && bytes[at] == b'>' {
            at += 1;
        } else {
            break;
        }
    }
    match bytes.get(at)? {
        b'-' | b'*' | b'+' => at += 1,
        b'0'..=b'9' => {
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            if !matches!(bytes.get(at)?, b'.' | b')') {
                return None;
            }
            at += 1;
        }
        _ => return None,
    }
    let spaces = bytes[at..].iter().take_while(|byte| **byte == b' ' || **byte == b'\t').count();
    if spaces == 0 {
        return None;
    }
    at += spaces;
    if bytes.get(at) != Some(&b'[') || bytes.get(at + 2) != Some(&b']') {
        return None;
    }
    let checked = match bytes[at + 1] {
        b' ' => false,
        b'x' | b'X' => true,
        _ => return None,
    };
    if !matches!(bytes.get(at + 3), None | Some(b' ' | b'\t' | b'\r')) {
        return None;
    }
    Some((at + 1, checked))
}

/// What a tick changed: the notes after it, and the item's text for History.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ticked {
    pub notes: String,
    pub item: String,
}

/// Sets the box on line `line` of `notes` to `checked`. `expected` is that line as the person saw it,
/// so a tick never lands on another line after someone else edited the notes. `Ok(None)` when the
/// box already reads `checked`.
pub(crate) fn tick(notes: &str, line: usize, expected: &str, checked: bool) -> Result<Option<Ticked>, String> {
    let mut lines: Vec<String> = notes.split('\n').map(str::to_string).collect();
    let changed = "These notes changed since they were shown. Look again and retry.";
    let Some(current) = lines.get(line) else { return Err(changed.into()) };
    let Some((index, ticked)) = find_box(current) else { return Err(changed.into()) };
    // The other person may have ticked it already: same box, same text, other state.
    let (expected_index, _) = find_box(expected).ok_or("That line isn't a checklist item.")?;
    if expected_index != index || current[index + 1..] != expected[index + 1..] || current[..index] != expected[..index]
    {
        return Err(changed.into());
    }
    if ticked == checked {
        return Ok(None);
    }
    let item = current[index + 2..].trim().to_string();
    let mark = if checked { "x" } else { " " };
    lines[line].replace_range(index..index + 1, mark);
    Ok(Some(Ticked { notes: lines.join("\n"), item }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_boxes_on_list_lines_only() {
        assert_eq!(find_box("- [ ] Backup"), Some((3, false)));
        assert_eq!(find_box("  * [x] Backup"), Some((5, true)));
        assert_eq!(find_box("> 12) [X] Quoted"), Some((7, true)));
        assert_eq!(find_box("+ [ ]"), Some((3, false)));
        for plain in ["[ ] no marker", "-[ ] no space", "- [y] other", "- [ ]x tight", "text", ""] {
            assert_eq!(find_box(plain), None, "{plain}");
        }
    }

    #[test]
    fn ticks_and_unticks_one_line() {
        let notes = "Steps\n- [ ] Backup\n- [x] Restore";
        let ticked = tick(notes, 1, "- [ ] Backup", true).unwrap().unwrap();
        assert_eq!(ticked, Ticked { notes: "Steps\n- [x] Backup\n- [x] Restore".into(), item: "Backup".into() });
        let unticked = tick(notes, 2, "- [x] Restore", false).unwrap().unwrap();
        assert_eq!(unticked.notes, "Steps\n- [ ] Backup\n- [ ] Restore");
    }

    #[test]
    fn does_nothing_when_the_box_already_reads_so() {
        assert_eq!(tick("- [x] Backup", 0, "- [ ] Backup", true), Ok(None));
    }

    #[test]
    fn refuses_a_line_that_changed_or_is_not_a_checklist_item() {
        let notes = "- [ ] Backup\n- [ ] Restore";
        assert!(tick(notes, 0, "- [ ] Restore", true).is_err());
        assert!(tick(notes, 5, "- [ ] Backup", true).is_err());
        assert!(tick("Plain", 0, "Plain", true).is_err());
    }

    #[test]
    fn keeps_windows_line_ends() {
        let ticked = tick("- [ ] Backup\r\n- [ ] Restore", 0, "- [ ] Backup\r", true).unwrap().unwrap();
        assert_eq!((ticked.notes.as_str(), ticked.item.as_str()), ("- [x] Backup\r\n- [ ] Restore", "Backup"));
    }
}
