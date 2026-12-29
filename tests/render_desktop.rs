//! Render the complete desktop view with GPUI's real offscreen renderer.
//!
//! Set BGFM_RENDER_DIR to save the screenshots for visual inspection. The
//! fixture contains synthetic display data only; no GPU workload is submitted
//! and no Manager or Node Agent is contacted.

use std::sync::Arc;

use bgfm_desktop::{
    api::ManagerClient,
    app::{DesktopApp, Page},
    appearance::use_dark_theme,
    config::ClientConfig,
    model::{Artifact, BillingRecord, GpuDevice, JobRecord, JobSpec, JobStatus, NodeRecord},
};
use gpui_kit::{
    AppContext as _, AssetSource, Bounds, HeadlessAppContext, Task, WindowBounds, WindowOptions,
    assets::AllAssets, base::Root, px, size, test::TestWindowExt as _,
};

fn ready<T: 'static>(task: Task<T>) -> T {
    use std::future::Future as _;

    let mut task = std::pin::pin!(task);
    match task
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(output) => output,
        std::task::Poll::Pending => panic!("window should be ready after run_until_parked"),
    }
}

fn local_display_client() -> ManagerClient {
    ManagerClient::new(&ClientConfig {
        version: 1,
        manager_url: "http://127.0.0.1:9".into(),
        token: "offline-rendering-placeholder-not-a-credential".into(),
    })
    .expect("the offline fixture uses a valid origin")
}

fn display_job() -> JobRecord {
    JobRecord {
        job_id: "job_display_fixture".into(),
        owner_id: "user_display".into(),
        node_id: "node_display".into(),
        gpu_ids: vec!["amd-0".into()],
        status: JobStatus::Succeeded,
        spec: JobSpec {
            image: "localhost/validated-workload@sha256:display".into(),
            script: "display fixture only; never submitted".into(),
            gpu_count: 1,
            ..JobSpec::default()
        },
        created_at_ms: 1_782_000_000_000,
        started_at_ms: 1_782_000_001_000,
        finished_at_ms: 1_782_000_002_042,
        runtime_ms: 1_042,
        accepted_price_micros_per_hour: 1_000_000,
        currency: "USD".into(),
        ..JobRecord::default()
    }
}

fn main() {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(AllAssets) as Arc<dyn AssetSource>,
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        use_dark_theme(cx);
    });
    let opening = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Default::default(),
                    size: size(px(1440.), px(920.)),
                })),
                focus: false,
                show: false,
                ..WindowOptions::default()
            },
            cx,
            |window, cx| {
                let view = cx.new(|cx| DesktopApp::new(Ok(ClientConfig::default()), window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
    });
    cx.run_until_parked();
    let (handle, root) = ready(opening).expect("the offscreen desktop window opens");
    cx.update_window(handle, |_, window, cx| {
        let view = root
            .read(cx)
            .view()
            .clone()
            .downcast::<DesktopApp>()
            .expect("Root contains the DesktopApp view");
        view.update(cx, |app, cx| {
            let job = display_job();
            app.client = Some(local_display_client());
            app.config.manager_url = "https://manager.display.invalid".into();
            app.connected = true;
            app.nodes = vec![NodeRecord {
                node_id: "node_display".into(),
                name: "display-node".into(),
                online: true,
                devices: vec![GpuDevice {
                    id: "amd-0".into(),
                    vendor: "AMD".into(),
                    model: "Display fixture only".into(),
                    memory_mb: 16_304,
                    render_node: "/dev/dri/renderD128".into(),
                }],
                ..NodeRecord::default()
            }];
            app.jobs = vec![job.clone()];
            app.selected_job = Some(job.clone());
            app.page = Page::Jobs;
            app.log_job_id = job.job_id.clone();
            app.logs = "GPU kernel returned the expected validation marker.\nExecution finished.".into();
            app.log_cursor = app.logs.len() as u64;
            app.logs_terminal = true;
            app.billing_job_id = job.job_id.clone();
            app.billing = Some(BillingRecord {
                job_id: job.job_id.clone(),
                node_id: job.node_id.clone(),
                status: JobStatus::Succeeded,
                record_type: "terminal_ledger".into(),
                currency: "USD".into(),
                unit_price_micros_per_hour: 1_000_000,
                billable_runtime_ms: 1_042,
                estimated_cost_micros: 1,
                started_at_ms: job.started_at_ms,
                billed_through_ms: job.finished_at_ms,
                finished_at_ms: job.finished_at_ms,
                rounding: "ceil".into(),
                milliseconds_per_hour: 3_600_000,
                ..Default::default()
            });
            app.artifacts_job_id = job.job_id;
            app.artifacts = vec![
                Artifact {
                    name: "result.txt".into(),
                    size: 42,
                    sha256: "a".repeat(64),
                },
                Artifact {
                    name: "report.json".into(),
                    size: 128,
                    sha256: "b".repeat(64),
                },
            ];
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(
            window.find("artifact-refresh").role(),
            Some(gpui_kit::Role::Button)
        );
        assert_eq!(
            window.find("artifact-download").role(),
            Some(gpui_kit::Role::Button)
        );
        assert!(window.find("artifact-download").bounds().size.width > px(0.));
    })
    .expect("the complete Jobs view lays out and renders");

    let image = cx
        .capture_screenshot(handle)
        .expect("Linux must provide GPUI's real offscreen renderer");
    let (width, height) = image.dimensions();
    assert_eq!((width > 0, height > 0), (true, true));
    assert!(image.into_raw().chunks(4).any(|pixel| pixel[0..3] != [0, 0, 0]));

    if let Some(directory) = std::env::var_os("BGFM_RENDER_DIR") {
        // Capture again because the first image was consumed by the pixel check.
        let image = cx.capture_screenshot(handle).expect("capture the final frame");
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).expect("create the requested screenshot directory");
        image
            .save(directory.join("jobs.png"))
            .expect("save the rendered desktop screenshot");
    }
}
