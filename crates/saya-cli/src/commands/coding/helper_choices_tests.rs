//! The lead's choice of profile for one helper. Each helper runs against
//! scripted providers on loopback, one per profile, so a test sees which
//! endpoint a request reached.
#![cfg(unix)]

use super::CodingError;
use super::helper_choices::HelperExtras;
use super::helper_choices_support::{RUN, call, endpoint, job, models, task_records, two_profiles};
use super::parent_turn_provider::Scripted;
use saya_config::SecretRef;

#[tokio::test]
async fn a_profile_runs_the_helper_on_that_endpoint() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-profile", &lead, two_profiles(&a, &b), None).await;
    tokio::time::timeout(RUN, f.job.task_run(call(Some("beta"), &[])))
        .await
        .expect("the helper settles")
        .expect("the helper runs");
    assert_eq!(models(&b), ["beta-model"]);
    assert_eq!(a.arrived() + lead.arrived(), 0, "only beta was asked");
}

#[tokio::test]
async fn a_call_with_no_profile_runs_on_the_jobs_own_endpoint() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-default", &lead, two_profiles(&a, &b), None).await;
    f.job.task_run(call(None, &[])).await.unwrap();
    assert_eq!(lead.arrived(), 1);
    assert_eq!(a.arrived() + b.arrived(), 0);
}

#[tokio::test]
async fn the_build_roles_profile_is_the_default() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-build", &lead, two_profiles(&a, &b), Some("alpha")).await;
    f.job.task_run(call(None, &[])).await.unwrap();
    assert_eq!(models(&a), ["alpha-model"]);
    assert_eq!(lead.arrived() + b.arrived(), 0);
}

#[tokio::test]
async fn an_unknown_profile_is_refused_naming_the_usable_ones_and_stages_nothing() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-unknown", &lead, two_profiles(&a, &b), None).await;
    let refused = f.job.task_run(call(Some("gamma"), &[])).await.unwrap_err();
    assert!(
        matches!(refused, CodingError::HelperChoice(_)),
        "{refused:?}"
    );
    assert_eq!(
        refused.to_string(),
        "unknown profile `gamma`: the usable profiles are alpha, beta"
    );
    assert_eq!(task_records(&f), 0);
    assert_eq!(lead.arrived() + a.arrived() + b.arrived(), 0);
}

#[tokio::test]
async fn fewer_than_two_usable_profiles_offer_no_profile() {
    let (lead, a) = (Scripted::start(), Scripted::start());
    let one = vec![endpoint("alpha", &a, "alpha-model", None)];
    let f = job("choice-one", &lead, one, None).await;
    assert!(f.job.helper_offers().profiles.is_empty());
    let refused = f.job.task_run(call(Some("alpha"), &[])).await.unwrap_err();
    assert!(refused.to_string().contains("fewer than two"), "{refused}");
}

#[tokio::test]
async fn a_profile_whose_key_is_missing_is_not_usable() {
    let (lead, a, b, c) = (
        Scripted::start(),
        Scripted::start(),
        Scripted::start(),
        Scripted::start(),
    );
    let mut profiles = two_profiles(&a, &b);
    let mut keyless = endpoint("gamma", &c, "gamma-model", None);
    keyless.api_key = Some(SecretRef::Env {
        env: "SAYA_TEST_R8E6_NEVER_SET".to_owned(),
    });
    profiles.push(keyless);
    let f = job("choice-keyless", &lead, profiles, None).await;
    let names: Vec<String> = f
        .job
        .helper_offers()
        .profiles
        .into_iter()
        .map(|offer| offer.name)
        .collect();
    assert_eq!(names, ["alpha", "beta"]);
    let refused = f.job.task_run(call(Some("gamma"), &[])).await.unwrap_err();
    assert!(refused.to_string().contains("alpha, beta"), "{refused}");
}

#[tokio::test]
async fn an_offer_is_one_line_with_the_description_cut_to_sixty_characters() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let long = "d".repeat(90);
    let profiles = vec![
        endpoint("alpha", &a, "alpha-model", Some(&long)),
        endpoint("beta", &b, "beta-model", None),
    ];
    let f = job("choice-lines", &lead, profiles, None).await;
    let lines: Vec<String> = f
        .job
        .helper_offers()
        .profiles
        .iter()
        .map(super::helper_choices::ProfileOffer::line)
        .collect();
    assert_eq!(
        lines[0],
        format!(
            "`alpha`: openai_compatible/alpha-model \u{2014} {}",
            "d".repeat(60)
        )
    );
    assert_eq!(lines[1], "`beta`: openai_compatible/beta-model");
}

#[tokio::test]
async fn one_usable_profile_beside_an_unusable_one_offers_no_profile() {
    let (lead, a, c) = (Scripted::start(), Scripted::start(), Scripted::start());
    let mut keyless = endpoint("gamma", &c, "gamma-model", None);
    keyless.api_key = Some(SecretRef::Env {
        env: "SAYA_TEST_S2_NEVER_SET".to_owned(),
    });
    let profiles = vec![endpoint("alpha", &a, "alpha-model", None), keyless];
    let f = job("choice-one-usable", &lead, profiles, None).await;
    assert!(f.job.helper_offers().profiles.is_empty());
    let refused = f.job.task_run(call(Some("alpha"), &[])).await.unwrap_err();
    assert!(refused.to_string().contains("fewer than two"), "{refused}");
}

#[tokio::test]
async fn a_calls_profile_model_wins_over_the_types_model() {
    let (lead, a, b) = (Scripted::start(), Scripted::start(), Scripted::start());
    let f = job("choice-model", &lead, two_profiles(&a, &b), None).await;
    let beta = endpoint("beta", &b, "beta-model", None);
    let named = HelperExtras {
        profile: Some("beta".to_owned()),
        skills: Vec::new(),
    };
    let type_model = || Some("type-model".to_owned());
    assert_eq!(
        f.job.helper_model(&named, &beta, type_model()),
        "beta-model"
    );
    let unnamed = HelperExtras::default();
    assert_eq!(
        f.job.helper_model(&unnamed, &beta, type_model()),
        "type-model"
    );
    assert_eq!(f.job.helper_model(&unnamed, &beta, None), "beta-model");
}
