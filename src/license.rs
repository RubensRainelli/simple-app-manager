/*
 * Personal and Educational Free License (PEF License / PEFL)
 * Version 1.0 - 2026-05-26
 * Copyright (c) 2026 Rubens Rainelli
 *
 * Contact Details:
 *   Email: rubens@rainelli.it
 *   GitHub: https://github.com/RubensRainelli/
 *   Tel: (+39) 342 811 5882
 *
 * Personal and educational free use permitted.
 * Corporate, business or enterprise use prohibited without written authorization and fee.
 * The full license can be found in the LICENSE file.
 */

use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::Language;

/// Official English text of the Personal and Educational Free License (PEFL) v1.0.
pub const PEFL_TEXT_EN: &str = include_str!("../LICENSE");

/// Official Italian text of the Personal and Educational Free License (PEFL) v1.0.
pub const PEFL_TEXT_IT: &str = include_str!("../LICENSE.it");

/// Maximum local acceptance cache validity under Clause 3 (7 days).
pub const PEFL_ACCEPTANCE_TTL_SECS: u64 = 7 * 24 * 60 * 60;

pub const PEFL_SPEC_URL: &str = "https://github.com/RubensRainelli/pefl-license-spec";
pub const PROJECT_REPO_URL: &str = "https://github.com/RubensRainelli/simple-app-manager";
pub const AUTHOR_NAME: &str = "Rubens Rainelli";
pub const AUTHOR_EMAIL: &str = "rubens@rainelli.it";
pub const AUTHOR_GITHUB: &str = "https://github.com/RubensRainelli/";
pub const AUTHOR_PHONE: &str = "(+39) 342 811 5882";

/// Returns the verbatim PEFL v1.0 license text in the requested language.
pub fn full_license_text(lang: Language) -> &'static str {
    match lang {
        Language::En => PEFL_TEXT_EN,
        Language::It => PEFL_TEXT_IT,
    }
}

/// Current UNIX timestamp in seconds.
pub fn current_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Validates Clause 3 local acceptance persistence (strictly < 7 days old and not in the future).
pub fn is_acceptance_valid(accepted_at: Option<u64>, now_epoch_secs: u64) -> bool {
    match accepted_at {
        Some(ts) if now_epoch_secs >= ts => (now_epoch_secs - ts) < PEFL_ACCEPTANCE_TTL_SECS,
        _ => false,
    }
}

/// Returns remaining whole days (rounded up, capped at 7) while acceptance is still valid.
pub fn days_remaining(accepted_at: Option<u64>, now_epoch_secs: u64) -> Option<u64> {
    if !is_acceptance_valid(accepted_at, now_epoch_secs) {
        return None;
    }
    let ts = accepted_at?;
    let elapsed = now_epoch_secs - ts;
    let remaining = PEFL_ACCEPTANCE_TTL_SECS.saturating_sub(elapsed);
    let days = remaining.div_ceil(24 * 60 * 60);
    Some(days.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_verbatim_pefl_texts() {
        assert!(PEFL_TEXT_EN.contains("Personal and Educational Free License"));
        assert!(PEFL_TEXT_EN.contains("Rubens Rainelli"));
        assert!(PEFL_TEXT_EN.contains("https://github.com/RubensRainelli/pefl-license-spec"));
        assert!(PEFL_TEXT_IT.contains("Personal and Educational Free License"));
        assert!(PEFL_TEXT_IT.contains("Uso Privato"));
        assert!(PEFL_TEXT_IT.contains("Rubens Rainelli"));
    }

    #[test]
    fn enforces_seven_day_acceptance_ttl() {
        let now = 1_800_000_000u64;
        assert!(!is_acceptance_valid(None, now));
        assert!(is_acceptance_valid(Some(now), now));
        assert!(is_acceptance_valid(Some(now - (6 * 86_400 + 82_800)), now));
        assert!(!is_acceptance_valid(
            Some(now - PEFL_ACCEPTANCE_TTL_SECS),
            now
        ));
        assert!(!is_acceptance_valid(
            Some(now - PEFL_ACCEPTANCE_TTL_SECS - 1),
            now
        ));
        assert!(!is_acceptance_valid(Some(now + 120), now));
    }

    #[test]
    fn calculates_days_remaining_correctly() {
        let now = 1_800_000_000u64;
        assert_eq!(days_remaining(None, now), None);
        assert_eq!(days_remaining(Some(now), now), Some(7));
        assert_eq!(days_remaining(Some(now - 6 * 86_400), now), Some(1));
        assert_eq!(days_remaining(Some(now - 7 * 86_400), now), None);
    }
}
