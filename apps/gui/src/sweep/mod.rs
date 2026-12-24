//! Screenshot sweep (FR-52). Under the `ui-sweep` feature the window walks the
//! scenes of a plan, asks egui for a screenshot of each and writes it as a PNG
//! with a line in `index.md`. Without the feature nothing reads the plan
//! variable: the variable names exist only in this feature's `from_env`.
//! This is a development tool: it writes files from the frame loop, once per
//! scene, never in a release build.
#![cfg_attr(not(feature = "ui-sweep"), allow(dead_code))]

pub mod plan;
pub mod png;

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use wl_backend_api::{Language, ThemeMode};

use crate::shell::Route;
use plan::{Entry, SceneDef, Size};

/// Built from two literals: the catalog scan reads a dotted word as a message
/// context.
const INDEX_FILE: &str = concat!("index", ".md");

/// What the script hands the binary, already read from the environment.
pub struct Vars {
    pub plan: Option<String>,
    pub out: Option<String>,
    pub size: Option<String>,
    pub language: Option<String>,
    pub theme: Option<String>,
}

struct Timing {
    /// From the window being ready to the first scene.
    ready: Duration,
    /// From opening a scene to asking for its screenshot.
    settle: Duration,
    /// From asking to giving up.
    reply: Duration,
}

const TIMING: Timing = Timing {
    ready: Duration::from_secs(30),
    settle: Duration::from_millis(1500),
    reply: Duration::from_secs(10),
};

enum Phase {
    Waiting,
    Settling {
        scene: &'static SceneDef,
        since: Instant,
    },
    Requested {
        scene: &'static SceneDef,
        since: Instant,
    },
    Finished,
}

/// The script of a scene that opens an editor: the key, then the text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Editor {
    Idle,
    Opened,
    Typed,
}

/// What is typed into the first field, with ascenders and descenders so that
/// the vertical alignment of text in a field can be judged.
const SAMPLE_TEXT: &str = "Aster Languages gjpqy";

pub struct Sweep {
    queue: VecDeque<Entry>,
    out: PathBuf,
    size: Size,
    language: Language,
    theme: ThemeMode,
    timing: Timing,
    started: Instant,
    resized: bool,
    phase: Phase,
    /// What of the editor script of the current scene has been sent.
    editor: Editor,
}

impl Sweep {
    pub fn new(vars: Vars) -> Result<Self, String> {
        let plan = vars.plan.ok_or("no plan file")?;
        let out = PathBuf::from(vars.out.ok_or("no output directory")?);
        if !out.is_dir() {
            return Err("the output directory does not exist".to_owned());
        }
        let size = vars
            .size
            .as_deref()
            .and_then(Size::from_token)
            .ok_or("unknown size")?;
        let language = vars
            .language
            .as_deref()
            .and_then(plan::language_from_token)
            .ok_or("unknown language")?;
        let theme = vars
            .theme
            .as_deref()
            .and_then(plan::theme_from_token)
            .ok_or("unknown theme")?;
        let text = std::fs::read_to_string(&plan).map_err(|_| "the plan file cannot be read")?;
        Ok(Self {
            queue: plan::parse_plan(&text).into(),
            out,
            size,
            language,
            theme,
            timing: TIMING,
            started: Instant::now(),
            resized: false,
            phase: Phase::Waiting,
            editor: Editor::Idle,
        })
    }

    /// Input for the frame about to be drawn: Ctrl+N then the sample text,
    /// for a scene that opens an editor. They enter before the page is drawn,
    /// as the keyboard would.
    pub fn pending_events(&mut self) -> (Vec<egui::Event>, egui::Modifiers) {
        let Phase::Settling { scene, since } = self.phase else {
            return (Vec::new(), egui::Modifiers::NONE);
        };
        if !scene.new_record {
            return (Vec::new(), egui::Modifiers::NONE);
        }
        let elapsed = since.elapsed();
        let key = |pressed| egui::Event::Key {
            key: egui::Key::N,
            physical_key: Some(egui::Key::N),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        match self.editor {
            Editor::Idle if elapsed >= self.timing.settle / 4 => {
                self.editor = Editor::Opened;
                (vec![key(true), key(false)], egui::Modifiers::COMMAND)
            }
            Editor::Opened if elapsed >= self.timing.settle / 2 => {
                self.editor = Editor::Typed;
                (
                    vec![egui::Event::Text(SAMPLE_TEXT.to_owned())],
                    egui::Modifiers::NONE,
                )
            }
            _ => (Vec::new(), egui::Modifiers::NONE),
        }
    }

    /// The scenes are all taken. The window does not wait for the guard of an
    /// editor left dirty: the sweep is a development tool.
    pub fn finished(&self) -> bool {
        matches!(self.phase, Phase::Finished)
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn theme(&self) -> ThemeMode {
        self.theme
    }

    /// One frame. `ready` is the window showing the shell; the route to open,
    /// if the scene is not on the current one, goes back to the caller.
    pub fn step(&mut self, ctx: &egui::Context, ready: bool, current: Route) -> Option<Route> {
        if matches!(self.phase, Phase::Finished) {
            return None;
        }
        if !self.resized {
            let (width, height) = self.size.inner();
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
            self.resized = true;
        }
        if !ready {
            if self.started.elapsed() > self.timing.ready {
                self.fail_all("the window never reached the shell");
            }
            ctx.request_repaint_after(Duration::from_millis(100));
            return None;
        }
        ctx.request_repaint_after(Duration::from_millis(50));
        match self.phase {
            Phase::Waiting => self.open_next(ctx, current),
            Phase::Settling { scene, since } => {
                if since.elapsed() >= self.timing.settle {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                        egui::UserData::default(),
                    ));
                    self.phase = Phase::Requested {
                        scene,
                        since: Instant::now(),
                    };
                }
                None
            }
            Phase::Requested { scene, since } => {
                let reply = ctx.input(|input| {
                    input.events.iter().find_map(|event| match event {
                        egui::Event::Screenshot { image, .. } => Some(Arc::clone(image)),
                        _ => None,
                    })
                });
                if let Some(image) = reply {
                    self.accept(scene, &image);
                } else if since.elapsed() > self.timing.reply {
                    self.fail(scene.name, "no screenshot reply");
                    self.phase = Phase::Waiting;
                }
                None
            }
            Phase::Finished => None,
        }
    }

    fn open_next(&mut self, ctx: &egui::Context, current: Route) -> Option<Route> {
        while let Some(entry) = self.queue.pop_front() {
            match entry {
                Entry::Unknown(text) => self.fail(&text, "no such scene"),
                Entry::Scene(scene) => {
                    self.editor = Editor::Idle;
                    self.phase = Phase::Settling {
                        scene,
                        since: Instant::now(),
                    };
                    return (scene.route != current).then_some(scene.route);
                }
            }
        }
        self.phase = Phase::Finished;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        None
    }

    /// Writes the screenshot of `scene` and its index line.
    fn accept(&mut self, scene: &'static SceneDef, image: &egui::ColorImage) {
        self.phase = Phase::Waiting;
        let name = plan::file_name(scene, self.size, self.language, self.theme);
        let rgba: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|pixel| pixel.to_array())
            .collect();
        let [width, height] = image.size;
        let written = png::encode_rgba(width as u32, height as u32, &rgba)
            .map_err(|_| "the image cannot be encoded")
            .and_then(|bytes| {
                std::fs::write(self.out.join(&name), bytes)
                    .map_err(|_| "the file cannot be written")
            });
        match written {
            Ok(()) => self.record(&format!("- ok `{name}`")),
            Err(reason) => self.fail(scene.name, reason),
        }
    }

    fn fail(&mut self, scene: &str, reason: &str) {
        let line = format!(
            "- FAILED `{}` ({} {} {}): {reason}",
            plan::shown(scene),
            self.size.token(),
            plan::language_token(self.language),
            plan::theme_token(self.theme)
        );
        self.record(&line);
    }

    fn fail_all(&mut self, reason: &str) {
        let waiting = std::mem::take(&mut self.queue);
        for entry in waiting {
            match entry {
                Entry::Scene(scene) => self.fail(scene.name, reason),
                Entry::Unknown(text) => self.fail(&text, reason),
            }
        }
        self.phase = Phase::Finished;
    }

    fn record(&self, line: &str) {
        let appended = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.out.join(INDEX_FILE))
            .and_then(|mut index| writeln!(index, "{line}"));
        if appended.is_err() {
            eprintln!("ui-sweep: the index cannot be written");
        }
    }
}

/// The sweep the script asked for. A request that cannot be met ends the
/// process with status 2, so that no capture is claimed.
#[cfg(feature = "ui-sweep")]
pub fn from_env() -> Option<Sweep> {
    let plan = std::env::var("WL_SWEEP_PLAN").ok()?;
    let vars = Vars {
        plan: Some(plan),
        out: std::env::var("WL_SWEEP_OUT").ok(),
        size: std::env::var("WL_SWEEP_SIZE").ok(),
        language: std::env::var("WL_SWEEP_LANG").ok(),
        theme: std::env::var("WL_SWEEP_THEME").ok(),
    };
    match Sweep::new(vars) {
        Ok(sweep) => Some(sweep),
        Err(reason) => {
            eprintln!("ui-sweep: {reason}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("wl-sweep-{label}-{}", std::process::id()));
            std::fs::remove_dir_all(&path).ok();
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn sweep(scratch: &Scratch, plan_text: &str) -> Sweep {
        let plan = scratch.0.join("plan.txt");
        std::fs::write(&plan, plan_text).unwrap();
        let out = scratch.0.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let mut sweep = Sweep::new(Vars {
            plan: Some(plan.to_string_lossy().into_owned()),
            out: Some(out.to_string_lossy().into_owned()),
            size: Some("900x640".to_owned()),
            language: Some("it".to_owned()),
            theme: Some("dark".to_owned()),
        })
        .unwrap();
        sweep.timing = Timing {
            ready: Duration::ZERO,
            settle: Duration::ZERO,
            reply: Duration::ZERO,
        };
        sweep
    }

    fn out_files(scratch: &Scratch) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(scratch.0.join("out"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn index(scratch: &Scratch) -> String {
        std::fs::read_to_string(scratch.0.join("out").join(INDEX_FILE)).unwrap_or_default()
    }

    #[test]
    fn a_scene_that_does_not_exist_is_a_failed_capture_without_a_file() {
        let scratch = Scratch::new("unknown");
        let mut sweep = sweep(&scratch, "../x\nnot a scene\n");
        let ctx = egui::Context::default();
        assert_eq!(sweep.step(&ctx, true, Route::Home), None);
        let index = index(&scratch);
        assert_eq!(index.matches("FAILED").count(), 2, "{index}");
        assert!(
            index.contains("..?x") && index.contains("no such scene"),
            "{index}"
        );
        assert_eq!(out_files(&scratch), [INDEX_FILE]);
    }

    #[test]
    fn a_scene_opens_its_route_then_writes_the_named_png_and_an_index_line() {
        let scratch = Scratch::new("scene");
        let mut sweep = sweep(&scratch, "clients\n");
        let ctx = egui::Context::default();
        assert_eq!(sweep.step(&ctx, true, Route::Home), Some(Route::Clients));
        assert_eq!(sweep.step(&ctx, true, Route::Clients), None); // settled: asks for the screenshot
        let image = egui::ColorImage::filled([2, 2], egui::Color32::RED);
        let Phase::Requested { scene, .. } = sweep.phase else {
            panic!("no request")
        };
        sweep.accept(scene, &image);
        assert_eq!(
            out_files(&scratch),
            ["clients-clients-900x640-it-dark.png", INDEX_FILE]
        );
        assert!(index(&scratch).contains("- ok `clients-clients-900x640-it-dark.png`"));
    }

    #[test]
    fn an_unanswered_request_is_a_failed_capture() {
        let scratch = Scratch::new("silent");
        let mut sweep = sweep(&scratch, "home\n");
        let ctx = egui::Context::default();
        sweep.step(&ctx, true, Route::Home);
        sweep.step(&ctx, true, Route::Home);
        sweep.step(&ctx, true, Route::Home);
        assert!(
            index(&scratch).contains("FAILED `home`"),
            "{}",
            index(&scratch)
        );
        assert_eq!(out_files(&scratch), [INDEX_FILE]);
    }

    #[test]
    fn a_window_that_never_gets_ready_fails_every_scene() {
        let scratch = Scratch::new("never");
        let mut sweep = sweep(&scratch, "home\nclients\n");
        let ctx = egui::Context::default();
        sweep.step(&ctx, false, Route::Home);
        assert_eq!(index(&scratch).matches("FAILED").count(), 2);
    }

    #[test]
    fn a_plan_or_token_that_does_not_fit_is_refused() {
        let scratch = Scratch::new("refused");
        let vars = |size: &str| Vars {
            plan: Some(scratch.0.join("missing.txt").to_string_lossy().into_owned()),
            out: Some(scratch.0.to_string_lossy().into_owned()),
            size: Some(size.to_owned()),
            language: Some("en".to_owned()),
            theme: Some("light".to_owned()),
        };
        assert!(Sweep::new(vars("900x640")).is_err(), "missing plan file");
        assert!(Sweep::new(vars("../x")).is_err(), "unknown size");
    }
}
