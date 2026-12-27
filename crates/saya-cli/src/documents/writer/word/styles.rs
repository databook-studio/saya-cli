//! The styles, lists and settings every new Word file has.

pub(super) const NAMESPACE: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(super) const RELATED: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The list of marks. The numbered ones follow it.
pub(super) const BULLETS: usize = 1;

/// The sizes of the headings, in half points.
const SIZES: [usize; 6] = [36, 30, 26, 24, 22, 22];

pub(super) fn styles() -> String {
    let mut out = format!(
        "<w:styles xmlns:w=\"{NAMESPACE}\"><w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:cs=\"Arial\"/><w:sz w:val=\"22\"/>\
         <w:szCs w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>\
         <w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault>\
         </w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\">\
         <w:name w:val=\"Normal\"/><w:qFormat/><w:rPr><w:rFonts w:ascii=\"Arial\" \
         w:hAnsi=\"Arial\" w:cs=\"Arial\"/></w:rPr></w:style>\
         <w:style w:type=\"character\" w:default=\"1\" w:styleId=\"DefaultParagraphFont\">\
         <w:name w:val=\"Default Paragraph Font\"/><w:uiPriority w:val=\"1\"/><w:semiHidden/>\
         </w:style><w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\">\
         <w:name w:val=\"Normal Table\"/><w:uiPriority w:val=\"99\"/><w:semiHidden/><w:tblPr>\
         <w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/>\
         <w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/>\
         <w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>"
    );
    for (at, size) in SIZES.iter().enumerate() {
        let level = at + 1;
        out.push_str(&format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"Heading{level}\">\
             <w:name w:val=\"heading {level}\"/><w:basedOn w:val=\"Normal\"/>\
             <w:next w:val=\"Normal\"/><w:uiPriority w:val=\"9\"/><w:qFormat/><w:pPr><w:keepNext/>\
             <w:keepLines/><w:spacing w:before=\"{}\" w:after=\"80\"/><w:outlineLvl w:val=\"{at}\"/>\
             </w:pPr><w:rPr><w:b/><w:bCs/><w:color w:val=\"1F3864\"/><w:sz w:val=\"{size}\"/>\
             <w:szCs w:val=\"{size}\"/></w:rPr></w:style>",
            if level == 1 { 360 } else { 240 }
        ));
    }
    out.push_str(&format!(
        "<w:style w:type=\"paragraph\" w:styleId=\"ListParagraph\"><w:name w:val=\"List Paragraph\"/>\
         <w:basedOn w:val=\"Normal\"/><w:uiPriority w:val=\"34\"/><w:qFormat/><w:pPr>\
         <w:ind w:left=\"720\"/><w:contextualSpacing/></w:pPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/>\
         <w:basedOn w:val=\"Normal\"/><w:uiPriority w:val=\"29\"/><w:qFormat/><w:pPr>\
         <w:ind w:left=\"567\" w:right=\"567\"/></w:pPr><w:rPr><w:i/><w:iCs/>\
         <w:color w:val=\"404040\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"Code\"><w:name w:val=\"Code\"/>\
         <w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" \
         w:fill=\"F2F2F2\"/><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:rPr>\
         <w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\" w:cs=\"Courier New\"/>\
         <w:sz w:val=\"19\"/><w:szCs w:val=\"19\"/></w:rPr></w:style>\
         <w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/>\
         <w:basedOn w:val=\"DefaultParagraphFont\"/><w:uiPriority w:val=\"99\"/><w:rPr>\
         <w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr></w:style>\
         <w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/>\
         <w:basedOn w:val=\"TableNormal\"/><w:uiPriority w:val=\"39\"/><w:tblPr><w:tblBorders>\
         {}</w:tblBorders></w:tblPr></w:style></w:styles>",
        borders()
    ));
    out
}

/// The lines of a table. They stand in its style and in each table too, as not
/// every program looks at the style.
pub(super) fn borders() -> String {
    let border = |side: &str| {
        format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"A6A6A6\"/>")
    };
    ["top", "left", "bottom", "right", "insideH", "insideV"]
        .map(border)
        .concat()
}

/// The room between the words of a cell and its lines, for a table and for a
/// cell, as programs look at one or the other.
pub(super) fn room(element: &str) -> String {
    let side = |(side, wide): (&str, usize)| format!("<w:{side} w:w=\"{wide}\" w:type=\"dxa\"/>");
    let sides = [("top", 40), ("left", 108), ("bottom", 40), ("right", 108)];
    format!("<w:{element}>{}</w:{element}>", sides.map(side).concat())
}

/// The list of marks, and one for each numbered list of the document.
pub(super) fn numbering(lists: &[(usize, u32)]) -> String {
    let scheme = |id: usize, level: &dyn Fn(usize) -> String| {
        let levels: String = (0..9)
            .map(|at| {
                format!(
                    "<w:lvl w:ilvl=\"{at}\"><w:start w:val=\"1\"/>{}<w:lvlJc w:val=\"left\"/><w:pPr>\
                     <w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>",
                    level(at),
                    720 * (at + 1)
                )
            })
            .collect();
        format!(
            "<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>\
             {levels}</w:abstractNum>"
        )
    };
    let marks = scheme(0, &|at| {
        let mark = ["•", "◦", "▪"][at % 3];
        format!("<w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"{mark}\"/>")
    });
    let numbers = scheme(1, &|at| {
        let format = ["decimal", "lowerLetter", "lowerRoman"][at % 3];
        format!(
            "<w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"%{}.\"/>",
            at + 1
        )
    });
    let mut out = format!(
        "<w:numbering xmlns:w=\"{NAMESPACE}\">{marks}{numbers}<w:num w:numId=\"{BULLETS}\">\
         <w:abstractNumId w:val=\"0\"/></w:num>"
    );
    for (at, (level, first)) in lists.iter().enumerate() {
        out.push_str(&format!(
            "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"{level}\">\
             <w:startOverride w:val=\"{first}\"/></w:lvlOverride></w:num>",
            BULLETS + 1 + at
        ));
    }
    out.push_str("</w:numbering>");
    out
}

/// Without the version it was made for, Word opens a file as an older one.
pub(super) fn settings() -> String {
    format!(
        "<w:settings xmlns:w=\"{NAMESPACE}\"><w:defaultTabStop w:val=\"720\"/><w:compat>\
         <w:compatSetting w:name=\"compatibilityMode\" \
         w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>"
    )
}
