use super::{
    App, Duration, GpuSample, HashSet, Instant, ProcessRow, Sample, System, VecDeque, battery_info,
    database, gpu_clock, meminfo_value, network_probe, process_program, tr,
};

impl App {
    pub(super) fn refresh_gpu(&mut self) {
        self.gpus.refresh(true);
        self.gpu_samples = self
            .gpus
            .iter()
            .map(|gpu| GpuSample {
                name: gpu
                    .model()
                    .or(gpu.vendor())
                    .unwrap_or(tr("GPU desconocida", "Unknown GPU"))
                    .to_owned(),
                usage: gpu.usage(),
                used_memory: gpu.used_memory(),
                total_memory: gpu.total_memory(),
            })
            .collect();
        let gpu_usage = self
            .gpu_samples
            .iter()
            .filter_map(|g| g.usage)
            .next()
            .unwrap_or(0.);
        self.gpu_history.push_back(gpu_usage);
        if self.gpu_samples.iter().all(|g| g.usage.is_none())
            && let Some(mhz) = gpu_clock()
        {
            self.gpu_frequency.push_back(mhz);
        } else {
            self.gpu_frequency.clear();
        }
        for h in [&mut self.gpu_history, &mut self.gpu_frequency] {
            if h.len() > 120 {
                h.pop_front();
            }
        }
    }
    pub(super) fn refresh(&mut self) {
        self.battery = battery_info();
        self.load = System::load_average().ok();
        while let Some(network_probe::Reading {
            ping,
            jitter,
            interfaces,
        }) = self.probe.try_read()
        {
            self.ping_ms = ping;
            self.jitter_ms = jitter;
            self.interfaces = interfaces;
            for (sample, history) in [
                (ping, &mut self.latency_history),
                (jitter, &mut self.jitter_history),
            ] {
                if let Some(v) = sample {
                    history.push_back(v);
                    if history.len() > 30 {
                        history.pop_front();
                    }
                } else {
                    history.clear();
                }
            }
        }
        self.system.refresh_cpu_all();
        self.core_history
            .resize_with(self.system.cpus().len(), VecDeque::new);
        for (cpu, h) in self.system.cpus().iter().zip(&mut self.core_history) {
            h.push_back(cpu.usage());
            if h.len() > 48 {
                h.pop_front();
            }
        }
        self.system.refresh_memory();
        // Only sample processes. Linux provides the thread count directly in stat.
        let metadata = sysinfo::UpdateKind::OnlyIfNotSet;
        let mut fields = sysinfo::ProcessRefreshKind::nothing()
            .with_memory()
            .with_cpu()
            .with_disk_usage()
            .with_exe(metadata)
            .with_user(metadata)
            .without_tasks();
        if !self.prefs.private {
            fields = fields.with_cmd(metadata);
        }
        self.system
            .refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, fields);
        self.networks.refresh(true);

        self.users.refresh();
        let cpu = self.system.global_cpu_usage();
        let cpu_scale = self.system.cpus().len().max(1) as f32;
        let total = self.system.total_memory() as f64 / 1_073_741_824.;
        let used = self.system.used_memory() as f64 / 1_073_741_824.;
        let totals = self.networks.iter().fold((0u64, 0u64), |a, (_, n)| {
            (a.0 + n.received(), a.1 + n.transmitted())
        });
        let seconds = self.last_tick.elapsed().as_secs_f64().max(0.01);
        let down = (totals.0 as f64 / seconds) as u64;
        let up = (totals.1 as f64 / seconds) as u64;
        self.download_history.push_back(down as f32);
        self.upload_history.push_back(up as f32);
        self.process_rows = self
            .system
            .processes()
            .iter()
            .filter(|(_, process)| process.thread_kind().is_none())
            .map(|(pid, p)| {
                let io = p.disk_usage();
                let owner = p
                    .user_id()
                    .and_then(|id| self.users.get_user_by_id(id))
                    .map(|u| u.name().to_owned())
                    .unwrap_or_else(|| tr("desconocido", "unknown").into());
                ProcessRow {
                    started: p.start_time(),
                    pid: pid.as_u32(),
                    name: process_program(p),
                    executable: p
                        .exe()
                        .map(|path| path.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    command: if self.prefs.private {
                        String::new()
                    } else {
                        p.cmd()
                            .iter()
                            .map(|arg| arg.to_string_lossy())
                            .collect::<Vec<_>>()
                            .join(" ")
                    },
                    owner,
                    parent: p.parent().map(|parent| parent.as_u32()),
                    threads: std::cell::OnceCell::new(),
                    cpu: p.cpu_usage() / cpu_scale,
                    memory: p.memory(),
                    status: format!("{:?}", p.status()),
                    read: io.read_bytes,
                    written: io.written_bytes,
                    runtime: p.run_time(),
                }
            })
            .collect();
        let active_pids: HashSet<_> = self.process_rows.iter().map(ProcessRow::identity).collect();
        let total_memory = self.system.total_memory().max(1) as f32;
        for process in &self.process_rows {
            let history = self.process_history.entry(process.identity()).or_default();
            history.push_back((process.cpu, process.memory as f32 * 100. / total_memory));
            if history.len() > 120 {
                history.pop_front();
            }
        }
        self.process_history
            .retain(|pid, _| active_pids.contains(pid));
        self.sample = Sample {
            cpu,
            ram_used: used,
            ram_total: total,
            cache: meminfo_value("Cached").unwrap_or(0),
            down,
            up,
        };
        self.cpu_history.push_back(cpu);
        self.cpu_history_detail.push_back(cpu);
        self.memory_history
            .push_back((used as f32, self.system.used_swap() as f32 / 1_073_741_824.));
        if self.memory_history.len() > 120 {
            self.memory_history.pop_front();
        }
        if self.cpu_history.len() > 60 {
            self.cpu_history.pop_front();
        }
        for values in [
            &mut self.cpu_history_detail,
            &mut self.download_history,
            &mut self.upload_history,
        ] {
            if values.len() > 120 {
                values.pop_front();
            }
        }
        if self.last_saved.elapsed() >= Duration::from_secs(60) {
            let ram = if total > 0. { used * 100. / total } else { 0. };
            if let Err(e) = database::save_sample(&self.db, cpu, ram) {
                self.error = Some(e.to_string());
            } else {
                self.history.push((cpu, ram as f32));
                if self.history.len() > 100 {
                    self.history.remove(0);
                }
            }
            self.last_saved = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::egui;
    #[test]
    fn refresh_tracks_process_identity_and_privacy() {
        let mut app = App::new(&egui::Context::default());
        let pid = std::process::id();
        app.prefs.private = true;
        app.refresh();
        let me = app.process_rows.iter().find(|r| r.pid == pid).unwrap();
        assert!(me.command.is_empty());
        assert!(me.threads.get().is_none());
        assert!(me.threads() > 1);
        let key = me.identity();
        let stale = (pid, key.1.saturating_sub(1));
        app.process_history
            .insert(stale, VecDeque::from([(42., 1.)]));
        app.prefs.private = false;
        app.refresh();
        let me = app.process_rows.iter().find(|r| r.pid == pid).unwrap();
        assert!(!me.command.is_empty());
        assert!(!app.process_history.contains_key(&stale));
        assert_eq!(app.process_history[&key].len(), 2);
    }
}
