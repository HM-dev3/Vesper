use serde::{Deserialize, Serialize};

pub const PREWARM_DOMAINS: &[&str] = &[
    "pubgmobile.com",
    "pubg.com",
    "krafton.com",
    "gameloop.com",
    "tencentgames.com",
    "igamecj.com",
    "gcloud.qq.com",
    "supercell.com",
    "brawlstars.com",
    "clashofclans.com",
    "riotgames.com",
    "riotclient.com",
    "riotcdn.net",
    "leagueoflegends.com",
    "valorant.com",
    "callofduty.com",
    "activision.com",
    "epicgames.com",
    "fortnite.com",
    "unrealengine.com",
    "steampowered.com",
    "store.steampowered.com",
    "api.steampowered.com",
    "steamcommunity.com",
    "steamcontent.com",
    "steamstatic.com",
    "valvesoftware.com",
    "valve.net",
    "blizzard.com",
    "battle.net",
    "ea.com",
    "origin.com",
    "roblox.com",
    "rbxcdn.com",
    "discord.com",
    "discordapp.com",
    "discord.gg",
    "xboxlive.com",
    "xbox.com",
    "playstation.com",
    "playstation.net",
    "mobilelegends.com",
    "moonton.com",
    "garena.com",
    "freefiremobile.com",
    "hoyoverse.com",
    "mihoyo.com",
    "levelinfinite.com",
    "wildrift.leagueoflegends.com",
    "discord.media",
    "discordapp.net",
    "faceit.com",
    "respawn.com",
    "nintendo.net",
    "nintendo.com",
    "steamgames.com",
    "epicgames.dev",
    "easy.ac",
    "battleye.com",
    "hoyolab.com",
    "ubisoft.com",
    "rockstargames.com",
    "cloudflare.com",
    "akamaihd.net",
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GamingStatus {
    pub enabled: bool,
    pub pinned_resolver: String,
    pub jitter_ms: f64,
    pub prewarmed_domains: u32,
    pub cache_hit_us: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GamingCandidate {
    pub ecs: bool,
    pub rtt_ms: f64,
    pub jitter_ms: f64,
    pub loss_pct: f64,
}

pub fn rank_gaming(candidates: &[GamingCandidate]) -> Option<usize> {
    let mut viable: Vec<(usize, &GamingCandidate)> = candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.loss_pct <= 0.0)
        .collect();
    if viable.is_empty() {
        viable = candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| candidate.loss_pct < 100.0)
            .collect();
        viable.sort_by(|left, right| {
            left.1
                .loss_pct
                .total_cmp(&right.1.loss_pct)
                .then(left.1.jitter_ms.total_cmp(&right.1.jitter_ms))
                .then(left.1.rtt_ms.total_cmp(&right.1.rtt_ms))
        });
    } else {
        viable.sort_by(|left, right| {
            left.1
                .jitter_ms
                .total_cmp(&right.1.jitter_ms)
                .then(left.1.rtt_ms.total_cmp(&right.1.rtt_ms))
        });
    }
    let (best_index, best) = *viable.first()?;
    if best.ecs {
        return Some(best_index);
    }
    let mut ecs_best: Option<(usize, &GamingCandidate)> = None;
    for (index, candidate) in &viable {
        if !candidate.ecs || candidate.loss_pct > best.loss_pct {
            continue;
        }
        let replace = match ecs_best {
            None => true,
            Some((_, current)) => candidate.rtt_ms < current.rtt_ms,
        };
        if replace {
            ecs_best = Some((*index, candidate));
        }
    }
    if let Some((index, candidate)) = ecs_best {
        if candidate.rtt_ms <= best.rtt_ms + 8.0 {
            return Some(index);
        }
    }
    Some(best_index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{find, is_ecs, GAMING_PRESET_IDS, RACER_PRESET_IDS};

    #[test]
    fn ecs_presets_carry_hardcoded_bootstraps() {
        let google = find("google-ecs").expect("google preset");
        assert_eq!(google.bootstrap_v4, &["8.8.8.8", "8.8.4.4"]);
        assert_eq!(google.doh, Some("https://dns.google/dns-query"));
        assert_eq!(google.dot, Some("dns.google:853"));
        let quad9 = find("quad9-ecs").expect("quad9 preset");
        assert_eq!(quad9.bootstrap_v4, &["9.9.9.11", "149.112.112.11"]);
        assert!(is_ecs("google-ecs"));
        assert!(is_ecs("quad9-ecs"));
        assert!(RACER_PRESET_IDS.contains(&"google-ecs"));
        assert!(GAMING_PRESET_IDS.contains(&"quad9-ecs"));
    }

    #[test]
    fn ranking_prefers_lowest_jitter_and_skips_loss() {
        let candidates = [
            GamingCandidate {
                ecs: false,
                rtt_ms: 20.0,
                jitter_ms: 9.0,
                loss_pct: 0.0,
            },
            GamingCandidate {
                ecs: false,
                rtt_ms: 24.0,
                jitter_ms: 2.0,
                loss_pct: 0.0,
            },
            GamingCandidate {
                ecs: false,
                rtt_ms: 12.0,
                jitter_ms: 0.5,
                loss_pct: 5.0,
            },
        ];
        assert_eq!(rank_gaming(&candidates), Some(1));
    }

    #[test]
    fn ranking_prefers_ecs_within_eight_ms_rtt() {
        let candidates = [
            GamingCandidate {
                ecs: false,
                rtt_ms: 20.0,
                jitter_ms: 1.5,
                loss_pct: 0.0,
            },
            GamingCandidate {
                ecs: true,
                rtt_ms: 27.0,
                jitter_ms: 2.0,
                loss_pct: 0.0,
            },
        ];
        assert_eq!(rank_gaming(&candidates), Some(1));
    }

    #[test]
    fn ranking_keeps_faster_non_ecs_when_ecs_is_far() {
        let candidates = [
            GamingCandidate {
                ecs: false,
                rtt_ms: 20.0,
                jitter_ms: 1.5,
                loss_pct: 0.0,
            },
            GamingCandidate {
                ecs: true,
                rtt_ms: 35.0,
                jitter_ms: 0.8,
                loss_pct: 0.0,
            },
        ];
        assert_eq!(rank_gaming(&candidates), Some(1));
        let far = [
            GamingCandidate {
                ecs: false,
                rtt_ms: 20.0,
                jitter_ms: 0.5,
                loss_pct: 0.0,
            },
            GamingCandidate {
                ecs: true,
                rtt_ms: 40.0,
                jitter_ms: 1.0,
                loss_pct: 0.0,
            },
        ];
        assert_eq!(rank_gaming(&far), Some(0));
    }

    #[test]
    fn ranking_falls_back_to_lowest_loss_when_no_lossless_candidate_exists() {
        let candidates = [
            GamingCandidate {
                ecs: false,
                rtt_ms: 45.0,
                jitter_ms: 4.0,
                loss_pct: 40.0,
            },
            GamingCandidate {
                ecs: true,
                rtt_ms: 35.0,
                jitter_ms: 2.0,
                loss_pct: 20.0,
            },
            GamingCandidate {
                ecs: false,
                rtt_ms: 90.0,
                jitter_ms: 1.0,
                loss_pct: 100.0,
            },
        ];
        assert_eq!(rank_gaming(&candidates), Some(1));
    }
}
