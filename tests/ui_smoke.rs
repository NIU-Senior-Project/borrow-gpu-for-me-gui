use bgfm_desktop::{
    api::ManagerClient,
    app::{DesktopApp, Page},
    appearance::use_dark_theme,
    config::ClientConfig,
    model::{GpuDevice, NodeRecord},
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
