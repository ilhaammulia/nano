//! Application entry point, runtime setup, gamepad polling loop, and window launch.

use super::*;

pub fn run() {
    let engine = ThemeEngine::load_builtin();
    assert!(engine.active().is_some(), "no built-in theme loaded");

    // IGDB and cloud code use reqwest, which needs a Tokio runtime. GPUI polls our
    // futures on the main thread, so keep a runtime alive and entered for the whole run.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("failed to start async runtime");
    let _runtime_guard = runtime.enter();

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());

    let data_dir = if exe_dir.join("data").join("nano.db").exists() {
        exe_dir.join("data")
    } else {
        std::env::current_dir().unwrap_or_default().join("data")
    };
    fs::create_dir_all(&data_dir).expect("failed to create data dir");
    fs::create_dir_all(data_dir.join("cache").join("media")).expect("failed to create cache dir");
    fs::create_dir_all(data_dir.join("roms")).expect("failed to create roms dir");
    fs::create_dir_all(data_dir.join("saves")).expect("failed to create saves dir");
    fs::create_dir_all(data_dir.join("saves").join("states")).expect("failed to create states dir");
    fs::create_dir_all(data_dir.join("backups")).expect("failed to create backups dir");
    fs::create_dir_all(data_dir.join("themes")).expect("failed to create themes dir");
    let config_path = data_dir.join("nano.toml");
    let config = crate::application::SettingsUseCase::load(&config_path).unwrap_or_default();
    let config = Arc::new(Mutex::new(config));

    let db_path = data_dir.join("nano.db");
    let conn = database::open(db_path.to_str().unwrap_or("data/nano.db"))
        .expect("failed to open nano.db");
    // Games reference emulator rows, so they must exist before the first game is added.
    let _ = crate::application::EmulatorUseCase::ensure_emulators(&conn);
    let db = Arc::new(Mutex::new(conn));

    installer::set_root(data_dir.join("emulators"));
    crate::rom::rawg::set_data_dir(data_dir.clone());
    let shell_data_dir = data_dir.clone();
    let mut engine = Some(engine);
    gpui_kit::application().run(move |cx: &mut App| {
        // Initialize the GPUI Kit layers (component library, theme) before any window.
        gpui_kit::init(cx);
        cx.set_global(Gamepad::new());
        let audio = AudioPlayer::new();
        audio.set_enabled(config.lock().map(|c| c.ui_sounds).unwrap_or(false));
        crate::ui::components::busy::set_reduce_motion(
            config.lock().map(|c| c.reduce_motion).unwrap_or(false),
        );
        cx.set_global(audio);
        let rawg_cfg = {
            let lock = config.lock().ok();
            lock.as_deref()
                .unwrap_or(&NanoConfig::default())
                .rawg
                .clone()
        };
        let tgdb_key = config.lock().ok().map(|c| c.thegamesdb.api_key.clone()).unwrap_or_default();
        cx.set_global(RawgClient::new(rawg_cfg.api_key).with_thegamesdb(tgdb_key));
        cx.spawn(|cx: &mut AsyncApp| {
            let app = (&*cx).clone();
            async move {
                let mut gilrs = gilrs::Gilrs::new().ok();
                let mut chord = false;
                // Which controller is in the player's hands, so button pictures match it.
                let pad_info = |g: &gilrs::Gilrs, id: gilrs::GamepadId| {
                    let pad = g.gamepad(id);
                    (pad.name().to_string(), pad.vendor_id())
                };
                let mut last_info: Option<(String, Option<u16>)> = None;
                // A pad that was already plugged in before Nano started.
                let mut announce_info: Option<(String, Option<u16>)> = gilrs
                    .as_ref()
                    .and_then(|g| g.gamepads().find(|(_, p)| p.is_connected()).map(|(id, _)| pad_info(g, id)));
                loop {
                    // Only wake the window when the controller did something. Updating the
                    // global on every poll would repaint the whole UI 60 times a second.
                    let mut events = Vec::new();
                    if let Some(g) = gilrs.as_mut() {
                        // Some pads report the D-pad as buttons and others as two axes: turn
                        // the axes into buttons so both work, and let a held D-pad repeat.
                        use gilrs::ev::filter::{axis_dpad_to_button, Filter, Repeat};
                        while let Some(e) = g
                            .next_event()
                            .filter_ev(&axis_dpad_to_button, g)
                            .filter_ev(&Repeat { after: Duration::from_millis(400), every: Duration::from_millis(110) }, g)
                        {
                            events.push(e);
                        }
                    }
                    if let (Some(g), Some(e)) = (gilrs.as_ref(), events.last()) {
                        // The pad that was just used is the one to draw buttons for.
                        let info = pad_info(g, e.id);
                        if last_info.as_ref() != Some(&info) {
                            announce_info = Some(info);
                        }
                    }
                    if !events.is_empty() || chord || announce_info.is_some() {
                        let info = announce_info.take();
                        if let Some(i) = &info {
                            last_info = Some(i.clone());
                        }
                        chord = app.update_global::<Gamepad, bool>(|gp, _app| {
                            if let Some((name, vendor)) = info {
                                gp.set_controller(name, vendor);
                            }
                            gp.tick(events);
                            gp.chord_pending()
                        });
                    }
                    // No pad plugged in: only hot-plug needs noticing, so wake rarely.
                    let pad_present = gilrs.as_ref().map_or(false, |g| g.gamepads().any(|(_, p)| p.is_connected()));
                    let wait = if chord { 16 } else if pad_present { 25 } else { 250 };
                    app.background_executor().timer(Duration::from_millis(wait)).await;
                }
            }
        })
        .detach();

        // Open big (1600x900), but never larger than 92% of the screen.
        let (win_w, win_h) = match cx.primary_display() {
            Some(d) => {
                let b = d.bounds().size;
                (
                    (f32::from(b.width) * 0.92).min(1600.0).max(1000.0),
                    (f32::from(b.height) * 0.92).min(900.0).max(640.0),
                )
            }
            None => (1600.0, 900.0),
        };
        let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // Hide the OS caption; Nano draws its own title strip with window buttons.
            titlebar: Some(TitlebarOptions {
                title: Some("Nano".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        };
        eprintln!("nano: opening window ({win_w}x{win_h})");
        let window_ctx = gpui_kit::open_window(options, cx, move |_, cx| {
            let engine = engine.take().expect("shell is built once");
            let config = config.clone();
            let db = db.clone();
            let data_dir = shell_data_dir.clone();
            cx.new(|cx| NanoShell::new(engine, config, db, data_dir, cx))
        });
        eprintln!("nano: activating");
        cx.activate(true);
        eprintln!("nano: activated");
        // open_window returns a Task that only runs once the event loop is polling.
        // Dropping it cancels the window, so hand it to a spawned future and log the result.
        cx.spawn(move |_: &mut AsyncApp| async move {
            match window_ctx.await {
                Ok(_) => eprintln!("nano: window open ok"),
                Err(e) => eprintln!("nano: window open FAILED: {e:?}"),
            }
        })
        .detach();
    });
}
