mod support;

use std::collections::BTreeMap;

use serde_json::{Map, json};
use support::conformance::{
    AccountHandle, ConformanceHarness, ConformanceSession, ConformanceStart, ConformanceStep,
};
use support::conformance_base_url;

#[test]
fn runs_shared_api_conformance_cases() {
    let Some(base) = conformance_base_url() else {
        return;
    };
    let harness = ConformanceHarness::new(base.clone());
    let cases = harness.cases();
    assert!(!cases.is_empty(), "no conformance cases were returned");
    for conformance_case in cases {
        let start = harness.start(&conformance_case.id);
        let session = ConformanceSession::new(base.clone(), harness.clone(), start);
        for (index, step) in conformance_case.steps.iter().enumerate() {
            let actual = session.execute(step);
            assert_eq!(
                step.expect, actual,
                "conformance case {} step {index} ({}) as {}",
                conformance_case.id, step.call, step.actor
            );
        }
    }
}

#[test]
#[should_panic(expected = "unsupported conformance action unknownAction")]
fn rejects_unknown_conformance_actions() {
    let base = "http://127.0.0.1:9".to_owned();
    let mut actors = BTreeMap::new();
    actors.insert(
        "owner".to_owned(),
        AccountHandle {
            id: "acct-owner".to_owned(),
            email: "owner@example.com".to_owned(),
            psn: Some("Owner_One".to_owned()),
            token: Some("token-owner".to_owned()),
        },
    );
    let start = ConformanceStart {
        actors,
        laps: BTreeMap::new(),
    };
    let session = ConformanceSession::new(base.clone(), ConformanceHarness::new(base), start);
    let step = ConformanceStep {
        actor: "owner".to_owned(),
        call: "unknownAction".to_owned(),
        args: Map::new(),
        expect: json!(true),
    };

    session.execute(&step);
}
