//! What the workbook has no place for.

/// What the pages do not show, or show in a simpler way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    /// The names of pictures that are missing, stand outside of the file or have
    /// a format that nobody here can draw.
    pub pictures: Vec<String>,
    /// Charts without a part of them, for example the bars for errors.
    pub charts: u64,
    pub chart_cell_limit: bool,
    /// The small charts that fill a cell each. They have no words.
    pub sparklines: u64,
    /// Drawings that are not a simple form. Their words are in the text.
    pub shapes: u64,
    /// Charts that nobody here can draw right, inserted documents, 3D scenes, videos and
    /// others.
    pub objects: u64,
    /// Formulas without a saved result.
    pub formulas: u64,
    /// Cells behind the last one that fits into the memory.
    pub cells: u64,
    pub has_controls: bool,
    /// Colors that depend on the values of cells, and that nobody here can tell.
    pub has_rules: bool,
    pub has_header_pictures: bool,
    /// Older values of cells, which somebody has changed since.
    pub has_changes: bool,
    /// The file goes on, but it is damaged or too large to read more of it.
    pub is_cut: bool,
}
