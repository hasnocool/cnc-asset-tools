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
    /// Include loose files outside MIX archives as typed nodes.
    pub loose: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            parse_ini: true,
            max_entries: 100_000,
            dedupe_archives: true,
            loose: false,
        }
    }
}
