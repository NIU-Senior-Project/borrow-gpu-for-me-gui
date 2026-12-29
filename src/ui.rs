use std::time::SystemTime;

use crate::model::{Artifact, GpuDevice, JobRecord, JobStatus, NodeRecord};
use gpui_kit::{AnyElement, App, Context, Div, ElementId, Hsla, Window, div, prelude::*, px, rgb};
use gpui_kit::{
    assets::IconName,
    base::{Selectable as _, StyledExt as _},
    component::{
        Disableable as _, Theme,
        button::{Button, ButtonVariants as _},
        input::{Input, InputContentType},
    },
};
use jiff::{Timestamp, ZonedDateTime, fmt::strtime};

use crate::app::{DesktopApp, Page};

const BACKGROUND: u32 = 0x0a0f18;
const SIDEBAR: u32 = 0x0d1420;
const SURFACE: u32 = 0x111b2a;
const SURFACE_RAISED: u32 = 0x162235;
const BORDER: u32 = 0x26354a;
const TEXT: u32 = 0xe5eef8;
const MUTED: u32 = 0x8c9db3;
const ACCENT: u32 = 0x55d6a5;
const BLUE: u32 = 0x72a7ff;
const RED: u32 = 0xff7e88;
const YELLOW: u32 = 0xf4c96b;

fn color(value: u32) -> Hsla {
    rgb(value).into()
}

fn base_panel() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(color(SURFACE))
        .border_1()
        .border_color(color(BORDER))
        .rounded_lg()
}

impl DesktopApp {
    pub fn render_shell(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .size_full()
            .overflow_hidden()
            .bg(color(BACKGROUND))
            .text_color(color(TEXT))
            .child(self.render_sidebar(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.render_topbar(window, cx))
                    .child(self.render_error())
                    .child(self.render_page(window, cx))
                    .child(self.render_statusbar()),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str,
                    page: Page,
                    title: &'static str,
                    subtitle: &'static str,
                    icon: IconName,
                    cx: &mut Context<Self>| {
            let selected = self.page == page;
            let mut button = Button::new(id)
                .ghost()
                .w_full()
                .h(px(56.))
                .justify_start()
                .rounded_md()
                .selected(selected)
                .icon(icon)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(div().text_sm().font_semibold().child(title))
                        .child(div().text_xs().text_color(color(MUTED)).child(subtitle)),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.navigate(page, cx)));
            if selected {
                button = button.bg(color(SURFACE_RAISED));
            }
            button
        };
        div()
            .flex()
            .flex_col()
            .w(px(236.))
            .h_full()
            .flex_shrink_0()
            .bg(color(SIDEBAR))
            .border_r_1()
            .border_color(color(BORDER))
            .p_4()
            .gap_5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_1()
                    .py_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(38.))
                            .h(px(38.))
                            .rounded_md()
                            .bg(color(0x173e37))
                            .border_1()
                            .border_color(color(0x2b6f5e))
                            .child(gpui_kit::component::Icon::new(IconName::Zap).text_color(color(ACCENT))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_lg()
                                    .font_bold()
                                    .text_color(color(TEXT))
                                    .child("borrow gpu"),
                            )
                            .child(div().text_xs().text_color(color(MUTED)).child("FOR ME · DESKTOP")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .px_2()
                            .pb_1()
                            .text_xs()
                            .text_color(color(MUTED))
                            .child("WORKSPACE"),
                    )
                    .child(item(
                        "nav-overview",
                        Page::Overview,
                        "Overview",
                        "Cluster at a glance",
                        IconName::LayoutDashboard,
                        cx,
                    ))
                    .child(item(
                        "nav-jobs",
                        Page::Jobs,
                        "Jobs",
                        "Logs & artifacts",
                        IconName::ListTodo,
                        cx,
                    ))
                    .child(item(
                        "nav-nodes",
                        Page::Nodes,
                        "Compute",
                        "Available GPU nodes",
                        IconName::Server,
                        cx,
                    ))
                    .child(item(
                        "nav-submit",
                        Page::Submit,
                        "New job",
                        "Submit a workload",
                        IconName::CirclePlus,
                        cx,
                    )),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(item(
                        "nav-settings",
                        Page::Settings,
                        "Settings",
                        "Connection & identity",
                        IconName::Settings,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .child(div().size(px(7.)).rounded_full().bg(color(if self.connected {
                                ACCENT
                            } else {
                                MUTED
                            })))
                            .child(div().text_xs().text_color(color(MUTED)).child(
                                if self.client.is_some() {
                                    if self.connected {
                                        "Manager connected"
                                    } else {
                                        "Reconnecting…"
                                    }
                                } else {
                                    "Sign-in required"
                                },
                            )),
                    ),
            )
    }

    fn render_topbar(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(58.))
            .flex_shrink_0()
            .px_6()
            .border_b_1()
            .border_color(color(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(gpui_kit::component::Icon::new(IconName::Radio).text_color(color(MUTED)))
                    .child(div().text_xs().text_color(color(MUTED)).child("MANAGER"))
                    .child(div().text_sm().truncate().child(self.config.manager_url.clone())),
            )
            .child(
                Button::new("refresh-cluster")
                    .ghost()
                    .icon(if self.refreshing {
                        IconName::LoaderCircle
                    } else {
                        IconName::RefreshCw
                    })
                    .label("Refresh")
                    .disabled(self.refreshing || self.client.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh(cx);
                        cx.notify();
                    })),
            )
    }

    fn render_error(&self) -> impl IntoElement {
        if let Some(error) = self.last_error.as_ref().or(self.refresh_error.as_ref()) {
            return div()
                .flex()
                .items_start()
                .gap_3()
                .mx_6()
                .mt_4()
                .p_3()
                .rounded_md()
                .bg(color(0x321c29))
                .border_1()
                .border_color(color(0x673442))
                .text_sm()
                .text_color(color(0xffb8bd))
                .child(gpui_kit::component::Icon::new(IconName::TriangleAlert))
                .child(div().flex_1().child(error.clone()))
                .into_any_element();
        }
        div().into_any_element()
    }

    fn render_page(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.client.is_none() && self.page != Page::Settings {
            return self.render_sign_in_required(cx).into_any_element();
        }
        match self.page {
            Page::Overview => self.render_overview(cx).into_any_element(),
            Page::Jobs => self.render_jobs(window, cx).into_any_element(),
            Page::Nodes => self.render_nodes(cx).into_any_element(),
            Page::Submit => self.render_submit(cx).into_any_element(),
            Page::Settings => self.render_settings(cx).into_any_element(),
        }
    }

    fn render_statusbar(&self) -> impl IntoElement {
        let sync = self.last_sync.map_or_else(
            || "Not synchronized".into(),
            |time| {
                let elapsed = SystemTime::now()
                    .duration_since(time)
                    .unwrap_or_default()
                    .as_secs();
                format!("Last sync {elapsed}s ago · read-only polling")
            },
        );
        div()
            .flex()
            .justify_between()
            .items_center()
            .h(px(34.))
            .flex_shrink_0()
            .px_6()
            .border_t_1()
            .border_color(color(BORDER))
            .bg(color(SIDEBAR))
            .child(
                div()
                    .text_xs()
                    .text_color(color(MUTED))
                    .truncate()
                    .child(self.status.clone()),
            )
            .child(div().text_xs().text_color(color(MUTED)).child(sync))
    }

    fn render_sign_in_required(&self, cx: &mut Context<Self>) -> impl IntoElement {
        scroll_page("sign-in-required")
            .items_center()
            .justify_center()
            .child(
                base_panel()
                    .w(px(560.))
                    .items_center()
                    .gap_4()
                    .p_8()
                    .child(gpui_kit::component::Icon::new(IconName::ShieldCheck).size(px(40.)).text_color(color(ACCENT)))
                    .child(div().text_2xl().font_semibold().child("Connect your GPU workspace"))
                    .child(div().text_sm().text_color(color(MUTED)).text_center().child("Use your existing BGFM user token. It stays in the same private XDG configuration as the CLI."))
                    .child(Button::new("required-settings").primary().icon(IconName::Settings).label("Open connection settings")
                        .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Settings, cx)))),
            )
    }

    fn render_overview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let online = self
            .nodes
            .iter()
            .filter(|node| node.online && !node.draining)
            .count();
        let devices = self
            .nodes
            .iter()
            .filter(|node| node.online && !node.draining)
            .map(|node| node.devices.len())
            .sum::<usize>();
        let running = self
            .jobs
            .iter()
            .filter(|job| {
                matches!(
                    job.status,
                    JobStatus::Running | JobStatus::Dispatching | JobStatus::Queued
                )
            })
            .count();
        let succeeded = self
            .jobs
            .iter()
            .filter(|job| job.status == JobStatus::Succeeded)
            .count();
        scroll_page("overview-scroll")
            .child(page_heading("Your GPU workspace", "Run real compute across your trusted private cluster.", "OVERVIEW"))
            .child(
                div().flex().gap_4().mt_5()
                    .child(metric_card("metric-nodes", "Eligible nodes", online, "ready for scheduling", IconName::Server, ACCENT))
                    .child(metric_card("metric-gpus", "Advertised GPUs", devices, "across online nodes", IconName::Cpu, BLUE))
                    .child(metric_card("metric-active", "Active work", running, "queued or running", IconName::Activity, YELLOW))
                    .child(metric_card("metric-finished", "Completed", succeeded, "visible succeeded jobs", IconName::CircleCheck, ACCENT)),
            )
            .child(
                div().flex().gap_4().mt_4()
                    .child(
                        base_panel().flex_1().min_w_0().p_6().gap_5().bg(color(0x10231f)).border_color(color(0x285348))
                            .child(div().text_xs().font_semibold().text_color(color(ACCENT)).child("YOUR NEXT WORKLOAD"))
                            .child(div().text_3xl().font_bold().text_color(color(TEXT)).max_w(px(610.)).child("Compute without the command line."))
                            .child(div().text_sm().text_color(color(MUTED)).max_w(px(590.)).child("Choose a script, target an eligible GPU and follow execution in real time. Download artifacts only after SHA-256 verification."))
                            .child(div().flex().gap_3()
                                .child(Button::new("overview-new-job").primary().icon(IconName::Play).label("Create a job")
                                    .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Submit, cx))))
                                .child(Button::new("overview-browse-nodes").outline().icon(IconName::Server).label("Browse compute")
                                    .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Nodes, cx))))),
                    )
                    .child(
                        base_panel().w(px(320.)).flex_shrink_0().p_5().gap_4()
                            .child(section_heading("Connection health", IconName::Waypoints))
                            .child(key_value("Status", if self.connected { "Connected" } else { "Unavailable" }))
                            .child(key_value("Managed identity", if self.config.token.is_empty() { "Missing" } else { "Configured" }))
                            .child(key_value("Transport", if self.config.manager_url.starts_with("https://") { "HTTPS" } else { "Explicit private HTTP" }))
                            .child(div().text_xs().text_color(color(MUTED)).child("Only authenticated read operations refresh automatically. Jobs are never resubmitted without your action.")),
                    ),
            )
            .child(
                base_panel().mt_4().p_5().gap_4()
                    .child(div().flex().justify_between().items_center()
                        .child(section_heading("Recent jobs", IconName::Clock))
                        .child(Button::new("recent-view-all").ghost().label("View all").icon(IconName::ArrowRight)
                            .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Jobs, cx)))))
                    .children(self.jobs.iter().take(5).map(|job| compact_job_row(job, cx)))
                    .when(self.jobs.is_empty(), |this| this.child(empty_state("No jobs yet", "Submit a script to put an advertised GPU to work.", IconName::ListTodo))),
            )
    }

    fn render_nodes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let nodes = self
            .nodes
            .iter()
            .map(|node| node_card(node, cx))
            .collect::<Vec<_>>();
        scroll_page("nodes-scroll")
            .child(page_heading("Compute nodes", "Live capabilities advertised by registered agents. Device presence is not a GPU-kernel benchmark.", "RESOURCES"))
            .children(nodes)
            .when(self.nodes.is_empty(), |this| this.child(empty_state("No registered nodes", "Start a Node Agent and let it heartbeat to this Manager.", IconName::Server)))
    }

    fn render_jobs(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selected_job.clone();
        let job_rows = self
            .jobs
            .iter()
            .map(|job| {
                job_list_row(
                    job,
                    selected
                        .as_ref()
                        .is_some_and(|selected| selected.job_id == job.job_id),
                    cx,
                )
            })
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p_6()
            .gap_4()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_end()
                    .child(page_heading(
                        "Jobs & execution",
                        "Monitor progress, inspect output and retrieve verified results.",
                        "OPERATIONS",
                    ))
                    .child(
                        Button::new("jobs-new")
                            .primary()
                            .icon(IconName::Plus)
                            .label("New job")
                            .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Submit, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .flex_1()
                    .min_h_0()
                    .child(
                        base_panel()
                            .w(px(330.))
                            .flex_shrink_0()
                            .min_h_0()
                            .child(
                                div()
                                    .px_4()
                                    .py_3()
                                    .border_b_1()
                                    .border_color(color(BORDER))
                                    .text_xs()
                                    .text_color(color(MUTED))
                                    .child(format!("{} VISIBLE JOBS", self.jobs.len())),
                            )
                            .child(
                                div()
                                    .id("job-list-scroll")
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .children(job_rows)
                                    .when(self.jobs.is_empty(), |this| {
                                        this.child(empty_state(
                                            "No jobs",
                                            "Your submitted work will appear here.",
                                            IconName::ListTodo,
                                        ))
                                    }),
                            ),
                    )
                    .child(selected.map_or_else(
                        || {
                            base_panel()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .child(empty_state(
                                    "Select a job",
                                    "Choose a job to inspect its logs and artifacts.",
                                    IconName::SquareMousePointer,
                                ))
                                .into_any_element()
                        },
                        |job| self.render_job_detail(&job, cx).into_any_element(),
                    )),
            )
    }

    fn render_job_detail(&self, job: &JobRecord, cx: &mut Context<Self>) -> impl IntoElement {
        let is_current_logs = self.log_job_id == job.job_id;
        let logs = if is_current_logs && !self.logs.is_empty() {
            self.logs.clone()
        } else {
            match job.status {
                JobStatus::Queued | JobStatus::Dispatching => "Waiting for node output…".into(),
                _ => "No output loaded yet. Use the log refresh button.".into(),
            }
        };
        let artifact_items = self
            .artifacts
            .iter()
            .enumerate()
            .map(|(index, artifact)| {
                artifact_row(
                    artifact,
                    index == self.selected_artifact,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_artifact = index;
                        cx.notify();
                    }),
                )
            })
            .collect::<Vec<_>>();
        div()
            .id("job-detail-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .gap_4()
            .child(
                base_panel()
                    .p_5()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_start()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .items_center()
                                            .child(status_pill(job.status))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(color(MUTED))
                                                    .child(job.owner_id.clone()),
                                            ),
                                    )
                                    .child(div().text_sm().font_semibold().child(job.job_id.clone())),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        Button::new("job-refresh-logs")
                                            .outline()
                                            .icon(IconName::RefreshCw)
                                            .label("Logs")
                                            .disabled(self.logs_loading)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.logs_terminal = false;
                                                this.refresh_logs(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("job-cancel")
                                            .danger()
                                            .outline()
                                            .icon(IconName::OctagonX)
                                            .label(if job.dev_shell { "End shell" } else { "Cancel" })
                                            .disabled(!self.selected_cancelable() || self.cancel_inflight)
                                            .loading(self.cancel_inflight)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.confirm_cancel(window, cx)
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_6()
                            .child(key_value(
                                "Node",
                                if job.node_id.is_empty() {
                                    "Unassigned"
                                } else {
                                    &job.node_id
                                },
                            ))
                            .child(key_value(
                                "GPUs",
                                &if job.gpu_ids.is_empty() {
                                    "—".into()
                                } else {
                                    job.gpu_ids.join(", ")
                                },
                            ))
                            .child(key_value("Runtime", &format_runtime(job.runtime_ms)))
                            .child(key_value("Created", &format_timestamp(job.created_at_ms))),
                    )
                    .child(key_value("Container image", &job.spec.image))
                    .when_some(job.error.as_ref(), |this, error| {
                        this.child(
                            div()
                                .p_3()
                                .rounded_md()
                                .bg(color(0x321c29))
                                .text_sm()
                                .text_color(color(RED))
                                .child(format!("{} · {}", error.code, error.message)),
                        )
                    }),
            )
            .when(job.dev_shell, |this| this.child(self.render_dev_shell(job, cx)))
            .child(self.render_billing(job, cx))
            .child(
                base_panel()
                    .min_h(px(260.))
                    .max_h(px(440.))
                    .p_4()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(section_heading("Live output", IconName::Terminal))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(color(MUTED))
                                    .child(if self.logs_terminal {
                                        "TERMINAL"
                                    } else if self.logs_loading {
                                        "RECEIVING"
                                    } else {
                                        "INCREMENTAL"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("log-output-scroll")
                            .flex_1()
                            .min_h(px(180.))
                            .overflow_y_scroll()
                            .rounded_md()
                            .bg(color(0x080d14))
                            .border_1()
                            .border_color(color(BORDER))
                            .p_4()
                            .font_family(Theme::global(cx).mono_font_family.clone())
                            .text_sm()
                            .text_color(color(0xc4d4e3))
                            .child(logs),
                    )
                    .when_some(self.logs_error.as_ref(), |this, error| {
                        this.child(div().text_xs().text_color(color(RED)).child(error.clone()))
                    }),
            )
            .child(
                base_panel()
                    .p_4()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(section_heading("Artifacts", IconName::PackageOpen))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        Button::new("artifact-refresh")
                                            .outline()
                                            .icon(IconName::RefreshCw)
                                            .label("List")
                                            .disabled(self.artifacts_loading)
                                            .loading(self.artifacts_loading)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.artifacts_job_id.clear();
                                                this.refresh_artifacts(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("artifact-download")
                                            .primary()
                                            .icon(IconName::Download)
                                            .label("Download & verify")
                                            .disabled(self.artifacts.is_empty() || self.download_inflight)
                                            .loading(self.download_inflight)
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.download_selected(cx)),
                                            ),
                                    ),
                            ),
                    )
                    .children(artifact_items)
                    .when_some(self.artifacts_error.as_ref(), |this, error| {
                        this.child(div().text_xs().text_color(color(RED)).child(error.clone()))
                    })
                    .when(self.artifacts.is_empty(), |this| {
                        this.child(div().text_sm().text_color(color(MUTED)).child(
                            if job.status == JobStatus::Succeeded {
                                "No artifacts were produced. Write files to /work/artifacts/ in your job."
                            } else {
                                "Artifacts become available after a supported terminal job."
                            },
                        ))
                    })
                    .when_some(self.last_download.as_ref(), |this, receipt| {
                        this.child(div().pt_2().text_xs().text_color(color(ACCENT)).child(format!(
                            "Verified {} bytes · {}",
                            receipt.size,
                            receipt.path.display()
                        )))
                    }),
            )
    }

    fn render_dev_shell(&self, job: &JobRecord, cx: &mut Context<Self>) -> Div {
        let running = job.status == JobStatus::Running;
        let control_available = running && !job.cancel_requested;
        base_panel()
            .p_4()
            .gap_4()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(section_heading("Dedicated dev shell", IconName::Terminal))
                    .child(
                        Button::new("dev-shell-open")
                            .primary()
                            .icon(IconName::Terminal)
                            .label("Open / reconnect")
                            .disabled(!control_available)
                            .on_click(cx.listener(|this, _, _, cx| this.open_dev_shell_terminal(cx))),
                    ),
            )
            .child(div().text_sm().text_color(color(MUTED)).child(
                "Each launch creates a new short-lived Ed25519 key and one-time SSH grant. Reconnecting enters your existing container; it does not create another job.",
            ))
            .child(
                div()
                    .flex()
                    .gap_6()
                    .child(key_value("Authorized through", &format_timestamp(job.deadline_at_ms)))
                    .child(key_value("Absolute lease limit", &format_timestamp(job.lease_limit_at_ms))),
            )
            .when(control_available, |this| {
                this.child(
                    div()
                        .flex()
                        .items_end()
                        .gap_3()
                        .child(div().w(px(250.)).child(form_field(
                            "Remaining authorization",
                            "Seconds from the server's acknowledgement, capped by the absolute lease limit",
                            Input::new(&self.inputs.lease_seconds),
                        )))
                        .child(
                            Button::new("dev-shell-lease")
                                .outline()
                                .icon(IconName::Clock)
                                .label("Set remaining lease")
                                .disabled(self.lease_inflight)
                                .loading(self.lease_inflight)
                                .on_click(cx.listener(|this, _, _, cx| this.update_selected_lease(cx))),
                        ),
                )
            })
            .when(running && job.cancel_requested, |this| {
                this.child(div().text_sm().text_color(color(MUTED)).child(
                    "Cancellation is recorded and waiting for the terminal node response. New SSH grants and lease changes are unavailable.",
                ))
            })
            .when(!running && !job.status.is_terminal(), |this| {
                this.child(div().text_sm().text_color(color(MUTED)).child(
                    "The Open / reconnect control becomes available after the container reaches RUNNING.",
                ))
            })
    }

    fn render_billing(&self, job: &JobRecord, cx: &mut Context<Self>) -> Div {
        let billing = self
            .billing
            .as_ref()
            .filter(|_| self.billing_job_id == job.job_id);
        base_panel()
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(section_heading("Usage & billing", IconName::ListTodo))
                    .child(
                        Button::new("billing-refresh")
                            .outline()
                            .icon(IconName::RefreshCw)
                            .label("Refresh billing")
                            .disabled(self.billing_loading)
                            .loading(self.billing_loading)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.billing_job_id.clear();
                                this.refresh_billing(cx);
                            })),
                    ),
            )
            .when_some(self.billing_error.as_ref(), |this, error| {
                this.child(div().p_3().rounded_md().bg(color(0x321c29)).text_sm().text_color(color(RED)).child(error.clone()))
            })
            .when_some(billing, |this, billing| {
                this.child(
                    div()
                        .flex()
                        .gap_6()
                        .items_start()
                        .child(key_value("Record", &billing.record_type.replace('_', " ").to_uppercase()))
                        .child(key_value("Billable time", &format!("{} ms", billing.billable_runtime_ms)))
                        .child(key_value("Unit price snapshot", &format!("{} {} micro-units / hour", billing.unit_price_micros_per_hour, billing.currency)))
                        .child(key_value("Amount", &format_micros(billing.estimated_cost_micros, &billing.currency))),
                )
                .child(
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(color(BACKGROUND))
                        .font_family(Theme::global(cx).mono_font_family.clone())
                        .text_xs()
                        .text_color(color(MUTED))
                        .child("cost = ceil(billable_runtime_ms * unit_price_micros_per_hour / 3600000)"),
                )
                .child(div().text_xs().text_color(color(MUTED)).child(format!(
                    "Started {} · billed through {} · locally rechecked integer arithmetic; live amounts are estimates until a terminal ledger exists.",
                    format_timestamp(billing.started_at_ms),
                    format_timestamp(billing.billed_through_ms),
                )))
                .when(billing.record_type == "terminal_provisional", |this| {
                    this.child(div().p_3().rounded_md().bg(color(0x302a18)).text_sm().text_color(color(YELLOW)).child(
                        "The job is terminal, but its durable ledger is still being reconciled. This verified provisional amount is not final; read-only refresh continues automatically.",
                    ))
                })
                .when(!billing.lease_changes.is_empty(), |this| {
                    this.child(div().text_xs().font_semibold().text_color(color(MUTED)).child("RECENT LEASE AUDIT"))
                        .children(billing.lease_changes.iter().rev().take(8).map(|change| {
                            div().text_xs().text_color(color(MUTED)).child(format!(
                                "{} · {} · {} → {}",
                                format_timestamp(change.changed_at_ms),
                                change.action,
                                format_timestamp(change.previous_deadline_at_ms),
                                format_timestamp(change.new_deadline_at_ms),
                            ))
                        }))
                })
            })
            .when(billing.is_none() && !self.billing_loading, |this| {
                this.child(div().text_sm().text_color(color(MUTED)).child(
                    "No verified billing response is loaded for this job.",
                ))
            })
            .child(div().text_xs().text_color(color(MUTED)).child(
                "Read only: price, runtime and ledger values come from the dispatch snapshot and Manager. Clients cannot modify them.",
            ))
    }

    fn render_submit(&self, cx: &mut Context<Self>) -> impl IntoElement {
        scroll_page("submit-scroll")
            .child(page_heading("Create a workload", "Submit a local UTF-8 script through the authenticated Manager API.", "NEW JOB"))
            .child(div().flex().gap_4().mt_5().items_start()
                .child(base_panel().flex_1().min_w_0().p_5().gap_5()
                    .child(section_heading("Workload definition", IconName::FileCode))
                    .child(form_field("Script file", "A local executable script, mounted into the job", div().flex().gap_2()
                        .child(div().flex_1().child(Input::new(&self.inputs.script)))
                        .child(Button::new("browse-script").outline().icon(IconName::FolderOpen).label("Browse").disabled(self.picking_file)
                            .on_click(cx.listener(|this, _, _, cx| this.browse_script(cx))))))
                    .child(form_field("Container image", "Prefer a fully qualified, digest-pinned reference", Input::new(&self.inputs.image)))
                    .child(div().flex().gap_4()
                        .child(div().flex_1().child(form_field("GPU count", "1–8 devices", Input::new(&self.inputs.gpu_count))))
                        .child(div().flex_1().child(form_field("Minimum VRAM", "Mebibytes per job", Input::new(&self.inputs.memory)))))
                    .child(div().flex().gap_4()
                        .child(div().flex_1().child(form_field("Runtime timeout", "Seconds · maximum 86400", Input::new(&self.inputs.runtime))))
                        .child(div().flex_1().child(form_field("Queue timeout", "Seconds · unassigned work only", Input::new(&self.inputs.queue)))))
                    .child(form_field("Maximum price", "Integer micro-units per hour · 0 means no paid offer", Input::new(&self.inputs.price)))
                    .child(div().flex().gap_4()
                        .child(div().flex_1().child(form_field("GPU model", "Optional exact model filter", Input::new(&self.inputs.model))))
                        .child(div().w(px(230.)).child(form_field("Scheduling filters", "Click either value to cycle available options", div().flex().flex_col().gap_2()
                            .child(Button::new("vendor-cycle").outline().w_full().justify_between().label(format!("Vendor · {}", ["Any", "AMD", "NVIDIA"][self.vendor_index]))
                                .on_click(cx.listener(|this, _, _, cx| this.cycle_vendor(cx))))
                            .child(Button::new("target-cycle").outline().w_full().justify_between().label(format!("Node · {}", self.target_label()))
                                .on_click(cx.listener(|this, _, _, cx| this.cycle_target(cx)))))))),
                )
                .child(base_panel().w(px(300.)).flex_shrink_0().p_5().gap_4()
                    .child(section_heading("Ready to dispatch", IconName::Send))
                    .child(key_value("Vendor", ["Any", "AMD", "NVIDIA"][self.vendor_index]))
                    .child(key_value("Target", &self.target_label()))
                    .child(key_value("Output", "/work/artifacts/"))
                    .child(div().h(px(1.)).bg(color(BORDER)))
                    .child(div().text_sm().text_color(color(MUTED)).child("The Manager performs final schema and scheduling checks. A network failure never causes an automatic job retry."))
                    .child(Button::new("submit-job").primary().w_full().h(px(44.)).icon(IconName::Play).label("Submit job")
                        .disabled(self.submit_inflight).loading(self.submit_inflight)
                        .on_click(cx.listener(|this, _, _, cx| this.submit_job(cx))))
                    .child(Button::new("submit-dev-shell").outline().w_full().h(px(44.)).icon(IconName::Terminal).label("Create dev shell")
                        .disabled(self.submit_inflight).loading(self.submit_inflight)
                        .on_click(cx.listener(|this, _, _, cx| this.submit_dev_shell(cx))))
                    .child(div().text_xs().text_color(color(MUTED)).child("Dev shell creation ignores the local script and uses Runtime timeout as the initial lease. Open or reconnect it from Jobs after it reaches RUNNING."))
                    .child(div().text_xs().text_color(color(MUTED)).child("Trusted private-cluster workloads are not a sandbox for hostile native GPU code."))),
            )
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        scroll_page("settings-scroll")
            .child(page_heading("Connection & identity", "The desktop app manages the same XDG client configuration as the BGFM CLI.", "SETTINGS"))
            .child(div().flex().gap_4().mt_5().items_start()
                .child(base_panel().flex_1().min_w_0().p_5().gap_5()
                    .child(section_heading("Manager connection", IconName::Link))
                    .child(form_field("Manager URL", "HTTP(S) origin only; paths, URL credentials and queries are rejected", Input::new(&self.inputs.manager_url)
                        .content_type(InputContentType::Url)))
                    .child(form_field("User token", "Masked on screen. Leave blank to keep the currently saved token.", Input::new(&self.inputs.token)
                        .content_type(InputContentType::Password).mask_toggle()))
                    .child(div().flex().items_center().gap_3()
                        .child(Button::new("save-connection").primary().icon(IconName::Check).label("Save & connect")
                            .on_click(cx.listener(|this, _, window, cx| this.save_connection(window, cx))))
                        .child(Button::new("logout").danger().outline().icon(IconName::LogOut).label("Sign out")
                            .disabled(self.config.token.is_empty())
                            .on_click(cx.listener(|this, _, window, cx| this.confirm_logout(window, cx)))))
                    .child(div().text_xs().text_color(color(MUTED)).child("Tokens are saved with 0600 permissions in a 0700 directory on Unix. They are never rendered in the connection summary or copied into jobs.")))
                .child(base_panel().w(px(330.)).flex_shrink_0().p_5().gap_4()
                    .child(section_heading("Managed dotfile", IconName::FolderLock))
                    .child(div().text_xs().text_color(color(MUTED)).child("ACTIVE CONFIGURATION"))
                    .child(div().p_3().rounded_md().bg(color(BACKGROUND)).font_family(Theme::global(cx).mono_font_family.clone()).text_sm().child(self.config_display_path.clone()))
                    .child(key_value("Schema", "version 1"))
                    .child(key_value("Saved identity", if self.config.token.is_empty() { "Not configured" } else { "Configured · hidden" }))
                    .child(div().h(px(1.)).bg(color(BORDER)))
                    .child(div().text_sm().text_color(color(MUTED)).child("The GUI connects directly to your Manager. It does not embed Node credentials, join tokens, or modify server configuration."))),
            )
    }
}

fn form_field(label: &str, hint: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().text_sm().font_semibold().child(label.to_string()))
        .child(control)
        .child(div().text_xs().text_color(color(MUTED)).child(hint.to_string()))
}

fn page_heading(title: &str, description: &str, eyebrow: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_semibold()
                .text_color(color(ACCENT))
                .child(eyebrow.to_string()),
        )
        .child(
            div()
                .text_2xl()
                .font_bold()
                .text_color(color(TEXT))
                .child(title.to_string()),
        )
        .child(
            div()
                .text_sm()
                .text_color(color(MUTED))
                .child(description.to_string()),
        )
}

fn section_heading(title: &str, icon: IconName) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(gpui_kit::component::Icon::new(icon).text_color(color(MUTED)))
        .child(div().text_base().font_semibold().child(title.to_string()))
}

fn scroll_page(id: impl Into<ElementId>) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_y_scroll()
        .p_6()
        .pb_8()
}

fn metric_card(
    _id: &'static str,
    title: &str,
    value: usize,
    detail: &str,
    icon: IconName,
    accent: u32,
) -> Div {
    base_panel()
        .flex_1()
        .p_4()
        .gap_3()
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(div().text_sm().text_color(color(MUTED)).child(title.to_string()))
                .child(gpui_kit::component::Icon::new(icon).text_color(color(accent))),
        )
        .child(div().text_3xl().font_bold().child(value.to_string()))
        .child(div().text_xs().text_color(color(MUTED)).child(detail.to_string()))
}

fn key_value(label: &str, value: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(div().text_xs().text_color(color(MUTED)).child(label.to_string()))
        .child(div().text_sm().child(value.to_string()))
}

fn compact_job_row(job: &JobRecord, cx: &Context<DesktopApp>) -> impl IntoElement {
    let id = job.job_id.clone();
    let node = if job.node_id.is_empty() {
        "Awaiting allocation".into()
    } else {
        job.node_id.clone()
    };
    clickable_row(ElementId::Name(format!("overview-{}", job.job_id).into()))
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(color(BORDER))
        .hover(|this| this.bg(color(SURFACE_RAISED)))
        .on_click(cx.listener(move |this, _, _, cx| this.select_job(id.clone(), cx)))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .truncate()
                                .child(job.job_id.clone()),
                        )
                        .child(div().text_xs().text_color(color(MUTED)).child(node)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(status_pill(job.status))
                        .child(
                            div()
                                .text_xs()
                                .text_color(color(MUTED))
                                .w(px(75.))
                                .child(format_timestamp(job.created_at_ms)),
                        ),
                ),
        )
}

fn job_list_row(job: &JobRecord, selected: bool, cx: &Context<DesktopApp>) -> impl IntoElement {
    let id = job.job_id.clone();
    clickable_row(ElementId::Name(format!("job-{}", job.job_id).into()))
        .w_full()
        .p_4()
        .gap_2()
        .border_b_1()
        .border_color(color(BORDER))
        .when(selected, |this| {
            this.bg(color(SURFACE_RAISED))
                .border_l_2()
                .border_color(color(ACCENT))
        })
        .hover(|this| this.bg(color(SURFACE_RAISED)))
        .on_click(cx.listener(move |this, _, _, cx| this.select_job(id.clone(), cx)))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_semibold()
                        .truncate()
                        .child(job.job_id.clone()),
                )
                .child(status_pill(job.status)),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(color(MUTED))
                .child(if job.node_id.is_empty() {
                    "Awaiting allocation".into()
                } else {
                    job.node_id.clone()
                })
                .child(format_runtime(job.runtime_ms)),
        )
}

fn clickable_row(id: impl Into<ElementId>) -> gpui_kit::Stateful<Div> {
    div().id(id).flex().flex_col().cursor_pointer()
}

fn empty_state(title: &str, message: &str, icon: IconName) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .p_8()
        .child(gpui_kit::component::Icon::new(icon).text_color(color(MUTED)))
        .child(div().text_base().font_semibold().child(title.to_string()))
        .child(
            div()
                .text_sm()
                .text_center()
                .text_color(color(MUTED))
                .child(message.to_string()),
        )
}

fn status_pill(status: JobStatus) -> Div {
    let (foreground, background) = match status {
        JobStatus::Succeeded => (ACCENT, 0x14392f),
        JobStatus::Running | JobStatus::Dispatching => (BLUE, 0x172d49),
        JobStatus::Queued => (YELLOW, 0x382f1c),
        JobStatus::Failed | JobStatus::TimedOut | JobStatus::Lost => (RED, 0x3a202b),
        JobStatus::Canceled | JobStatus::Unknown => (MUTED, 0x26303c),
    };
    div()
        .px_2()
        .py_1()
        .rounded_full()
        .bg(color(background))
        .text_xs()
        .font_semibold()
        .text_color(color(foreground))
        .child(status.label())
}

fn node_card(node: &NodeRecord, cx: &Context<DesktopApp>) -> impl IntoElement {
    let eligible = node.online && !node.draining;
    let devices = node.devices.clone();
    let target = node.node_id.clone();
    base_panel()
        .mt_4()
        .p_5()
        .gap_4()
        .child(
            div()
                .flex()
                .justify_between()
                .items_start()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(div().text_lg().font_semibold().child(node.name.clone()))
                                .child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .rounded_full()
                                        .bg(color(if eligible { 0x14392f } else { 0x3a202b }))
                                        .text_xs()
                                        .text_color(color(if eligible { ACCENT } else { RED }))
                                        .child(if eligible { "ELIGIBLE" } else { "UNAVAILABLE" }),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(color(MUTED))
                                .child(format!("{} · owner {}", node.node_id, node.owner_id)),
                        ),
                )
                .child(
                    Button::new(ElementId::Name(format!("target-node-{}", node.node_id).into()))
                        .outline()
                        .icon(IconName::Play)
                        .label("Run here")
                        .disabled(!eligible)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(index) = this.nodes.iter().position(|node| node.node_id == target) {
                                this.target_node_index = index + 1;
                            }
                            this.navigate(Page::Submit, cx);
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .gap_6()
                .child(key_value(
                    "Advertised VRAM",
                    &format!(
                        "{} MiB",
                        node.devices.iter().map(|device| device.memory_mb).sum::<u64>()
                    ),
                ))
                .child(key_value(
                    "Price",
                    &format!(
                        "{} {} micro-units / hour",
                        node.price_micros_per_hour, node.currency
                    ),
                ))
                .child(key_value("Heartbeat", &format_timestamp(node.last_heartbeat_ms)))
                .child(key_value(
                    "Dev shell",
                    &node.dev_shell.as_ref().map_or_else(
                        || "Not advertised".into(),
                        |shell| format!("SSH · up to {} s", shell.max_session_seconds),
                    ),
                )),
        )
        .children(devices.into_iter().map(gpu_card))
}

fn gpu_card(device: GpuDevice) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .p_3()
        .rounded_md()
        .bg(color(SURFACE_RAISED))
        .border_1()
        .border_color(color(BORDER))
        .child(gpui_kit::component::Icon::new(IconName::Cpu).text_color(color(ACCENT)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .child(format!("{} · {}", device.id, device.model)),
                )
                .child(div().text_xs().text_color(color(MUTED)).child(format!(
                    "{} · {} MiB{}",
                    device.vendor,
                    device.memory_mb,
                    if device.render_node.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", device.render_node)
                    }
                ))),
        )
}

fn artifact_row(
    artifact: &Artifact,
    selected: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    Button::new(ElementId::Name(format!("artifact-{}", artifact.name).into()))
        .outline()
        .justify_between()
        .w_full()
        .selected(selected)
        .icon(IconName::FileCheck)
        .label(format!("{} · {} bytes", artifact.name, artifact.size))
        .tooltip(format!("SHA-256 {}", artifact.sha256))
        .on_click(on_click)
}

fn format_timestamp(milliseconds: i64) -> String {
    if milliseconds <= 0 {
        return "—".into();
    }
    Timestamp::from_millisecond(milliseconds)
        .map(|timestamp| {
            let zoned: ZonedDateTime = timestamp.to_zoned_datetime(jiff::tz::TimeZone::system());
            strtime::format("%Y-%m-%d %H:%M:%S", &zoned).unwrap_or_else(|_| zoned.to_string())
        })
        .unwrap_or_else(|_| milliseconds.to_string())
}

fn format_runtime(milliseconds: i64) -> String {
    if milliseconds <= 0 {
        return "—".into();
    }
    if milliseconds < 1000 {
        format!("{milliseconds} ms")
    } else {
        format!("{:.1} s", milliseconds as f64 / 1000.0)
    }
}

fn format_micros(micros: i64, currency: &str) -> String {
    let major = micros / 1_000_000;
    let minor = micros.abs() % 1_000_000;
    format!("{major}.{minor:06} {currency}")
}

impl Render for DesktopApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_shell(window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_is_bounded_for_invalid_timestamps() {
        assert_eq!(format_timestamp(0), "—");
        assert_eq!(format_timestamp(-1), "—");
        assert_eq!(format_runtime(1300), "1.3 s");
    }
}
