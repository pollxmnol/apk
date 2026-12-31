use slint::android::AndroidApp;
use slint::platform::WindowEvent;
use slint::ComponentHandle;
use std::{ffi::CString, fs, path::Path, time::Duration};

/// Unpacks assets/cfp.zip (Pieces, Sounds, Bots, ...) once per game data version.
fn unpack(app: &AndroidApp, root: &Path) -> Option<()> {
    let name = CString::new("cfp.zip").ok()?;
    let asset = app.asset_manager().open(&name)?;
    let mut zip = zip::ZipArchive::new(asset).ok()?;
    let stamp = root.join(format!(".data-{}", zip.len()));
    if !stamp.exists() {
        zip.extract(root).ok()?;
        fs::write(stamp, b"").ok()?;
    }
    Some(())
}

/// Folder holding our .so files (the only place Android lets us run an engine from).
fn lib_dir() -> Option<String> {
    let maps = fs::read_to_string("/proc/self/maps").ok()?;
    let line = maps.lines().find(|l| l.ends_with("/libcfp.so"))?;
    let path = &line[line.find('/')?..];
    Some(Path::new(path).parent()?.to_string_lossy().into_owned())
}

#[no_mangle]
fn android_main(app: AndroidApp) {
    slint::android::init(app.clone()).expect("slint");
    let Some(root) = app.internal_data_path() else { return };
    std::env::set_var("HOME", &root);
    if let Some(d) = lib_dir() {
        std::env::set_var("CFP_ENGINE", format!("{d}/libstockfish.so"));
    }
    if unpack(&app, &root).is_none() {
        return;
    }
    let root = root.to_string_lossy().into_owned();
    let _ = crate::APP_ROOT.set(root.clone());
    crate::set_log_path(format!("{}/cfp.log", crate::user_dir()));

    let ui = crate::MainWindow::new().expect("window");
    crate::create_app(&ui, &root);

    // The layout is designed for a desktop window: shrink it to fit the screen.
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(100), move || {
        let Some(ui) = weak.upgrade() else { return };
        let size = ui.window().size();
        let scale = (size.width as f32 / 1000.0).min(size.height as f32 / 660.0);
        if scale > 0.0 {
            ui.window().dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
            ui.window().dispatch_event(WindowEvent::Resized { size: size.to_logical(scale) });
        }
    });

    let _ = ui.run();
    crate::engine::engine().shutdown();
    crate::engine::bot_engine().shutdown();
}
