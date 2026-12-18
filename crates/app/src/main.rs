#[cfg(feature = "mem-probe")]
mod kprobe;
mod autosave;
mod smoke;
mod navlib;
mod report_dialog;
mod board_statistics;
mod embedded_files;
mod generators_dialog;
mod syntax_help;
mod update_notice;
mod bom_dialog;
mod database_settings;
mod image_converter;
mod pcm_dialog;
mod check_job;
mod destination_dialog;
mod job_settings;
mod remote_panel;
mod remote_symbols;
mod render_job;
mod sim_model_dialog;
mod advanced_config_dialog;
mod configure_paths;
mod footprint_assignment;
mod footprint_viewer;
mod symbol_viewer;
mod library_tables;
mod dialogs;
mod fields_table;
mod fp_fields;
mod pad_table;
mod lib_properties;
mod pin_table;
mod symbol_checker;
mod lib_fields;
mod lib_links;
mod preferences;
mod calculator;
mod setup;
mod project_manager;
mod shell;
mod test_ref;
#[cfg(all(test, windows))]
mod package_window_tests;
#[cfg(all(test, windows))]
mod interactive_bench;
mod kelvin_json;
mod simulator;
mod connect_agents;
mod first_run;
mod ai_switch;
mod ledger;
mod receipt;
mod support;
mod intro;
mod theme;
mod vcs;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

use kelvin_app::canvas::CanvasCompositor;
use rune::AppSpec;
use rune::compose::{Compositor, DeviceKey, Frame};

use shell::{State, Viewer3dGpu};

#[cfg(feature = "mem-probe")]
#[global_allocator]
static ALLOCATOR: kprobe::Counting = kprobe::Counting;

struct ShellCompositor {
    canvas: CanvasCompositor<State>,
    viewer3d: Viewer3dGpu,
    drawn: bool,
    launch: Option<shell::launch::Probe>,
    smoke: Option<smoke::Smoke>,
    adapter: Option<(DeviceKey, u64)>,
}

impl Compositor<State> for ShellCompositor {
    fn features(&self) -> wgpu::Features {
        self.canvas.features()
    }

    fn animating(&self) -> bool {
        self.smoke.is_some() || self.canvas.animating() || self.viewer3d.animating()
    }

    fn summary(&mut self, device: &wgpu::Device) -> Option<String> {
        self.canvas.summary(device)
    }

    fn render(&mut self, f: &mut Frame<'_, State>) {
        if self.drawn && let Some(probe) = self.launch.take() {
            probe.finish(&mut f.rt.state);
        }
        self.viewer3d.render(f);
        let (device, queue) = (f.device, f.queue);
        let viewer3d = &mut self.viewer3d;
        self.canvas.render_with(f, &mut |pass, site| {
            viewer3d.composite(device, queue, pass, site);
        });
        if !self.drawn {
            self.drawn = true;
            if let Some(started) = shell::STARTED.get() {
                eprintln!("kelvin: first frame {:.0} ms after start", started.elapsed().as_secs_f64() * 1000.0);
                kelvin_engine::trace::mark("first frame");
            }
        }
        let key = f.device_key();
        let adapter = match self.adapter {
            Some((held, adapter)) if held == key => adapter,
            _ => {
                let mut hasher = DefaultHasher::new();
                format!("{:?}", f.device.adapter_info()).hash(&mut hasher);
                hasher.finish()
            }
        };
        self.adapter = Some((key, adapter));
        shell::after_frame(f.rt, adapter);
        if let Some(probe) = &mut self.launch {
            probe.frame(&f.rt.state);
        }
        if let Some(smoke) = &mut self.smoke {
            smoke.frame(f);
        }
        #[cfg(feature = "mem-probe")]
        kprobe::frame(f.device);
        #[cfg(windows)]
        remote_panel::host::frame(f.rt);
    }
}

fn scroll_argv() -> Vec<String> {
    let mut argv: Vec<String> = std::env::args().skip(1).collect();
    if !argv.iter().any(|argument| argument == "--scroll-bars") {
        argv.push("--scroll-bars".into());
        argv.push("always".into());
    }
    argv
}

fn main() {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--bench-agent-host") {
        if let Err(error) = shell::benchmark_host() {
            eprintln!("Kelvin benchmark host: {error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--list-scenes") {
        for (name, _) in shell::SCENES {
            println!("{name}");
        }
        return;
    }
    let smoke = smoke::start();
    #[cfg(feature = "mem-probe")]
    kprobe::start();
    let _ = shell::STARTED.set(Instant::now());
    kelvin_engine::cache::hold_writes();
    kelvin_engine::trace::mark("main");
    #[cfg(windows)]
    if let Some(base) = kelvin_engine::project::pcm::user_cache_base() {
        kelvin_render::keep_compiled_shaders_in(base.join("kelvin").join("10.0").join("shaders"));
    }
    if !std::env::args().any(|argument| argument == "--scene" || argument == "--snap") {
        preferences::adapter::apply_at_start();
    }
    if std::env::args().any(|argument| argument == "--scene") {
        kelvin_engine::offline::forbid_network();
    } else if std::env::args().any(|argument| argument == "--snap") {
        kelvin_engine::cache::turn_off();
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let arguments: Vec<String> = std::env::args().collect();
        let paths: Vec<std::path::PathBuf> = arguments.iter().skip(1).filter(|argument| !argument.starts_with('-')).map(std::path::PathBuf::from).collect();
        let helper = smoke.is_some() || arguments.iter().any(|argument| matches!(argument.as_str(), "--scene" | "--snap" | "--new-drawing-sheet" | "--calculator")) || shell::gerbview::is_gerber_set(&paths);
        if !helper && !rune::single_instance("dev.kelvin.Kelvin") {
            return;
        }
    }
    let saved = shell::frame::load();
    let spec = AppSpec {
        min_size: Some((960.0, 640.0)),
        scenes: shell::SCENES,
        fonts: theme::text::FONTS,
        families: theme::text::FAMILIES,
        setup: Some(shell::setup),
        poll: Some(shell::poll),
        on_key: Some(shell::on_key),
        hold: Some(shell::holds),
        hold_input: Some(shell::holds_input),
        ..AppSpec::new("Kelvin", (1440.0, 900.0), shell::init, shell::view)
    };
    let app = rune::App::new(spec).args(scroll_argv()).modifier_keys().standard_menus().guard_close(shell::leaving::holds, shell::leaving::asked).on_close(shell::leaving::left).on_quit(shell::leaving::left).on_open_file(shell::os_open::open_from_os).on_reopen(shell::os_open::reopened);
    shell::leaving::connect(&app.handle());
    shell::native_menu::connect(&app.handle());
    let app = if cfg!(target_os = "macos") { app.titlebar(shell::titlebar::mac_titlebar()) } else { app };
    #[cfg(windows)]
    {
        let handle = app.handle();
        remote_panel::host::connect(std::rc::Rc::new(move || handle.wake()));
    }
    let app = {
        let handle = app.handle();
        app.on_window(shell::frame::window_hook(handle))
    };
    let app = app.compositor(ShellCompositor { canvas: CanvasCompositor::new(shell::canvases, shell::workspace::parked_scenes), viewer3d: Viewer3dGpu::default(), drawn: false, launch: shell::launch::Probe::start(), smoke, adapter: None });
    rune::run_windows(move |displays| [rune::WindowSpec::from_app("main", shell::frame::placed(app, saved, displays))]);
}
