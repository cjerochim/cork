//! Leading a channel (HANDOFF 25, 26.4). The lead is a role, not a worker:
//! whoever is active claims a channel, the same way a worker claims a task.
//! One holder at a time; a claim lapses when its time runs out, and anyone
//! may then claim it. A claim covers the channels under it, so two leads
//! never overlap.
//!
//! Each channel's claims live in the stream `lead:<channel>`. The board
//! keeps every channel's [`Lead`] in memory, folded from those events.

use crate::Millis;
use crate::actor::Actor;
use crate::channel::normalize_channel;
use crate::error::{BoardError, ErrorCode, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How long a lead's claim lasts unless renewed: the same as a task's.
pub const DEFAULT_LEAD_MS: i64 = 15 * 60 * 1000;
/// The longest a lead may ask for at once.
pub const MAX_LEAD_MS: i64 = 24 * 60 * 60 * 1000;

pub fn lead_stream(channel: &str) -> String {
    format!("lead:{channel}")
}

/// Who leads a channel, and until when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lead {
    pub channel: String,
    pub holder: Actor,
    /// When this holder first claimed it.
    pub since: Millis,
    pub expires_at: Millis,
    /// Whose live claim this one took over, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_from: Option<Actor>,
}

impl Lead {
    pub fn live(&self, now: Millis) -> bool {
        self.expires_at > now
    }
}

/// Events in a `lead:<channel>` stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum LeadEvent {
    LeadClaimed {
        channel: String,
        holder: Actor,
        expires_at: Millis,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        taken_from: Option<Actor>,
    },
    LeadRenewed {
        channel: String,
        holder: Actor,
        expires_at: Millis,
    },
    /// The holder let go, or `taken_by` took it over.
    LeadReleased {
        channel: String,
        holder: Actor,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        taken_by: Option<Actor>,
    },
}

impl LeadEvent {
    pub const TYPES: [&'static str; 3] = ["LeadClaimed", "LeadRenewed", "LeadReleased"];

    pub fn event_type(&self) -> &'static str {
        match self {
            LeadEvent::LeadClaimed { .. } => "LeadClaimed",
            LeadEvent::LeadRenewed { .. } => "LeadRenewed",
            LeadEvent::LeadReleased { .. } => "LeadReleased",
        }
    }

    pub fn channel(&self) -> &str {
        match self {
            LeadEvent::LeadClaimed { channel, .. }
            | LeadEvent::LeadRenewed { channel, .. }
            | LeadEvent::LeadReleased { channel, .. } => channel,
        }
    }
}

/// Every channel's lead, as the events left it. Lapsed claims stay until
/// replaced; [`Leads::live`] leaves them out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Leads(BTreeMap<String, Lead>);

/// Is `a` the channel `b`, or over or under it?
fn overlaps(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

fn lease(ms: Option<i64>) -> Result<i64> {
    let ms = ms.unwrap_or(DEFAULT_LEAD_MS);
    if !(1..=MAX_LEAD_MS).contains(&ms) {
        return Err(BoardError::invalid(format!(
            "a lead's claim lasts 1 ms to {} hours",
            MAX_LEAD_MS / 3_600_000
        )));
    }
    Ok(ms)
}

impl Leads {
    pub fn apply(&mut self, e: &LeadEvent, at: Millis) {
        match e {
            LeadEvent::LeadClaimed {
                channel,
                holder,
                expires_at,
                taken_from,
            } => {
                self.0.insert(
                    channel.clone(),
                    Lead {
                        channel: channel.clone(),
                        holder: holder.clone(),
                        since: at,
                        expires_at: *expires_at,
                        taken_from: taken_from.clone(),
                    },
                );
            }
            LeadEvent::LeadRenewed {
                channel,
                expires_at,
                ..
            } => {
                if let Some(l) = self.0.get_mut(channel) {
                    l.expires_at = *expires_at;
                }
            }
            LeadEvent::LeadReleased { channel, .. } => {
                self.0.remove(channel);
            }
        }
    }

    /// The live claims, by channel.
    pub fn live(&self, now: Millis) -> impl Iterator<Item = &Lead> {
        self.0.values().filter(move |l| l.live(now))
    }

    /// Who leads `channel` now: its own claim, or one over it.
    pub fn of(&self, channel: &str, now: Millis) -> Option<&Lead> {
        self.live(now)
            .filter(|l| channel == l.channel || channel.starts_with(&format!("{}/", l.channel)))
            .max_by_key(|l| l.channel.len())
    }

    /// `who` claims `channel`. Claiming one you already lead renews it. A
    /// live claim by someone else on it, or over or under it, is refused,
    /// unless `take`: then those claims end, and the board records who took
    /// them.
    pub fn claim(
        &self,
        channel: &str,
        who: &Actor,
        lease_ms: Option<i64>,
        take: bool,
        now: Millis,
    ) -> Result<Vec<LeadEvent>> {
        let channel = normalize_channel(channel)?;
        let expires_at = now + lease(lease_ms)?;
        if let Some(l) = self.0.get(&channel)
            && l.live(now)
            && &l.holder == who
        {
            return Ok(vec![LeadEvent::LeadRenewed {
                channel,
                holder: who.clone(),
                expires_at,
            }]);
        }
        let others: Vec<&Lead> = self
            .live(now)
            .filter(|l| overlaps(&l.channel, &channel) && &l.holder != who)
            .collect();
        if !others.is_empty() && !take {
            let o = others[0];
            return Err(BoardError::new(
                ErrorCode::ChannelLed,
                format!(
                    "{} leads {} until it lapses or lets go; `--take` takes over",
                    o.holder, o.channel
                ),
            ));
        }
        let mut out: Vec<LeadEvent> = others
            .iter()
            .map(|o| LeadEvent::LeadReleased {
                channel: o.channel.clone(),
                holder: o.holder.clone(),
                taken_by: Some(who.clone()),
            })
            .collect();
        out.push(LeadEvent::LeadClaimed {
            channel,
            holder: who.clone(),
            expires_at,
            taken_from: others.first().map(|o| o.holder.clone()),
        });
        Ok(out)
    }

    /// `who` extends their live claim on `channel`.
    pub fn renew(
        &self,
        channel: &str,
        who: &Actor,
        lease_ms: Option<i64>,
        now: Millis,
    ) -> Result<LeadEvent> {
        let channel = normalize_channel(channel)?;
        let expires_at = now + lease(lease_ms)?;
        match self.0.get(&channel) {
            Some(l) if l.live(now) && &l.holder == who => Ok(LeadEvent::LeadRenewed {
                channel,
                holder: who.clone(),
                expires_at,
            }),
            Some(l) if l.live(now) => Err(BoardError::new(
                ErrorCode::ClaimLost,
                format!("{} leads {channel} now", l.holder),
            )),
            _ => Err(BoardError::new(
                ErrorCode::ClaimNotHeld,
                format!("nobody leads {channel}; claim it again"),
            )),
        }
    }

    /// `who` posted work to `channel` or answered there (25, 26.4): working
    /// is leading. If `who` leads it, or a channel over it, that claim is
    /// renewed. If nobody does, `who` now leads `channel`. If someone else
    /// does, nothing changes: the work is posted, the lead stays theirs.
    pub fn by_working(&self, channel: &str, who: &Actor, now: Millis) -> Result<Vec<LeadEvent>> {
        let channel = normalize_channel(channel)?;
        match self.of(&channel, now) {
            Some(l) if &l.holder == who => Ok(vec![LeadEvent::LeadRenewed {
                channel: l.channel.clone(),
                holder: who.clone(),
                expires_at: now + DEFAULT_LEAD_MS.max(l.expires_at - now),
            }]),
            Some(_) => Ok(vec![]),
            // A claim under this channel by someone else blocks it, as `claim` would.
            None => Ok(self
                .claim(&channel, who, None, false, now)
                .unwrap_or_default()),
        }
    }

    /// `who` lets go of `channel`. Nothing to do if they do not lead it.
    pub fn release(&self, channel: &str, who: &Actor, now: Millis) -> Result<Option<LeadEvent>> {
        let channel = normalize_channel(channel)?;
        Ok(match self.0.get(&channel) {
            Some(l) if l.live(now) && &l.holder == who => Some(LeadEvent::LeadReleased {
                channel,
                holder: who.clone(),
                taken_by: None,
            }),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(p: &str) -> Actor {
        Actor::new("chris", Some(p.into())).unwrap()
    }

    fn run(leads: &mut Leads, evs: &[LeadEvent], at: Millis) {
        for e in evs {
            leads.apply(e, at);
        }
    }

    #[test]
    fn one_lead_at_a_time_and_claiming_again_renews() {
        let mut l = Leads::default();
        let e = l
            .claim("/shop/work/", &a("claude"), None, false, 0)
            .unwrap();
        assert_eq!(e[0].event_type(), "LeadClaimed");
        assert_eq!(e[0].channel(), "shop/work");
        run(&mut l, &e, 0);
        assert_eq!(l.of("shop/work/api", 1).unwrap().holder, a("claude"));
        assert!(l.of("shop/docs", 1).is_none());

        let again = l.claim("shop/work", &a("claude"), None, false, 10).unwrap();
        assert_eq!(again[0].event_type(), "LeadRenewed");
        run(&mut l, &again, 10);
        assert_eq!(l.of("shop/work", 11).unwrap().since, 0);

        for c in ["shop/work", "shop", "shop/work/api"] {
            let err = l.claim(c, &a("codex"), None, false, 20).unwrap_err();
            assert_eq!(err.code, ErrorCode::ChannelLed, "{c}");
            assert!(err.message.contains("claude via chris"), "{}", err.message);
        }
        assert!(l.claim("shop/docs", &a("codex"), None, false, 20).is_ok());
    }

    #[test]
    fn working_is_leading() {
        let mut l = Leads::default();
        // Posting to a channel nobody leads makes you its lead.
        let e = l.by_working("p/work", &a("claude"), 0).unwrap();
        assert_eq!(e[0].event_type(), "LeadClaimed");
        run(&mut l, &e, 0);
        // Working again, there or under it, renews that claim.
        let e = l.by_working("p/work/api", &a("claude"), 60_000).unwrap();
        assert_eq!(e[0].event_type(), "LeadRenewed");
        assert_eq!(e[0].channel(), "p/work");
        run(&mut l, &e, 60_000);
        assert_eq!(
            l.of("p/work", 60_001).unwrap().expires_at,
            60_000 + DEFAULT_LEAD_MS
        );
        // Someone else's work leaves the lead where it is.
        assert!(
            l.by_working("p/work", &a("codex"), 70_000)
                .unwrap()
                .is_empty()
        );
        // A longer claim is never shortened.
        let e = l
            .claim("q/work", &a("claude"), Some(3_600_000), false, 0)
            .unwrap();
        run(&mut l, &e, 0);
        let e = l.by_working("q/work", &a("claude"), 1).unwrap();
        run(&mut l, &e, 1);
        assert_eq!(l.of("q/work", 2).unwrap().expires_at, 3_600_000);
        // A claim under the channel by someone else: nothing, as `claim` refuses.
        let e = l.claim("r/work/api", &a("codex"), None, false, 0).unwrap();
        run(&mut l, &e, 0);
        assert!(l.by_working("r/work", &a("claude"), 1).unwrap().is_empty());
    }

    #[test]
    fn a_claim_lapses_and_anyone_may_claim_it_then() {
        let mut l = Leads::default();
        let e = l
            .claim("p/work", &a("claude"), Some(100), false, 0)
            .unwrap();
        run(&mut l, &e, 0);
        assert!(l.of("p/work", 99).is_some());
        assert!(l.of("p/work", 100).is_none());
        let e = l.claim("p/work", &a("codex"), None, false, 100).unwrap();
        assert_eq!(e.len(), 1);
        assert!(matches!(
            &e[0],
            LeadEvent::LeadClaimed {
                taken_from: None,
                ..
            }
        ));
        run(&mut l, &e, 100);
        assert_eq!(l.of("p/work", 101).unwrap().holder, a("codex"));
        assert_eq!(
            l.renew("p/work", &a("claude"), None, 101).unwrap_err().code,
            ErrorCode::ClaimLost
        );
    }

    #[test]
    fn take_ends_every_overlapping_claim_and_says_who() {
        let mut l = Leads::default();
        let e = l.claim("p/work/api", &a("x"), None, false, 0).unwrap();
        run(&mut l, &e, 0);
        let e = l.claim("p/work/ui", &a("y"), None, false, 0).unwrap();
        run(&mut l, &e, 0);
        let e = l.claim("p/work", &a("z"), None, true, 5).unwrap();
        let types: Vec<&str> = e.iter().map(|e| e.event_type()).collect();
        assert_eq!(types, ["LeadReleased", "LeadReleased", "LeadClaimed"]);
        assert!(matches!(&e[0], LeadEvent::LeadReleased { taken_by: Some(t), .. } if *t == a("z")));
        run(&mut l, &e, 5);
        assert_eq!(l.live(6).count(), 1);
        assert_eq!(l.of("p/work/api", 6).unwrap().holder, a("z"));
    }

    #[test]
    fn renew_and_release_are_the_holders() {
        let mut l = Leads::default();
        assert_eq!(
            l.renew("p/work", &a("x"), None, 0).unwrap_err().code,
            ErrorCode::ClaimNotHeld
        );
        let e = l.claim("p/work", &a("x"), Some(10), false, 0).unwrap();
        run(&mut l, &e, 0);
        let r = l.renew("p/work", &a("x"), Some(50), 5).unwrap();
        run(&mut l, std::slice::from_ref(&r), 5);
        assert_eq!(l.of("p/work", 6).unwrap().expires_at, 55);
        assert!(l.release("p/work", &a("y"), 6).unwrap().is_none());
        let r = l.release("p/work", &a("x"), 6).unwrap().unwrap();
        run(&mut l, std::slice::from_ref(&r), 6);
        assert!(l.of("p/work", 7).is_none());
        assert!(l.claim("p/work", &a("x"), Some(0), false, 0).is_err());
    }

    #[test]
    fn events_round_trip_as_json() {
        let e = LeadEvent::LeadClaimed {
            channel: "p/work".into(),
            holder: a("x"),
            expires_at: 9,
            taken_from: None,
        };
        let j = serde_json::to_value(&e).unwrap();
        assert_eq!(j["type"], "LeadClaimed");
        assert_eq!(serde_json::from_value::<LeadEvent>(j).unwrap(), e);
    }
}
