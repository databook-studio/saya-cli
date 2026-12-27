//! The parts of an Office file and how they name each other. Every part that is
//! opened is ticked off, so that what is left at the end can be said.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use super::xml::{Bad, Token, Xml};
use super::zip::{Archive, plain};
use crate::documents::{Loss, Refusal};

const TYPES: &str = "[content_types].xml";

/// Where a relation leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// A part of this file, by its plain name.
    Inside(String),
    /// Somewhere else. It is text, and is never opened.
    Outside(String),
}

#[derive(Debug, Clone)]
pub(super) struct Relation {
    /// The last word of its type, such as `image`.
    pub kind: String,
    pub target: Target,
}

/// The relations of one part, by the name the part uses for each.
#[derive(Debug, Default)]
pub(super) struct Relations(HashMap<String, Relation>);

impl Relations {
    pub(super) fn get(&self, id: &str) -> Option<&Relation> {
        self.0.get(id)
    }

    /// The parts of this file related by one kind, by name.
    pub(super) fn of(&self, kind: &str) -> Vec<&str> {
        let mut parts: Vec<&str> = (self.0.values())
            .filter(|relation| relation.kind == kind)
            .filter_map(|relation| match &relation.target {
                Target::Inside(part) => Some(part.as_str()),
                Target::Outside(_) => None,
            })
            .collect();
        parts.sort_unstable();
        parts
    }

    pub(super) fn inside(&self, id: &str) -> Option<&str> {
        match &self.get(id)?.target {
            Target::Inside(part) => Some(part),
            Target::Outside(_) => None,
        }
    }

    /// The address a link leads to.
    pub(super) fn outside(&self, id: &str) -> Option<&str> {
        match &self.get(id)?.target {
            Target::Outside(address) => Some(address),
            Target::Inside(_) => None,
        }
    }
}

pub(super) struct Package<'a> {
    archive: &'a Archive<'a>,
    /// The type of a part, by its name, and else by how its name ends.
    types: HashMap<String, String>,
    by_ending: HashMap<String, String>,
    ticked: RefCell<HashSet<usize>>,
}

impl<'a> Package<'a> {
    /// `None` when the container holds something else than an Office file.
    pub(super) fn open(archive: &'a Archive<'a>) -> Result<Option<Self>, Refusal> {
        let Some(listed) = archive.find(TYPES) else {
            return Ok(None);
        };
        let mut package = Self {
            archive,
            types: HashMap::new(),
            by_ending: HashMap::new(),
            ticked: RefCell::new(HashSet::new()),
        };
        package.type_list(listed).map_err(|Bad| package.broken())?;
        Ok(Some(package))
    }

    fn type_list(&mut self, listed: usize) -> Result<(), Bad> {
        let mut xml = Xml::open(self.archive, listed)?;
        loop {
            match xml.next()? {
                Token::Open(tag) => {
                    let Some(kind) = tag.get("ContentType") else {
                        continue;
                    };
                    let kind = kind.to_lowercase();
                    if let Some(name) = tag.get("PartName").as_deref().and_then(plain) {
                        self.types.insert(name, kind);
                    } else if let Some(ending) = tag.get("Extension") {
                        self.by_ending.insert(ending.to_lowercase(), kind);
                    }
                }
                Token::End => return Ok(()),
                _ => {}
            }
        }
    }

    /// Why a part that must be read was not.
    pub(super) fn broken(&self) -> Refusal {
        if self.archive.swelled() {
            Refusal::Swells
        } else {
            Refusal::Broken
        }
    }

    /// `Err` once more was opened than may be: every reader asks after a part
    /// it could not read to its end.
    pub(super) fn still_small(&self) -> Result<(), Refusal> {
        if self.archive.swelled() {
            return Err(Refusal::Swells);
        }
        Ok(())
    }

    pub(super) fn kind(&self, part: &str) -> &str {
        let ending = part.rsplit('.').next().unwrap_or_default();
        self.types
            .get(part)
            .or_else(|| self.by_ending.get(ending))
            .map_or("", String::as_str)
    }

    pub(super) fn has(&self, part: &str) -> bool {
        self.archive.find(part).is_some()
    }

    /// The parts whose type names `kind`, by their plain names.
    pub(super) fn of_kind(&self, kind: &str) -> Vec<String> {
        (self.archive.names())
            .filter_map(|(_, name)| plain(name))
            .filter(|part| self.kind(part).contains(kind))
            .collect()
    }

    pub(super) fn size(&self, part: &str) -> u64 {
        (self.archive.find(part)).map_or(0, |number| self.archive.size(number))
    }

    /// Notes that a part was read or told of.
    pub(super) fn tick(&self, part: &str) {
        if let Some(number) = self.archive.find(part) {
            self.ticked.borrow_mut().insert(number);
        }
    }

    /// Notes a part and everything it leads to: a chart is told of with the
    /// table it was drawn from.
    pub(super) fn tick_related(&self, part: &str) {
        let mut waiting = vec![part.to_owned()];
        while let Some(part) = waiting.pop() {
            let new = (self.archive.find(&part))
                .is_some_and(|number| self.ticked.borrow_mut().insert(number));
            // One that was read already leads nowhere new, but the first.
            if new || waiting.is_empty() {
                let related = self.relations(&part).unwrap_or_default();
                let inside = related
                    .0
                    .values()
                    .filter_map(|relation| match &relation.target {
                        Target::Inside(part) if !self.is_ticked(part) => Some(part.clone()),
                        _ => None,
                    });
                waiting.extend(inside);
            }
        }
    }

    fn is_ticked(&self, part: &str) -> bool {
        let number = self.archive.find(part);
        number.is_none_or(|number| self.ticked.borrow().contains(&number))
    }

    pub(super) fn xml(&self, part: &str) -> Result<Xml<'a>, Bad> {
        self.tick(part);
        Xml::open(self.archive, self.archive.find(part).ok_or(Bad)?)
    }

    pub(super) fn whole(&self, part: &str, most: usize) -> Option<Vec<u8>> {
        self.tick(part);
        self.archive.whole(self.archive.find(part)?, most)
    }

    /// What `part` is related to; `""` is the file itself.
    pub(super) fn relations(&self, part: &str) -> Result<Relations, Bad> {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let slash = if folder.is_empty() { "" } else { "/" };
        let mut relations = Relations::default();
        let Some(number) = self
            .archive
            .find(&format!("{folder}{slash}_rels/{name}.rels"))
        else {
            return Ok(relations);
        };
        let mut xml = Xml::open(self.archive, number)?;
        loop {
            match xml.next()? {
                Token::Open(tag) if tag.name() == "Relationship" => {
                    let (Some(id), Some(target)) = (tag.get("Id"), tag.get("Target")) else {
                        continue;
                    };
                    let kind = tag.get("Type").unwrap_or_default();
                    let kind = kind.rsplit('/').next().unwrap_or_default().to_owned();
                    let outside = tag.get("TargetMode").is_some_and(|mode| mode == "External");
                    let target = if outside {
                        Target::Outside(target)
                    } else {
                        // One that leads out of the file leads nowhere.
                        let Some(part) = beside(folder, &target) else {
                            continue;
                        };
                        Target::Inside(part)
                    };
                    relations.0.insert(id, Relation { kind, target });
                }
                Token::End => return Ok(relations),
                _ => {}
            }
        }
    }

    /// What was not opened and is not known to say nothing.
    pub(super) fn left(&self) -> Vec<Loss> {
        let ticked = self.ticked.borrow();
        let (mut pictures, mut media, mut packed, mut other) = (0, 0, false, 0);
        let mut pieces = false;
        for (number, name) in self.archive.names() {
            if ticked.contains(&number) {
                continue;
            }
            let part = plain(name);
            match part.as_deref().map(|part| (part, self.kind(part))) {
                Some((part, kind)) if says_nothing(part, kind) => {}
                // They are of a template, with looks and pictures of their own.
                Some((part, _)) if part.contains("/glossary/") => pieces = true,
                Some((_, kind)) if kind.starts_with("image/") => pictures += 1,
                Some((_, kind)) if kind.starts_with("audio/") || kind.starts_with("video/") => {
                    media += 1;
                }
                Some((part, _)) if part.contains("/embeddings/") => packed = true,
                _ => other += 1,
            }
        }
        let mut left = Vec::new();
        left.extend((pictures > 0).then_some(Loss::Pictures(pictures)));
        left.extend((media > 0).then_some(Loss::Media(media)));
        left.extend(packed.then_some(Loss::PackedFiles));
        left.extend(pieces.then_some(Loss::Pieces));
        left.extend((other > 0).then_some(Loss::OtherParts(other)));
        left
    }
}

/// `target` as `folder` means it, or `None` when it leads out of the file.
fn beside(folder: &str, target: &str) -> Option<String> {
    let target = target.split('#').next().unwrap_or_default();
    let target = target.replace('\\', "/");
    let mut path: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        folder.split('/').filter(|part| !part.is_empty()).collect()
    };
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                path.pop()?;
            }
            part => path.push(part),
        }
    }
    plain(&path.join("/"))
}

/// Parts that hold how a document looks or was made, and none of its content.
fn says_nothing(part: &str, kind: &str) -> bool {
    const PLACES: [&str; 6] = [
        "docprops/",
        "customxml/",
        "_xmlsignatures/",
        "[trash]/",
        "[content_types].xml",
        "_rels/",
    ];
    const KINDS: [&str; 37] = [
        "websettings",
        "styleswitheffects",
        "commentsextensible",
        "theme",
        "styles",
        "settings",
        "fonttable",
        "font",
        "printersettings",
        "calcchain",
        "presprops",
        "viewprops",
        "tablestyles",
        "slidelayout",
        "slidemaster",
        "notesmaster",
        "handoutmaster",
        "tags",
        "chartstyle",
        "chartcolorstyle",
        "themeoverride",
        "person",
        "people",
        "table",
        "pivottable",
        "pivotcachedefinition",
        "sheetmetadata",
        "webextension",
        "taskpanes",
        "changesinfo",
        "revisioninfo",
        "keymapcustomizations",
        "numbering",
        "vbadata",
        "vmldrawing",
        "commentsextended",
        "commentsids",
    ];
    let kind = kind.strip_suffix("+xml").unwrap_or(kind);
    let last = kind.rsplit(['.', '/', '-']).next().unwrap_or_default();
    let place = PLACES.iter().any(|place| part.starts_with(place));
    place || part.ends_with(".rels") || KINDS.contains(&last) || part.ends_with("thumbnail.jpeg")
}
