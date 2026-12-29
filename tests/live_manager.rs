//! Opt-in acceptance against an existing trusted Manager and terminal job.
//! This test only performs authenticated GET requests and verified downloads;
//! it cannot create, cancel, redispatch or replace a submitted GPU workload.

use std::{fs, path::PathBuf};

use bgfm_desktop::{api::ManagerClient, config::ClientConfig};

#[test]
#[ignore = "requires BGFM_LIVE_JOB_ID, a running Manager and an existing terminal job"]
fn existing_job_logs_and_artifacts_pass_end_to_end() {
    let job_id = std::env::var("BGFM_LIVE_JOB_ID").expect("set BGFM_LIVE_JOB_ID to an existing job");
    let config = ClientConfig::load().expect("load the shared CLI-compatible client configuration");
    let client = ManagerClient::new(&config).expect("construct the authenticated Manager client");
    let (nodes, jobs) = client.snapshot().expect("query real connected nodes and jobs");
    assert!(
        !nodes.is_empty(),
        "the acceptance Manager must have a registered node"
    );
    let job = jobs
        .iter()
        .find(|job| job.job_id == job_id)
        .unwrap_or_else(|| panic!("existing job {job_id} was not found"));
    assert!(
        job.status.is_terminal(),
        "choose a terminal job for incremental log acceptance"
    );
    let billing = client.billing(&job_id).expect("read the billing projection");
    assert_eq!(billing.job_id, job_id);
    assert_eq!(billing.milliseconds_per_hour, 3_600_000);
    assert_eq!(billing.rounding, "ceil");
    let numerator = i128::from(billing.billable_runtime_ms) * i128::from(billing.unit_price_micros_per_hour);
    let expected_cost = (numerator + 3_599_999) / 3_600_000;
    assert_eq!(i128::from(billing.estimated_cost_micros), expected_cost);
    if billing.started_at_ms > 0 {
        assert_eq!(billing.record_type, "terminal_ledger");
        assert_eq!(billing.billed_through_ms, billing.finished_at_ms);
        assert!(billing.billable_runtime_ms >= 0);
        assert!(
            billing.billable_runtime_ms <= billing.finished_at_ms - billing.started_at_ms,
            "monotonic workload runtime precedes or matches terminal wall time"
        );
    } else {
        assert_eq!(billing.record_type, "not_started");
        assert_eq!(billing.billable_runtime_ms, 0);
        assert_eq!(billing.estimated_cost_micros, 0);
    }

    let mut cursor = 0;
    let mut logs = String::new();
    let mut terminal = false;
    for _ in 0..32 {
        let chunk = client.logs(&job_id, cursor).expect("fetch a bounded log chunk");
        assert_eq!(chunk.cursor, cursor, "Manager echoed the requested cursor");
        assert!(chunk.next_cursor >= cursor, "the log cursor is monotonic");
        terminal = chunk.terminal && (chunk.next_cursor == cursor || chunk.data.len() < 65_536);
        logs.push_str(&chunk.data);
        cursor = chunk.next_cursor;
        if terminal {
            break;
        }
    }
    assert!(
        terminal,
        "incremental log retrieval terminates within 32 bounded chunks"
    );
    assert!(
        !logs.is_empty(),
        "the existing real job must expose execution logs"
    );

    let artifacts = client.artifacts(&job_id).expect("list recorded artifacts");
    assert!(
        !artifacts.is_empty(),
        "the acceptance job must have artifacts to verify"
    );
    let directory = std::env::var_os("BGFM_LIVE_ARTIFACT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("bgfm-desktop-live-artifacts"));
    let mut verified = 0;
    for artifact in &artifacts {
        let receipt = client
            .download_artifact(&job_id, artifact, &directory.join(&artifact.name))
            .expect("download to a temporary file, verify SHA-256, then publish");
        assert_eq!(receipt.size, artifact.size);
        assert_eq!(receipt.sha256, artifact.sha256.to_ascii_lowercase());
        assert_eq!(fs::metadata(&receipt.path).unwrap().len(), artifact.size);
        verified += 1;
    }
    assert_eq!(verified, artifacts.len());
    println!(
        "Existing job {}: {} bytes of logs, {verified} SHA-256-verified artifacts in {}",
        job.job_id,
        logs.len(),
        directory.display()
    );
}
