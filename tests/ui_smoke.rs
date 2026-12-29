use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::TcpListener,
    thread,
};

use bgfm_desktop::{
    api::ManagerClient,
    app::{DesktopApp, Page},
    appearance::use_dark_theme,
    config::ClientConfig,
    model::{BillingRecord, GpuDevice, JobRecord, JobStatus, NodeRecord},
};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, TestAppContext, base::Root, px, size, test::TestWindowExt as _,
};

fn open_window(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<DesktopApp>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        use_dark_theme(cx);
    });
    let mut content = None;
    let window = cx.open_window(
        size(px(1440.), px(920.)),
        |window, cx: &mut gpui_kit::Context<Root>| {
            let view = cx.new(|cx| DesktopApp::new(Ok(ClientConfig::default()), window, cx));
            content = Some(view.clone());
            Root::new(view, window, cx)
        },
    );
    (window.into(), content.expect("the window runs its builder"))
}

fn connectless_client() -> ManagerClient {
    // This is only an authenticated state for layout/navigation tests. The
    // tests never reach a real Manager or submit any work.
    ManagerClient::new(&ClientConfig {
        version: 1,
        manager_url: "http://127.0.0.1:9".into(),
        token: "unit-test-token-not-a-real-credential".into(),
    })
    .expect("local fixture URL is valid")
}

#[gpui_kit::test]
fn navigates_real_controls_and_targets_a_node(cx: &mut TestAppContext) {
    let (window, view) = open_window(cx);
    cx.update_window(window, |_, window, cx| {
        view.update(cx, |app, cx| {
            app.client = Some(connectless_client());
            app.nodes.push(NodeRecord {
                node_id: "node_test".into(),
                name: "test-radeon".into(),
                online: true,
                devices: vec![GpuDevice {
                    id: "amd-0".into(),
                    vendor: "AMD".into(),
                    model: "Test only; no kernel execution".into(),
                    memory_mb: 16304,
                    render_node: "/dev/dri/renderD128".into(),
                }],
                ..Default::default()
            });
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(
            window.find("save-connection").role(),
            Some(gpui_kit::Role::Button)
        );

        window.click("nav-nodes", cx);
        assert_eq!(
            window.find("target-node-node_test").role(),
            Some(gpui_kit::Role::Button)
        );
        window.click("target-node-node_test", cx);
        assert!(window.find("submit-job").bounds().size.width > px(0.));
        assert!(window.find("submit-dev-shell").bounds().size.width > px(0.));
        assert_eq!(view.read(cx).page, Page::Submit);
        assert_eq!(view.read(cx).target_label(), "test-radeon");

        window.click("nav-settings", cx);
        assert_eq!(view.read(cx).page, Page::Settings);
        // The saved identity is never put into an editable input value.
        assert!(view.read(cx).inputs.token.read(cx).value().is_empty());
    })
    .unwrap();
}

#[gpui_kit::test]
fn renders_verified_dev_shell_controls_and_rejects_invalid_lease_offline(cx: &mut TestAppContext) {
    let (window, view) = open_window(cx);
    cx.update_window(window, |_, window, cx| {
        let job_id = "job_0123456789abcdef0123456789abcdef".to_string();
        view.update(cx, |app, cx| {
            let job = JobRecord {
                job_id: job_id.clone(),
                owner_id: "alice".into(),
                node_id: "node_test".into(),
                status: JobStatus::Running,
                dev_shell: true,
                deadline_at_ms: 1_800_000_000_000,
                lease_limit_at_ms: 1_800_000_100_000,
                ..Default::default()
            };
            app.client = Some(connectless_client());
            app.page = Page::Jobs;
            app.jobs = vec![job.clone()];
            app.selected_job = Some(job);
            app.billing_job_id = job_id.clone();
            app.billing = Some(BillingRecord {
                job_id,
                node_id: "node_test".into(),
                status: JobStatus::Running,
                dev_shell: true,
                record_type: "live_estimate".into(),
                currency: "USD".into(),
                unit_price_micros_per_hour: 1_000_000,
                billable_runtime_ms: 1_250,
                estimated_cost_micros: 348,
                started_at_ms: 10_000,
                billed_through_ms: 11_250,
                rounding: "ceil".into(),
                milliseconds_per_hour: 3_600_000,
                ..Default::default()
            });
            cx.notify();
        });
        window.render_frame(cx);
        for id in ["dev-shell-open", "dev-shell-lease", "billing-refresh"] {
            assert_eq!(window.find(id).role(), Some(gpui_kit::Role::Button));
            assert!(window.find(id).bounds().size.width > px(0.));
        }
        view.update(cx, |app, cx| {
            app.inputs.lease_seconds.update(cx, |input, cx| {
                input.set_value("0", window, cx);
            });
        });
        window.click("dev-shell-lease", cx);
        let app = view.read(cx);
        assert!(
            app.last_error
                .as_deref()
                .is_some_and(|error| error.contains("between 1 and 86400"))
        );
        assert!(!app.lease_inflight);

        view.update(cx, |app, cx| {
            if let Some(job) = app.selected_job.as_mut() {
                job.cancel_requested = true;
            }
            app.jobs[0].cancel_requested = true;
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(window.find("dev-shell-open").role(), Some(gpui_kit::Role::Button));
        view.update(cx, |app, cx| {
            app.inputs.lease_seconds.update(cx, |input, cx| {
                input.set_value("60", window, cx);
            });
            app.update_selected_lease(cx);
            assert!(!app.lease_inflight);
            assert!(
                app.last_error
                    .as_deref()
                    .is_some_and(|error| error.contains("not being canceled"))
            );
            app.open_dev_shell_terminal(cx);
            assert!(
                app.last_error
                    .as_deref()
                    .is_some_and(|error| error.contains("not being canceled"))
            );
        });
    })
    .unwrap();
}

#[gpui_kit::test]
fn dev_shell_submission_error_survives_followup_refresh(cx: &mut TestAppContext) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let worker = thread::spawn(move || {
        let mut requests = Vec::new();
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                request.push_str(&line);
            }
            let (status, body) = if request.starts_with("POST /v1/dev-shells ") {
                (
                    "409 Conflict",
                    r#"{"error":{"code":"NO_DEV_SHELL","message":"no eligible dev-shell node","retryable":true}}"#,
                )
            } else if request.starts_with("GET /v1/nodes ") {
                ("200 OK", r#"{"nodes":[]}"#)
            } else if request.starts_with("GET /v1/jobs ") {
                ("200 OK", r#"{"jobs":[]}"#)
            } else {
                (
                    "500 Internal Server Error",
                    r#"{"error":{"message":"unexpected request"}}"#,
                )
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            requests.push(request);
        }
        requests
    });

    let (window, view) = open_window(cx);
    cx.update_window(window, |_, window, cx| {
        view.update(cx, |app, cx| {
            app.client = Some(
                ManagerClient::new(&ClientConfig {
                    version: 1,
                    manager_url: format!("http://{address}"),
                    token: "offline-fixture-token".into(),
                })
                .unwrap(),
            );
            app.navigate(Page::Submit, cx);
            app.refresh_error = Some("stale read-only refresh failure".into());
            app.inputs.image.update(cx, |input, cx| {
                input.set_value("docker.io/library/alpine:3.22", window, cx);
            });
        });
        window.render_frame(cx);
        window.click("submit-dev-shell", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let app = view.read(cx);
        assert!(
            app.last_error.as_deref().is_some_and(
                |error| error.contains("NO_DEV_SHELL") && error.contains("no eligible dev-shell node")
            ),
            "create error disappeared after refresh: {:?}",
            app.last_error
        );
        assert!(app.connected);
        assert!(app.refresh_error.is_none());
        assert!(!app.submit_inflight);
    });
    let requests = worker.join().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /v1/dev-shells "));
    assert!(requests[1].starts_with("GET /v1/nodes "));
    assert!(requests[2].starts_with("GET /v1/jobs "));
}

#[gpui_kit::test]
fn rejects_gpu_count_overflow_before_dispatch(cx: &mut TestAppContext) {
    let (window, view) = open_window(cx);
    let script = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(script.path(), "#!/bin/sh\necho offline-test\n").unwrap();
    cx.update_window(window, |_, window, cx| {
        view.update(cx, |app, cx| {
            app.client = Some(connectless_client());
            app.navigate(Page::Submit, cx);
        });
        window.render_frame(cx);
        view.update(cx, |app, cx| {
            for (input, value) in [
                (&app.inputs.script, script.path().display().to_string()),
                (&app.inputs.image, "docker.io/library/alpine:3.22".into()),
                (&app.inputs.gpu_count, "4294967297".into()),
            ] {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        });
        window.click("submit-job", cx);
        let app = view.read(cx);
        assert!(
            app.last_error
                .as_deref()
                .is_some_and(|error| error.contains("GPU count"))
        );
        assert!(!app.submit_inflight);
        assert_eq!(app.jobs.len(), 0);
        assert!(app.selected_job.is_none());
    })
    .unwrap();
}
