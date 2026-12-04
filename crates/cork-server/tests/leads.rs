//! Leading a channel over HTTP (HANDOFF 25, 26.4): one lead at a time, a
//! claim lapses, `take` takes over, and leads survive a restart because
//! they are events on the board.

mod common;

use common::*;
use serde_json::json;

#[tokio::test]
async fn one_lead_per_channel_with_take_release_and_restart() {
    let d = Daemon::start().await;
    let claude = d.client("claude");
    let codex = d.client("codex");

    let r = claude
        .post("/channels/shop%2Fwork/claim", json!({}))
        .await
        .ok();
    assert_eq!(r["channel"], "shop/work");
    assert_eq!(r["lead"]["holder"]["profile"], "claude");
    let first_expiry = r["lead"]["expires_at"].as_i64().unwrap();
    assert!(first_expiry > r["now"].as_i64().unwrap() + 14 * 60 * 1000);

    // Someone else, on it or under it, is refused.
    for ch in ["shop%2Fwork", "shop%2Fwork%2Fapi", "shop"] {
        let r = codex
            .post(&format!("/channels/{ch}/claim"), json!({}))
            .await;
        assert_eq!(r.status, 409, "{ch}");
        assert_eq!(r.code(), "channel_led", "{ch}");
    }
    // A channel beside it is free.
    codex
        .post("/channels/shop%2Fdocs/claim", json!({}))
        .await
        .ok();

    // Claiming again renews; renew is the holder's alone.
    let r = claude
        .post(
            "/channels/shop%2Fwork/renew",
            json!({ "lease_ms": 3_600_000 }),
        )
        .await
        .ok();
    assert!(r["lead"]["expires_at"].as_i64().unwrap() > first_expiry);
    let r = codex.post("/channels/shop%2Fwork/renew", json!({})).await;
    assert_eq!(r.code(), "claim_lost");

    // The channel list shows who leads, even under a led channel.
    let c = claude
        .post(
            "/channels/shop%2Fwork%2Fapi/messages",
            json!({ "text": "hi" }),
        )
        .await
        .ok();
    assert_eq!(c["channel"], "shop/work/api");
    let list = claude.get("/channels").await.ok();
    let api = list["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["path"] == "shop/work/api")
        .unwrap();
    assert_eq!(api["lead"]["channel"], "shop/work");
    assert_eq!(list["leads"].as_array().unwrap().len(), 2);

    // Take over, and the board says who from.
    let r = codex
        .post("/channels/shop%2Fwork/claim", json!({ "take": true }))
        .await
        .ok();
    assert_eq!(r["lead"]["holder"]["profile"], "codex");
    assert_eq!(r["lead"]["taken_from"]["profile"], "claude");

    // Leads are events: a restart folds them back.
    let (path, port, dir) = d.shutdown().await;
    let d = Daemon::open(path, Some(port)).await;
    let codex = d.client("codex");
    let list = codex.get("/channels").await.ok();
    assert_eq!(list["leads"].as_array().unwrap().len(), 2);
    let r = codex
        .post("/channels/shop%2Fwork/release", json!({}))
        .await
        .ok();
    assert!(r["lead"].is_null(), "{r}");
    // Releasing what you do not lead writes nothing and is fine.
    codex
        .post("/channels/shop%2Fwork/release", json!({}))
        .await
        .ok();
    let list = codex.get("/channels").await.ok();
    assert_eq!(list["leads"].as_array().unwrap().len(), 1);
    // The events are in the log, under the channel.
    let ev = codex
        .get("/events?after=0&channel=shop/work&type=LeadClaimed&type=LeadReleased")
        .await
        .ok();
    let types: Vec<&str> = ev["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        ["LeadClaimed", "LeadReleased", "LeadClaimed", "LeadReleased"]
    );
    drop(dir);
}

#[tokio::test]
async fn a_lead_lapses_when_its_time_runs_out() {
    let d = Daemon::start().await;
    let a = d.client("a");
    let b = d.client("b");
    a.post("/channels/p%2Fwork/claim", json!({ "lease_ms": 200 }))
        .await
        .ok();
    assert_eq!(
        b.post("/channels/p%2Fwork/claim", json!({})).await.code(),
        "channel_led"
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let r = b.post("/channels/p%2Fwork/claim", json!({})).await.ok();
    assert_eq!(r["lead"]["holder"]["profile"], "b");
    assert!(r["lead"]["taken_from"].is_null());
    assert_eq!(
        a.post("/channels/p%2Fwork/renew", json!({})).await.code(),
        "claim_lost"
    );
    let r = a
        .post("/channels/p%2Fwork/claim", json!({ "lease_ms": 0 }))
        .await;
    assert_eq!(r.code(), "invalid_input");
}
