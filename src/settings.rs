use crate::input::{ClickPlan, KeyPlan};
use crate::scope::Scope;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub const DEFAULT_REPO: &str = "https://huggingface.co/LiquidAI/d1-Omni-2B-GGUF";
pub const MAX_CONTEXT: u32 = 128_000;
pub const DEFAULT_CONTEXT: u32 = 65_536;
pub const DEFAULT_RETRIES: u16 = 2;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Browser {
    pub executable_path: String,
    pub user_data_dir: String,
    pub profile_directory: String,
    pub profile_mode: String,
    pub extra_args: Vec<String>,
    pub cdp_endpoint: String,
    pub headless: bool,
    pub viewport: Viewport,
    pub timeout_ms: u64,
    pub action_timeout_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            executable_path: String::new(),
            user_data_dir: String::new(),
            profile_directory: "Default".into(),
            profile_mode: "direct".into(),
            extra_args: vec![],
            cdp_endpoint: String::new(),
            headless: false,
            viewport: Viewport {
                width: 1280,
                height: 720,
            },
            timeout_ms: 30000,
            action_timeout_ms: 5000,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Gguf,
    Onnx,
    Mlx,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Repository {
    pub url: String,
    pub format: Format,
    #[serde(default)]
    pub runner: String,
}

impl Repository {
    pub fn slug(&self) -> Result<String> {
        let url = url::Url::parse(&self.url)?;
        let parts: Vec<_> = url.path().trim_matches('/').split('/').collect();
        ensure!(
            url.scheme() == "https"
                && url.host_str() == Some("huggingface.co")
                && parts.len() == 2
                && parts.iter().all(|p| !p.is_empty()
                    && *p != ".."
                    && p.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))),
            "Enter a Hugging Face model repository URL."
        );
        Ok(parts.join("/"))
    }
}

#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mcp {
    pub stdio: bool,
    pub https: bool,
    pub port: Option<u16>,
    pub host: String,
    pub auth_key: String,
    pub cert_path: String,
    pub key_path: String,
}

#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq)]
pub struct Prompt {
    pub name: String,
    pub text: String,
    #[serde(default)]
    pub sensitivity: crate::sensitivity::Sensitivity,
}

impl Prompt {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.trim().is_empty() && !self.text.trim().is_empty(),
            "Give the template a name and a prompt"
        );
        ensure!(
            self.text.len() <= 16000,
            "Enter a task of up to 16000 bytes"
        );
        self.sensitivity.validate()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub layout: crate::window_layout::Layout,
    #[serde(default)]
    pub overlay: crate::overlay_settings::Overlay,
    pub click: ClickPlan,
    pub key: KeyPlan,
    pub browser: Browser,
    pub models: Vec<Repository>,
    pub selected_model: Option<String>,
    pub download_dir: String,
    #[serde(default)]
    pub workflow_export_dir: Option<PathBuf>,
    pub context: Option<u32>,
    pub model_device: Option<String>,
    pub retries: Option<u16>,
    pub bindings: BTreeMap<String, String>,
    pub mcp: Mcp,
    pub prompts: Vec<Prompt>,
    pub scope: Option<Scope>,
    pub record_decisions: bool,
    #[serde(default)]
    pub action_delay_ms: Option<u64>,
}

impl Default for Settings {
    fn default() -> Self {
        let keys = [
            ("click", "F6"),
            ("key", "F7"),
            ("agent", "F8"),
            ("workflow", "F5"),
            ("record", "F9"),
            ("replay", "F10"),
            ("stop", "F11"),
        ];
        Self {
            layout: crate::window_layout::Layout::default(),
            overlay: crate::overlay_settings::Overlay::first_run(),
            click: ClickPlan::default(),
            key: KeyPlan::default(),
            browser: Browser::default(),
            models: vec![Repository {
                url: DEFAULT_REPO.into(),
                format: Format::Gguf,
                runner: String::new(),
            }],
            selected_model: Some(DEFAULT_REPO.into()),
            download_dir: String::new(),
            workflow_export_dir: dirs::download_dir(),
            context: Some(DEFAULT_CONTEXT),
            model_device: None,
            retries: Some(DEFAULT_RETRIES),
            bindings: keys
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
            mcp: Mcp::default(),
            prompts: vec![],
            scope: None,
            record_decisions: false,
            action_delay_ms: None,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        self.layout.validate()?;
        self.overlay.validate()?;
        ensure!(
            self.workflow_export_dir
                .as_ref()
                .is_none_or(|path| path.is_absolute()),
            "Use an absolute workflow export folder"
        );
        ensure!(
            self.retries.is_none_or(|n| n <= 1000),
            "Retries must be between 0 and 1000"
        );
        self.click.validate()?;
        self.key.validate()?;
        ensure!(
            self.action_delay_ms
                .is_none_or(|ms| ms <= crate::input::MAX_DELAY),
            "Action delay must be between 0 ms and 7 days"
        );
        let mut ids = HashSet::new();
        for model in &self.models {
            ensure!(ids.insert(model.slug()?), "Duplicate repository");
        }
        if let Some(selected) = &self.selected_model {
            ensure!(
                self.models.iter().any(|m| &m.url == selected),
                "Unknown selected model"
            );
        }
        ensure!(
            self.context
                .is_none_or(|n| (512..=MAX_CONTEXT).contains(&n)),
            "Context must be within 512–128000 tokens"
        );
        ensure!(
            self.download_dir.is_empty() || Path::new(&self.download_dir).is_absolute(),
            "Use an absolute model directory"
        );
        let b = &self.browser;
        ensure!(
            (100..=180000).contains(&b.timeout_ms)
                && (100..=180000).contains(&b.action_timeout_ms)
                && (100..=7680).contains(&b.viewport.width)
                && (100..=7680).contains(&b.viewport.height),
            "Browser dimensions or timeouts are outside the supported range"
        );
        ensure!(
            ["direct", "isolated"].contains(&b.profile_mode.as_str()),
            "Unknown profile mode"
        );
        for prompt in &self.prompts {
            prompt.validate()?;
        }
        crate::hotkeys::parse(&self.bindings)?;
        crate::mcp::validate(&self.mcp)
    }

    pub fn repository(&self) -> Result<&Repository> {
        self.models
            .iter()
            .find(|r| Some(&r.url) == self.selected_model.as_ref())
            .context("Select a model under Settings → Models")
    }

    pub fn model_dir(&self, root: &Path) -> PathBuf {
        if self.download_dir.is_empty() {
            root.join("models")
        } else {
            PathBuf::from(&self.download_dir)
        }
    }
}
