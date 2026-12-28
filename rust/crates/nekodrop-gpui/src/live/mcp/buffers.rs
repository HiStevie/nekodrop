// SPDX-License-Identifier: GPL-2.0-only
use super::*;
use nekodrop_transfer::tuning::{self, PROTOCOLS};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(in crate::live) fn store(file: &Path, value: &Value) -> io::Result<()> {
    let mut tmp =
        tempfile::NamedTempFile::new_in(file.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    tmp.write_all(&serde_json::to_vec(value)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(file)?;
    Ok(())
}
fn load(file: &Path) -> Option<Value> {
    if fs::metadata(file).ok()?.len() > 4096 {
        return None;
    }
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}
fn tuning_file(d: &Desktop) -> PathBuf {
    d.core
        .paths()
        .settings
        .with_file_name("mcp-buffers-v1.json")
}

#[derive(Default)]
pub(in crate::live) struct Buffers {
    base: Value,
    temporary: Value,
    until: Option<Instant>,
    pending: Vec<&'static str>,
}
impl Buffers {
    pub(in crate::live) fn current(&self, p: &str) -> Value {
        if self.temporary[p].is_object() {
            self.temporary[p].clone()
        } else if self.base[p].is_object() {
            self.base[p].clone()
        } else {
            json!({})
        }
    }
    pub(in crate::live) fn summary(&self) -> Value {
        let mut v = json!({});
        for p in PROTOCOLS {
            v[p] = tuning::resolved(p, &self.current(p));
        }
        v
    }
    fn apply(&mut self, p: &'static str, d: &Desktop) {
        self.pending.retain(|item| *item != p);
        if send(d, p, Some(&self.current(p)), 0) == Err("worker_busy") {
            self.pending.push(p);
        }
    }
    pub(in crate::live) fn sync(&mut self, d: &Desktop) {
        for p in std::mem::take(&mut self.pending) {
            self.apply(p, d);
        }
    }
    pub(in crate::live) fn started(&mut self, p: &str, d: &Desktop) {
        if let Some(p) = PROTOCOLS.into_iter().find(|k| *k == p) {
            if self.base[p].is_object() || self.temporary[p].is_object() {
                self.apply(p, d)
            }
        }
    }
    pub(in crate::live) fn cancel(&mut self, d: &Desktop) {
        self.until = None;
        let old = self.temporary.take();
        for p in PROTOCOLS {
            if old[p].is_object() {
                self.apply(p, d);
            }
        }
    }
    pub(in crate::live) fn tick(&mut self, d: &Desktop, allow: bool) {
        if self
            .until
            .is_some_and(|end| !allow || Instant::now() >= end)
        {
            self.cancel(d);
        }
        if !self.pending.is_empty() {
            self.sync(d);
        }
    }
    pub(in crate::live) fn commit(&mut self, d: &Desktop, reset: bool) -> io::Result<()> {
        let mut next = if reset { json!({}) } else { self.base.clone() };
        if !reset {
            for p in PROTOCOLS {
                if self.temporary[p].is_object() {
                    next[p] = self.temporary[p].clone();
                }
            }
        }
        store(&tuning_file(d), &next)?;
        self.install(d, next);
        Ok(())
    }
    fn install(&mut self, d: &Desktop, next: Value) {
        self.base = next;
        self.temporary = Value::Null;
        self.until = None;
        for p in PROTOCOLS {
            self.apply(p, d)
        }
    }
    pub(in crate::live) fn active(&self) -> bool {
        self.until.is_some()
    }
    pub(in crate::live) fn saved(&self) -> bool {
        PROTOCOLS.iter().any(|p| self.base[*p].is_object())
    }
}
fn send(
    d: &Desktop,
    protocol: &str,
    values: Option<&Value>,
    request: u64,
) -> Result<(), &'static str> {
    let mut msg = json!({"protocol":protocol,"request":request});
    if let Some(v) = values {
        msg["values"] = v.clone();
    }
    d.core
        .protocol("protocol.buffers", &msg)
        .map(|_| ())
        .map_err(|e| {
            if e.contains("busy") {
                "worker_busy"
            } else {
                "worker_offline"
            }
        })
}
impl Access {
    pub(in crate::live) fn profile(
        &mut self,
        d: &Desktop,
        s: &Snapshot,
        import: Option<Value>,
        reset: bool,
        busy: bool,
    ) -> Result<(), ()> {
        if busy {
            return Err(());
        }
        let radio = &s.wifi;
        let trial = !radio["radioTrial"].is_null();
        let mut cmd = json!({"do":"radio-profile","reset":reset});
        let mut send = trial || reset && radio["radioSaved"] == true;
        let old = self.buffers.base.clone();
        if let Some(file) = import {
            if trial || self.buffers.active() || !tuning::validate(&file, radio) {
                return Err(());
            }
            let body = &file["profile"];
            cmd["card"] = body["card"].clone();
            cmd["options"] = body["radio"].clone();
            send = body["radio"]
                .as_object()
                .unwrap()
                .iter()
                .any(|(k, v)| radio[k] != *v);
            let next = body["transfer"].clone();
            store(&tuning_file(d), &next).map_err(|_| ())?;
            self.buffers.install(d, next);
        } else {
            if !reset
                && !(self.buffers.active()
                    || trial && self.trial_requested && radio["radio"] == "on")
            {
                return Err(());
            }
            self.buffers.commit(d, reset).map_err(|_| ())?;
        }
        if send
            && !d
                .core
                .service_link()
                .is_some_and(|l| l.is_connected() && l.try_send_command(cmd))
        {
            if store(&tuning_file(d), &old).is_ok() {
                self.buffers.install(d, old);
            }
            return Err(());
        }
        Ok(())
    }
    pub(in crate::live) fn experiment(
        &mut self,
        d: &Desktop,
        frame: &Value,
        msg: &Value,
        busy: bool,
    ) -> Result<(), ()> {
        if busy
            || self.buffers.active()
            || !frame["radioTrial"].is_null()
            || !frame["hardwareId"].is_string()
            || msg["hardwareId"] != frame["hardwareId"]
        {
            return Err(());
        }
        let mut next = self.buffers.base.clone();
        for (p, patch) in msg["values"].as_object().ok_or(())? {
            if !tuning::valid(p, patch) {
                return Err(());
            }
            for (k, v) in patch.as_object().unwrap() {
                next[p][k] = v.clone();
            }
        }
        store(&tuning_file(d), &next).map_err(|_| ())?;
        self.buffers.install(d, next);
        Ok(())
    }
    pub(in crate::live) fn init(&mut self, d: &Desktop, s: &mut Status) {
        self.buffers.base = json!({});
        if let Some(v) = load(&tuning_file(d)) {
            for p in PROTOCOLS {
                if tuning::valid(p, &v[p]) {
                    self.buffers.base[p] = v[p].clone();
                    self.buffers.apply(p, d);
                }
            }
        }
        s.saved = self.buffers.saved();
    }
}
