//! Programs inside of a file. Nothing here runs them.

/// Whether one of these parts of a ZIP file is a macro.
pub fn is_there(parts: &[String]) -> bool {
    parts.iter().any(|name| {
        let name = name.to_ascii_lowercase();
        let end = name.rsplit('/').next().unwrap_or_default();
        // Many files have empty lists of macros.
        let is_list = matches!(
            end,
            "script-lc.xml" | "script-lb.xml" | "dialog-lc.xml" | "dialog-lb.xml"
        );
        end == "vbaproject.bin"
            || name.starts_with("basic/") && end.ends_with(".xml") && !is_list
            || name.starts_with("scripts/") && !end.is_empty()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_is_no_macro() {
        let is_there = |name: &str| is_there(&["content.xml".into(), name.into()]);
        for name in [
            "Basic/Standard/Module1.xml",
            "Scripts/python/hello.py",
            "word/vbaProject.bin",
        ] {
            assert!(is_there(name), "{name}");
        }
        for name in [
            "Basic/script-lc.xml",
            "Basic/Standard/script-lb.xml",
            "Pictures/Basic.xml",
        ] {
            assert!(!is_there(name), "{name}");
        }
    }
}
