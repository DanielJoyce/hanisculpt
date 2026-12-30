// SPDX-License-Identifier: AGPL-3.0-only

//! What the search for a slicer finds, over a machine of the test's own
//! ([`Roots::under`]): each packaging alone, all of them in order, and none
//! (issue 318). Nothing here reads the machine the tests run on, and so
//! nothing here is skipped on one that has no slicer.

use super::*;
use hani_core::testing::Scratch;

/// Write `text` to `path`, and the folders above it.
fn lay(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a scratch tree");
    std::fs::write(path, text).expect("a scratch file");
}

/// A machine of `os` in `scratch`, with nothing installed on it.
fn machine(scratch: &Scratch, os: &'static str) -> Roots {
    Roots { os, ..Roots::under(&scratch.join("machine")) }
}

/// The application's folders in `scratch`, with a slicer looked for in
/// `roots`.
fn places(scratch: &Scratch, roots: &Roots) -> Places {
    Places::under(scratch).with_slicer_roots(roots.clone())
}

/// Every road to an install, by platform, from the one that is taken first:
/// the file, from the machine's root.
const ROADS: [(&str, &[&str]); 3] = [
    (
        "linux",
        &[
            // The AppImage called that and no more, then the highest
            // version, a release before what led to it, then any other name;
            // then the native packages; then the flatpaks, the user's own
            // before the system's and the id of today before the one before
            // it.
            "home/Applications/OrcaSlicer.AppImage",
            "home/Applications/OrcaSlicer_V2.10.0.AppImage",
            "home/Applications/OrcaSlicer_V2.4.0_aarch64.AppImage",
            "home/Applications/OrcaSlicer_V2.4.0 (1).AppImage",
            "home/Applications/OrcaSlicer_V2.4.0_Linux.AppImage",
            "home/Applications/OrcaSlicer_V2.4.0.AppImage",
            "home/Applications/OrcaSlicer_Linux_AppImage_Ubuntu2404_V2.4.0.AppImage",
            "home/Applications/OrcaSlicer_V2.4.0-RC10.AppImage",
            "home/Applications/OrcaSlicer_V2.4.0-rc2.AppImage",
            "home/Applications/OrcaSlicer_V2.4.0_beta.AppImage",
            "home/Applications/OrcaSlicer_V2.4.0-alpha.AppImage",
            "home/Applications/OrcaSlicer_Ubuntu24.04_V2.3.1.AppImage",
            "home/Applications/OrcaSlicer_nightly.AppImage",
            "home/Applications/OrcaSlicer_V2.AppImage",
            "usr/bin/orca-slicer",
            "usr/local/bin/orca-slicer",
            "home/.local/share/flatpak/exports/bin/com.orcaslicer.OrcaSlicer",
            "home/.local/share/flatpak/exports/bin/io.github.softfever.OrcaSlicer",
            "var/lib/flatpak/exports/bin/com.orcaslicer.OrcaSlicer",
            "var/lib/flatpak/exports/bin/io.github.softfever.OrcaSlicer",
        ],
    ),
    (
        "macos",
        &[
            "Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer",
            "home/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer",
        ],
    ),
    (
        "windows",
        &[
            "Program Files/OrcaSlicer/orca-slicer.exe",
            "home/AppData/Local/Programs/OrcaSlicer/orca-slicer.exe",
            "Program Files (x86)/OrcaSlicer/orca-slicer.exe",
        ],
    ),
];

#[test]
fn every_way_a_slicer_is_installed_is_found_alone() {
    for (os, roads) in ROADS {
        for road in roads {
            let scratch = Scratch::new("slicer-alone");
            let places = places(&scratch, &machine(&scratch, os));
            assert_eq!(find(&places), None, "{os}: found one where none is installed");

            let installed = scratch.join("machine").join(road);
            lay(&installed, "");
            assert_eq!(find(&places), Some(installed), "{os}: {road} was not found");
        }
    }
}

/// With all of them installed the first is taken, and as each is removed the
/// one after it.
#[test]
fn the_installs_are_taken_in_the_order_of_the_table() {
    for (os, roads) in ROADS {
        let scratch = Scratch::new("slicer-order");
        let places = places(&scratch, &machine(&scratch, os));
        let installed: Vec<PathBuf> =
            roads.iter().map(|road| scratch.join("machine").join(road)).collect();
        for path in &installed {
            lay(path, "");
        }
        for path in &installed {
            assert_eq!(find(&places).as_ref(), Some(path), "{os}: not the next in order");
            std::fs::remove_file(path).expect("it was laid");
        }
        assert_eq!(find(&places), None, "{os}: something else was taken for a slicer");
    }
}

/// `$XDG_DATA_HOME` moves the user's own flatpaks, and nothing is looked for
/// where they would otherwise be.
#[test]
fn a_flatpak_is_looked_for_in_the_data_home_the_environment_names() {
    let scratch = Scratch::new("slicer-data-home");
    let share = scratch.join("elsewhere");
    let roots = Roots { data_home: Some(share.clone()), ..machine(&scratch, "linux") };
    let places = places(&scratch, &roots);

    let usual = "machine/home/.local/share/flatpak/exports/bin/com.orcaslicer.OrcaSlicer";
    lay(&scratch.join(usual), "");
    assert_eq!(find(&places), None);

    let moved = share.join("flatpak/exports/bin/com.orcaslicer.OrcaSlicer");
    lay(&moved, "");
    assert_eq!(find(&places), Some(moved));
}

/// What is asked of the user's environment, one variable a field: one that
/// is not read is a road lost on the user's machine that no test over a
/// scratch tree would miss.
#[test]
fn the_users_roots_are_read_from_the_environment() {
    let at = crate::paths::absolute;
    let read = |os, set: &[(&str, PathBuf)]| {
        Roots::of_environment(os, &|key| {
            set.iter().find(|(name, _)| *name == key).map(|(_, path)| path.clone())
        })
    };
    let bare = Roots { os: "linux", system: Some(PathBuf::from("/")), ..Roots::default() };
    assert_eq!(read("linux", &[]), bare);

    let every = [
        ("HOME", at("home/someone")),
        ("USERPROFILE", at("home/not-this-one")),
        ("XDG_DATA_HOME", at("data")),
        ("XDG_CONFIG_HOME", at("config")),
        ("APPDATA", at("roaming")),
        ("LOCALAPPDATA", at("local")),
        ("ProgramFiles", at("programs")),
        ("ProgramFiles(x86)", at("programs-x86")),
    ];
    let user = Roots {
        home: Some(at("home/someone")),
        data_home: Some(at("data")),
        config_home: Some(at("config")),
        roaming: Some(at("roaming")),
        local: Some(at("local")),
        program_files: Some(at("programs")),
        program_files_x86: Some(at("programs-x86")),
        ..bare.clone()
    };
    assert_eq!(read("linux", &every), user);

    // Windows has no `HOME`, and what is not a whole path is none.
    let profile = [("USERPROFILE", at("home/someone"))];
    assert_eq!(read("linux", &profile).home, Some(at("home/someone")));
    let relative = [
        ("HOME", PathBuf::from("someone")),
        ("XDG_DATA_HOME", PathBuf::from("data")),
        ("XDG_CONFIG_HOME", PathBuf::from("config")),
    ];
    assert_eq!(read("linux", &relative), bare);
}

/// The user's machine is the platform this was built for, from its root.
/// That it is the one the user's `Places` have is a test of `paths.rs`.
#[test]
fn the_users_roots_are_those_of_this_platform() {
    let user = Roots::of_user();
    assert_eq!(user.os, std::env::consts::OS);
    assert_eq!(user.system.as_deref(), Some(Path::new("/")));
}

// --- the presets -------------------------------------------------------------

/// A preset directory at `path`, for a printer whose plate is `width` across,
/// last used `seconds` after the epoch.
fn lay_presets(path: &Path, width: u32, seconds: u64) {
    let name = path.file_name().and_then(std::ffi::OsStr::to_str).expect("a name");
    lay(
        &path.join("system/Maker/machine/plate.json"),
        &format!(
            r#"{{"name":"Maker One","printer_model":"One","printer_variant":"0.4",
                "print_host":"192.0.2.46","printhost_apikey":"SUPERSECRET",
                "printable_area":["0x0","{width}x0","{width}x100","0x100"]}}"#
        ),
    );
    std::fs::create_dir_all(path.join("user")).expect("a scratch tree");
    let conf = path.join(format!("{name}.conf"));
    lay(&conf, r#"{"presets":{"machine":"Maker One"}}"#);
    let used = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let file = std::fs::File::options().write(true).open(&conf).expect("it was laid");
    file.set_modified(used).expect("a time");
}

#[test]
fn the_presets_of_every_packaging_are_found() {
    let roads = [
        ("linux", "home/.config/OrcaSlicer"),
        // A fork nobody here has heard of, natively and in a sandbox.
        ("linux", "home/.config/SomebodysOrca"),
        ("linux", "home/.var/app/com.orcaslicer.OrcaSlicer/config/OrcaSlicer"),
        ("linux", "home/.var/app/org.example.Fork/config/Fork"),
        ("linux", "home/snap/orca-slicer/current/.config/OrcaSlicer"),
        ("macos", "home/Library/Application Support/OrcaSlicer"),
        ("windows", "home/AppData/Roaming/OrcaSlicer"),
        ("windows", "home/AppData/Local/Fork"),
    ];
    for (os, road) in roads {
        let scratch = Scratch::new("presets-alone");
        let places = places(&scratch, &machine(&scratch, os));
        assert_eq!(datadir(&places), None, "{os}: presets where no slicer has been");
        assert_eq!(plate_centre(&places), None);

        let presets = scratch.join("machine").join(road);
        lay_presets(&presets, 200, 1);
        assert_eq!(datadir(&places), Some(presets), "{os}: {road} was not found");
        assert_eq!(plate_centre(&places), Some((100.0, 50.0)), "{os}: {road}");
    }

    // And where `$XDG_CONFIG_HOME` says.
    let scratch = Scratch::new("presets-config-home");
    let config = scratch.join("elsewhere");
    let roots = Roots { config_home: Some(config.clone()), ..machine(&scratch, "linux") };
    lay_presets(&config.join("OrcaSlicer"), 200, 1);
    assert_eq!(datadir(&places(&scratch, &roots)), Some(config.join("OrcaSlicer")));
}

/// In order: what the user wrote down, then the presets of the slicer that
/// would be opened, then the ones last used.
#[test]
fn the_presets_read_are_those_of_the_slicer_that_would_be_opened() {
    let scratch = Scratch::new("presets-order");
    let places = places(&scratch, &machine(&scratch, "linux"));
    let home = scratch.join("machine/home");
    let native = home.join(".config/OrcaSlicer");
    let sandboxed = home.join(".var/app/com.orcaslicer.OrcaSlicer/config/OrcaSlicer");
    let [older, newer] = ["Older", "Newer"].map(|name| home.join(".config").join(name));
    let named = scratch.join("named/OrcaSlicer");
    lay_presets(&older, 10, 100);
    lay_presets(&newer, 20, 200);
    lay_presets(&named, 50, 1);

    assert_eq!(datadir(&places), Some(newer), "not the one last used");
    lay_presets(&sandboxed, 30, 1);
    lay_presets(&native, 40, 2);
    assert_eq!(datadir(&places), Some(native), "not where a native slicer keeps them");
    let flatpak = "machine/var/lib/flatpak/exports/bin/com.orcaslicer.OrcaSlicer";
    lay(&scratch.join(flatpak), "");
    assert_eq!(datadir(&places), Some(sandboxed.clone()), "not the flatpak's own");

    let conf = places.config_file("slicer.conf").expect("a scratch folder");
    lay(&conf, &format!("datadir = {}\n", named.display()));
    assert_eq!(datadir(&places), Some(named), "not the folder the user named");
    lay(&conf, "datadir = not/a/whole/path\n");
    assert_eq!(datadir(&places), Some(sandboxed), "a folder that is not there is no folder");
}

/// An installation as they are: the machine selected is the user's own copy
/// of a shipped one, saved with nothing inherited, and the process and the
/// filament name the shipped one alone (`sibling_machines`).
fn lay_a_whole_install(home: &Path) {
    let presets = home.join(".config/OrcaSlicer");
    lay_presets(&presets, 200, 1);
    lay(&presets.join("OrcaSlicer.conf"), r#"{"presets":{"machine":"Mine"}}"#);
    lay(
        &presets.join("user/default/machine/mine.json"),
        r#"{"name":"Mine","inherits":"","printer_model":"One","printer_variant":"0.4",
            "printable_area":["0x0","200x0","200x100","0x100"],
            "print_host":"192.0.2.46","printhost_apikey":"SUPERSECRET"}"#,
    );
    lay(
        &presets.join("system/Maker/process/fine.json"),
        r#"{"name":"0.20 Standard","compatible_printers":["Maker One"],"layer_height":"0.2"}"#,
    );
    lay(
        &presets.join("system/Maker/filament/Brand/pla.json"),
        r##"{"name":"Brand PLA","compatible_printers":["Maker One"],
            "filament_colour":["#010203"],"nozzle_temperature":["210"]}"##,
    );
}

/// The three presets are named, the palette's colours are the ones written,
/// and nothing of the printer's address or its key is there.
#[test]
fn an_exports_settings_bind_the_presets_and_carry_no_secret() {
    let scratch = Scratch::new("presets-body");
    let places = places(&scratch, &machine(&scratch, "linux"));
    let mut palette = crate::palette::Palette::default();
    palette.slots[0].colour = crate::palette::SlotColour::read("#ABCDEF").expect("a colour");
    assert_eq!(project_settings_body(&places, &palette), None, "settings from no slicer");

    lay_a_whole_install(&scratch.join("machine/home"));
    let body = project_settings_body(&places, &palette).expect("a whole install");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("valid JSON");
    let slots = palette.slots.len();

    // Without the process and the filament Orca invents `(yourfile.3mf)` for
    // each, which was the reported bug.
    assert_eq!(parsed["printer_settings_id"], "Mine");
    assert_eq!(parsed["print_settings_id"], "0.20 Standard");
    assert_eq!(parsed["filament_settings_id"], serde_json::json!(vec!["Brand PLA"; slots]));
    assert_eq!(parsed["nozzle_temperature"], serde_json::json!(vec!["210"; slots]));
    assert_eq!(parsed["from"], "project");

    // The palette beats the filament preset's colour, one a slot.
    let colours = parsed["filament_colour"].as_array().expect("colours");
    assert_eq!(colours[0], "#ABCDEF", "a preset colour beat the palette");
    assert_eq!(colours.len(), slots, "one colour per slot");

    for key in parsed.as_object().expect("an object").keys() {
        assert!(!is_secret(key), "the export would have carried {key}");
    }
    for leaked in ["SUPERSECRET", "192.0.2.46"] {
        assert!(!body.contains(leaked), "{leaked} reached the exported project settings");
    }
}
