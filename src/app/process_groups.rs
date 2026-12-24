//! Application totals for a single snapshot. Membership never depends on command
//! lines, and indices must be invalidated when the process snapshot is replaced.
use super::{HashMap, ProcessRow};
use std::cell::OnceCell;

#[derive(Default)]
pub(super) struct ProcessGroups {
    pub(super) groups: Vec<Group>,
    ready: bool,
    links: Vec<usize>,
    slots: Vec<usize>,
    by_pid: HashMap<u32, usize>,
}

#[derive(Default)]
pub(super) struct Group {
    pub(super) root: usize,
    pub(super) members: Vec<usize>,
    pub(super) cpu: f32,
    pub(super) memory: u64,
    pub(super) read: u64,
    pub(super) written: u64,
    threads: OnceCell<usize>,
}

impl Group {
    pub(super) fn threads(&self, rows: &[ProcessRow]) -> usize {
        *self
            .threads
            .get_or_init(|| self.members.iter().map(|&i| rows[i].threads()).sum())
    }
}

// Shared runtimes are not application identifiers. In particular, distinct
// Electron apps can use the exact same system Electron executable.
pub(super) fn shared_runtime(name: &str) -> bool {
    matches!(
        name,
        "sh" | "bash"
            | "fish"
            | "dash"
            | "zsh"
            | "ksh"
            | "nu"
            | "busybox"
            | "env"
            | "node"
            | "nodejs"
            | "java"
            | "javaw"
            | "perl"
            | "ruby"
            | "php"
            | "lua"
            | "deno"
            | "bun"
            | "mono"
            | "dotnet"
            | "flatpak"
            | "bwrap"
            | "wine"
            | "wine64"
            | "systemd"
            | "systemd-run"
    ) || name.starts_with("python")
        || name.starts_with("electron")
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

fn same_family(parent: &ProcessRow, child: &ProcessRow) -> bool {
    if parent.owner != child.owner || parent.started > child.started {
        return false;
    }
    let program = basename(&parent.executable);
    let helper = basename(&child.executable);
    if parent.executable == child.executable {
        return !program.is_empty()
            && (!shared_runtime(program) || program.starts_with("electron"));
    }
    // Known browser helpers can run outside their main executable's directory.
    // Don't absorb arbitrary descendants (a terminal, for example, owns the
    // user's shell but should not be charged for every command it launches).
    let browser_helper = matches!(
        helper,
        "chrome_crashpad_handler"
            | "crashpad_handler"
            | "chrome-sandbox"
            | "plugin-container"
            | "crashreporter"
            | "pingsender"
            | "glxtest"
            | "vaapitest"
            | "WebKitWebProcess"
            | "WebKitNetworkProcess"
            | "WebKitGPUProcess"
            | "QtWebEngineProcess"
    );
    if browser_helper {
        return !program.is_empty()
            && (!shared_runtime(program) || program.starts_with("electron"));
    }
    // Different binaries bundled with a desktop app, including AppImages.
    let Some((dir, _)) = parent.executable.rsplit_once('/') else {
        return false;
    };
    (dir.starts_with("/opt/") || dir.starts_with("/tmp/.mount_") || dir.starts_with("/usr/lib/"))
        && child
            .executable
            .strip_prefix(dir)
            .is_some_and(|s| s.starts_with('/'))
        && (!shared_runtime(program) || program.starts_with("electron"))
}

// Iterative union-find keeps deep helper trees and racing, cyclic snapshots safe.
fn find(links: &mut [usize], mut index: usize) -> usize {
    while links[index] != index {
        links[index] = links[links[index]];
        index = links[index];
    }
    index
}

impl ProcessGroups {
    pub(super) fn invalidate(&mut self) {
        self.ready = false;
    }

    pub(super) fn update(&mut self, rows: &[ProcessRow]) {
        if self.ready {
            return;
        }
        self.links.clear();
        self.links.extend(0..rows.len());
        self.by_pid.clear();
        self.by_pid
            .extend(rows.iter().enumerate().map(|(i, row)| (row.pid, i)));
        let mut executables = HashMap::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            // A helper shared by several bundles must never bridge those
            // applications. Prefer direct ownership over executable matching.
            let peer = if let Some(&parent) = row.parent.and_then(|pid| self.by_pid.get(&pid))
                && parent != i
                && same_family(&rows[parent], row)
            {
                parent
            } else if !row.executable.is_empty() && !shared_runtime(basename(&row.executable)) {
                *executables
                    .entry((&row.owner, &row.executable))
                    .or_insert(i)
            } else {
                continue;
            };
            let other = find(&mut self.links, peer);
            let current = find(&mut self.links, i);
            self.links[current] = other;
        }
        for i in 0..rows.len() {
            self.links[i] = find(&mut self.links, i);
        }

        self.slots.clear();
        self.slots.resize(rows.len(), usize::MAX);
        let mut count = 0;
        for (i, row) in rows.iter().enumerate() {
            let family = self.links[i];
            let slot = &mut self.slots[family];
            if *slot == usize::MAX {
                *slot = count;
                count += 1;
                if *slot == self.groups.len() {
                    self.groups.push(Group::default());
                }
                let group = &mut self.groups[*slot];
                group.members.clear();
                group.root = i;
                group.cpu = 0.;
                group.memory = 0;
                group.read = 0;
                group.written = 0;
                group.threads.take();
            }
            let group = &mut self.groups[*slot];
            let rank = |index: usize| {
                let r = &rows[index];
                let child = r
                    .parent
                    .and_then(|pid| self.by_pid.get(&pid))
                    .is_some_and(|&p| {
                        p != index && self.links[p] == family && rows[p].started <= r.started
                    });
                (child, r.started, r.pid)
            };
            if rank(i) < rank(group.root) {
                group.root = i;
            }
            group.members.push(i);
            group.cpu += row.cpu;
            group.memory = group.memory.saturating_add(row.memory);
            group.read = group.read.saturating_add(row.read);
            group.written = group.written.saturating_add(row.written);
        }
        self.groups.truncate(count);
        for group in &mut self.groups {
            if group.members.len() > 1 {
                group
                    .members
                    .sort_unstable_by_key(|&i| (i != group.root, rows[i].pid));
            }
        }
        self.ready = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, parent: Option<u32>, exe: &str) -> ProcessRow {
        ProcessRow {
            started: 1,
            pid,
            name: basename(exe).into(),
            executable: exe.into(),
            owner: "user".into(),
            parent,
            command: String::new(),
            threads: OnceCell::new(),
            cpu: 0.25,
            memory: 20,
            read: 3,
            written: 5,
            runtime: 0,
            status: String::new(),
        }
    }

    #[test]
    fn browser_helpers_and_instances_count_once_across_reordered_snapshots() {
        let zen = "/opt/zen/zen-bin";
        let mut rows = [
            row(12, Some(22), zen),
            row(22, None, zen),
            row(30, None, zen),
            row(13, Some(12), "/opt/zen/plugin-container"),
            row(14, Some(12), zen),
        ];
        rows[0].name = "Isolated Web Co".into();
        rows[4].owner = "other".into();
        let mut model = ProcessGroups::default();
        for _ in 0..2 {
            model.invalidate();
            model.update(&rows);
            assert_eq!(model.groups.len(), 2);
            let app = model.groups.iter().find(|g| g.members.len() == 4).unwrap();
            assert_eq!(rows[app.root].pid, 22);
            assert_eq!(
                (app.cpu, app.memory, app.read, app.written),
                (1., 80, 12, 20)
            );
            assert!(rows.iter().all(|r| r.threads.get().is_none()));
            rows.reverse();
        }
    }

    #[test]
    fn shared_crash_handlers_do_not_join_unrelated_applications() {
        let helper = "/usr/lib/electron/chrome_crashpad_handler";
        let rows = [
            row(10, None, "/opt/first/app"),
            row(11, Some(10), helper),
            row(12, None, "/opt/second/app"),
            row(13, Some(12), helper),
        ];
        let mut model = ProcessGroups::default();
        model.update(&rows);
        assert_eq!(model.groups.len(), 2);
        assert_eq!(model.groups[0].members, [0, 1]);
        assert_eq!(model.groups[1].members, [2, 3]);
    }

    #[test]
    fn runtimes_keep_unrelated_apps_separate_and_threads_are_lazy() {
        let electron = "/usr/lib/electron/electron";
        let rows = [
            row(42, None, electron),
            row(43, Some(42), electron),
            row(44, None, electron),
            row(45, Some(42), "/usr/bin/bash"),
            row(46, Some(45), "/usr/bin/bash"),
            row(47, Some(45), ""),
            row(48, Some(47), ""),
        ];
        let mut model = ProcessGroups::default();
        model.update(&rows);
        assert_eq!(model.groups.len(), 6);
        assert!(rows.iter().all(|r| r.threads.get().is_none()));
        rows[0].threads.set(2).unwrap();
        rows[1].threads.set(4).unwrap();
        assert_eq!(model.groups[0].threads(&rows), 6);
        model.invalidate();
        model.update(&rows[..1]);
        assert_eq!(model.groups.len(), 1);
        assert_eq!(model.groups[0].threads(&rows), 2);
    }
}
