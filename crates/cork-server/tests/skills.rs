//! The agent skills over HTTP (HANDOFF 22): `/llms.txt` and `/skills/<name>`,
//! open without a token, still Host-checked. No agents run here.

mod common;

use common::*;

fn get(d: &Daemon, path: &str, host: Option<&str>) -> reqwest::RequestBuilder {
    let mut r = reqwest::Client::new().get(format!("http://127.0.0.1:{}{path}", d.port));
    if let Some(h) = host {
        r = r.header("host", h);
    }
    r
}

#[tokio::test]
async fn skills_are_served_without_a_token() {
    let d = Daemon::start().await;
    for s in cork_core::skills::SKILLS {
        for path in [
            format!("/skills/{}", s.name),
            format!("/skills/{}.md", s.name),
        ] {
            let r = get(&d, &path, None).send().await.unwrap();
            assert_eq!(r.status(), 200, "{path}");
            assert!(
                r.headers()["content-type"]
                    .to_str()
                    .unwrap()
                    .starts_with("text/markdown")
            );
            assert_eq!(
                r.text().await.unwrap(),
                s.text,
                "{path} is the built-in text"
            );
        }
    }
    let r = get(&d, "/skills/leader", None).send().await.unwrap();
    assert_eq!(r.status(), 404);
    assert!(r.text().await.unwrap().contains("worker, lead, client"));
}

#[tokio::test]
async fn llms_txt_links_the_skills_on_the_callers_address() {
    let d = Daemon::start().await;
    let r = get(&d, "/llms.txt", None).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let t = r.text().await.unwrap();
    let base = format!("http://127.0.0.1:{}", d.port);
    for s in ["worker", "lead", "client"] {
        assert!(t.contains(&format!("{base}/skills/{s}")), "{t}");
    }
}

#[tokio::test]
async fn a_foreign_host_is_still_refused() {
    let d = Daemon::start().await;
    for path in ["/llms.txt", "/skills/lead"] {
        let r = get(&d, path, Some("evil.example")).send().await.unwrap();
        assert_eq!(r.status(), 403, "{path}");
    }
}
