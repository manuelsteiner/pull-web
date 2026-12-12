//! A bag's flavour profile: the roaster's tasting notes ("Raspberry",
//! "Dark Chocolate"). Stored as one text like Beanconqueror's `aromatics`,
//! the notes separated by commas, so an export lines up.

use crate::Invalid;

/// At most this many notes per bag.
pub const MAX_NOTES: usize = 12;
/// At most this many characters per note.
pub const MAX_NOTE_CHARS: usize = 40;

/// The notes in `s`, in order: split at commas, semicolons and line breaks,
/// trimmed, inner spaces collapsed, empty ones and repeats (case ignored)
/// left out.
pub fn notes(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in s.split([',', ';', '\n', '\r']) {
        let n = part.split_whitespace().collect::<Vec<_>>().join(" ");
        if !n.is_empty() && !out.iter().any(|o| o.to_lowercase() == n.to_lowercase()) {
            out.push(n);
        }
    }
    out
}

/// `s` as stored: its notes joined with ", ", or why it can't be.
pub fn normalize(s: &str) -> Result<String, Invalid> {
    let n = notes(s);
    if n.len() > MAX_NOTES {
        return Err(Invalid::new(format!("a flavour profile has at most {MAX_NOTES} notes")));
    }
    if let Some(long) = n.iter().find(|n| n.chars().count() > MAX_NOTE_CHARS) {
        return Err(Invalid::new(format!("flavour note \"{long}\" is longer than {MAX_NOTE_CHARS} characters")));
    }
    Ok(n.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_trims_and_dedupes() {
        assert_eq!(notes(" Raspberry,dark  chocolate;\nraspberry, ,Creamy & Round "), ["Raspberry", "dark chocolate", "Creamy & Round"]);
        assert!(notes("").is_empty());
        assert!(notes(" , ;").is_empty());
    }

    #[test]
    fn normalizes() {
        assert_eq!(normalize("Almond;Chocolate\nCherry").unwrap(), "Almond, Chocolate, Cherry");
        assert_eq!(normalize("").unwrap(), "");
    }

    #[test]
    fn refuses_too_many_or_too_long() {
        let many = (0..13).map(|i| format!("n{i}")).collect::<Vec<_>>().join(",");
        assert!(normalize(&many).is_err());
        assert!(normalize(&"x".repeat(41)).is_err());
        assert!(normalize(&"x".repeat(40)).is_ok());
    }
}
