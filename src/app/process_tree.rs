//! A view over one process snapshot. Only the renderer needs to touch visible rows.
use super::{HashMap, HashSet, ProcessRow, ProcessSort, tr};

#[derive(Clone, Copy, Default, Eq, PartialEq, Debug)]
pub(super) enum Category {
    #[default]
    All,
    Apps,
    Services,
    System,
}

impl Category {
    pub(super) const ALL: [Self; 4] = [Self::All, Self::Apps, Self::Services, Self::System];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => tr("Todos", "All"),
            Self::Apps => tr("Aplicaciones", "Apps"),
            Self::Services => tr("Servicios", "Services"),
            Self::System => tr("Sistema", "System"),
        }
    }

    // Linux exposes no universal app/service flag. Use the same metadata even
    // in privacy mode and never read command lines or inspect /proc for this.
    pub(super) fn of(row: &ProcessRow) -> Self {
        // Linux comm is often truncated to 15 bytes.
        let name = row
            .executable
            .rsplit('/')
            .next()
            .filter(|exe| row.name.len() == 15 && exe.starts_with(&row.name))
            .unwrap_or(&row.name);
        if row.pid <= 2 || row.parent == Some(2) || name.starts_with("kworker/") {
            return Self::System;
        }
        if row.executable.starts_with("/usr/lib/systemd/")
            || row.executable.starts_with("/usr/libexec/")
            || name.starts_with("systemd")
            || name.starts_with("dbus-")
            || name.starts_with("xdg-desktop-")
            || name.ends_with("-portal")
            || name == "tailscaled"
            || name.ends_with("-daemon")
            || matches!(
                name,
                "pipewire"
                    | "pipewire-pulse"
                    | "wireplumber"
                    | "pulseaudio"
                    | "NetworkManager"
                    | "sshd"
                    | "cupsd"
                    | "bluetoothd"
                    | "polkitd"
                    | "udisksd"
                    | "upowerd"
                    | "rtkit-daemon"
                    | "cron"
                    | "crond"
                    | "dockerd"
                    | "containerd"
                    | "postgres"
                    | "mysqld"
                    | "mariadbd"
                    | "nginx"
                    | "httpd"
                    | "avahi-daemon"
                    | "wpa_supplicant"
            )
        {
            Self::Services
        } else if row.owner == "root" || row.executable.is_empty() && row.memory == 0 {
            Self::System
        } else {
            Self::Apps
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub(super) index: usize,
    pub(super) depth: usize,
    pub(super) children: usize,
}

#[derive(Default)]
pub(super) struct ProcessTree {
    group_mode: bool,
    pub(super) expanded: HashSet<(u32, u64)>,
    pub(super) collapsed: HashSet<(u32, u64)>,
    pub(super) visible: Vec<Entry>,
    pub(super) peak_memory: u64,
    pub(super) counts: [usize; 4],
    branches: Vec<(u32, u64)>,
    query: String,
    options: Option<(Category, ProcessSort, bool, bool)>,
    order: Vec<usize>,
    by_pid: HashMap<u32, usize>,
    links: Vec<Links>,
    stack: Vec<(usize, usize, bool)>,
}

#[derive(Clone, Copy, Default)]
struct Links {
    first_child: Option<usize>,
    next_sibling: Option<usize>,
    children: usize,
    has_parent: bool,
    visited: bool,
}

impl ProcessTree {
    pub(super) fn invalidate(&mut self) {
        self.options = None;
        self.query.clear();
    }

    pub(super) fn has_collapsed_branch(&self) -> bool {
        !self.collapsed.is_empty() && self.branches.iter().any(|key| self.collapsed.contains(key))
    }

    pub(super) fn expand_all(&mut self) {
        for key in &self.branches {
            self.collapsed.remove(key);
        }
        self.invalidate();
    }

    pub(super) fn collapse_all(&mut self) {
        self.collapsed.extend(self.branches.iter().copied());
        self.invalidate();
    }

    pub(super) fn update(
        &mut self,
        rows: &[ProcessRow],
        query: &str,
        category: Category,
        sort: ProcessSort,
        descending: bool,
        tree: bool,
    ) {
        let query = query.trim();
        let options = (category, sort, descending, tree);
        if !self.group_mode && self.options == Some(options) && self.query == query {
            return;
        }
        self.group_mode = false;
        self.options = Some(options);
        self.query.clear();
        self.query.push_str(query);
        self.visible.clear();
        self.order.clear();
        self.branches.clear();
        self.counts.fill(0);
        self.peak_memory = 1;
        self.by_pid.clear();
        if tree || !self.collapsed.is_empty() {
            self.by_pid
                .extend(rows.iter().enumerate().map(|(i, row)| (row.pid, i)));
            self.collapsed.retain(|id| {
                self.by_pid
                    .get(&id.0)
                    .is_some_and(|&i| rows[i].identity() == *id)
            });
        }
        let needle = query.to_lowercase();
        let numeric = !needle.is_empty() && needle.bytes().all(|b| b.is_ascii_digit());
        for (index, row) in rows.iter().enumerate() {
            if !needle.is_empty() && !matches_search(row, &needle, numeric) {
                self.by_pid.remove(&row.pid);
                continue;
            }
            let kind = Category::of(row);
            self.counts[Category::All as usize] += 1;
            self.counts[kind as usize] += 1;
            if category != Category::All && category != kind {
                self.by_pid.remove(&row.pid);
                continue;
            }
            self.peak_memory = self.peak_memory.max(row.memory);
            self.order.push(index);
        }
        self.order.sort_unstable_by(|&i, &j| {
            let (a, b) = (&rows[i], &rows[j]);
            let order = match sort {
                ProcessSort::Cpu => a
                    .cpu
                    .total_cmp(&b.cpu)
                    .then_with(|| a.memory.cmp(&b.memory)),
                ProcessSort::Memory => a
                    .memory
                    .cmp(&b.memory)
                    .then_with(|| a.cpu.total_cmp(&b.cpu)),
                ProcessSort::Pid => a.pid.cmp(&b.pid),
                ProcessSort::Name => a.name.cmp(&b.name),
                ProcessSort::Arguments => a.command.cmp(&b.command),
                ProcessSort::Threads => a.threads().cmp(&b.threads()),
                ProcessSort::Owner => a.owner.cmp(&b.owner),
            };
            let order = if descending { order.reverse() } else { order };
            order.then_with(|| a.pid.cmp(&b.pid))
        });
        if tree {
            self.flatten(rows);
        } else {
            self.visible.extend(self.order.iter().map(|&index| Entry {
                index,
                depth: 0,
                children: 0,
            }));
        }
    }

    // Group summaries keep the complete app totals even if only one child matched.
    pub(super) fn grouped(
        &mut self,
        rows: &[ProcessRow],
        groups: &[super::process_groups::Group],
        query: &str,
        category: Category,
        sort: ProcessSort,
        descending: bool,
    ) {
        let options = (category, sort, descending, false);
        let query = query.trim();
        if self.group_mode && self.options == Some(options) && self.query == query {
            return;
        }
        self.group_mode = true;
        self.options = Some(options);
        self.query.clear();
        self.query.push_str(query);
        self.visible.clear();
        self.order.clear();
        self.counts.fill(0);
        self.peak_memory = 1;
        let needle = query.to_lowercase();
        let numeric = needle.bytes().all(|b| b.is_ascii_digit());
        for (i, g) in groups.iter().enumerate() {
            if !needle.is_empty()
                && !g
                    .members
                    .iter()
                    .any(|&j| matches_search(&rows[j], &needle, numeric))
            {
                continue;
            }
            let kind = Category::of(&rows[g.root]);
            self.counts[0] += 1;
            self.counts[kind as usize] += 1;
            if category != Category::All && category != kind {
                continue;
            }
            self.order.push(i);
            self.peak_memory = self.peak_memory.max(g.memory);
        }
        self.order.sort_unstable_by(|&i, &j| {
            let (a, b) = (&groups[i], &groups[j]);
            let (x, y) = (&rows[a.root], &rows[b.root]);
            let ord = match sort {
                ProcessSort::Cpu => a
                    .cpu
                    .total_cmp(&b.cpu)
                    .then_with(|| a.memory.cmp(&b.memory)),
                ProcessSort::Memory => a.memory.cmp(&b.memory),
                ProcessSort::Pid => x.pid.cmp(&y.pid),
                ProcessSort::Name => x.name.cmp(&y.name),
                ProcessSort::Owner => x.owner.cmp(&y.owner),
                ProcessSort::Arguments => x.command.cmp(&y.command),
                ProcessSort::Threads => a.threads(rows).cmp(&b.threads(rows)),
            };
            (if descending { ord.reverse() } else { ord }).then_with(|| x.pid.cmp(&y.pid))
        });
        for &i in &self.order {
            let group = &groups[i];
            self.visible.push(Entry {
                index: i,
                depth: 0,
                children: group.members.len().saturating_sub(1),
            });
            if group.members.len() > 1 && self.expanded.contains(&rows[group.root].identity()) {
                self.visible
                    .extend(group.members.iter().map(|&index| Entry {
                        index,
                        depth: 1,
                        children: 0,
                    }));
            }
        }
    }

    fn flatten(&mut self, rows: &[ProcessRow]) {
        self.links.clear();
        self.links.resize(rows.len(), Links::default());
        // Prepend in reverse sort order. Siblings share a single flat buffer.
        for &index in self.order.iter().rev() {
            let row = &rows[index];
            let Some(&parent) = row.parent.and_then(|pid| self.by_pid.get(&pid)) else {
                continue;
            };
            if index == parent || rows[parent].started > row.started {
                continue;
            }
            self.links[index].has_parent = true;
            self.links[index].next_sibling = self.links[parent].first_child.replace(index);
            if self.links[parent].children == 0 {
                self.branches.push(rows[parent].identity());
            }
            self.links[parent].children += 1;
        }
        // Walk real roots first. Recover any cycles left in a racing snapshot
        // without recursion or reintroducing descendants of collapsed nodes.
        for &index in self.order.iter().rev() {
            self.stack.push((index, 0, false));
        }
        for &index in self.order.iter().rev() {
            if !self.links[index].has_parent {
                self.stack.push((index, 0, false));
            }
        }
        while let Some((index, depth, hidden)) = self.stack.pop() {
            let link = &mut self.links[index];
            if link.visited {
                continue;
            }
            link.visited = true;
            if !hidden {
                self.visible.push(Entry {
                    index,
                    depth,
                    children: link.children,
                });
            }
            if let Some(sibling) = link.next_sibling {
                self.stack.push((sibling, depth, hidden));
            }
            if let Some(child) = link.first_child {
                let folded =
                    self.query.is_empty() && self.collapsed.contains(&rows[index].identity());
                self.stack.push((child, depth + 1, hidden || folded));
            }
        }
    }
}

fn matches_search(row: &ProcessRow, needle: &str, numeric: bool) -> bool {
    let contains = |text: &str| {
        if text.is_ascii() {
            text.as_bytes()
                .windows(needle.len())
                .any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
        } else {
            text.to_lowercase().contains(needle)
        }
    };
    numeric && row.pid.to_string().contains(needle)
        || contains(&row.name)
        || contains(&row.owner)
        || contains(&row.executable)
        || contains(&row.command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, parent: Option<u32>, name: &str) -> ProcessRow {
        ProcessRow {
            started: 10,
            pid,
            name: name.into(),
            executable: format!("/usr/bin/{name}"),
            command: String::new(),
            owner: "user".into(),
            parent,
            threads: Default::default(),
            cpu: pid as f32,
            memory: 128,
            status: String::new(),
            read: 0,
            written: 0,
            runtime: 0,
        }
    }

    #[test]
    fn group_sort_search_expand_and_return_to_list() {
        use crate::app::process_groups::ProcessGroups;
        let mut rows = [
            process(3, None, "browser"),
            process(4, Some(3), "browser"),
            process(5, None, "editor"),
        ];
        rows[1].name = "WebExtensions".into();
        rows[2].memory = 220;
        let mut apps = ProcessGroups::default();
        apps.update(&rows);
        let mut view = ProcessTree::default();
        let update = |view: &mut ProcessTree, query: &str| {
            view.grouped(
                &rows,
                &apps.groups,
                query,
                Category::All,
                ProcessSort::Memory,
                true,
            )
        };
        update(&mut view, "");
        assert_eq!(view.counts[0], 2);
        let first = &apps.groups[view.visible[0].index];
        assert_eq!(first.memory, 256);
        assert_eq!(first.root, 0);
        update(&mut view, "webextensions");
        assert_eq!(view.visible.len(), 1);
        assert_eq!(view.peak_memory, 256);
        view.expanded.insert(rows[0].identity());
        view.invalidate();
        update(&mut view, "webextensions");
        assert_eq!(
            view.visible.iter().map(|e| e.depth).collect::<Vec<_>>(),
            [0, 1, 1]
        );
        view.update(
            &rows,
            "webextensions",
            Category::All,
            ProcessSort::Memory,
            true,
            false,
        );
        assert_eq!(view.visible.len(), 1);
        assert_eq!(view.visible[0].index, 1);
        assert!(rows.iter().all(|r| r.threads.get().is_none()));
    }

    #[test]
    fn siblings_sort_locally_and_search_reveals_folded_children() {
        let rows = [
            process(5, None, "Parent"),
            process(12, Some(5), "worker"),
            process(9, Some(5), "helper"),
            process(15, Some(9), "helper child"),
        ];
        let mut model = ProcessTree::default();
        let update = |model: &mut ProcessTree, query: &str| {
            model.update(&rows, query, Category::All, ProcessSort::Cpu, true, true);
            model
                .visible
                .iter()
                .map(|e| (rows[e.index].pid, e.depth, e.children))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            update(&mut model, ""),
            [(5, 0, 2), (12, 1, 0), (9, 1, 1), (15, 2, 0)]
        );
        model.collapse_all();
        assert_eq!(update(&mut model, ""), [(5, 0, 2)]);
        assert_eq!(update(&mut model, "HELPER"), [(9, 0, 1), (15, 1, 0)]);
        assert_eq!(update(&mut model, ""), [(5, 0, 2)]);
        model.update(&rows, "", Category::All, ProcessSort::Cpu, true, false);
        assert_eq!(model.visible[0].index, 3);
        assert!(rows.iter().all(|row| row.threads.get().is_none()));
    }

    #[test]
    fn stale_parents_cycles_and_reused_ids_are_safe() {
        let mut rows = [
            process(8, Some(9), "a"),
            process(9, Some(8), "b"),
            process(10, Some(10), "self"),
            process(11, Some(99), "missing"),
        ];
        let mut model = ProcessTree::default();
        model.update(&rows, "", Category::All, ProcessSort::Pid, false, true);
        assert_eq!(
            model
                .visible
                .iter()
                .map(|e| e.index)
                .collect::<HashSet<_>>()
                .len(),
            rows.len()
        );
        model.collapse_all();
        rows[0].started += 1;
        rows[0].parent = None;
        model.update(&rows, "", Category::All, ProcessSort::Pid, false, true);
        assert!(!model.collapsed.contains(&(8, 10)));
        assert_eq!(model.visible.len(), rows.len());
        assert!(model.visible.iter().all(|e| e.depth == 0));
    }

    #[test]
    fn truncated_portal_and_filtered_peak() {
        let mut rows = [
            process(5, None, "xdg-document-portal"),
            process(6, None, "editor"),
        ];
        rows[0].name.truncate(15);
        rows[0].memory = 512;
        assert!(Category::of(&rows[0]) == Category::Services);
        let mut tree = ProcessTree::default();
        tree.update(&rows, "", Category::Apps, ProcessSort::Memory, true, true);
        assert_eq!(tree.peak_memory, 128);
    }

    #[test]
    fn category_counts_follow_search_and_ignore_folds() {
        let rows = [
            process(1, None, "systemd"),
            process(3, Some(1), "pipewire"),
            process(4, Some(3), "Éditeur"),
        ];
        let mut model = ProcessTree::default();
        model.update(&rows, "", Category::Apps, ProcessSort::Name, true, true);
        assert_eq!(model.counts, [3, 1, 1, 1]);
        assert_eq!(model.visible.len(), 1);
        assert_eq!(model.visible[0].depth, 0);
        model.update(
            &rows,
            "édi",
            Category::Services,
            ProcessSort::Name,
            true,
            true,
        );
        assert_eq!(model.counts, [1, 1, 0, 0]);
        assert!(model.visible.is_empty());
    }
}
