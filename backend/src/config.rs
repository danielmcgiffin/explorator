use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct SignalConfig {
    pub signals: Vec<Signal>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Signal {
    pub id: String,
    pub track: String,
    pub group: String,
    pub weight: u8,
    pub patterns: Vec<String>,
    #[serde(default)]
    pub negative_patterns: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct IcpConfig {
    pub buyers: BuyerIcp,
    pub partners: PartnerIcp,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct BuyerIcp {
    pub employee_range: String,
    pub revenue_range: String,
    pub industries: Vec<String>,
    pub buyer_titles: Vec<String>,
    pub hard_exclude: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PartnerIcp {
    pub types: Vec<String>,
    pub proof_of_work_patterns: Vec<String>,
    pub their_pains: Vec<String>,
    pub offer_fit: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub signals: SignalConfig,
    pub icp: IcpConfig,
}

pub fn load_signals(path: &Path) -> anyhow::Result<SignalConfig> {
    let contents = std::fs::read_to_string(path)?;
    let config: SignalConfig = serde_yaml::from_str(&contents)?;
    Ok(config)
}

pub fn load_icp(path: &Path) -> anyhow::Result<IcpConfig> {
    let contents = std::fs::read_to_string(path)?;
    let config: IcpConfig = serde_yaml::from_str(&contents)?;
    Ok(config)
}

pub fn load_app_config(config_dir: &Path) -> anyhow::Result<AppConfig> {
    let signals = load_signals(&config_dir.join("signals.yaml"))?;
    let icp = load_icp(&config_dir.join("icp.yaml"))?;
    Ok(AppConfig { signals, icp })
}
