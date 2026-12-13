//! Crosshair share codes (`CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx`).
//!
//! CS2 demos do not record the players' crosshair settings, so enemy POVs use CS2's
//! crosshair unless the user supplies a share code (documented in docs/LIMITATIONS.md).

const ALPHABET: &[u8] = b"ABCDEFGHJKLMNOPQRSTUVWXYZabcdefhijkmnopqrstuvwxyz23456789";

pub fn is_share_code(code: &str) -> bool {
    let Some(body) = code.strip_prefix("CSGO-") else { return false };
    let parts: Vec<&str> = body.split('-').collect();
    parts.len() == 5 && parts.iter().all(|p| p.len() == 5 && p.bytes().all(|b| ALPHABET.contains(&b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_codes() {
        assert!(is_share_code("CSGO-O4Jsi-V36wY-rTMGK-9w7qF-jQ8WB"));
        assert!(!is_share_code("CSGO-O4Jsi-V36wY-rTMGK-9w7qF"));
        assert!(!is_share_code("CSGO-O4Jsi-V36wY-rTMGK-9w7qF-jQ8W0"));
        assert!(!is_share_code("csgo-O4Jsi-V36wY-rTMGK-9w7qF-jQ8WB"));
    }
}
