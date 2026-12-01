//! What an API key (or a connector's sign-in) may do. Phones and hubs are
//! devices, not keys: they have their own fixed rights. No scope ever reads
//! the BLE token or the La Marzocco login.

/// Name, what it allows (as the key page says it), whether assistants get
/// it by default.
pub const SCOPES: [(&str, &str, bool); 14] = [
    ("beans:read", "Read bags, roasters and photos", true),
    ("beans:write", "Add, change and delete bags, roasters and photos", true),
    ("shots:read", "Read shots and their weight curves", true),
    ("shots:write", "Change, add and delete shots", true),
    ("hubs:read", "Read the hubs and their next bean", true),
    ("hubs:write", "Pick the next bean, rename hubs", true),
    ("machine:read", "Read the machine's settings from La Marzocco (never its BLE token or login)", true),
    ("machine:write", "Switches the machine: power, steam, temperatures, pre-brewing, standby, schedule, backflush", true),
    ("stats:read", "Read the statistics", true),
    ("logs:read", "Read the logs hubs sent", true),
    ("logs:request", "Ask a hub to send its log, like Get logs", true),
    ("firmware:read", "List uploaded firmware and what each channel serves", false),
    ("firmware:upload", "Upload signed firmware releases", false),
    ("firmware:serve", "Choose which release a channel serves (hubs install it)", false),
];

pub fn all() -> impl Iterator<Item = &'static str> {
    SCOPES.iter().map(|s| s.0)
}

pub fn is_scope(s: &str) -> bool {
    all().any(|x| x == s)
}

/// What a connector gets when it asks for nothing particular (or for the
/// old catch-all `pull`): everything but firmware.
pub fn assistant_defaults() -> Vec<&'static str> {
    SCOPES.iter().filter(|s| s.2).map(|s| s.0).collect()
}

/// A space-separated scope string, cleaned: known scopes only, `pull`
/// expanded to the assistant defaults, sorted, no repeats.
pub fn normalize(s: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for w in s.split_whitespace() {
        if w == "pull" {
            out.extend(assistant_defaults());
        } else if is_scope(w) {
            out.push(all().find(|x| *x == w).unwrap_or_default());
        }
    }
    out.sort_unstable();
    out.dedup();
    out.join(" ")
}

pub fn has(scopes: &str, want: &str) -> bool {
    scopes.split_whitespace().any(|s| s == want || (s == "pull" && assistant_defaults().contains(&want)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes() {
        assert_eq!(normalize("firmware:serve  firmware:upload junk firmware:upload"), "firmware:serve firmware:upload");
        let d = normalize("pull");
        assert!(has(&d, "machine:write") && !has(&d, "firmware:upload"));
        assert!(has("pull", "beans:read") && !has("pull", "firmware:read"));
        assert!(!is_scope("devices:all") && !is_scope("") && is_scope("logs:read"));
        assert_eq!(all().count(), 14);
        assert!(is_scope("logs:request") && has("pull", "logs:request"));
    }
}
