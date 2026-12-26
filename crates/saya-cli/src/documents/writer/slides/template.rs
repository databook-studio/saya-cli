//! What every new presentation has beside its slides: the look, the master the
//! slides take it from, and the page their notes are on.

pub(super) const NAMESPACES: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
    xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";

const ROOT: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
    <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/>\
    <a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";

/// The tree of shapes of any page.
pub(super) fn tree(shapes: &str) -> String {
    format!("<p:spTree>{ROOT}{shapes}</p:spTree>")
}

/// A place on a page, in the units of the format: 12,700 to a point.
#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Place {
    pub(super) fn xml(self, prefix: &str) -> String {
        let Self {
            x,
            y,
            width,
            height,
        } = self;
        format!(
            "<{prefix}:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{width}\" cy=\"{height}\"/>\
             </{prefix}:xfrm>"
        )
    }
}

pub(super) const POINT: usize = 12_700;
pub(super) const TITLE: Place = Place {
    x: 838_200,
    y: 365_125,
    width: 10_515_600,
    height: 1_000_000,
};
pub(super) const BODY: Place = Place {
    x: 838_200,
    y: 1_500_000,
    width: 10_515_600,
    height: 4_900_000,
};
/// The two places of the first slide.
pub(super) const FIRST_TITLE: Place = Place {
    x: 1_524_000,
    y: 1_700_000,
    width: 9_144_000,
    height: 1_800_000,
};
pub(super) const FIRST_BODY: Place = Place {
    x: 1_524_000,
    y: 3_650_000,
    width: 9_144_000,
    height: 1_500_000,
};

/// A place of a master or a layout, still empty.
fn empty(id: usize, kind: &str, place: Place, body: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Placeholder {id}\"/><p:cNvSpPr>\
         <a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr>{}\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody>{body}<a:lstStyle/>\
         <a:p><a:endParaRPr lang=\"en-US\"/></a:p></p:txBody></p:sp>",
        place.xml("a")
    )
}

const MIDDLE: &str = "<a:bodyPr anchor=\"ctr\"><a:normAutofit/></a:bodyPr>";
const TOP: &str = "<a:bodyPr><a:normAutofit/></a:bodyPr>";
const BOTTOM: &str = "<a:bodyPr anchor=\"b\"><a:normAutofit/></a:bodyPr>";
const COLOURS: &str = "bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" \
    accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" \
    accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"";
const GROUND: &str = "<p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg>";

pub(super) fn master(layouts: &[String]) -> String {
    let listed: String = (layouts.iter().enumerate())
        .map(|(at, id)| {
            let number = 2_147_483_649usize + at;
            format!("<p:sldLayoutId id=\"{number}\" r:id=\"{id}\"/>")
        })
        .collect();
    let level = |at: usize| {
        format!(
            "<a:lvl{at}pPr marL=\"{0}\" indent=\"-228600\"><a:spcBef><a:spcPts val=\"500\"/></a:spcBef>\
             <a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/><a:defRPr sz=\"2000\"><a:solidFill>\
             <a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/>\
             <a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl{at}pPr>",
            228_600 + 457_200 * (at - 1)
        )
    };
    let levels: String = (1..=9).map(level).collect();
    let shapes =
        empty(2, "type=\"title\"", TITLE, MIDDLE) + &empty(3, "type=\"body\" idx=\"1\"", BODY, TOP);
    format!(
        "<p:sldMaster {NAMESPACES}><p:cSld>{GROUND}{}</p:cSld><p:clrMap {COLOURS}/>\
         <p:sldLayoutIdLst>{listed}</p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr>\
         <a:buNone/><a:defRPr sz=\"3600\" b=\"1\"><a:solidFill><a:schemeClr val=\"tx2\"/></a:solidFill>\
         <a:latin typeface=\"+mj-lt\"/><a:ea typeface=\"+mj-ea\"/><a:cs typeface=\"+mj-cs\"/></a:defRPr>\
         </a:lvl1pPr></p:titleStyle><p:bodyStyle>{levels}</p:bodyStyle><p:otherStyle/></p:txStyles>\
         </p:sldMaster>",
        tree(&shapes)
    )
}

/// The layout of the first slide, and the one of all others.
pub(super) fn layout(first: bool) -> String {
    let (kind, name, shapes) = if first {
        let title = empty(2, "type=\"ctrTitle\"", FIRST_TITLE, BOTTOM);
        let below = empty(3, "type=\"subTitle\" idx=\"1\"", FIRST_BODY, TOP);
        ("title", "Title Slide", title + &below)
    } else {
        let title = empty(2, "type=\"title\"", TITLE, MIDDLE);
        (
            "obj",
            "Title and Content",
            title + &empty(3, "idx=\"1\"", BODY, TOP),
        )
    };
    format!(
        "<p:sldLayout {NAMESPACES} type=\"{kind}\" preserve=\"1\"><p:cSld name=\"{name}\">{}</p:cSld>\
         <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
        tree(&shapes)
    )
}

const NOTES_PICTURE: Place = Place {
    x: 685_800,
    y: 1_143_000,
    width: 5_486_400,
    height: 3_086_100,
};
const NOTES_BODY: Place = Place {
    x: 685_800,
    y: 4_400_550,
    width: 5_486_400,
    height: 3_600_450,
};

/// The picture of the slide on the page of its notes.
pub(super) fn notes_picture() -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" \
         noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr>\
         </p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:sp>",
        NOTES_PICTURE.xml("a")
    )
}

pub(super) fn notes_master() -> String {
    let shapes = notes_picture() + &empty(3, "type=\"body\" idx=\"1\"", NOTES_BODY, "<a:bodyPr/>");
    format!(
        "<p:notesMaster {NAMESPACES}><p:cSld>{GROUND}{}</p:cSld><p:clrMap {COLOURS}/><p:notesStyle>\
         <a:lvl1pPr><a:defRPr sz=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill>\
         <a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>",
        tree(&shapes)
    )
}

pub(super) fn theme() -> String {
    let colour =
        |name: &str, value: &str| format!("<a:{name}><a:srgbClr val=\"{value}\"/></a:{name}>");
    let colours: String = [
        ("dk1", "1A1A1A"),
        ("lt1", "FFFFFF"),
        ("dk2", "1F3864"),
        ("lt2", "E7E6E6"),
        ("accent1", "2F5597"),
        ("accent2", "C55A11"),
        ("accent3", "7F7F7F"),
        ("accent4", "BF9000"),
        ("accent5", "2E75B6"),
        ("accent6", "548235"),
        ("hlink", "0563C1"),
        ("folHlink", "954F72"),
    ]
    .map(|(name, value)| colour(name, value))
    .concat();
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line =
        |width: usize| format!("<a:ln w=\"{width}\">{fill}<a:prstDash val=\"solid\"/></a:ln>");
    let font = "<a:latin typeface=\"Arial\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>";
    format!(
        "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Plain\">\
         <a:themeElements><a:clrScheme name=\"Plain\">{colours}</a:clrScheme><a:fontScheme name=\"Plain\">\
         <a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme>\
         <a:fmtScheme name=\"Plain\"><a:fillStyleLst>{fills}</a:fillStyleLst><a:lnStyleLst>{}{}{}\
         </a:lnStyleLst><a:effectStyleLst>{effects}</a:effectStyleLst><a:bgFillStyleLst>{fills}\
         </a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>",
        line(6_350),
        line(12_700),
        line(19_050),
        fills = fill.repeat(3),
        effects = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3),
    )
}
