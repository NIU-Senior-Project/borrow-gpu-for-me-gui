use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::{
    api::{ClientError, DownloadReceipt, ManagerClient},
    config::{ClientConfig, config_path},
    model::{Artifact, BillingRecord, JobRecord, JobSpec, JobStatus, LogChunk, NodeRecord},
};
use gpui_kit::component::{WindowExt as _, button::ButtonVariant, input::InputState};
use gpui_kit::{Context, Entity, Task, Window, prelude::*};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Overview,
    Jobs,
    Nodes,
    Submit,
    Settings,
}

pub struct FormInputs {
    pub script: Entity<InputState>,
    pub image: Entity<InputState>,
    pub gpu_count: Entity<InputState>,
    pub memory: Entity<InputState>,
    pub runtime: Entity<InputState>,
    pub queue: Entity<InputState>,
    pub price: Entity<InputState>,
    pub model: Entity<InputState>,
    pub lease_seconds: Entity<InputState>,
    pub manager_url: Entity<InputState>,
    pub token: Entity<InputState>,
}

pub struct DesktopApp {
    pub page: Page,
    pub config: ClientConfig,
    pub config_display_path: String,
    pub client: Option<ManagerClient>,
    pub nodes: Vec<NodeRecord>,
    pub jobs: Vec<JobRecord>,
    pub selected_job: Option<JobRecord>,
    pub logs: String,
    pub log_job_id: String,
    pub log_cursor: u64,
    pub logs_terminal: bool,
    pub logs_loading: bool,
    logs_loading_request: (u64, String),
    pub logs_error: Option<String>,
    pub artifacts: Vec<Artifact>,
    pub artifacts_job_id: String,
    pub artifacts_loading: bool,
    artifacts_loading_request: (u64, String),
    pub artifacts_error: Option<String>,
    pub selected_artifact: usize,
    pub billing: Option<BillingRecord>,
    pub billing_job_id: String,
    pub billing_loading: bool,
    billing_loading_request: (u64, String),
    pub billing_error: Option<String>,
    pub inputs: FormInputs,
    pub vendor_index: usize,
    pub target_node_index: usize,
    pub connected: bool,
    pub last_sync: Option<SystemTime>,
    pub refreshing: bool,
    pub submit_inflight: bool,
    pub connecting: bool,
    pub cancel_inflight: bool,
    pub lease_inflight: bool,
    pub download_inflight: bool,
    pub picking_file: bool,
    pub status: String,
    // Submission/action errors must survive the subsequent GET-only refresh.
    pub last_error: Option<String>,
    pub refresh_error: Option<String>,
    pub last_download: Option<DownloadReceipt>,
    last_submission: Option<(String, JobSpec, bool)>,
    connection_generation: u64,
    selection_generation: u64,
    ticks: u64,
    _ticker: Task<()>,
}

impl DesktopApp {
    pub fn new(loaded: Result<ClientConfig, String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (config, startup_error) = match loaded {
            Ok(config) => (config, None),
            Err(error) => (ClientConfig::default(), Some(error)),
        };
        let manager_url = config.manager_url.clone();
        let inputs = FormInputs {
            script: input(window, cx, "", "/absolute/path/to/job.sh"),
            image: input(window, cx, "", "registry/repo@sha256:…"),
            gpu_count: input(window, cx, "1", "1"),
            memory: input(window, cx, "1024", "MiB"),
            runtime: input(window, cx, "300", "seconds"),
            queue: input(window, cx, "300", "seconds"),
            price: input(window, cx, "0", "micro-units / hour"),
            model: input(window, cx, "", "Any GPU model"),
            lease_seconds: input(window, cx, "1800", "remaining seconds"),
            manager_url: input(window, cx, &manager_url, "https://manager.example"),
            token: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Paste your user token")
                    .masked(true)
            }),
        };
        let client = if config.token.is_empty() {
            None
        } else {
            match ManagerClient::new(&config) {
                Ok(client) => Some(client),
                Err(error) => {
                    return Self::with_client_error(
                        config,
                        inputs,
                        error.to_string(),
                        startup_error,
                        window,
                        cx,
                    );
                }
            }
        };
        let config_display_path = config_path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|error| error);
        let has_client = client.is_some();
        let mut app = Self {
            page: if has_client {
                Page::Overview
            } else {
                Page::Settings
            },
            config,
            config_display_path,
            client,
            nodes: Vec::new(),
            jobs: Vec::new(),
            selected_job: None,
            logs: String::new(),
            log_job_id: String::new(),
            log_cursor: 0,
            logs_terminal: false,
            logs_loading: false,
            logs_loading_request: (0, String::new()),
            logs_error: None,
            artifacts: Vec::new(),
            artifacts_job_id: String::new(),
            artifacts_loading: false,
            artifacts_loading_request: (0, String::new()),
            artifacts_error: None,
            selected_artifact: 0,
            billing: None,
            billing_job_id: String::new(),
            billing_loading: false,
            billing_loading_request: (0, String::new()),
            billing_error: None,
            inputs,
            vendor_index: 0,
            target_node_index: 0,
            connected: false,
            last_sync: None,
            refreshing: false,
            submit_inflight: false,
            connecting: false,
            cancel_inflight: false,
            lease_inflight: false,
            download_inflight: false,
            picking_file: false,
            status: if has_client {
                "Connecting through your saved BGFM identity…".into()
            } else {
                "Sign in to connect to a GPU cluster".into()
            },
            last_error: startup_error,
            refresh_error: None,
            last_download: None,
            last_submission: None,
            connection_generation: 0,
            selection_generation: 0,
            ticks: 0,
            _ticker: cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(700)).await;
                    if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                        break;
                    }
                }
            }),
        };
        if has_client {
            app.refresh(cx);
        }
        app
    }

    fn with_client_error(
        config: ClientConfig,
        inputs: FormInputs,
        client_error: String,
        startup_error: Option<String>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(700)).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            page: Page::Settings,
            config_display_path: config_path()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|error| error),
            config,
            client: None,
            inputs,
            logs: String::new(),
            log_job_id: String::new(),
            log_cursor: 0,
            logs_terminal: false,
            logs_loading: false,
            logs_loading_request: (0, String::new()),
            logs_error: None,
            artifacts: Vec::new(),
            artifacts_job_id: String::new(),
            artifacts_loading: false,
            artifacts_loading_request: (0, String::new()),
            artifacts_error: None,
            selected_artifact: 0,
            billing: None,
            billing_job_id: String::new(),
            billing_loading: false,
            billing_loading_request: (0, String::new()),
            billing_error: None,
            nodes: Vec::new(),
            jobs: Vec::new(),
            selected_job: None,
            vendor_index: 0,
            target_node_index: 0,
            connected: false,
            last_sync: None,
            refreshing: false,
            submit_inflight: false,
            connecting: false,
            cancel_inflight: false,
            lease_inflight: false,
            download_inflight: false,
            picking_file: false,
            status: "Fix the saved connection settings".into(),
            last_error: Some(
                startup_error.map_or(client_error.clone(), |error| format!("{error}\n{client_error}")),
            ),
            refresh_error: None,
            last_download: None,
            last_submission: None,
            connection_generation: 0,
            selection_generation: 0,
            ticks: 0,
            _ticker: ticker,
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.client.is_none() {
            return;
        }
        self.ticks = self.ticks.wrapping_add(1);
        if self.page == Page::Jobs && self.selected_job.is_some() {
            self.refresh_logs(cx);
            self.refresh_artifacts(cx);
            self.refresh_billing(cx);
        }
        if self.ticks % 6 == 0 {
            self.refresh(cx);
        }
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        if page == Page::Jobs {
            self.refresh_logs(cx);
            self.refresh_artifacts(cx);
            self.refresh_billing(cx);
        }
        cx.notify();
    }

    fn background<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> Result<T, ClientError> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, ClientError>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let generation = self.connection_generation;
        let operation = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = operation.await;
            let _ = this.update_in(cx, |this, window, cx| {
                // A response from a previous Manager identity must never
                // populate or mutate the newly connected session.
                if this.connection_generation == generation {
                    done(this, result, window, cx);
                }
            });
        })
        .detach();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else { return };
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        self.background(
            cx,
            move || client.snapshot(),
            |this, result, _, cx| {
                this.refreshing = false;
                match result {
                    Ok((mut nodes, mut jobs)) => {
                        nodes.sort_by(|left, right| left.name.cmp(&right.name));
                        jobs.sort_by_key(|job| std::cmp::Reverse(job.created_at_ms));
                        this.nodes = nodes;
                        this.jobs = jobs;
                        this.connected = true;
                        this.last_sync = Some(SystemTime::now());
                        this.refresh_error = None;
                        this.status = format!(
                            "{} online · {} visible job{}",
                            this.nodes.iter().filter(|node| node.online).count(),
                            this.jobs.len(),
                            if this.jobs.len() == 1 { "" } else { "s" }
                        );
                        let selected_id = this.selected_job.as_ref().map(|job| job.job_id.clone());
                        this.selected_job = selected_id
                            .as_ref()
                            .and_then(|id| this.jobs.iter().find(|job| &job.job_id == id).cloned())
                            .or_else(|| this.jobs.first().cloned());
                        this.refresh_artifacts(cx);
                    }
                    Err(error) => {
                        this.connected = false;
                        this.refresh_error = Some(error.to_string());
                        this.status = "Manager unavailable · automatic read-only refresh continues".into();
                    }
                }
                cx.notify();
            },
        );
    }

    pub fn select_job(&mut self, job_id: String, cx: &mut Context<Self>) {
        let Some(job) = self.jobs.iter().find(|job| job.job_id == job_id).cloned() else {
            return;
        };
        self.selected_job = Some(job);
        self.selection_generation = self.selection_generation.wrapping_add(1);
        self.page = Page::Jobs;
        self.logs.clear();
        self.log_job_id.clear();
        self.log_cursor = 0;
        self.logs_terminal = false;
        self.logs_error = None;
        self.artifacts.clear();
        self.artifacts_job_id.clear();
        self.artifacts_error = None;
        self.selected_artifact = 0;
        self.billing = None;
        self.billing_job_id.clear();
        self.billing_error = None;
        self.last_download = None;
        self.refresh_logs(cx);
        self.refresh_artifacts(cx);
        self.refresh_billing(cx);
        cx.notify();
    }

    pub fn refresh_logs(&mut self, cx: &mut Context<Self>) {
        if self.logs_loading || self.logs_terminal {
            return;
        }
        let Some(job) = self.selected_job.as_ref() else {
            return;
        };
        let Some(client) = self.client.clone() else { return };
        let job_id = job.job_id.clone();
        let cursor = if self.log_job_id == job_id {
            self.log_cursor
        } else {
            0
        };
        let selection_generation = self.selection_generation;
        self.logs_loading = true;
        self.logs_loading_request = (selection_generation, job_id.clone());
        self.background(
            cx,
            {
                let job_id = job_id.clone();
                move || client.logs(&job_id, cursor)
            },
            move |this, result, _, cx| {
                if this.logs_loading_request.0 != selection_generation
                    || this.logs_loading_request.1 != job_id
                {
                    return;
                }
                this.logs_loading_request = (0, String::new());
                this.logs_loading = false;
                if this.selection_generation != selection_generation
                    || this.selected_job.as_ref().map(|job| job.job_id.as_str()) != Some(job_id.as_str())
                {
                    this.refresh_logs(cx);
                    cx.notify();
                    return;
                }
                match result {
                    Ok(LogChunk {
                        cursor: received_cursor,
                        next_cursor,
                        data,
                        terminal,
                    }) => {
                        if received_cursor != cursor
                            || next_cursor < cursor
                            || cursor.checked_add(data.len() as u64) != Some(next_cursor)
                        {
                            this.logs_error =
                                Some("Manager returned an inconsistent incremental log cursor".into());
                        } else {
                            if this.log_job_id != job_id {
                                this.logs.clear();
                                this.log_job_id = job_id;
                            }
                            this.logs.push_str(&data);
                            this.log_cursor = next_cursor;
                            this.logs_error = None;
                            this.logs_terminal = terminal && (next_cursor == cursor || data.len() < 65_536);
                        }
                    }
                    Err(error) => this.logs_error = Some(error.to_string()),
                }
                cx.notify();
            },
        );
    }

    pub fn refresh_artifacts(&mut self, cx: &mut Context<Self>) {
        if self.artifacts_loading {
            return;
        }
        let Some(job) = self.selected_job.as_ref() else {
            return;
        };
        if !job.status.is_terminal() {
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let job_id = job.job_id.clone();
        if self.artifacts_job_id == job_id {
            return;
        }
        let selection_generation = self.selection_generation;
        self.artifacts_loading = true;
        self.artifacts_loading_request = (selection_generation, job_id.clone());
        self.artifacts_error = None;
        self.background(
            cx,
            {
                let job_id = job_id.clone();
                move || client.artifacts(&job_id)
            },
            move |this, result, _, cx| {
                if this.artifacts_loading_request.0 != selection_generation
                    || this.artifacts_loading_request.1 != job_id
                {
                    return;
                }
                this.artifacts_loading_request = (0, String::new());
                this.artifacts_loading = false;
                if this.selection_generation != selection_generation
                    || this.selected_job.as_ref().map(|job| job.job_id.as_str()) != Some(job_id.as_str())
                {
                    // Do not apply an old selection's response. GET-only
                    // recovery is safe and starts only for the current job.
                    this.refresh_artifacts(cx);
                    cx.notify();
                    return;
                }
                match result {
                    Ok(artifacts) => {
                        this.artifacts = artifacts;
                        this.artifacts_job_id = job_id;
                        this.artifacts_error = None;
                        this.selected_artifact =
                            this.selected_artifact.min(this.artifacts.len().saturating_sub(1));
                    }
                    Err(error) => this.artifacts_error = Some(error.to_string()),
                }
                cx.notify();
            },
        );
    }

    pub fn refresh_billing(&mut self, cx: &mut Context<Self>) {
        if self.billing_loading {
            return;
        }
        let Some(job) = self.selected_job.as_ref() else {
            return;
        };
        if self.billing_job_id == job.job_id
            && self
                .billing
                .as_ref()
                .is_some_and(|billing| billing_is_final(billing, job.status))
        {
            return;
        }
        let Some(client) = self.client.clone() else { return };
        let job_id = job.job_id.clone();
        let selection_generation = self.selection_generation;
        self.billing_loading = true;
        self.billing_loading_request = (selection_generation, job_id.clone());
        self.background(
            cx,
            {
                let job_id = job_id.clone();
                move || client.billing(&job_id)
            },
            move |this, result, _, cx| {
                if this.billing_loading_request.0 != selection_generation
                    || this.billing_loading_request.1 != job_id
                {
                    return;
                }
                this.billing_loading_request = (0, String::new());
                this.billing_loading = false;
                if this.selection_generation != selection_generation
                    || this.selected_job.as_ref().map(|job| job.job_id.as_str()) != Some(job_id.as_str())
                {
                    this.refresh_billing(cx);
                    cx.notify();
                    return;
                }
                match result {
                    Ok(billing) => {
                        if let Err(error) = verify_billing(&billing, &job_id) {
                            this.billing_error = Some(error);
                        } else {
                            this.billing = Some(billing);
                            this.billing_job_id = job_id;
                            this.billing_error = None;
                        }
                    }
                    Err(error) => this.billing_error = Some(error.to_string()),
                }
                cx.notify();
            },
        );
    }

    pub fn browse_script(&mut self, cx: &mut Context<Self>) {
        if self.picking_file {
            return;
        }
        self.picking_file = true;
        self.background(
            cx,
            || {
                Ok(rfd::FileDialog::new()
                    .set_title("Choose a BGFM job script")
                    .pick_file())
            },
            |this, result, window, cx| {
                this.picking_file = false;
                match result {
                    Ok(Some(path)) => {
                        let value = path.display().to_string();
                        this.inputs
                            .script
                            .update(cx, |input, cx| input.set_value(value, window, cx));
                        this.status = "Script selected".into();
                    }
                    Ok(None) => {}
                    Err(error) => this.last_error = Some(error.to_string()),
                }
                cx.notify();
            },
        );
    }

    pub fn cycle_vendor(&mut self, cx: &mut Context<Self>) {
        self.vendor_index = (self.vendor_index + 1) % 3;
        cx.notify();
    }

    pub fn cycle_target(&mut self, cx: &mut Context<Self>) {
        self.target_node_index = (self.target_node_index + 1) % (self.nodes.len() + 1);
        cx.notify();
    }

    pub fn submit_job(&mut self, cx: &mut Context<Self>) {
        self.submit(cx, false);
    }

    pub fn submit_dev_shell(&mut self, cx: &mut Context<Self>) {
        self.submit(cx, true);
    }

    fn submit(&mut self, cx: &mut Context<Self>, dev_shell: bool) {
        if self.submit_inflight {
            return;
        }
        let spec = match self.job_spec(cx, dev_shell) {
            Ok(spec) => spec,
            Err(error) => {
                self.last_error = Some(error);
                cx.notify();
                return;
            }
        };
        let Some(client) = self.client.clone() else {
            self.last_error = Some("Sign in before submitting a job".into());
            return;
        };
        let key = self
            .last_submission
            .as_ref()
            .filter(|(_, previous, previous_dev_shell)| previous == &spec && *previous_dev_shell == dev_shell)
            .map(|(key, _, _)| key.clone())
            .unwrap_or_else(|| format!("gui-{}", Uuid::new_v4().simple()));
        let request_spec = spec.clone();
        self.last_submission = Some((key.clone(), spec, dev_shell));
        self.submit_inflight = true;
        self.last_error = None;
        self.status = if dev_shell {
            "Creating one leased dev shell; no automatic retry will follow".into()
        } else {
            "Submitting one job; no automatic retry will follow".into()
        };
        self.background(
            cx,
            move || {
                if dev_shell {
                    client.create_dev_shell(&request_spec, &key)
                } else {
                    client.submit(&request_spec, &key)
                }
            },
            |this, result, _, cx| {
                this.submit_inflight = false;
                match result {
                    Ok(job) => {
                        this.last_submission = None;
                        this.status = format!("Accepted {}", job.job_id);
                        this.last_error = None;
                        this.select_job(job.job_id.clone(), cx);
                        this.refresh(cx);
                    }
                    Err(error) => {
                        this.last_error = Some(format!(
                            "{error}\nSubmission outcome may be unknown. The unchanged form keeps one idempotency key; no retry was sent automatically."
                        ));
                        this.status = "Submission not confirmed · inspect the job list".into();
                        this.refresh(cx);
                    }
                }
                cx.notify();
            },
        );
    }

    fn job_spec(&self, cx: &mut Context<Self>, dev_shell: bool) -> Result<JobSpec, String> {
        let script = if dev_shell {
            "while :; do sleep 3600; done\n".into()
        } else {
            let path_text = self.inputs.script.read(cx).value().trim().to_string();
            let path = expand_home(Path::new(&path_text))?;
            let metadata = fs::metadata(&path)
                .map_err(|error| format!("Cannot inspect script {}: {error}", path.display()))?;
            if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 262_144 {
                return Err("Script must be a file containing 1–262144 bytes".into());
            }
            let bytes =
                fs::read(&path).map_err(|error| format!("Cannot read script {}: {error}", path.display()))?;
            String::from_utf8(bytes).map_err(|_| "Job script must contain valid UTF-8".to_string())?
        };
        let value = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let integer = |input: &Entity<InputState>, label: &str| {
            value(input)
                .parse::<u64>()
                .map_err(|_| format!("{label} must be a non-negative integer"))
        };
        let target_node = if self.target_node_index == 0 {
            String::new()
        } else {
            self.nodes
                .get(self.target_node_index - 1)
                .map(|node| node.node_id.clone())
                .ok_or_else(|| "The selected target node is no longer available".to_string())?
        };
        let gpu_count = u32::try_from(integer(&self.inputs.gpu_count, "GPU count")?)
            .map_err(|_| "GPU count is outside the supported integer range".to_string())?;
        let price = i64::try_from(integer(&self.inputs.price, "Maximum price")?)
            .map_err(|_| "Maximum price is outside the supported integer range".to_string())?;
        let spec = JobSpec {
            image: value(&self.inputs.image),
            script,
            gpu_count,
            min_gpu_memory_mb: integer(&self.inputs.memory, "Minimum VRAM")?,
            gpu_vendor: ["", "AMD", "NVIDIA"][self.vendor_index].into(),
            gpu_model: value(&self.inputs.model),
            target_node,
            max_runtime_seconds: integer(&self.inputs.runtime, "Runtime timeout")?,
            queue_timeout_seconds: integer(&self.inputs.queue, "Queue timeout")?,
            max_price_micros_per_hour: price,
        };
        spec.validate()?;
        Ok(spec)
    }

    pub fn open_dev_shell_terminal(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.selected_job.as_ref() else {
            return;
        };
        if !job.dev_shell || job.status != JobStatus::Running || job.cancel_requested {
            self.last_error = Some(
                "Open a terminal only for a RUNNING dedicated dev shell that is not being canceled".into(),
            );
            cx.notify();
            return;
        }
        match crate::terminal::open_dev_shell(&job.job_id) {
            Ok(message) => {
                self.status = message;
                self.last_error = None;
            }
            Err(error) => self.last_error = Some(error),
        }
        cx.notify();
    }

    pub fn update_selected_lease(&mut self, cx: &mut Context<Self>) {
        if self.lease_inflight {
            return;
        }
        let (Some(job), Some(client)) = (self.selected_job.as_ref(), self.client.clone()) else {
            return;
        };
        if !job.dev_shell || job.status != JobStatus::Running || job.cancel_requested {
            self.last_error = Some(
                "Lease control requires a RUNNING dedicated dev shell that is not being canceled".into(),
            );
            cx.notify();
            return;
        }
        let seconds = match self.inputs.lease_seconds.read(cx).value().trim().parse::<u64>() {
            Ok(value) if (1..=86_400).contains(&value) => value,
            _ => {
                self.last_error = Some("Lease seconds must be between 1 and 86400".into());
                cx.notify();
                return;
            }
        };
        let job_id = job.job_id.clone();
        let selection_generation = self.selection_generation;
        self.lease_inflight = true;
        self.last_error = None;
        self.status = format!("Setting remaining authorization for {job_id}");
        self.background(
            cx,
            move || client.update_dev_lease(&job_id, seconds),
            move |this, result, _, cx| {
                this.lease_inflight = false;
                match result {
                    Ok(updated) => {
                        if this.selection_generation == selection_generation {
                            this.selected_job = Some(updated.clone());
                        }
                        if let Some(job) = this.jobs.iter_mut().find(|job| job.job_id == updated.job_id) {
                            *job = updated.clone();
                        }
                        this.status = format!("Lease confirmed through {}", updated.deadline_at_ms);
                        this.billing = None;
                        this.billing_job_id.clear();
                        this.refresh_billing(cx);
                        this.refresh(cx);
                    }
                    Err(error) => {
                        let uncertain = matches!(error, ClientError::Network(_));
                        this.last_error = Some(if uncertain {
                            format!("{error}\nLease outcome is unknown. Read-only refresh will reconcile it; no PATCH was retried automatically.")
                        } else {
                            error.to_string()
                        });
                        this.refresh(cx);
                        this.refresh_billing(cx);
                    }
                }
                cx.notify();
            },
        );
    }

    pub fn confirm_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.selected_job.as_ref() else {
            return;
        };
        if job.status.is_terminal() || self.cancel_inflight {
            return;
        }
        let entity = cx.entity().downgrade();
        let job_id = job.job_id.clone();
        let dev_shell = job.dev_shell;
        window.open_alert_dialog(cx, move |dialog, _, _| {
            dialog
                .ok_variant(ButtonVariant::Danger)
                .title(if dev_shell { "End this dev shell?" } else { "Cancel this GPU job?" })
                .description(if dev_shell {
                    format!("{job_id}\nThe container will be stopped, SSH grants revoked, and the GPU allocation released. Final billing will be available.")
                } else {
                    format!("{job_id}\nThe workload will be stopped. Its result may be incomplete.")
                })
                .show_cancel(true)
                .on_ok({
                    let entity = entity.clone();
                    move |_, _, cx| {
                        let _ = entity.update(cx, |this, cx| this.cancel_selected(cx));
                        true
                    }
                })
        });
    }

    fn cancel_selected(&mut self, cx: &mut Context<Self>) {
        let (Some(job), Some(client)) = (self.selected_job.as_ref(), self.client.clone()) else {
            return;
        };
        let job_id = job.job_id.clone();
        self.cancel_inflight = true;
        self.status = format!("Requesting cancellation for {job_id}");
        self.background(
            cx,
            move || client.cancel(&job_id),
            |this, result, _, cx| {
                this.cancel_inflight = false;
                match result {
                    Ok(job) => {
                        this.status = format!("Cancellation acknowledged: {}", job.status.label());
                        this.refresh(cx);
                    }
                    Err(error) => {
                        this.last_error = Some(error.to_string());
                        // CANCEL_NOT_CONFIRMED still persists cancellation
                        // intent. Re-read before offering new shell controls.
                        this.refresh(cx);
                    }
                }
                cx.notify();
            },
        );
    }

    pub fn download_selected(&mut self, cx: &mut Context<Self>) {
        if self.download_inflight {
            return;
        }
        let (Some(job), Some(artifact), Some(client)) = (
            self.selected_job.as_ref(),
            self.artifacts.get(self.selected_artifact),
            self.client.clone(),
        ) else {
            self.last_error = Some("Select a completed job and an artifact first".into());
            cx.notify();
            return;
        };
        self.download_inflight = true;
        let selection_generation = self.selection_generation;
        let job_id = job.job_id.clone();
        let artifact = artifact.clone();
        let filename = artifact.name.clone();
        self.background(
            cx,
            move || {
                let destination = rfd::FileDialog::new()
                    .set_title("Download a SHA-256 verified artifact")
                    .set_file_name(&filename)
                    .save_file();
                let Some(destination) = destination else {
                    return Ok(None);
                };
                client
                    .download_artifact(&job_id, &artifact, &destination)
                    .map(Some)
            },
            move |this, result, _, cx| {
                this.download_inflight = false;
                let selected_job_changed = this.selection_generation != selection_generation;
                match result {
                    Ok(Some(receipt)) => {
                        this.status = format!("Verified SHA-256 · {}", receipt.path.display());
                        if !selected_job_changed {
                            this.last_download = Some(receipt);
                        }
                        this.last_error = None;
                    }
                    Ok(None) => this.status = "Download canceled".into(),
                    Err(error) => this.last_error = Some(error.to_string()),
                }
                cx.notify();
            },
        );
    }

    pub fn save_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.connecting {
            return;
        }
        let manager_url = self
            .inputs
            .manager_url
            .read(cx)
            .value()
            .trim()
            .trim_end_matches('/')
            .to_string();
        let entered_token = self.inputs.token.read(cx).value().to_string();
        let token = if entered_token.is_empty() {
            self.config.token.clone()
        } else {
            entered_token
        };
        let config = ClientConfig {
            version: 1,
            manager_url,
            token,
        };
        let client = match ManagerClient::new(&config) {
            Ok(client) => client,
            Err(error) => {
                self.last_error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        if let Err(error) = config.save() {
            self.last_error = Some(error);
            cx.notify();
            return;
        }
        self.inputs.token.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        self.clear_manager_state();
        self.config = config;
        self.client = Some(client);
        self.last_error = None;
        self.status = "Saved private client configuration · connecting…".into();
        self.page = Page::Overview;
        self.refresh(cx);
        cx.notify();
    }

    pub fn confirm_logout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            dialog
                .ok_variant(ButtonVariant::Danger)
                .title("Sign out on this computer?")
                .description(
                    "The managed BGFM user token will be removed. Jobs and Manager data are not deleted.",
                )
                .show_cancel(true)
                .on_ok({
                    let entity = entity.clone();
                    move |_, _, cx| {
                        let _ = entity.update(cx, |this, cx| this.logout(cx));
                        true
                    }
                })
        });
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        match ClientConfig::logout() {
            Ok(_) => {
                self.clear_manager_state();
                self.client = None;
                self.config.token.clear();
                self.page = Page::Settings;
                self.status = "Signed out · local token removed".into();
                self.last_error = None;
            }
            Err(error) => self.last_error = Some(error.to_string()),
        }
        cx.notify();
    }

    pub fn target_label(&self) -> String {
        if self.target_node_index == 0 {
            "Any eligible node".into()
        } else {
            self.nodes
                .get(self.target_node_index - 1)
                .map(|node| node.name.clone())
                .unwrap_or_else(|| "Unavailable node".into())
        }
    }

    pub fn selected_cancelable(&self) -> bool {
        self.selected_job
            .as_ref()
            .is_some_and(|job| !job.status.is_terminal() && job.status != JobStatus::Unknown)
    }

    fn clear_manager_state(&mut self) {
        self.connection_generation = self.connection_generation.wrapping_add(1);
        self.selection_generation = self.selection_generation.wrapping_add(1);
        self.nodes.clear();
        self.jobs.clear();
        self.selected_job = None;
        self.logs.clear();
        self.log_job_id.clear();
        self.log_cursor = 0;
        self.logs_terminal = false;
        self.logs_loading = false;
        self.logs_loading_request = (0, String::new());
        self.logs_error = None;
        self.artifacts.clear();
        self.artifacts_job_id.clear();
        self.artifacts_loading = false;
        self.artifacts_loading_request = (0, String::new());
        self.artifacts_error = None;
        self.selected_artifact = 0;
        self.billing = None;
        self.billing_job_id.clear();
        self.billing_loading = false;
        self.billing_loading_request = (0, String::new());
        self.billing_error = None;
        self.target_node_index = 0;
        self.connected = false;
        self.last_sync = None;
        self.refresh_error = None;
        self.refreshing = false;
        self.submit_inflight = false;
        self.connecting = false;
        self.cancel_inflight = false;
        self.lease_inflight = false;
        self.download_inflight = false;
        self.last_download = None;
        self.last_submission = None;
        self.ticks = 0;
    }
}

fn checked_billable_cost(runtime_ms: i64, hourly_micros: i64) -> Option<i64> {
    if runtime_ms < 0 || hourly_micros < 0 {
        return None;
    }
    let numerator = i128::from(runtime_ms) * i128::from(hourly_micros);
    let cost = (numerator + 3_599_999) / 3_600_000;
    i64::try_from(cost).ok()
}

fn billing_is_final(billing: &BillingRecord, job_status: JobStatus) -> bool {
    billing.record_type == "terminal_ledger"
        || (job_status.is_terminal() && billing.record_type == "not_started")
}

fn verify_billing(billing: &BillingRecord, expected_job_id: &str) -> Result<(), String> {
    if billing.job_id != expected_job_id {
        return Err("Billing response belongs to a different job".into());
    }
    if billing.milliseconds_per_hour != 3_600_000 || billing.rounding != "ceil" {
        return Err("Manager returned an unsupported billing formula".into());
    }
    let expected_cost =
        checked_billable_cost(billing.billable_runtime_ms, billing.unit_price_micros_per_hour)
            .ok_or_else(|| "Billing values are negative or exceed the supported integer range".to_string())?;
    if billing.estimated_cost_micros != expected_cost {
        return Err(format!(
            "Billing integrity check failed: ceil({} * {} / 3600000) is {}, not {}",
            billing.billable_runtime_ms,
            billing.unit_price_micros_per_hour,
            expected_cost,
            billing.estimated_cost_micros
        ));
    }
    if billing.status == JobStatus::Unknown {
        return Err("Billing response has an unknown job status".into());
    }
    match billing.record_type.as_str() {
        "not_started" if billing.started_at_ms == 0 => {}
        "live_estimate" if billing.status == JobStatus::Running && billing.started_at_ms > 0 => {}
        "terminal_ledger" | "terminal_provisional"
            if billing.status.is_terminal() && billing.started_at_ms > 0 => {}
        _ => return Err("Billing record type does not match the job lifecycle".into()),
    }
    let wall_window = if billing.started_at_ms > 0 {
        billing
            .billed_through_ms
            .checked_sub(billing.started_at_ms)
            .filter(|runtime| *runtime >= 0)
            .ok_or_else(|| "Billing timestamps do not form a valid runtime".to_string())?
    } else {
        if billing.billable_runtime_ms != 0 || billing.billed_through_ms != 0 {
            return Err("A job that has not started cannot have billable runtime".into());
        }
        0
    };
    // Live projections are computed directly from these timestamps. Terminal
    // records instead use the runner's monotonic workload measurement, which can
    // precede container teardown and metadata finalization by a small interval.
    let terminal_measure = matches!(
        billing.record_type.as_str(),
        "terminal_ledger" | "terminal_provisional"
    );
    if billing.billable_runtime_ms > wall_window
        || (!terminal_measure && billing.billable_runtime_ms != wall_window)
    {
        return Err("Billing runtime exceeds or disagrees with its recorded execution window".into());
    }
    if terminal_measure
        && (billing.finished_at_ms <= 0 || billing.billed_through_ms != billing.finished_at_ms)
    {
        return Err("Terminal billing does not end at the recorded finish time".into());
    }
    if billing.currency.len() != 3 || !billing.currency.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return Err("Billing response has an invalid currency".into());
    }
    Ok(())
}

fn input(
    window: &mut Window,
    cx: &mut Context<DesktopApp>,
    value: &str,
    placeholder: &str,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(value)
            .placeholder(placeholder)
    })
}

fn expand_home(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Choose a job script".into());
    }
    let text = path.to_string_lossy();
    if text == "~" || text.starts_with("~/") {
        let home = std::env::var_os("HOME").ok_or_else(|| "Cannot expand ~ without HOME".to_string())?;
        return Ok(PathBuf::from(home).join(text.strip_prefix("~/").unwrap_or("")));
    }
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_expansion_is_explicit_and_safe() {
        assert_eq!(
            expand_home(Path::new("relative/file.sh")).unwrap(),
            PathBuf::from("relative/file.sh")
        );
        assert!(expand_home(Path::new("")).is_err());
    }

    fn billing_fixture() -> BillingRecord {
        BillingRecord {
            job_id: "job_0123456789abcdef0123456789abcdef".into(),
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
        }
    }

    #[test]
    fn billing_is_recomputed_with_integer_ceiling() {
        let billing = billing_fixture();
        assert_eq!(checked_billable_cost(1, 1), Some(1));
        assert_eq!(checked_billable_cost(0, 1_000_000), Some(0));
        assert_eq!(checked_billable_cost(i64::MAX, i64::MAX), None);
        assert!(verify_billing(&billing, &billing.job_id).is_ok());

        let mut rounded_down = billing.clone();
        rounded_down.estimated_cost_micros = 347;
        assert!(verify_billing(&rounded_down, &billing.job_id).is_err());
        let mut wrong_runtime = billing.clone();
        wrong_runtime.billable_runtime_ms = 1_251;
        wrong_runtime.estimated_cost_micros = 348;
        assert!(verify_billing(&wrong_runtime, &billing.job_id).is_err());
        let mut wrong_job = billing.clone();
        wrong_job.job_id = "job_other".into();
        assert!(verify_billing(&wrong_job, &billing.job_id).is_err());
    }

    #[test]
    fn terminal_ledger_and_unstarted_estimates_have_distinct_shapes() {
        let mut terminal = billing_fixture();
        terminal.status = JobStatus::Canceled;
        terminal.record_type = "terminal_ledger".into();
        terminal.finished_at_ms = 11_250;
        terminal.billable_runtime_ms = 1_200;
        terminal.estimated_cost_micros = 334;
        assert!(verify_billing(&terminal, &terminal.job_id).is_ok());
        terminal.record_type = "live_estimate".into();
        assert!(verify_billing(&terminal, &terminal.job_id).is_err());

        terminal.record_type = "terminal_provisional".into();
        assert!(
            verify_billing(&terminal, &terminal.job_id).is_ok(),
            "a provisional terminal record uses the same verified runner measurement, but remains refreshable"
        );
        terminal.billed_through_ms = 11_251;
        assert!(verify_billing(&terminal, &terminal.job_id).is_err());

        let queued = BillingRecord {
            job_id: "job_0123456789abcdef0123456789abcdef".into(),
            status: JobStatus::Queued,
            record_type: "not_started".into(),
            currency: "USD".into(),
            rounding: "ceil".into(),
            milliseconds_per_hour: 3_600_000,
            ..Default::default()
        };
        assert!(verify_billing(&queued, &queued.job_id).is_ok());
        let canceled_before_start = BillingRecord {
            status: JobStatus::Canceled,
            finished_at_ms: 20_000,
            ..queued
        };
        assert!(verify_billing(&canceled_before_start, &canceled_before_start.job_id).is_ok());
    }

    #[test]
    fn provisional_terminal_billing_remains_refreshable() {
        let mut billing = billing_fixture();
        billing.status = JobStatus::Succeeded;
        assert!(!billing_is_final(&billing, billing.status));
        billing.record_type = "terminal_provisional".into();
        assert!(!billing_is_final(&billing, billing.status));
        billing.record_type = "terminal_ledger".into();
        assert!(billing_is_final(&billing, billing.status));
        billing.record_type = "not_started".into();
        assert!(billing_is_final(&billing, billing.status));
        assert!(!billing_is_final(&billing, JobStatus::Running));
    }
}
