//! The full-screen surface and `[ai.roles]`: entering plan mode moves the next
//! request to the plan endpoint, leaving it moves it back, and the transcript
//! says so. Two scripted providers prove which one answered.

#![cfg(unix)]

use saya_agent::PermissionMode;

use super::run_cmd::CmdPort;
use super::surface_fixture::{Fixture, surface_roles};
use crate::commands::coding::parent_turn_provider::Scripted;

/// Waits until the line has finished the restatement a mode switch queued.
async fn settled(fixture: &Fixture) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while fixture.line.busy() || fixture.pending() {
        assert!(
            std::time::Instant::now() < deadline,
            "the switch never landed"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn plan_mode_moves_the_surface_to_the_plan_endpoint_and_back() {
    let planner = Scripted::start();
    let fixture = surface_roles("phase", &planner).await;
    fixture.port.switch_mode(PermissionMode::Plan);
    settled(&fixture).await;
    fixture.port.send("plan this".to_owned());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while planner.arrived() < 1 {
        assert!(
            std::time::Instant::now() < deadline,
            "the plan endpoint never answered"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(
        planner.bodies()[0].contains("plan-model"),
        "{}",
        planner.bodies()[0]
    );
    assert_eq!(
        fixture.provider.arrived(),
        0,
        "the build endpoint answered nothing"
    );
    assert!(
        fixture
            .said()
            .await
            .iter()
            .any(|said| said.contains("plan phase") && said.contains("plan-model")),
        "the switch is said"
    );

    fixture.port.switch_mode(PermissionMode::Ask);
    settled(&fixture).await;
    fixture.port.send("now build".to_owned());
    fixture.settle(1).await;
    assert_eq!(
        planner.arrived(),
        1,
        "plan answered nothing after the switch back"
    );
    assert!(fixture.state().model != "plan-model");
}
