// SPDX-License-Identifier: GPL-2.0-only
//! Buffer settings and redacted diagnostics for the feedback report. The MCP
//! server that used to live here (named pipe, tools, permissions) is removed
//! in NotAirDrop: nothing outside this process can call into it.
#![allow(dead_code)]
use super::{Desktop, Snapshot, TransferTrace};
use serde_json::{Value, json};
use std::{
    io,
    time::{Duration, Instant},
};

mod buffers;
mod query;
mod system;
pub(crate) fn feedback_system() -> Value {
    system::capture()
}
#[derive(Default)]
pub(super) struct Access {
    dropped: u64,
    audit: std::collections::VecDeque<Value>,
    logs: std::collections::VecDeque<query::Log>,
    log_start: Option<u64>,
    evicted: Option<u64>,
    samples: std::collections::VecDeque<Value>,
    trial_requested: bool,
    pub(super) buffers: buffers::Buffers,
}
#[derive(Clone, Default)]
pub struct Status {
    pub enabled: bool,
    pub write: bool,
    pub tune: bool,
    pub failed: bool,
    pub saved: bool,
    pub buffers: Value,
    pub trial: bool,
    pub duration: usize,
    pub calls: u64,
    pub changes: u64,
}
impl Access {
    pub(super) fn restore(&mut self, d: &Desktop) {
        self.buffers.cancel(d);
        if self.trial_requested
            && d.core.service_link().is_some_and(|l| {
                l.is_connected() && l.try_send_command(json!({"do":"radio-trial","stop":true}))
            })
        {
            self.trial_requested = false;
        }
    }
    pub(super) fn gap(&mut self, d: &Desktop) {
        self.dropped += 1;
        self.samples.clear();
        self.restore(d);
    }
    pub(super) fn sample(&mut self, line: &str, frame: &Value) {
        let Some((direction, rate)) = (if line.contains("AirDrop TX bytes=") {
            Some(("tx", "total_MiB_s"))
        } else if line.contains("AirDrop RX bytes=") {
            Some(("rx", "receive_MiB_s"))
        } else {
            None
        }) else {
            return;
        };
        let field = |name: &str| {
            line.split_ascii_whitespace()
                .find_map(|v| v.split_once('=').filter(|p| p.0 == name).map(|p| p.1))
        };
        let Some(bytes) = field("bytes").and_then(|n| n.parse::<u64>().ok()) else {
            return;
        };
        let Some(speed) = field(rate)
            .and_then(|n| n.parse::<f64>().ok())
            .filter(|s| s.is_finite() && *s > 0.)
        else {
            return;
        };
        if self.samples.len() == 32 {
            self.samples.pop_front();
        }
        self.samples.push_back(json!({"timestamp":now(),"bytes":bytes,"direction":direction,"MiB_s":speed,"upload_ms":field("upload_ms").and_then(|s|s.parse::<u64>().ok()),"ack_ms":field("ack_ms").and_then(|s|s.parse::<u64>().ok()),"receive_ms":field("receive_ms").and_then(|s|s.parse::<u64>().ok()),"trial":frame["radioTrial"]}));
    }
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn radio(raw: &Value) -> Value {
    let mut v = json!({});
    if raw.is_object() {
        v["concurrentFallback"] = json!(
            raw["concurrentFallback"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
        );
        v["supportedOptions"] = json!(
            [
                "highThroughput",
                "dataPlaneAccel",
                "coexPlan",
                "fastUnlock",
                "stationWifi6"
            ]
            .into_iter()
            .filter(|k| raw["supportedOptions"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == *k)))
            .collect::<Vec<_>>()
        );
        let trial = &raw["radioTrial"];
        if matches!(
            trial["key"].as_str(),
            Some("highThroughput" | "dataPlaneAccel" | "coexPlan" | "fastUnlock" | "stationWifi6")
        ) && trial["on"].is_boolean()
            || trial["key"] == "pinChannel"
                && matches!(trial["on"].as_u64(), Some(0 | 6 | 44 | 149))
        {
            v["radioTrial"] = json!({"key":trial["key"],"on":trial["on"]});
        }
    }
    if let Some(id) = raw["hardwareId"].as_str().and_then(system::model_id) {
        v["hardwareId"] = json!(id);
    }
    for k in [
        "coexPlan",
        "stationRetained",
        "radioSaved",
        "quickReleaseOnDemand",
        "wifi",
        "scanning",
        "radio",
        "mode",
        "effectiveMode",
        "channel",
        "pinChannel",
        "channelWidth",
        "idleSeconds",
        "card",
        "deaf",
        "highThroughput",
        "dataPlaneAccel",
        "stationWifi6",
        "modeChanging",
        "fastUnlock",
    ] {
        if let Some(item) = raw.get(k).filter(|a| {
            a.is_boolean() || a.is_number() || a.as_str().is_some_and(|t| t.len() <= 96)
        }) {
            v[k] = item.clone();
        }
    }
    v
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn privacy() {
        assert_eq!(
            radio(
                &json!({"ssid":"secret","card":"AX210","known":["psk"],"detail":"C:/private","networks":[],"deaf":false})
            ),
            json!({"card":"AX210","deaf":false,"concurrentFallback":false,"supportedOptions":[]})
        );
    }
}
