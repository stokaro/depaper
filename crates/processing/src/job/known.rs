//! The entries of objects that a kept page can have.
//!
//! The first list of each pair is used or copied. The second one does not
//! change how a page looks, and it is left out. An entry that is in neither
//! list is a reason for a picture, so that nothing is left out without a word.

use crate::pdf::{Checked, Dictionary};

/// Fonts, pictures, colors, shadings, functions and graphics states.
pub const PARTS: [&[&str]; 2] = [
    &[
        "Type",
        "Subtype",
        "Length",
        "Filter",
        "DecodeParms",
        // Compression
        "Predictor",
        "Colors",
        "BitsPerComponent",
        "Columns",
        "Rows",
        "K",
        "EndOfLine",
        "EndOfBlock",
        "EncodedByteAlign",
        "BlackIs1",
        "DamagedRowsBeforeError",
        "JBIG2Globals",
        "ColorTransform",
        // Pictures
        "Width",
        "Height",
        "ColorSpace",
        "Intent",
        "ImageMask",
        "Mask",
        "SMask",
        "Matte",
        "Decode",
        // Colors
        "N",
        "Range",
        "WhitePoint",
        "BlackPoint",
        "Gamma",
        "Matrix",
        // Shadings and functions
        "ShadingType",
        "Background",
        "BBox",
        "Domain",
        "Coords",
        "Function",
        "Extend",
        "BitsPerCoordinate",
        "BitsPerFlag",
        "VerticesPerRow",
        "FunctionType",
        "Size",
        "BitsPerSample",
        "Order",
        "Encode",
        "C0",
        "C1",
        "Functions",
        "Bounds",
        // Graphics states
        "LW",
        "LC",
        "LJ",
        "ML",
        "D",
        "FL",
        "SM",
        "SA",
        "OP",
        "op",
        "OPM",
        "AIS",
        "TK",
        "RI",
        "CA",
        "ca",
        "BM",
        // Fonts
        "BaseFont",
        "FirstChar",
        "LastChar",
        "Widths",
        "FontDescriptor",
        "Encoding",
        "ToUnicode",
        "DescendantFonts",
        "CIDSystemInfo",
        "Registry",
        "Ordering",
        "Supplement",
        "W",
        "DW",
        "CIDToGIDMap",
        "FontName",
        "FontFamily",
        "FontStretch",
        "FontWeight",
        "Flags",
        "FontBBox",
        "ItalicAngle",
        "Ascent",
        "Descent",
        "Leading",
        "CapHeight",
        "XHeight",
        "StemV",
        "StemH",
        "AvgWidth",
        "MaxWidth",
        "MissingWidth",
        "FontFile",
        "FontFile2",
        "FontFile3",
        "Length1",
        "Length2",
        "Length3",
        "BaseEncoding",
        "Differences",
    ],
    &[
        "AF",
        "Alternate",
        "Alternates",
        "AntiAlias",
        "CharSet",
        "CIDSet",
        "CMapName",
        "DL",
        "DW2",
        "ID",
        "Interpolate",
        "Lang",
        "LastModified",
        "Measure",
        "Metadata",
        "Name",
        "PieceInfo",
        "PtData",
        "StructParent",
        "Style",
        "W2",
        // Fonts for vertical lines are not kept.
        "WMode",
    ],
];

/// `Annots` is here because links are copied and all other notes are drawn into
/// the page.
pub const PAGE: [&[&str]; 2] = [
    &[
        "Type",
        "Parent",
        "Resources",
        "MediaBox",
        "CropBox",
        "Rotate",
        "Contents",
        "Annots",
        "Group",
    ],
    &[
        "ProcSet",
        "BleedBox",
        "TrimBox",
        "ArtBox",
        "BoxColorInfo",
        "LastModified",
        "Metadata",
        "PieceInfo",
        "StructParents",
        "Thumb",
        "B",
        "Tabs",
        "ID",
        "PZ",
        "Dur",
        "Trans",
        "AA",
        "PresSteps",
        "TemplateInstantiated",
        "SeparationInfo",
        "AF",
        "VP",
        "DPart",
    ],
];

pub const IMAGE: [&[&str]; 2] = [
    &[
        "Type",
        "Subtype",
        "Length",
        "Filter",
        "DecodeParms",
        "Width",
        "Height",
        "ColorSpace",
        "BitsPerComponent",
        "Intent",
        "ImageMask",
        "Mask",
        "SMask",
        "Matte",
        "Decode",
    ],
    &[
        "Name",
        "DL",
        "StructParent",
        "ID",
        "Metadata",
        "Interpolate",
        "Alternates",
        "AF",
        "Measure",
        "PtData",
        "LastModified",
        "PieceInfo",
    ],
];

pub const FORM: [&[&str]; 2] = [
    &[
        "Type",
        "Subtype",
        "Length",
        "Filter",
        "DecodeParms",
        "BBox",
        "Matrix",
        "Resources",
        "Group",
    ],
    &[
        "FormType",
        "Name",
        "DL",
        "Metadata",
        "PieceInfo",
        "LastModified",
        "StructParent",
        "StructParents",
        "AF",
        "Measure",
        "PtData",
    ],
];

/// A font of the kind Type 3: each letter is a drawing.
pub const DRAWN_FONT: [&[&str]; 2] = [
    &[
        "Type",
        "Subtype",
        "FontBBox",
        "FontMatrix",
        "CharProcs",
        "Encoding",
        "FirstChar",
        "LastChar",
        "Widths",
        "FontDescriptor",
        "Resources",
        "ToUnicode",
    ],
    &[
        "Name",
        "BaseFont",
        // Chrome writes it, but it has a meaning only for other fonts.
        "CIDToGIDMap",
        "Metadata",
        "PieceInfo",
        "LastModified",
    ],
];

/// A picture that stands in the content, with the short and the long names.
pub const INNER_IMAGE: [&[&str]; 2] = [
    &[
        "BPC",
        "BitsPerComponent",
        "CS",
        "ColorSpace",
        "D",
        "Decode",
        "DP",
        "DecodeParms",
        "F",
        "Filter",
        "H",
        "Height",
        "IM",
        "ImageMask",
        "Intent",
        "W",
        "Width",
    ],
    &["I", "Interpolate", "L", "Length"],
];

/// Viewers ignore names with a private prefix.
pub fn only_known(entries: &Dictionary, known: &[&[&str]; 2], what: &str) -> Checked<()> {
    for (key, _) in entries.iter() {
        let is_private = key.iter().any(|byte| b".:_".contains(byte));
        if !is_private && !known.iter().any(|list| has(list, key)) {
            let key = crate::child::plain(&String::from_utf8_lossy(key));
            return Err(format!("{what} has the entry {key}"));
        }
    }
    Ok(())
}

pub fn has(list: &[&str], key: &[u8]) -> bool {
    list.iter().any(|name| name.as_bytes() == key)
}
