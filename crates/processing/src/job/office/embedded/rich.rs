//! RTF object data holds an OLE 1.0 EmbeddedObject (MS-OLEDS 2.2.5).
//! Read the native data only. Linked objects and presentation data are
//! outside the scope of text extraction.
use super::{PART, Path, Reader, Result, limit};

fn sized<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let size = u32::from_le_bytes(input.split_off(..4)?.try_into().ok()?) as usize;
    input.split_off(..size)
}

fn string<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let end = input.iter().position(|&b| b == 0)?;
    let value = input.split_off(..end)?;
    input.split_off_first()?;
    Some(value)
}

// A Package includes paths on the author's machine. Only the display
// label can contribute a name. The following strings are never opened.
fn package(mut input: &[u8]) -> Option<(String, &[u8])> {
    if input.split_off(..2)? != [2, 0] {
        return None;
    }
    let label = string(&mut input)?;
    string(&mut input)?;
    input.split_off(..4)?;
    sized(&mut input)?;
    Some((
        // Older Windows packages have an ANSI label without a code page.
        // Keep a valid UTF-8 name or use Western Windows for legacy bytes.
        std::str::from_utf8(label).map_or_else(
            |_| {
                label
                    .iter()
                    .copied()
                    .map(crate::job::glyph_names::windows_1252)
                    .collect()
            },
            str::to_owned,
        ),
        sized(&mut input)?,
    ))
}

pub(super) fn native_stream(mut input: &[u8]) -> Option<(String, &[u8])> {
    package(sized(&mut input)?)
}

fn embedded(mut input: &[u8]) -> Option<(String, &[u8])> {
    input.split_off(..4)?; // OLE version
    if input.split_off(..4)? != [2, 0, 0, 0] {
        return None;
    }
    let class = sized(&mut input)?;
    sized(&mut input)?; // topic
    sized(&mut input)?; // item
    let body = sized(&mut input)?;
    if class
        .strip_suffix(&[0])
        .unwrap_or(class)
        .eq_ignore_ascii_case(b"Package")
    {
        package(body)
    } else {
        Some((String::new(), body))
    }
}

/// Consume one control word or escaped symbol. Binary runs are opaque
/// even when they contain braces or backslashes.
fn control<'a>(input: &mut &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
    let len = input.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    let word = input.split_off(..len.max(1))?;
    if len == 0 {
        return Some((word, &[]));
    }
    let size = input.iter().take_while(|b| b.is_ascii_digit()).count();
    let digits = input.split_off(..size)?;
    if input.first() == Some(&b' ') {
        input.split_off_first()?;
    }
    if word == b"deleted" && digits == b"0" {
        return Some((b"deleted0", &[]));
    }
    let bytes = if word == b"bin" {
        let n = std::str::from_utf8(digits).ok()?.parse::<usize>().ok()?;
        input.split_off(..n)?
    } else {
        &[]
    };
    Some((word, bytes))
}

fn data(input: &mut &[u8]) -> Result<Option<Vec<u8>>> {
    let mut buffer = Vec::new();
    let mut high = None;
    while let Some(&next) = input.first() {
        if next == b'}' {
            return Ok(high.is_none().then_some(buffer));
        }
        *input = &input[1..];
        if next.is_ascii_whitespace() {
            continue;
        }
        if next == b'\\' {
            let Some((b"bin", bytes)) = control(input) else {
                return Ok(None);
            };
            if high.is_some() {
                return Ok(None);
            }
            if bytes.len() as u64 + buffer.len() as u64 > PART {
                return Err(limit("object size"));
            }
            buffer.extend_from_slice(bytes);
        } else {
            let Some(digit) = char::from(next).to_digit(16) else {
                return Ok(None);
            };
            if let Some(first) = high.take() {
                if buffer.len() as u64 >= PART {
                    return Err(limit("object size"));
                }
                buffer.push((first << 4) | digit as u8);
            } else {
                high = Some(digit as u8)
            }
        }
    }
    Ok(None)
}

pub(super) fn scan(reader: &mut Reader<'_, '_>, path: &Path, depth: usize) -> Result<()> {
    // The converter has already read this same private file in full.
    // Charge decoded objects below. A large outer picture is not one.
    let source = std::fs::read(path)?;
    let mut input = source.as_slice();
    // A revision flag applies to child groups and ends at the closing brace.
    let mut parents = Vec::new();
    let mut deleted = false;
    let mut container = None;
    let mut embed = false;
    while let Some(&byte) = input.split_off_first() {
        let level = parents.len();
        match byte {
            b'{' => parents.push(deleted),
            b'}' => {
                if container == Some(level) {
                    container = None;
                    embed = false;
                }
                deleted = parents.pop().unwrap_or(false);
            }
            b'\\' => {
                let Some((name, _)) = control(&mut input) else {
                    if embed {
                        reader.unread += 1;
                    }
                    break;
                };
                match name {
                    b"deleted" => deleted = true,
                    b"deleted0" => deleted = false,
                    b"object" => {
                        container = Some(level);
                        embed = false;
                    }
                    b"objemb" if container == Some(level) => embed = true,
                    b"objdata" if embed && !deleted => {
                        embed = false;
                        if let Some(object) = data(&mut input)? {
                            super::charge(&mut reader.left, object.len() as u64)?;
                            if let Some((label, bytes)) = embedded(&object) {
                                reader.file(&label, bytes, depth)?;
                                continue;
                            }
                        }
                        reader.unread += 1;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_native_text_without_using_the_authors_paths() {
        let mut package = b"\x02\0M\xfcller.txt\0X:\\Docs\\note.txt\0\0\0\x03\0".to_vec();
        for bytes in [b"Y:\\tmp\\a\0".as_slice(), b"Riverword"] {
            package.extend(u32::try_from(bytes.len()).unwrap().to_le_bytes());
            package.extend(bytes);
        }
        let mut stream = u32::try_from(package.len()).unwrap().to_le_bytes().to_vec();
        stream.extend(&package);
        let (name, text) = native_stream(&stream).unwrap();
        assert_eq!(name, "Müller.txt");
        assert_eq!(text, b"Riverword");
        stream.pop();
        assert!(native_stream(&stream).is_none());
    }

    #[test]
    fn skip_escaped_and_binary_braces_and_only_decode_whole_bytes() {
        let mut text = br"bin3 {\}end".as_slice();
        assert_eq!(control(&mut text).unwrap().1, br"{\}");
        assert_eq!(text, b"end");
        for mut bad in [b"01 2}".as_slice(), b"GG}", br"\bin7 few}"] {
            assert!(data(&mut bad).unwrap().is_none());
        }
        let mut bytes = br"61 62 \bin1 c}".as_slice();
        assert_eq!(data(&mut bytes).unwrap().unwrap(), b"abc");
    }
}
