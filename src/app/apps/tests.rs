use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A private directory that is removed when the test ends.
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sysdash-apps-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, body: &str) -> String {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, body).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn launcher(&self, path: &str, keys: &str) {
        self.write(
            path,
            &format!("[Desktop Entry]\nType=Application\n{keys}\n"),
        );
    }

    fn package(&self, name: &str, extra: &str, files: &str) {
        self.write(
            &format!("db/{name}-1/desc"),
            &format!("%NAME%\n{name}\n\n%VERSION%\n1-1\n\n%SIZE%\n100\n\n{extra}"),
        );
        self.write(
            &format!("db/{name}-1/files"),
            &format!("%FILES%\n{files}\n"),
        );
    }

    fn sources(&self) -> Sources {
        Sources {
            launchers: vec![self.0.join("user"), self.0.join("system")],
            pacman: self.0.join("db"),
            dpkg: self.0.join("dpkg"),
            apt: self.0.join("extended_states"),
            snap: [self.0.join("snap"), self.0.join("images")],
            home: self.0.join("home"),
            desktops: "Hyprland".into(),
            ..Sources::default()
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn app<'a>(library: &'a Library, id: &str) -> &'a Installed {
    library.apps.iter().find(|a| a.id == id).unwrap()
}

#[test]
fn launchers_are_localized_filtered_and_overridden() {
    let f = Fixture::new();
    f.launcher(
        "system/a.desktop",
        "Name=Files\nName[es_AR]=Archivos\nGenericName=Manager\nExec=a %U\n[Desktop Action x]\nName=Wrong",
    );
    f.launcher(
        "system/kde/b.desktop",
        "Name=B\\sB\nComment=Hi\nComment[es]=Hola\nKeywords=web;\nKeywords[es]=red;",
    );
    f.launcher("user/hidden.desktop", "Name=H\nHidden=true");
    f.launcher("system/hidden.desktop", "Name=H");
    f.launcher("system/gnome.desktop", "Name=G\nOnlyShowIn=GNOME;");
    f.launcher("system/not.desktop", "Name=N\nNotShowIn=Hyprland;");
    f.launcher("system/try.desktop", "Name=T\nTryExec=/nonexistent/program");
    let found = desktop::scan(&f.sources().launchers, "Hyprland");
    let ids: Vec<_> = found.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["a.desktop", "kde-b.desktop"]);
    assert_eq!(found[0].name, ["Archivos", "Files"]);
    assert_eq!(found[0].about, ["Manager", "Manager"]);
    assert_eq!(found[0].argv, ["a"]);
    assert_eq!(found[1].name, ["B B", "B B"]);
    assert_eq!(found[1].about, ["Hola", "Hi"]);
    assert_eq!(found[1].keywords, "red; web;");
}

#[test]
fn categories_pick_the_section_people_expect() {
    let f = Fixture::new();
    for (i, (categories, expected)) in [
        ("Network;FileTransfer;Game;", Kind::Games),
        ("Games;", Kind::Games),
        ("Utility;TextEditor;Development;IDE;", Kind::Development),
        ("Office;FlowChart;Graphics;", Kind::Office),
        ("System;TerminalEmulator;", Kind::System),
        ("Network;WebBrowser;", Kind::Internet),
        ("AudioVideo;Recorder;", Kind::Media),
        ("AudioVideo;Mixer;Settings;", Kind::Media),
        ("Utility;TextEditor;", Kind::Utilities),
        ("Utility;Settings;", Kind::System),
        ("Science;", Kind::Learning),
        ("Qt;KDE;Documentation;", Kind::Utilities),
        ("Qt;Player;", Kind::Media),
        ("X-Own;", Kind::Other),
    ]
    .into_iter()
    .enumerate()
    {
        f.launcher(
            &format!("system/{i:02}.desktop"),
            &format!("Name={i}\nCategories={categories}"),
        );
        let found = desktop::scan(&f.sources().launchers, "");
        assert_eq!(found[i].kind, expected, "{categories}");
    }
}

#[test]
fn packages_own_launchers_and_the_rest_are_terminal_programs() {
    let f = Fixture::new();
    f.launcher(
        "system/suite-writer.desktop",
        "Name=Writer\nCategories=Office;\nExec=suite -w",
    );
    f.launcher(
        "system/suite-calc.desktop",
        "Name=Calc\nCategories=Office;\nExec=suite -c",
    );
    // The user's copy under another id must not add a second application.
    f.launcher(
        "user/copy.desktop",
        "Name=Writer\nCategories=Office;\nExec=suite -w",
    );
    f.launcher(
        "user/elsewhere.desktop",
        "Name=Tool\nExec=/usr/lib/tool/run",
    );
    f.package(
        "suite",
        "%VALIDATION%\npgp\n",
        "usr/bin/suite\nusr/share/applications/suite-writer.desktop\nusr/share/applications/suite-calc.desktop",
    );
    f.package(
        "tool",
        "%VALIDATION%\nnone\n",
        "usr/lib/tool/\nusr/lib/tool/run",
    );
    f.package(
        "cli",
        "%DESC%\nDoes things\n",
        "usr/bin/\nusr/bin/Cli\n\n%BACKUP%\nusr/bin/no",
    );
    f.package("dependency", "%REASON%\n1\n", "usr/bin/dep");
    f.package("library", "", "usr/lib/x.so");
    let library = f.sources().scan().library;

    let mut ids: Vec<_> = library.apps.iter().map(|a| a.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        [
            "elsewhere.desktop",
            "pkg:cli",
            "suite-calc.desktop",
            "suite-writer.desktop"
        ]
    );
    assert_eq!(app(&library, "elsewhere.desktop").origin, Origin::Aur);
    let writer = app(&library, "suite-writer.desktop");
    assert_eq!(writer.origin, Origin::Repository);
    assert_eq!(
        (writer.package.as_deref(), writer.size),
        (Some("suite"), 100)
    );
    let cli = app(&library, "pkg:cli");
    assert_eq!(
        (cli.kind, cli.about[0].as_str()),
        (Kind::Terminal, "Does things")
    );
    assert_eq!(cli.programs, ["cli"]);
    let office = library
        .folders
        .iter()
        .find(|f| f.kind == Kind::Office)
        .unwrap();
    assert_eq!(office.size, 100);
    assert_eq!(library.size, 300);
}

#[test]
fn debian_packages_give_their_size_and_origin() {
    let f = Fixture::new();
    f.launcher("system/gimp.desktop", "Name=GIMP\nExec=gimp-3 %U");
    f.write(
        "dpkg/status",
        "Package: gimp\nStatus: install ok installed\nPriority: optional\nInstalled-Size: 2\nVersion: 3:1.2-1\nDescription: Paint\n more\n\n\
         Package: libx\nStatus: install ok installed\nArchitecture: amd64\nInstalled-Size: 1\n\n\
         Package: gimp-data-extra\nSource: gimp (1.2)\nStatus: install ok installed\nInstalled-Size: 3\n\n\
         Package: gimp-help\nStatus: install ok installed\nInstalled-Size: 50\n\n\
         Package: tar\nStatus: install ok installed\nPriority: required\n\n\
         Package: gone\nStatus: deinstall ok config-files\n\n\
         Package: tmux\nStatus: install ok installed\nPriority: optional\nInstalled-Size: 1\nDescription: Multiplexer\n",
    );
    f.write(
        "dpkg/info/gimp.list",
        "/.\n/usr/bin\n/usr/bin/gimp-3\n/usr/share/applications/gimp.desktop\n",
    );
    for (name, path) in [
        ("libx:amd64", "/usr/bin/x-helper"),
        ("tar", "/bin/tar"),
        ("gone", "/usr/bin/gone"),
        ("tmux", "/usr/bin/tmux"),
    ] {
        f.write(&format!("dpkg/info/{name}.list"), path);
    }
    f.write("extended_states", "Package: libx\nAuto-Installed: 1\n\nPackage: gimp-data-extra\nAuto-Installed: 1\n\nPackage: gimp-help\nAuto-Installed: 1\n");
    let library = f.sources().scan().library;
    let mut ids: Vec<_> = library.apps.iter().map(|a| a.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["gimp.desktop", "pkg:tmux"]);
    let gimp = app(&library, "gimp.desktop");
    assert_eq!((gimp.origin, gimp.size), (Origin::Deb, 5 * 1024));
    assert_eq!(gimp.version, "3:1.2-1");
    assert!(gimp.installed > 0);
    assert_eq!(app(&library, "pkg:tmux").about[0], "Multiplexer");
}

#[test]
fn rpm_lists_are_split_into_packages() {
    let f = Fixture::new();
    let reasons = f.write(
        "packages.toml",
        "[packages]\n\"tmux.x86_64\" = {reason = \"User\"}\n\"glibc.x86_64\" = {reason = \"Dependency\"}\n",
    );
    let requested = packages::requested(Path::new(&reasons));
    let list = "\ttmux\t3.5-1\t100\t7\ttmux.src.rpm\tA multiplexer\n/usr/bin/tmux\n/usr/share/applications/kde/t.desktop\n\
                \tglibc\t2-1\t200\t8\tglibc.src.rpm\tLibrary\n/usr/bin/ldd\n\tempty\t1-1\t0\t9\t(none)\tNothing\n";
    let mut found = packages::Packages::default();
    found.parse_rpm(list.as_bytes(), &requested, &HashSet::from(["usr/bin/ldd"]));
    let names: Vec<_> = found
        .all
        .iter()
        .map(|p| (p.name.as_str(), p.explicit))
        .collect();
    assert_eq!(names, [("tmux", true), ("glibc", false), ("empty", false)]);
    let tmux = &found.all[0];
    assert_eq!((tmux.size, tmux.installed), (100, 7));
    assert_eq!((tmux.bins.len(), &*tmux.launchers[0]), (1, "kde-t.desktop"));
    assert_eq!(tmux.about, "A multiplexer");
    assert_eq!(found.owners["usr/bin/ldd"], 1);
}

#[test]
fn snaps_with_programs_are_listed_and_bases_are_not() {
    let f = Fixture::new();
    for (name, yaml) in [
        (
            "web",
            "name: web\nversion: \"9.1\"\nsummary: Browser\napps:\n  web:\n    command: x\n",
        ),
        (
            "cli",
            "name: cli\nversion: 2\napps:\n  cli:\n    environment:\n      A: b\n  other:\n    command: y\nplugs:\n  z:\n",
        ),
        ("core", "name: core\ntype: base\napps:\n  no:\n"),
        ("content", "name: content\nversion: 1\n"),
        (
            "service",
            "name: service\napps:\n  run:\n    command: x\n    daemon: simple\n",
        ),
    ] {
        f.write(&format!("snap/{name}/7/meta/snap.yaml"), yaml);
        std::os::unix::fs::symlink("7", f.0.join(format!("snap/{name}/current"))).unwrap();
        f.write(&format!("images/{name}_7.snap"), "12345");
    }
    f.launcher(
        "system/web_web.desktop",
        "Name=Web\nX-SnapInstanceName=web\nExec=/snap/bin/web %u",
    );
    let library = f.sources().scan().library;
    assert_eq!(library.apps.len(), 2);
    let web = app(&library, "web_web.desktop");
    assert_eq!((web.origin, web.size), (Origin::Snap, 5));
    assert_eq!(web.version, "9.1");
    let cli = app(&library, "snap:cli");
    assert_eq!(cli.programs, ["cli", "other"]);
    assert_eq!(cli.kind, Kind::Terminal);
}

#[test]
fn without_sizes_the_sections_weigh_what_they_hold() {
    let f = Fixture::new();
    f.launcher("system/a.desktop", "Name=A\nCategories=Game;\nExec=a");
    f.launcher("system/b.desktop", "Name=B\nCategories=Game;\nExec=b");
    f.launcher("system/c.desktop", "Name=C\nCategories=Network;\nExec=c");
    let library = f.sources().scan().library;
    assert_eq!((library.size, library.weights()), (0, vec![1., 2.]));
}

#[test]
fn appimages_and_local_programs_take_their_data_from_the_file() {
    let f = Fixture::new();
    let image = f.write("home/Apps/Demo_1.AppImage", "12345");
    f.launcher(
        "user/demo.desktop",
        &format!("Name=Demo App (1.2.3)\nExec=env A=1 \"{image}\" --x %U"),
    );
    f.launcher("user/java.desktop", "Name=Game\nExec=java -jar /x.jar");
    // What a system program needs is elsewhere, so the size of the file would mislead.
    f.launcher("system/tool.desktop", "Name=Tool\nExec=/bin/ls");
    let scan = f.sources().scan();
    let demo = app(&scan.library, "demo.desktop");
    assert_eq!(demo.name, ["Demo App", "Demo App"]);
    assert_eq!((demo.version.as_str(), demo.size), ("1.2.3", 5));
    assert_eq!(demo.origin, Origin::AppImage);
    assert!(demo.installed > 0);
    assert!(scan.programs.contains_key("demo-app"));
    assert!(scan.programs.contains_key("demo_1.appimage"));
    assert_eq!(app(&scan.library, "tool.desktop").size, 0);
    let game = app(&scan.library, "java.desktop");
    assert_eq!((game.origin, game.size), (Origin::Local, 0));
    assert!(game.programs.is_empty());
    assert_eq!(split_version("Tracer (PTSA)"), ("Tracer (PTSA)", ""));
}

#[test]
fn a_shared_program_belongs_to_the_launcher_that_is_named_after_it() {
    let f = Fixture::new();
    f.launcher(
        "system/foot-server.desktop",
        "Name=Server\nExec=foot --server",
    );
    f.launcher("system/foot.desktop", "Name=Foot\nExec=foot");
    f.launcher(
        "system/foot-settings.desktop",
        "Name=Settings\nExec=foot-settings\nStartupWMClass=foot",
    );
    f.launcher("user/mine.desktop", "Name=Mine\nExec=/usr/bin/env mine");
    f.package(
        "mine",
        "",
        "usr/bin/mine\nusr/share/applications/mine.desktop",
    );
    let override_path = f.write("home/bin/mine", "#!");
    f.launcher(
        "user/mine.desktop",
        &format!("Name=Mine\nExec={override_path}"),
    );
    let scan = f.sources().scan();
    assert_eq!(scan.library.apps[scan.programs["foot"]].id, "foot.desktop");
    // A user's own build replaces the packaged launcher without listing the package again.
    assert!(scan.library.apps.iter().all(|a| a.id != "pkg:mine"));
    assert_eq!(app(&scan.library, "mine.desktop").origin, Origin::Local);
}

#[test]
fn flatpak_sizes_are_parsed() {
    let found = packages::parse_flatpak("org.a\t1.2\t7.9\u{a0}MB\norg.b\t\t1.0 GB\n\n");
    assert_eq!(
        (found["org.a"].version.as_str(), found["org.a"].size),
        ("1.2", 7_900_000)
    );
    assert_eq!(found["org.b"].size, 1_000_000_000);
}

fn row(pid: u32, parent: Option<u32>, executable: &str, name: &str) -> ProcessRow {
    ProcessRow {
        started: 1,
        pid,
        name: name.into(),
        executable: executable.into(),
        owner: "user".into(),
        parent,
        command: String::new(),
        threads: Default::default(),
        cpu: 1.,
        memory: 10,
        read: 0,
        written: 0,
        runtime: 0,
        status: String::new(),
    }
}

#[test]
fn usage_adds_helpers_and_ignores_shared_runtimes() {
    let f = Fixture::new();
    f.launcher("system/web.desktop", "Name=Web\nExec=browser %U");
    f.launcher("system/site.desktop", "Name=Site\nExec=browser --app=x");
    f.launcher(
        "system/script.desktop",
        "Name=Script\nExec=python3 /x.py\nStartupWMClass=Script",
    );
    f.launcher("system/office.desktop", "Name=Office\nExec=start-office");
    f.package("suite-bin", "", "usr/share/applications/office.desktop");
    let mut shelf = Shelf::default();
    shelf.accept(f.sources().scan());
    let rows = [
        row(1, None, "/opt/web/Browser", "browser"),
        row(2, Some(1), "/opt/web/plugin-container", "Web Content"),
        row(3, None, "/usr/bin/python3", "script"),
        row(4, None, "/usr/bin/python3", "python3"),
        row(5, None, "/usr/lib/suite/program/main.bin", "main.bin"),
    ];
    shelf.track(&rows);
    let usage = |shelf: &Shelf, id: &str| {
        let apps = &shelf.library().unwrap().apps;
        shelf.usage(apps.iter().position(|a| a.id == id).unwrap())
    };
    assert_eq!(
        usage(&shelf, "web.desktop"),
        Some(Usage {
            cpu: 2.,
            memory: 20
        })
    );
    assert_eq!(usage(&shelf, "site.desktop"), None);
    assert_eq!(
        usage(&shelf, "script.desktop"),
        Some(Usage {
            cpu: 1.,
            memory: 10
        })
    );
    assert!(usage(&shelf, "office.desktop").is_some());
    // A new scan keeps the running totals until the next snapshot.
    shelf.accept(f.sources().scan());
    assert!(usage(&shelf, "web.desktop").is_some());
    shelf.track(&[]);
    assert_eq!(usage(&shelf, "web.desktop"), None);
}

#[test]
fn the_worker_answers_and_a_dead_one_leaves_an_empty_library() {
    let ctx = egui::Context::default();
    let mut shelf = Shelf::default();
    let started = Instant::now();
    while shelf.library().is_none() && started.elapsed() < Duration::from_secs(5) {
        shelf.load(&ctx);
        std::thread::yield_now();
    }
    assert!(shelf.library().unwrap().apps.is_empty());
    let mut shelf = Shelf {
        pending: Some(mpsc::channel().1),
        ..Shelf::default()
    };
    shelf.load(&ctx);
    assert!(shelf.library().unwrap().apps.is_empty());
}
