//! Scan options.

/// Options for [`crate::scan_root`].
#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// Parse INI content inside archives for reference edges.
    pub parse_ini: bool,
    /// Cap on total entry nodes (0 = unlimited).
    pub max_entries: usize,
    /// Skip archives whose (name, size) was already scanned.
    pub dedupe_archives: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            parse_ini: true,
            max_entries: 100_000,
            dedupe_archives: true,
        }
    }
}
