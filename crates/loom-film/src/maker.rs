use loom_render::wgpu::{AdapterInfo, Backend};

/// The program and its arguments that name the model of this machine.
pub const MACHINE: &[&str] = if cfg!(target_os = "macos") {
    &["/usr/sbin/sysctl", "-n", "hw.model"]
} else if cfg!(windows) {
    &["cmd", "/c", "echo %PROCESSOR_IDENTIFIER%"]
} else {
    &["cat", "/sys/devices/virtual/dmi/id/product_name"]
};

/// The program and its arguments that name this machine's OS and its version.
pub const OS: &[&str] = if cfg!(target_os = "macos") {
    &["/usr/bin/sw_vers"]
} else if cfg!(windows) {
    &["cmd", "/c", "ver"]
} else {
    &["uname", "-srm"]
};

/// What draws frames: the model of the machine, its OS, its GPU and the driver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Maker {
    pub machine: String,
    pub os: String,
    pub gpu: String,
    pub driver: String,
}

/// Whether `said` is something, in one line and with one space between its words, as `one_line` gives it.
pub fn plain(said: &str) -> bool {
    !said.is_empty() && !said.contains(char::is_control) && one_line(said) == said
}

pub fn one_line(said: &str) -> String {
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `said` names something: `wgpu` puts `?`, or a version of noughts, for what a driver does not tell.
pub fn told(said: &str) -> bool {
    let untold = |word| ["?", "0.0.0.0"].contains(&word);
    !said.trim().is_empty() && !said.split_whitespace().any(untold)
}

fn driver(gpu: &AdapterInfo, os: &str) -> String {
    let (name, more) = (gpu.driver.as_str(), gpu.driver_info.as_str());
    let own = one_line(&format!("{name} {more}"));
    let needed: &[&str] = match gpu.backend {
        Backend::Metal if own.is_empty() => return os.into(),
        Backend::Metal => &[&own],
        Backend::Vulkan => &[name, more],
        Backend::Dx12 => &[name],
        Backend::Gl => &[more],
        Backend::Noop | Backend::BrowserWebGpu => &[],
    };
    let known = !needed.is_empty() && needed.iter().all(|part| told(part));
    if known { own } else { String::new() }
}

impl Maker {
    /// From what `MACHINE` and `OS` print, and what the GPU says of itself. On Metal the driver is the OS's own. A GPU, or a driver elsewhere, that does not tell its name or version is left blank, and a record with a blank part is refused.
    #[must_use]
    pub fn new(machine: &str, os: &str, gpu: &AdapterInfo) -> Self {
        let labels = |word: &&str| !word.ends_with(':');
        let os: Vec<_> = os.split_whitespace().filter(labels).collect();
        let os = os.join(" ");
        Self {
            machine: one_line(&machine.replace(", ", " ")),
            gpu: if told(&gpu.name) {
                one_line(&format!("{} through {}", gpu.name, gpu.backend))
            } else {
                String::new()
            },
            driver: driver(gpu, &os),
            os,
        }
    }

    /// Whether it draws every byte as `other` does: the same GPU, driver and OS, on whichever machine. One that is not told is like no other.
    #[must_use]
    pub fn repeats(&self, other: &Self) -> bool {
        let known = [&self.gpu, &self.driver, &self.os];
        known.into_iter().all(|part| told(part)) && self.apart(other).is_none()
    }

    pub(crate) fn parts(&self) -> [(&'static str, &str); 4] {
        [
            ("machine", &self.machine),
            ("os", &self.os),
            ("gpu", &self.gpu),
            ("driver", &self.driver),
        ]
    }

    pub(crate) fn apart<'a>(&'a self, other: &'a Self) -> Option<[&'a str; 3]> {
        let parts = [
            ["GPU", &self.gpu, &other.gpu],
            ["driver", &self.driver, &other.driver],
            ["OS", &self.os, &other.os],
        ];
        parts.into_iter().find(|[_, one, other]| one != other)
    }
}
