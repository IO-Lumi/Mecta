//! Queue indices, never a full subscription's worth of Xray configs.
//! A single JNI command is consumed after each frame.
use super::*;
use mecta_shared::{
    config,
    state::{ConnectionMode, ConnectionPrefs, Engine},
};
use std::collections::{HashMap, VecDeque};

#[derive(Default)]
pub struct Probes {
    pub samples: HashMap<usize, Option<u64>>,
    queue: VecDeque<usize>,
    running: HashMap<u64, usize>,
    serial: u64,
    batch: bool,
}

impl Probes {
    pub fn pending(&self, index: usize) -> bool {
        self.running.values().any(|i| *i == index)
            || (self.batch && self.queue.front().is_some_and(|&first| index >= first))
            || (!self.batch && self.queue.contains(&index))
    }

    pub fn remaining(&self) -> usize {
        self.running.len() + self.queue.len()
    }

    pub fn one(&mut self, index: usize) {
        if !self.pending(index) {
            self.queue.push_back(index);
        }
    }

    pub fn all(&mut self, count: usize) {
        if self.remaining() == 0 {
            self.queue.extend(0..count);
            self.batch = true;
        }
    }

    pub fn cancel(&mut self) {
        self.queue.clear();
        self.running.clear();
        self.batch = false;
    }

    pub fn reset(&mut self) {
        self.cancel();
        self.samples.clear();
    }

    pub fn answer(&mut self, text: &str) {
        #[derive(serde::Deserialize)]
        struct Answer {
            key: u64,
            ms: Option<u64>,
        }
        if let Ok(result) = serde_json::from_str::<Answer>(text)
            && let Some(i) = self.running.remove(&result.key)
        {
            self.samples.insert(i, result.ms);
        }
    }
}

impl Phone {
    pub(crate) fn dispatch_probe(&mut self, ctx: &mut Context) {
        if self.action.is_some() || self.probes.running.len() >= 2 {
            return;
        }
        let Some(profile) = self.data.profiles.get(self.data.active) else {
            return;
        };
        let Some(index) = self.probes.queue.pop_front() else {
            return;
        };
        if self.probes.queue.is_empty() {
            self.probes.batch = false;
        } else {
            ctx.request_repaint();
        }
        let Some(server) = profile.servers.get(index) else {
            return;
        };
        self.probes.serial += 1;
        let key = self.probes.serial;
        let cmd = if self.status == 2 && index == profile.selected {
            json!({"cmd":"ping", "key":key, "port":u32::from(self.data.connection.port)+1})
        } else {
            let prefs = ConnectionPrefs {
                engine: Engine::Xray,
                mode: ConnectionMode::Proxy,
                ..Default::default()
            };
            let Ok(mut cfg) = config::generate_config(server, &prefs) else {
                self.probes.samples.insert(index, None);
                return;
            };
            // The probe worker assigns its own port immediately before launch.
            cfg["inbounds"] =
                json!([{"tag":"http-in","listen":"127.0.0.1","protocol":"http","settings":{}}]);
            cfg["log"] = json!({"loglevel":"none"});
            json!({"cmd":"ping","key":key,"config":cfg})
        };
        self.probes.running.insert(key, index);
        self.action = Some(cmd);
    }
}
