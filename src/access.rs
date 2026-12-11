//! obs-chat-hub v0.2.0 - aturan akses command (YouTube, TikTok, Twitch).
//!
//! Mode per platform:
//!
//! - `off`: tidak ada yang boleh.
//! - `all`: semua chat boleh.
//! - `supporter`: hanya supporter (data platform atau session cache).
//!
//! Kebijakan untuk mode `supporter`:
//!
//! - `strict`: hanya yang terbukti supporter.
//! - `fallback`: selama belum ada satu pun bukti supporter di sesi ini (data platform belum
//!   muncul), semua chat boleh; begitu ada bukti pertama, berlaku strict.
//!
//! Owner/broadcaster selalu boleh, moderator boleh bila `allow_moderators`
//! (keduanya hanya di mode `supporter`; mode `off` menolak semua).

use crate::cache::SessionCache;
use crate::config::{AccessMode, Config, Policy};
use crate::hub::Sender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow(&'static str),
    Deny(&'static str),
}

impl Decision {
    #[cfg(test)]
    pub fn allowed(self) -> bool {
        matches!(self, Decision::Allow(_))
    }
}

pub fn evaluate(cfg: &Config, cache: &SessionCache, s: &Sender) -> Decision {
    let access = cfg.access.for_platform(s.platform);
    match access.mode {
        AccessMode::Off => Decision::Deny("mode off"),
        AccessMode::All => Decision::Allow("semua chat"),
        AccessMode::Supporter => {
            if s.owner {
                return Decision::Allow("owner");
            }
            if s.moderator && cfg.access.allow_moderators {
                return Decision::Allow("moderator");
            }
            if s.flag.is_some() || cache.is_supporter(s.platform, &s.key) {
                return Decision::Allow("supporter");
            }
            if access.policy == Policy::Fallback && !cache.signal_seen(s.platform) {
                return Decision::Allow("fallback: belum ada data supporter");
            }
            Decision::Deny("bukan supporter")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::Reason;
    use crate::models::Platform;

    fn sender(p: Platform, key: &str) -> Sender {
        Sender { platform: p, key: key.into(), name: key.into(), owner: false, moderator: false, flag: None }
    }

    fn cfg(mode: AccessMode, policy: Policy) -> Config {
        let mut c = Config::default();
        for acc in [&mut c.access.youtube, &mut c.access.tiktok, &mut c.access.twitch] {
            acc.mode = mode;
            acc.policy = policy;
        }
        c
    }

    #[test]
    fn off_and_all() {
        let cache = SessionCache::new(None);
        let mut owner = sender(Platform::Youtube, "o");
        owner.owner = true;
        assert!(!evaluate(&cfg(AccessMode::Off, Policy::Strict), &cache, &owner).allowed());
        assert!(evaluate(&cfg(AccessMode::All, Policy::Strict), &cache, &sender(Platform::Twitch, "x")).allowed());
    }

    #[test]
    fn strict_requires_proof_but_staff_pass() {
        let cache = SessionCache::new(None);
        let c = cfg(AccessMode::Supporter, Policy::Strict);
        let viewer = sender(Platform::Tiktok, "v");
        assert!(!evaluate(&c, &cache, &viewer).allowed());

        let mut owner = viewer.clone();
        owner.owner = true;
        assert!(evaluate(&c, &cache, &owner).allowed());

        let mut moderator = viewer.clone();
        moderator.moderator = true;
        assert!(evaluate(&c, &cache, &moderator).allowed());
        let mut c2 = c.clone();
        c2.access.allow_moderators = false;
        assert!(!evaluate(&c2, &cache, &moderator).allowed());

        let mut flagged = viewer.clone();
        flagged.flag = Some(Reason::Member);
        assert!(evaluate(&c, &cache, &flagged).allowed());

        cache.mark(Platform::Tiktok, "v", "v", Reason::Gift);
        assert!(evaluate(&c, &cache, &viewer).allowed());
        assert!(!evaluate(&c, &cache, &sender(Platform::Tiktok, "lain")).allowed());
    }

    #[test]
    fn fallback_opens_until_first_supporter_signal() {
        let cache = SessionCache::new(None);
        let c = cfg(AccessMode::Supporter, Policy::Fallback);
        let viewer = sender(Platform::Youtube, "v");
        assert_eq!(evaluate(&c, &cache, &viewer), Decision::Allow("fallback: belum ada data supporter"));
        cache.mark(Platform::Youtube, "m", "m", Reason::Member);
        assert!(!evaluate(&c, &cache, &viewer).allowed(), "setelah ada sinyal, berlaku strict");
        // Platform lain tidak terpengaruh.
        assert!(evaluate(&c, &cache, &sender(Platform::Twitch, "v")).allowed());
    }
}
