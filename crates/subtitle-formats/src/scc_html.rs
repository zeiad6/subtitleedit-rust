//! SCC HTML helpers ported from C# `HtmlUtil.RemoveHtmlTags`, `HtmlUtil.FixInvalidItalicTags`
//! and `ScenaristClosedCaptions` raw-data helpers.
//!
//! The C# source lines referenced are from `src/libse/Common/HtmlUtil.cs` (lines 441-682,
//! 880-1298) and `src/libse/SubtitleFormats/ScenaristClosedCaptions.cs` (lines 1520-1589).

use crate::text::{NEWLINE, remove_ssa_tags, split_lines};

/// Maximum characters per CEA-608 line.
pub(crate) const MAX_CHARACTERS_PER_LINE: usize = 32;

/// Remove all HTML tags from the input string, optionally including SSA tags.
///
/// This is a port of `HtmlUtil.RemoveHtmlTags` (C# lines 441-543) with the
/// C# `RemoveCommonHtmlTags` logic inlined (C# lines 550-682). The fast
/// `TryGetTagLength` recogniser is re-implemented as manual span checks.
///
/// # Arguments
/// * `input` - The input string that may contain HTML tags.
/// * `also_ssa_tags` - Whether SSA/ASS override tags should also be removed.
///
/// # Returns
/// A new string with all HTML tags removed, and optionally SSA tags removed.
pub fn remove_html_tags(input: &str, also_ssa_tags: bool) -> String {
    if input.is_empty() || input.len() < 3 {
        return input.to_string();
    }

    let mut s = input.to_string();
    if also_ssa_tags {
        // The C# `Utilities.RemoveSsaTags(s, removeCommentBlocks: false)` is
        // `remove_ssa_tags(s, false, false)` here.
        s = remove_ssa_tags(&s, false, false);
    }

    if !s.contains('<') {
        return s;
    }

    // The C# code first calls `FixInvalidItalicTags` when "< " is present.
    // We replicate that behaviour.
    if s.contains("< ") {
        s = fix_invalid_italic_tags(&s);
    }

    // Scan once for the special tag prefixes the C# code handles explicitly
    // (box, v, c) so we can do the targeted removals before the generic pass.
    let mut has_b_tag = false;
    let mut has_v_tag = false;
    let mut has_c_tag = false;
    let mut i = s.find('<');
    while let Some(pos) = i {
        if pos + 1 >= s.len() {
            break;
        }
        let mut next = s.as_bytes()[pos + 1] as char;
        if next == '/' && pos + 2 < s.len() {
            next = s.as_bytes()[pos + 2] as char;
        }
        match next {
            'b' | 'B' => has_b_tag = true,
            'v' | 'V' => has_v_tag = true,
            'c' | 'C' => has_c_tag = true,
            _ => {}
        }
        i = s[pos + 1..].find('<').map(|idx| idx + pos + 1);
    }

    // <box> and </box> - exact literal removal as in C#
    if has_b_tag {
        s = s.replace("<box>", "").replace("</box>", "");
    }

    // WebVTT <v ...> and </v> - remove the whole opening tag up to '>'
    if has_v_tag {
        while let Some(start) = s.find("<v ") {
            if let Some(end) = s[start..].find('>') {
                s = s[..start].to_string() + &s[start + end + 1..];
            } else {
                break;
            }
        }
        // Also handle <v. variant
        while let Some(start) = s.find("<v.") {
            if let Some(end) = s[start..].find('>') {
                s = s[..start].to_string() + &s[start + end + 1..];
            } else {
                break;
            }
        }
        s = s.replace("</v>", "");
    }

    // WebVTT <c.> and </c> - remove the whole opening tag up to '>'
    if has_c_tag {
        while let Some(start) = s.find("<c.") {
            if let Some(end) = s[start..].find('>') {
                s = s[..start].to_string() + &s[start + end + 1..];
            } else {
                break;
            }
        }
        s = s.replace("</c>", "");
    }

    remove_common_html_tags(&s)
}

/// Optimized removal of common HTML tags (`<i>`, `<b>`, `<u>`, `<font>`,
/// their closing forms and malformed variants).
///
/// This is the Rust equivalent of `HtmlUtil.RemoveCommonHtmlTags` (C# lines 550-682)
/// with `TryGetTagLength` (C# lines 618-682) inlined. Uses a single pass over the
/// string with `IndexOf('<')` hops and bulk copies of plain text spans.
fn remove_common_html_tags(s: &str) -> String {
    if s.is_empty() {
        return s.to_string();
    }

    // The C# code uses stackalloc for <= 512 chars. We just use a String builder.
    let mut output = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let rest = &bytes[i..];
        // Find next '<'
        let tag_start = rest.iter().position(|&b| b == b'<');
        match tag_start {
            None => {
                // No more tags - copy rest and break
                output.push_str(&s[i..]);
                break;
            }
            Some(0) => {
                // Tag starts at current position
            }
            Some(pos) => {
                // Copy plain text before the tag
                output.push_str(&s[i..i + pos]);
                i += pos;
            }
        }

        // At this point s[i..] starts with '<'
        if let Some(tag_len) = try_get_tag_length(&s[i..]) {
            // Known tag - skip it
            i += tag_len;
        } else {
            // Not a known tag - keep the '<' and advance by 1
            output.push('<');
            i += 1;
        }
    }

    // If nothing was stripped, return original (matching C# behaviour)
    if output.len() == s.len() {
        s.to_string()
    } else {
        output
    }
}

/// Try to match a known HTML tag at the start of `slice` and return its length.
///
/// Mirrors `HtmlUtil.TryGetTagLength` (C# lines 618-682). The slice must
/// start with `<`. Returns `Some(length)` if a known tag is matched, `None`
/// otherwise.
fn try_get_tag_length(slice: &str) -> Option<usize> {
    let bytes = slice.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'<' {
        return None;
    }

    // 3-character tags: <i>, <b>, <u> (and uppercase)
    if bytes.len() >= 3 && bytes[2] == b'>' {
        let c = bytes[1] as char;
        if matches!(c, 'i' | 'I' | 'b' | 'B' | 'u' | 'U') {
            return Some(3);
        }
    }

    // 4-character tags: </i>, <i/>, etc.
    if bytes.len() >= 4 && bytes[3] == b'>' {
        // Case: </x>
        if bytes[1] == b'/' {
            let c = bytes[2] as char;
            if matches!(c, 'i' | 'I' | 'b' | 'B' | 'u' | 'U') {
                return Some(4);
            }
        }
        // Case: <x/>
        if bytes[2] == b'/' {
            let c = bytes[1] as char;
            if matches!(c, 'i' | 'I' | 'b' | 'B' | 'u' | 'U') {
                return Some(4);
            }
        }
    }

    // Longer tags: <font...>, </font> and malformed variants
    let slice_lower = slice.to_ascii_lowercase();

    // <font ...>
    if slice_lower.starts_with("<font") {
        if let Some(end_idx) = slice.find('>') {
            return Some(end_idx + 1);
        }
        // No closing '>' - not a complete tag, treat as text
        return None;
    }

    // </font> (exact, 7 chars)
    if slice_lower.starts_with("</font>") {
        return Some(7);
    }

    // Malformed variants: < /font> or </ font> (8 chars)
    if slice_lower.starts_with("< /font>") || slice_lower.starts_with("</ font>") {
        return Some(8);
    }

    None
}

/// Fix invalid or improperly formatted italic tags in the input HTML string.
///
/// This is a port of `HtmlUtil.FixInvalidItalicTags` (C# lines 880-1298).
/// The function handles a wide variety of malformed italic tag patterns that
/// appear in real-world subtitle files.
///
/// # Arguments
/// * `input` - The input HTML string to process.
///
/// # Returns
/// A string with corrected italic tags.
pub fn fix_invalid_italic_tags(input: &str) -> String {
    if input.is_empty() || !input.contains('<') {
        return input.to_string();
    }

    let mut text = input.to_string();

    // Strip leading {\...} prefix if present (C# lines 892-901)
    let mut pre_tags = String::new();
    if text.starts_with("{\\")
        && let Some(end_idx) = text[2..].find('}')
    {
        let end_idx = end_idx + 2;
        if end_idx > 2 {
            pre_tags = text[..=end_idx].to_string();
            text = text[end_idx + 1..].to_string();
        }
    }

    const BEGIN_TAG: &str = "<i>";
    const END_TAG: &str = "</i>";

    // Variations of begin/end tags from C# lines 867-873
    let begin_tag_variations = [
        "< i >", "< i>", "<i >", "< I >", "< I>", "<I >", "<i<", "<I<", "<I>",
    ];
    let end_tag_variations = [
        "< / i >", "< /i>", "</ i>", "< /i >", "</i >", "</ i >", "< / i>", "</I>", "< / I >",
        "< /I>", "</ I>", "< /I >", "</I >", "</ I >", "< / I>", "</i<", "</I<", "</I>",
    ];

    for var in begin_tag_variations {
        text = text.replace(var, BEGIN_TAG);
    }
    for var in end_tag_variations {
        text = text.replace(var, END_TAG);
    }

    // Merge adjacent </i> <i> into a space (C# lines 915-918)
    text = text.replace("</i> <i>", "_@_");
    text = text.replace(" _@_", "_@_");
    text = text.replace(" _@_ ", "_@_");
    text = text.replace("_@_", " ");
    text = text.replace(&format!(" </i>{NEWLINE}"), &format!("</i>{NEWLINE}"));

    // Self-closing <i/> handling (C# lines 921-930)
    if text.contains(BEGIN_TAG) {
        text = text.replace("<i/>", END_TAG);
        text = text.replace("<I/>", END_TAG);
    } else {
        text = text.replace("<i/>", "");
        text = text.replace("<I/>", "");
    }

    // Spacing around punctuation (C# lines 932-935). The two `</i>` forms
    // are no-ops in C# (`Replace(x, x)`), so they are omitted here.
    text = text.replace("]<i> ", "] <i>");
    text = text.replace(")<i> ", ") <i>");

    // Duplicate tags (C# lines 937-938)
    text = text.replace(&format!("{BEGIN_TAG}{BEGIN_TAG}"), BEGIN_TAG);
    text = text.replace(&format!("{END_TAG}{END_TAG}"), END_TAG);

    // Count tags and lines (C# lines 940-943)
    let italic_begin_tag_count = count_tag(&text, BEGIN_TAG);
    let italic_end_tag_count = count_tag(&text, END_TAG);
    let no_of_lines = get_number_of_lines(&text);

    if italic_begin_tag_count + italic_end_tag_count == 0 {
        return pre_tags + &text;
    }

    // Swap single reversed pair (C# lines 948-954)
    if italic_begin_tag_count == 1 && italic_end_tag_count == 1 {
        let begin_idx = text.find(BEGIN_TAG).unwrap_or(usize::MAX);
        let end_idx = text.find(END_TAG).unwrap_or(usize::MAX);
        if begin_idx < end_idx {
            // begin before end - correct order, do nothing
        } else if begin_idx != usize::MAX && end_idx != usize::MAX {
            // Reversed - swap them
            const PATTERN: &str = "___________@";
            text = text.replace(BEGIN_TAG, PATTERN);
            text = text.replace(END_TAG, BEGIN_TAG);
            text = text.replace(PATTERN, END_TAG);
        }
    }

    // Two begin, zero end (C# lines 956-969)
    if italic_begin_tag_count == 2 && italic_end_tag_count == 0 {
        let first_idx = text.find(BEGIN_TAG).unwrap_or(usize::MAX);
        let last_idx = text.rfind(BEGIN_TAG).unwrap_or(usize::MAX);
        let nl_len = NEWLINE.len();
        let last_idx_with_nl = text
            .rfind(&format!("{NEWLINE}{BEGIN_TAG}"))
            .map(|idx| idx + nl_len)
            .unwrap_or(usize::MAX);

        if no_of_lines == 2 && last_idx == last_idx_with_nl && first_idx < 2 {
            text = text.replace(NEWLINE, &format!("{END_TAG}{NEWLINE}")) + END_TAG;
        } else if last_idx != usize::MAX {
            let (before, after) = text.split_at(last_idx);
            text = before.to_string() + END_TAG + &after[BEGIN_TAG.len()..];
        }
    }

    // One begin, two end (C# lines 971-989)
    if italic_begin_tag_count == 1 && italic_end_tag_count == 2 {
        let first_end_idx = text.find(END_TAG).unwrap_or(usize::MAX);
        if text.starts_with("</i>-<i>-")
            || text.starts_with("</i>- <i>-")
            || text.starts_with("</i>- <i> -")
            || text.starts_with("</i>-<i> -")
        {
            text = text[5..].to_string();
        } else if first_end_idx == 0 {
            text = text[4..].to_string();
        } else if first_end_idx != usize::MAX {
            text = text[..first_end_idx].to_string() + &text[first_end_idx + END_TAG.len()..];
        }
    }

    // Two begin, one end (C# lines 991-1012)
    if italic_begin_tag_count == 2 && italic_end_tag_count == 1 {
        let lines: Vec<String> = split_lines(&text);
        if lines.len() == 2
            && lines[0].starts_with(BEGIN_TAG)
            && lines[0].ends_with(END_TAG)
            && lines[1].starts_with(BEGIN_TAG)
        {
            text = text.trim_end().to_string() + END_TAG;
        } else {
            // Remove the spurious last begin tag (C# lines 1001-1007)
            if let Some(last_idx) = text.rfind(BEGIN_TAG) {
                text = text[..last_idx].to_string() + &text[last_idx + BEGIN_TAG.len()..];
            }
        }
        if text.starts_with(BEGIN_TAG)
            && text.ends_with(END_TAG)
            && text.contains(&format!("{END_TAG}{NEWLINE}{BEGIN_TAG}"))
        {
            text = text.replace(&format!("{END_TAG}{NEWLINE}{BEGIN_TAG}"), NEWLINE);
        }
    }

    // One begin, zero end (C# lines 1014-1054)
    if italic_begin_tag_count == 1 && italic_end_tag_count == 0 {
        let mut lines: Vec<String> = split_lines(&text);
        for line in &mut lines {
            if let Some(italic_idx) = line.rfind(BEGIN_TAG) {
                let replacement = {
                    let after_tag = &line[italic_idx + BEGIN_TAG.len()..];
                    if is_text_formattable(after_tag) {
                        let insert_idx = calculate_early_insert_index(line, italic_idx);
                        line[..insert_idx].to_string() + END_TAG + &line[insert_idx..]
                    } else {
                        line.replace(BEGIN_TAG, "")
                    }
                };
                *line = replacement;
                break; // only one begin tag
            }
        }
        text = lines.join(NEWLINE);
    }

    // Zero begin, one end (C# lines 1056-1100)
    if italic_begin_tag_count == 0 && italic_end_tag_count == 1 {
        let clean_text = remove_open_close_tags(&text, &["i", "b", "u", "\u{0456}"]);
        let mut is_fixed = false;

        // Foo.</i>
        if text.ends_with(END_TAG)
            && !clean_text.starts_with('-')
            && !clean_text.contains(&format!("{NEWLINE}-"))
        {
            text = format!("{BEGIN_TAG}{text}");
            is_fixed = true;
        }

        // Two lines with dash prefix (C# lines 1070-1095)
        if !is_fixed
            && get_number_of_lines(&clean_text) == 2
            && let Some(nl_idx) = text.find(NEWLINE)
        {
            let first_line = text[..nl_idx].trim().to_string();
            let second_line = text[nl_idx + NEWLINE.len()..].trim().to_string();
            let mut new_first = first_line.clone();
            let mut new_second = second_line.clone();
            if first_line.ends_with(END_TAG) {
                new_first = format!("{BEGIN_TAG}{first_line}");
                is_fixed = true;
            }
            if second_line.ends_with(END_TAG) {
                new_second = format!("{BEGIN_TAG}{second_line}");
                is_fixed = true;
            }
            text = format!("{new_first}{NEWLINE}{new_second}");
        }
        if !is_fixed {
            text = text.replace(END_TAG, "");
        }
    }

    // Zero begin, two end with line break (C# lines 1102-1108)
    if italic_begin_tag_count == 0
        && italic_end_tag_count == 2
        && text.contains(&format!("{END_TAG}{NEWLINE}"))
        && text.ends_with(END_TAG)
    {
        text = text.replace(END_TAG, "");
        text = format!("{BEGIN_TAG}{text}{END_TAG}");
    }
    // Else-if branch (C# lines 1110-1116)
    else if italic_begin_tag_count == 0
        && italic_end_tag_count == 2
        && let Some(first_idx) = text.find(END_TAG)
    {
        text = text[..first_idx].to_string() + BEGIN_TAG + &text[first_idx + END_TAG.len()..];
    }

    // Two begin, two end, two lines (C# lines 1120-1187)
    if italic_begin_tag_count == 2
        && italic_end_tag_count == 2
        && no_of_lines == 2
        && let Some(nl_idx) = text.find(NEWLINE)
        && nl_idx > 0
        && text.len() > nl_idx + BEGIN_TAG.len() + END_TAG.len()
    {
        let first_line = text[..nl_idx].trim().to_string();
        let second_line = text[nl_idx + NEWLINE.len()..].trim().to_string();

        if first_line.len() > 10 && first_line.starts_with("- <i>") && first_line.ends_with(END_TAG)
        {
            text = format!(
                "<i>- {}{}{}",
                &first_line[5..first_line.len() - END_TAG.len()],
                NEWLINE,
                second_line
            );
            text = text.replace("<i>-  ", "<i>- ");
            if let Some(new_nl) = text.find(NEWLINE) {
                let first = text[..new_nl].trim();
                let second = text[new_nl + NEWLINE.len()..].trim();
                if starts_and_ends_with_tag(first, BEGIN_TAG, END_TAG)
                    && starts_and_ends_with_tag(second, BEGIN_TAG, END_TAG)
                {
                    text = text
                        .replace(BEGIN_TAG, "")
                        .replace(END_TAG, "")
                        .trim()
                        .to_string();
                    text = format!("{BEGIN_TAG}{text}{END_TAG}");
                }
            }
        }

        if second_line.len() > 10
            && second_line.starts_with("- <i>")
            && second_line.ends_with(END_TAG)
        {
            text = format!(
                "{}{NEWLINE}<i>- {}",
                first_line,
                &second_line[5..second_line.len() - END_TAG.len()]
            );
            text = text.replace("<i>-  ", "<i>- ");
            if let Some(new_nl) = text.find(NEWLINE) {
                let first = text[..new_nl].trim();
                let second = text[new_nl + NEWLINE.len()..].trim();
                if starts_and_ends_with_tag(first, BEGIN_TAG, END_TAG)
                    && starts_and_ends_with_tag(second, BEGIN_TAG, END_TAG)
                {
                    text = text
                        .replace(BEGIN_TAG, "")
                        .replace(END_TAG, "")
                        .trim()
                        .to_string();
                    text = format!("{BEGIN_TAG}{text}{END_TAG}");
                }
            }
        }

        if starts_and_ends_with_tag(&first_line, BEGIN_TAG, END_TAG)
            && starts_and_ends_with_tag(&second_line, BEGIN_TAG, END_TAG)
        {
            text = text
                .replace(BEGIN_TAG, "")
                .replace(END_TAG, "")
                .trim()
                .to_string();
            text = format!("{BEGIN_TAG}{text}{END_TAG}");
        }

        // FALCONE: pattern (C# lines 1152-1186)
        if let Some(col_idx) = text.find(':')
            && count_tag(&text, BEGIN_TAG) + count_tag(&text, END_TAG) == 4
            && text.len() > col_idx + 1
            && !text.as_bytes()[col_idx + 1].is_ascii_digit()
            && let Some(nl_idx) = text.find(NEWLINE)
            && nl_idx > 0
        {
            let first_line = text[..nl_idx].to_string();
            let second_line = text[nl_idx..].trim_start().to_string();

            let sec_col = second_line.find(':');
            if (sec_col.is_none()
                || sec_col.is_none_or(|idx| !is_between_numbers(&second_line, idx)))
                && let Some(idx) = first_line.find(':')
                && idx > 1
            {
                let pre = text[..=idx].trim_start().to_string();
                let temp_text = text[idx + 1..].to_string();
                if !temp_text.starts_with(']')
                    && !temp_text.starts_with(')')
                    && !temp_text.starts_with(NEWLINE)
                    && !temp_text.starts_with(&format!("{END_TAG}{NEWLINE}"))
                {
                    text = temp_text;
                    text = fix_invalid_italic_tags(&text).trim().to_string();
                    if text.starts_with("<i> ") || text.starts_with("<I> ") {
                        text = remove_space_before_after_tag(&text, BEGIN_TAG);
                    }
                    text = format!("{pre} {text}");
                }
            }
        }
    }

    // Three begin, one end, two lines (C# lines 1189-1209)
    if italic_begin_tag_count == 3
        && italic_end_tag_count == 1
        && no_of_lines == 2
        && let Some(nl_idx) = text.find(NEWLINE)
        && nl_idx > 0
    {
        let first_line = text[..nl_idx].trim();
        let second_line = text[nl_idx..].trim();

        if (starts_and_ends_with_tag(first_line, BEGIN_TAG, BEGIN_TAG)
            && starts_and_ends_with_tag(second_line, BEGIN_TAG, END_TAG))
            || (starts_and_ends_with_tag(second_line, BEGIN_TAG, BEGIN_TAG)
                && starts_and_ends_with_tag(first_line, BEGIN_TAG, END_TAG))
        {
            text = text
                .replace(BEGIN_TAG, "")
                .replace(END_TAG, "")
                .replace("  ", " ")
                .trim()
                .to_string();
            text = format!("{BEGIN_TAG}{text}{END_TAG}");
        }
    }

    // Zero begin, four end, two lines (C# lines 1211-1220)
    if no_of_lines == 2 && italic_begin_tag_count == 0 && italic_end_tag_count == 4 {
        let lines: Vec<String> = split_lines(&text);
        if lines.len() == 2 {
            text = format!(
                "{}{NEWLINE}{}",
                italicize_line_removing_stray_tag(&lines[0], END_TAG),
                italicize_line_removing_stray_tag(&lines[1], END_TAG)
            );
        }
    }

    // Four begin, zero end, two lines (C# lines 1222-1231)
    if no_of_lines == 2 && italic_begin_tag_count == 4 && italic_end_tag_count == 0 {
        let lines: Vec<String> = split_lines(&text);
        if lines.len() == 2 {
            text = format!(
                "{}{NEWLINE}{}",
                italicize_line_removing_stray_tag(&lines[0], BEGIN_TAG),
                italicize_line_removing_stray_tag(&lines[1], BEGIN_TAG)
            );
        }
    }

    // Three lines (C# lines 1233-1254)
    if no_of_lines == 3 {
        let lines: Vec<String> = split_lines(&text);
        if (italic_begin_tag_count == 3 && italic_end_tag_count == 2)
            || (italic_begin_tag_count == 2 && italic_end_tag_count == 3)
        {
            let mut number_of_italics = 0;
            for line in &lines {
                if line.starts_with(BEGIN_TAG) {
                    number_of_italics += 1;
                }
                if line.ends_with(END_TAG) {
                    number_of_italics += 1;
                }
            }
            if number_of_italics == 5 {
                // Fix missing tag
                text = format!(
                    "{BEGIN_TAG}{}{END_TAG}",
                    text.replace(BEGIN_TAG, "").replace(END_TAG, "")
                );
            }
        }
    }

    pre_tags + &text
}

/// Count occurrences of a tag in text.
fn count_tag(text: &str, tag: &str) -> usize {
    let mut count = 0;
    let mut start = 0;
    while let Some(pos) = text[start..].find(tag) {
        count += 1;
        start += pos + tag.len();
    }
    count
}

/// Get number of lines (C# `Utilities.GetNumberOfLines` counts '\n').
fn get_number_of_lines(text: &str) -> usize {
    text.chars().filter(|&c| c == '\n').count() + 1
}

/// Check if text has formattable content (letters/digits) - port of `HtmlUtil.IsTextFormattable`.
fn is_text_formattable(text: &str) -> bool {
    let len = text.len();
    if len == 0 {
        return false;
    }
    let mut index = 0;
    while index < len && text.as_bytes()[index] == b'<' {
        if let Some(gt) = text[index..].find('>') {
            index += gt + 1;
        } else {
            break;
        }
    }
    let mut from_len_idx = len.saturating_sub(1);
    while from_len_idx > 0 && text.as_bytes()[from_len_idx] == b'>' {
        if let Some(lt) = text[..from_len_idx].rfind('<') {
            if lt == 0 {
                break;
            }
            from_len_idx = lt - 1;
        } else {
            break;
        }
    }
    from_len_idx = if from_len_idx > 0 {
        from_len_idx
    } else {
        len - 1
    };

    if from_len_idx < index {
        return false;
    }

    text[index..=from_len_idx]
        .chars()
        .any(|c| c.is_ascii_alphanumeric())
}

/// Calculate early insert index for closing italic tag (C# local function).
fn calculate_early_insert_index(line: &str, italic_index: usize) -> usize {
    let len = line.len();
    // The C# code searches backwards from the end, bounded by the italic tag position
    // We'll do a simpler but equivalent search
    let search_start = if len > italic_index + 3 {
        len - italic_index - 3
    } else {
        0
    };
    let mut search_end = len;
    let mut found = None;

    while let Some(idx) = line[..search_end].rfind("</") {
        if idx <= italic_index + 3 {
            break;
        }
        found = Some(idx);
        if idx < search_start {
            break;
        }
        search_end = idx;
    }

    found.unwrap_or(len)
}

/// Check if a line starts and ends with specific tags.
fn starts_and_ends_with_tag(line: &str, begin_tag: &str, end_tag: &str) -> bool {
    line.starts_with(begin_tag) && line.ends_with(end_tag)
}

/// Check if a colon index is between numbers (C# `Utilities.IsBetweenNumbers`).
fn is_between_numbers(text: &str, colon_idx: usize) -> bool {
    if colon_idx == 0 || colon_idx >= text.len() - 1 {
        return false;
    }
    text.as_bytes()[colon_idx - 1].is_ascii_digit()
        && text.as_bytes()[colon_idx + 1].is_ascii_digit()
}

/// Remove specific open/close tags (port of `HtmlUtil.RemoveOpenCloseTags`).
fn remove_open_close_tags(text: &str, tags: &[&str]) -> String {
    if text.is_empty() || !text.contains('<') {
        return text.to_string();
    }

    // Simple regex-free implementation for the few tags we care about
    let mut result = text.to_string();
    for tag in tags {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        let open_upper = format!("<{}>", tag.to_ascii_uppercase());
        let close_upper = format!("</{}>", tag.to_ascii_uppercase());
        result = result
            .replace(&open, "")
            .replace(&close, "")
            .replace(&open_upper, "")
            .replace(&close_upper, "");
        // Also handle self-closing
        let self_close = format!("<{tag}/>");
        let self_close_upper = format!("<{}/>", tag.to_ascii_uppercase());
        result = result
            .replace(&self_close, "")
            .replace(&self_close_upper, "");
    }
    result
}

/// Remove space before/after a tag (C# `Utilities.RemoveSpaceBeforeAfterTag`).
fn remove_space_before_after_tag(text: &str, tag: &str) -> String {
    let open = format!(
        "<{}>",
        tag.trim_matches(|c| c == '<' || c == '>' || c == '/')
    );
    let close = format!(
        "</{}>",
        tag.trim_matches(|c| c == '<' || c == '>' || c == '/')
    );

    let mut result = text.to_string();
    // Space before open tag: " <i>" -> "<i>"
    result = result.replace(&format!(" {open}"), &open);
    // Space after open tag: "<i> " -> "<i>"
    result = result.replace(&format!("{open} "), &open);
    // Space before close tag: " </i>" -> "</i>"
    result = result.replace(&format!(" {close}"), &close);
    // Space after close tag: "</i> " -> "</i>"
    result = result.replace(&format!("{close} "), &close);
    result
}

/// Italicize a line removing stray tag (C# `ItalicizeLineRemovingStrayTag`).
fn italicize_line_removing_stray_tag(line: &str, stray_tag: &str) -> String {
    if !line.contains(stray_tag) {
        return line.to_string();
    }
    let line = line.replace(stray_tag, "").trim().to_string();
    format!("<i>{line}</i>")
}

/// Check if a 4-hex-digit string is a CEA-608 Preamble Address Code (PAC).
///
/// Port of `ScenaristClosedCaptions.IsPreambleAddressCode` (C# lines 1549-1560).
/// A PAC's first byte is a row code (0x10-0x17 plus odd-parity forms 0x91, 0x92, 0x94, 0x97)
/// and its second byte has high nibble 4-7 or C-F.
pub fn is_preamble_address_code(code: &str) -> bool {
    if code.len() != 4 {
        return false;
    }
    let first_byte = &code[0..2];
    is_preamble_address_row_code(first_byte)
        && "4567cdef".contains(&code[2..3].to_ascii_lowercase())
}

/// Check if a 2-hex-digit string is a valid PAC row code.
///
/// Port of `ScenaristClosedCaptions.IsPreambleAddressRowCode` (C# lines 1562-1569).
fn is_preamble_address_row_code(first_byte: &str) -> bool {
    matches!(
        first_byte.to_ascii_lowercase().as_str(),
        "10" | "11" | "12" | "13" | "14" | "15" | "16" | "17" | "91" | "92" | "94" | "97"
    )
}

/// Check if a PAC carries the white-italic style bit.
///
/// Port of `ScenaristClosedCaptions.IsItalicPreambleAddressCode` (C# lines 1574-1583).
/// The second byte (parity-stripped) is 0x4e, 0x4f, 0x6e, or 0x6f.
pub fn is_italic_preamble_address_code(code: &str) -> bool {
    if !is_preamble_address_code(code) {
        return false;
    }
    let second_byte = u8::from_str_radix(&code[2..4], 16).unwrap_or(0) & 0x7f;
    matches!(second_byte, 0x4e | 0x4f | 0x6e | 0x6f)
}

/// Check if a 2-hex-digit string is the first byte of a CEA-608 control code.
///
/// Port of `ScenaristClosedCaptions.IsControlCodeFirstByte` (C# lines 1586-1589).
/// High nibble is 1 or 9 (i.e., 0x1x or 0x9x with parity).
pub fn is_control_code_first_byte(two_hex: &str) -> bool {
    two_hex.len() == 2 && matches!(two_hex.chars().next(), Some('1' | '9'))
}

/// Check if any part in a sequence is a PAC.
///
/// Port of `ScenaristClosedCaptions.HasPreambleAddressCode` (C# lines 1533-1544).
pub fn has_preamble_address_code(parts: &[String]) -> bool {
    parts.iter().any(|part| is_preamble_address_code(part))
}

/// Check if any line in the text exceeds the CEA-608 column limit (32 chars).
///
/// Port of `ScenaristClosedCaptions.AnyLineTooLong` (C# lines 1520-1531).
/// Uses `remove_html_tags` with SSA tag removal, then checks UTF-16 code unit
/// length (matching C# `String.Length`).
pub fn any_line_too_long(text: &str) -> bool {
    for line in split_lines(text) {
        let stripped = remove_html_tags(&line, true);
        // C# String.Length returns UTF-16 code units
        let utf16_len = stripped.encode_utf16().count();
        if utf16_len > MAX_CHARACTERS_PER_LINE {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_html_tags_strips_common_tags() {
        assert_eq!(remove_html_tags("<i>hello</i>", false), "hello");
        assert_eq!(remove_html_tags("<b>bold</b>", false), "bold");
        assert_eq!(remove_html_tags("<u>underline</u>", false), "underline");
        assert_eq!(
            remove_html_tags("<font color=\"red\">text</font>", false),
            "text"
        );
    }

    #[test]
    fn remove_html_tags_handles_malformed_font_close() {
        assert_eq!(remove_html_tags("text</font>", false), "text");
        assert_eq!(remove_html_tags("text< /font>", false), "text");
        assert_eq!(remove_html_tags("text</ font>", false), "text");
    }

    #[test]
    fn remove_html_tags_keeps_stray_lt() {
        assert_eq!(remove_html_tags("a < b", false), "a < b");
        assert_eq!(remove_html_tags("x < y > z", false), "x < y > z");
    }

    #[test]
    fn remove_html_tags_removes_ssa_when_requested() {
        assert_eq!(remove_html_tags("{Hello}{\\i1}world", true), "{Hello}world");
        assert_eq!(remove_html_tags("a\\Nb", true), format!("a{NEWLINE}b"));
    }

    #[test]
    fn remove_html_tags_removes_box_v_c_tags() {
        assert_eq!(remove_html_tags("<box>hello</box>", false), "hello");
        assert_eq!(remove_html_tags("<v speaker>text</v>", false), "text");
        assert_eq!(remove_html_tags("<c.red>text</c>", false), "text");
    }

    #[test]
    fn fix_invalid_italic_tags_normalizes_spacing() {
        assert_eq!(fix_invalid_italic_tags("< i >hello< / i >"), "<i>hello</i>");
        assert_eq!(fix_invalid_italic_tags("<I>hello</I>"), "<i>hello</i>");
        assert_eq!(fix_invalid_italic_tags("<i>hello<i>"), "<i>hello</i>");
        assert_eq!(fix_invalid_italic_tags("</i>hello</i>"), "<i>hello</i>");
    }

    #[test]
    fn fix_invalid_italic_tags_handles_self_closing() {
        assert_eq!(fix_invalid_italic_tags("<i/>hello"), "hello");
        assert_eq!(fix_invalid_italic_tags("hello<i/>"), "hello");
        assert_eq!(fix_invalid_italic_tags("hello<i/>world"), "helloworld");
        assert_eq!(fix_invalid_italic_tags("<i>x<i/>"), "<i>x</i>");
    }

    #[test]
    fn fix_invalid_italic_tags_merges_adjacent() {
        assert_eq!(fix_invalid_italic_tags("</i> <i>"), " ");
        assert_eq!(fix_invalid_italic_tags(" </i> <i> "), "  ");
    }

    #[test]
    fn fix_invalid_italic_tags_handles_punctuation_spacing() {
        assert_eq!(fix_invalid_italic_tags("]<i> "), "] ");
        assert_eq!(fix_invalid_italic_tags(")<i> "), ") ");
        assert_eq!(fix_invalid_italic_tags("] </i>"), "<i>] </i>");
        assert_eq!(fix_invalid_italic_tags(") </i>"), "<i>) </i>");
    }

    #[test]
    fn fix_invalid_italic_tags_removes_duplicate_tags() {
        assert_eq!(
            fix_invalid_italic_tags("<i><i>hello</i></i>"),
            "<i>hello</i>"
        );
    }

    #[test]
    fn fix_invalid_italic_tags_swaps_reversed_single_pair() {
        assert_eq!(fix_invalid_italic_tags("</i>hello<i>"), "<i>hello</i>");
    }

    #[test]
    fn fix_invalid_italic_tags_two_begin_zero_end_two_lines() {
        let input = "<i>Line 1\n<i>Line 2";
        let result = fix_invalid_italic_tags(input);
        assert!(result.contains("</i>"));
        assert_eq!(result.matches("<i>").count(), 2);
        assert_eq!(result.matches("</i>").count(), 2);
    }

    #[test]
    fn fix_invalid_italic_tags_one_begin_two_end() {
        let input = "</i>hello</i>";
        let result = fix_invalid_italic_tags(input);
        assert_eq!(result.matches("<i>").count(), 1);
        assert_eq!(result.matches("</i>").count(), 1);
    }

    #[test]
    fn fix_invalid_italic_tags_two_begin_one_end() {
        let input = "<i>hello<i>";
        let result = fix_invalid_italic_tags(input);
        assert_eq!(result.matches("<i>").count(), 1);
        assert_eq!(result.matches("</i>").count(), 1);
    }

    #[test]
    fn fix_invalid_italic_tags_one_begin_zero_end_inserts_close() {
        let input = "<i>hello";
        let result = fix_invalid_italic_tags(input);
        assert!(result.ends_with("</i>"));
    }

    #[test]
    fn fix_invalid_italic_tags_zero_begin_one_end() {
        let input = "hello</i>";
        let result = fix_invalid_italic_tags(input);
        assert!(result.starts_with("<i>") && result.ends_with("</i>"));
    }

    #[test]
    fn fix_invalid_italic_tags_zero_begin_two_end_with_nl() {
        let input = format!("hello</i>{NEWLINE}world</i>");
        let result = fix_invalid_italic_tags(&input);
        assert!(result.starts_with("<i>") && result.ends_with("</i>"));
    }

    #[test]
    fn fix_invalid_italic_tags_three_begin_one_end() {
        let input = format!("<i><i>Line 1{NEWLINE}<i>Line 2</i>");
        let result = fix_invalid_italic_tags(&input);
        assert!(result.starts_with("<i>") && result.ends_with("</i>"));
    }

    #[test]
    fn fix_invalid_italic_tags_zero_begin_four_end() {
        let input = format!("</i>Line 1</i>{NEWLINE}</i>Line 2</i>");
        let result = fix_invalid_italic_tags(&input);
        assert!(result.contains("<i>") && result.contains("</i>"));
    }

    #[test]
    fn fix_invalid_italic_tags_four_begin_zero_end() {
        let input = format!("<i>Line 1<i>{NEWLINE}<i>Line 2<i>");
        let result = fix_invalid_italic_tags(&input);
        assert!(result.contains("<i>") && result.contains("</i>"));
    }

    #[test]
    fn fix_invalid_italic_tags_three_lines_five_tags() {
        let input = format!("<i>Line 1</i>{NEWLINE}<i>Line 2{NEWLINE}Line 3</i>");
        let result = fix_invalid_italic_tags(&input);
        assert!(result.starts_with("<i>") && result.ends_with("</i>"));
    }

    #[test]
    fn fix_invalid_italic_tags_preserves_pre_tags() {
        let input = r"{\an8}<i>hello</i>";
        let result = fix_invalid_italic_tags(input);
        assert!(result.starts_with(r"{\an8}"));
    }

    #[test]
    fn is_preamble_address_code_valid_row_codes() {
        // Standard row codes (parity stripped)
        assert!(is_preamble_address_code("1040")); // row 11, col 0
        assert!(is_preamble_address_code("1160")); // row 2, col 6
        assert!(is_preamble_address_code("1240")); // row 3, col 0
        assert!(is_preamble_address_code("1350")); // row 4, col 4
        assert!(is_preamble_address_code("1460")); // row 5, col 6
        assert!(is_preamble_address_code("1540")); // row 6, col 0
        assert!(is_preamble_address_code("1650")); // row 7, col 4
        assert!(is_preamble_address_code("1760")); // row 8, col 6
        assert!(is_preamble_address_code("1040")); // row 11 (0x10)
        assert!(is_preamble_address_code("1340")); // row 12 (0x13)
        assert!(is_preamble_address_code("1450")); // row 13 (0x14)
        assert!(is_preamble_address_code("1460")); // row 14 (0x14)
        assert!(is_preamble_address_code("1440")); // row 15 (0x14)

        // Odd-parity forms
        assert!(is_preamble_address_code("9140"));
        assert!(is_preamble_address_code("9260"));
        assert!(is_preamble_address_code("9450"));
        assert!(is_preamble_address_code("9760"));
    }

    #[test]
    fn is_preamble_address_code_rejects_invalid() {
        assert!(!is_preamble_address_code("1030")); // second byte high nibble 3
        assert!(!is_preamble_address_code("1080")); // second byte high nibble 8
        assert!(!is_preamble_address_code("1000")); // second byte high nibble 0
        assert!(is_preamble_address_code("10c0")); // c is valid (0xC)
        assert!(!is_preamble_address_code("1840")); // first byte 0x18 not a row code
        assert!(!is_preamble_address_code("2040")); // first byte 0x20 not a row code
        assert!(!is_preamble_address_code("104")); // too short
        assert!(!is_preamble_address_code("10400")); // too long
    }

    #[test]
    fn is_italic_preamble_address_code_cases() {
        // 0x4e, 0x4f, 0x6e, 0x6f (parity stripped)
        assert!(is_italic_preamble_address_code("104e")); // row 11, italic
        assert!(is_italic_preamble_address_code("114f")); // row 1, italic+underline
        assert!(is_italic_preamble_address_code("126e")); // row 3, italic
        assert!(is_italic_preamble_address_code("136f")); // row 4, italic+underline

        // Odd parity forms
        assert!(is_italic_preamble_address_code("914e"));
        assert!(is_italic_preamble_address_code("926f"));

        // Non-italic PACs
        assert!(!is_italic_preamble_address_code("1040")); // white
        assert!(!is_italic_preamble_address_code("1150")); // white underline
        assert!(!is_italic_preamble_address_code("1240")); // white
    }

    #[test]
    fn is_control_code_first_byte_cases() {
        assert!(is_control_code_first_byte("10"));
        assert!(is_control_code_first_byte("14"));
        assert!(is_control_code_first_byte("17"));
        assert!(is_control_code_first_byte("90"));
        assert!(is_control_code_first_byte("94"));
        assert!(is_control_code_first_byte("97"));
        assert!(!is_control_code_first_byte("20"));
        assert!(!is_control_code_first_byte("80"));
        assert!(!is_control_code_first_byte("00"));
        assert!(!is_control_code_first_byte("1")); // too short
        assert!(!is_control_code_first_byte("100")); // too long
    }

    #[test]
    fn has_preamble_address_code_cases() {
        let parts = vec![
            "9420".to_string(),
            "94ae".to_string(),
            "1040".to_string(),
            "c1c2".to_string(),
        ];
        assert!(has_preamble_address_code(&parts));

        let parts_no_pac = vec![
            "9420".to_string(),
            "94ae".to_string(),
            "c1c2".to_string(),
            "942f".to_string(),
        ];
        assert!(!has_preamble_address_code(&parts_no_pac));
    }

    #[test]
    fn any_line_too_long_utf16_count() {
        // 32 ASCII chars = 32 UTF-16 units = OK
        assert!(!any_line_too_long("12345678901234567890123456789012"));
        // 33 ASCII chars = 33 UTF-16 units = too long
        assert!(any_line_too_long("123456789012345678901234567890123"));
        // BMP chars count as one UTF-16 unit each
        assert!(!any_line_too_long(&"あ".repeat(32)));
        assert!(any_line_too_long(&"あ".repeat(33)));
        // Non-BMP chars count as two UTF-16 units each (C# String.Length)
        assert!(!any_line_too_long(&"😀".repeat(16)));
        assert!(any_line_too_long(&"😀".repeat(17)));
        // HTML tags are removed first
        assert!(!any_line_too_long(
            "<i>12345678901234567890123456789012</i>"
        ));
        assert!(any_line_too_long(
            "<i>123456789012345678901234567890123</i>"
        ));
        // SSA tags also removed when also_ssa_tags=true
        assert!(!any_line_too_long("{\\i1}12345678901234567890123456789012"));
        assert!(any_line_too_long("{\\i1}123456789012345678901234567890123"));
    }
}
