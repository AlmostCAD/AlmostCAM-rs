//! The hover words of the item editor's rows, the classic's own `title` of each row (its
//! `index.html`), with the plain apostrophe and the maker's name taken out (the window's font has
//! no curly marks, and the shoe tap's row names no maker; see docs/page-parity.md).

/// The words shown over a properties row, by its label.
pub fn property_tip(label: &str) -> Option<&'static str> {
    Some(match label {
        "ROUND POSITION" => "Where the round sits over the square - Central, Flat to a side, or Past a side by a value measured from the square's edge (negative = inside)",
        "Seam on" => "Which sides of the square the two halves split at their midpoints - the standard construction splits the depth sides; the other choices are a first article",
        "Units" => "The drawing units. AUTO reads the file's own; with none in the file it is inches",
        "Mirror" => "Turned over cuts the part as its mirror image (left to right)",
        "Name" => "Printed on the part's label with CUSTOM PART",
        "Shoe style" => "Boot (90\u{b0} shoe tap): the collar stands square to the main; the base runs the lead-in farther upstream over the shoe height and is swedged out onto the main \u{2014} Shop Standards, not the shoe angle. Tilted: the whole branch leans the shoe angle.",
        "Side A flange depth" => "Standard: 1/2, 3/4, 1, 1 1/2, 2 in \u{2014} or any custom depth",
        "Drive on" => "Which pair of sides folds the DRIVES (the other pair takes the slips). Labeling + folding only, no cut change. Auto = the shorter side; a square opening drives on the throat & heel.",
        "Cut on" => "Table: nested and cut on the machine. Coil line: every piece is sheared to length straight off the coil (it must be the full coil width across); the notches are done at the bench, and the job writes a cut-to-length list and a sheet-length label per sheet",
        "Construction" => "Two L pieces, one-piece wrap, 4 panels (tab pair + pocket pair: one face pair cut with the Pittsburgh pocket on both long edges, the other pair with the tab \u{2014} offered when a Two-L is too long for the table; nothing changes until you pick CUT AS 4 PANELS) or the pinwheel \u{2014} a straight run with BOTH ends TDF or TDC always cuts as the shop-standard Pinwheel (4 broke panels, no longitudinal seam) unless you explicitly choose another construction",
        "Seam at" => "Distance of each seam from the face's left corner, in inches (separate several with a comma)",
        "Seam stands" => "Which side of the duct the standing seam stands on - the label and the 3D only; the flat is cut the same either way",
        "Wrap construction" => "4 panels (tab pair + pocket pair, the default), 4 panels (book construction), wrap w/ breaks (2 combined-panel wraps, notched at the break), or panels + cheeks (2 broke panels + 2 flat cheeks, no corner seams \u{2014} the default for a pure same-size offset)",
        "Lip, start (depth)" => "Broke up/down lip at the wrap's leading (Side-A-corner) free edge \u{2014} 0 or blank = flat, no lip",
        "Lip, end (depth)" => "Broke up/down lip at the wrap's trailing free edge \u{2014} 0 or blank = flat, no lip",
        "Spec" => "The construction spec this item is built to - Auto picks the spec set up for its pressure class. Any field left on Auto (spec) takes the spec's answer for this item's size.",
        "Job spec" => "The spec every item of this job falls back to when its own spec is Auto and no spec is set up for its pressure class",
        "Along width - inches past the side" | "Along depth - inches past the side" => "Round edge past the side, inches; negative = inside the square",
        _ => return None,
    })
}
