//! Session logger: recent entries for the in-app panel, mirrored to stderr and
//! an optional file. Debug lines are only recorded when `--debug` is set.

use std::fs::File;
use std::io::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn tag(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }

    pub fn color(self) -> u32 {
        match self {
            Level::Debug => 0x00_88_99_AA,
            Level::Info => 0x00_CC_CC_DD,
            Level::Warn => 0x00_FF_D8_6C,
            Level::Error => 0x00_FF_88_88,
        }
    }
}

pub struct Line {
    pub level: Level,
    pub text: String,
}

pub struct Log {
    pub lines: Vec<Line>,
    pub debug: bool,
    pub visible: bool,
    file: Option<File>,
    path: Option<String>,
}

impl Log {
    pub fn new(debug: bool, path: Option<&str>) -> Log {
        let file = path.and_then(|p| File::create(p).ok());
        Log {
            lines: Vec::new(),
            debug,
            visible: false,
            file,
            path: path.map(|p| p.to_string()),
        }
    }

    pub fn file_path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    pub fn log(&mut self, level: Level, text: impl Into<String>) {
        if level == Level::Debug && !self.debug {
            return;
        }
        let text = text.into();
        eprintln!("[{}] {}", level.tag(), text);
        if let Some(f) = &mut self.file {
            let _ = writeln!(f, "[{}] {}", level.tag(), text);
            let _ = f.flush();
        }
        self.lines.push(Line { level, text });
        if self.lines.len() > 2000 {
            self.lines.drain(..500);
        }
    }

    pub fn debug(&mut self, text: impl Into<String>) {
        self.log(Level::Debug, text);
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.log(Level::Info, text);
    }

    pub fn warn(&mut self, text: impl Into<String>) {
        self.log(Level::Warn, text);
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.log(Level::Error, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_lines_filtered_without_flag() {
        let mut l = Log::new(false, None);
        l.debug("hidden");
        l.error("shown");
        assert_eq!(l.lines.len(), 1);
        assert_eq!(l.lines[0].level, Level::Error);
    }

    #[test]
    fn debug_lines_kept_with_flag() {
        let mut l = Log::new(true, None);
        l.debug("kept");
        assert_eq!(l.lines.len(), 1);
    }
}
