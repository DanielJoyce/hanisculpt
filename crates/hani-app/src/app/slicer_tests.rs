// SPDX-License-Identifier: AGPL-3.0-only

//! The slicer the application looks for is the one its own `Places` name,
//! by its messages (issue 318). What the search finds, and in what order, is
//! `slicer/search_tests.rs`.

use super::test_support::*;
use super::*;

/// Write `text` to `path`, and the folders above it.
fn lay(path: &std::path::Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a scratch tree");
    std::fs::write(path, text).expect("a scratch file");
}

/// The folder [`app_of_its_own_over`] put an application's places in.
fn root_of(app: &Hani) -> std::path::PathBuf {
    let config = app.places.folders().next().expect("a scratch folder");
    config.parent().expect("the folder they are in").to_path_buf()
}

/// How far a 3MF's one item is moved, and the span of its vertices, along
/// `x` and along `y`.
fn placed(path: &std::path::Path) -> [(f32, f32, f32); 2] {
    let bytes = std::fs::read(path).expect("the file should be there");
    let written = String::from_utf8_lossy(&bytes);
    let within = |line: &str, name: &str| -> Option<String> {
        let (_, rest) = line.split_once(&format!("{name}=\""))?;
        Some(rest.split('"').next().unwrap_or_default().to_string())
    };
    let item = written.lines().find(|line| line.contains("<item ")).expect("an item");
    let transform = within(item, "transform").expect("a transform");
    let moved: Vec<f32> = transform.split(' ').filter_map(|word| word.parse().ok()).collect();
    [("x", moved[9]), ("y", moved[10])].map(|(axis, moved)| {
        let (low, high) = written
            .lines()
            .filter(|line| line.contains("<vertex "))
            .filter_map(|line| within(line, axis)?.parse::<f32>().ok())
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), at| {
                (low.min(at), high.max(at))
            });
        (moved, low, high)
    })
}

/// The centring half of a 3MF's place: the plate is the one of the presets
/// the application's own `slicer.conf` names, and with no slicer the model is
/// not moved.
#[test]
fn an_export_is_centred_on_the_plate_of_the_slicer_it_finds() {
    let mut app = app_of_its_own_over(10.0);
    let root = root_of(&app);
    let path = root.join("placed.3mf");
    std::fs::create_dir_all(&root).expect("a scratch folder");

    export_to(&mut app, ExportFormat::ThreeMf, &path);
    assert!(placed(&path).iter().all(|(moved, ..)| *moved == 0.0), "moved with no plate known");

    let presets = root.join("presets/OrcaSlicer");
    lay(
        &presets.join("user/default/machine/one.json"),
        r#"{"name":"One","printable_area":["0x0","200x0","200x100","0x100"]}"#,
    );
    std::fs::create_dir_all(presets.join("system")).expect("a scratch tree");
    lay(&presets.join("OrcaSlicer.conf"), r#"{"presets":{"machine":"One"}}"#);
    let conf = app.places.config_file("slicer.conf").expect("a scratch folder");
    lay(&conf, &format!("datadir = {}\n", presets.display()));

    export_to(&mut app, ExportFormat::ThreeMf, &path);
    for ((moved, low, high), centre) in placed(&path).into_iter().zip([100.0, 50.0]) {
        let middle = (low + high) / 2.0 + moved;
        assert!((middle - centre).abs() < 1.0e-2, "centred on {middle} and not on {centre}");
    }
}

/// *Open in OrcaSlicer* opens the one its places have, and says so when they
/// have none, whatever is installed where the tests run.
#[test]
fn the_slicer_opened_is_one_of_the_applications_own_places() {
    let mut app = app_of_its_own_over(10.0);
    let staged = app.places.state_file("handoff.3mf").expect("a scratch folder");

    update(&mut app, Message::OpenInSlicer);
    assert_eq!(app.status, "could not find OrcaSlicer: install it and try again");
    assert!(!staged.exists(), "exported for a slicer that is not there");

    // A program that starts, ends and says nothing, where a package puts
    // the slicer.
    #[cfg(target_os = "linux")]
    {
        let installed = root_of(&app).join("machine/usr/bin/orca-slicer");
        std::fs::create_dir_all(installed.parent().unwrap()).expect("a scratch tree");
        std::os::unix::fs::symlink("/usr/bin/true", &installed).expect("a link");
        // Stopped, it hands nothing over.
        let hold = app.long_work.hold_the_next();
        update(&mut app, Message::OpenInSlicer);
        update(&mut app, Message::LongWorkStopped);
        assert_eq!(app.status, "not opened in OrcaSlicer: stopped");
        drop(hold);
        assert!(!staged.exists(), "a stopped export was put in place");
        // Nor what could not be written.
        std::fs::create_dir_all(&staged).expect("a folder in the file's way");
        update(&mut app, Message::OpenInSlicer);
        settle_long_work(&mut app);
        assert!(app.status.starts_with("could not write"), "{}", app.status);
        std::fs::remove_dir(&staged).expect("an empty folder");
        update(&mut app, Message::OpenInSlicer);
        settle_long_work(&mut app);
        assert_eq!(
            app.status,
            format!("opened in {}", crate::files::shown_path(&installed)),
            "not handed to the slicer in its own places"
        );
        assert!(staged.is_file());
    }
}
