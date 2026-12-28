//! The Tools tab: screenshots, and files into other formats.

pub mod ask;
pub mod capture;
pub mod choose;
pub mod convert;
pub mod crop;
pub mod documents;
pub mod gif;
pub mod libre;
pub mod media;
pub mod office;
pub mod pages;
pub mod panel;
pub mod pdf;
pub mod pdfdoc;
pub mod picker;
mod shade;
pub mod zip;

use capture::{Saved, Thumb};

/// News from the background, the picker and drops.
#[derive(Debug)]
pub enum News {
    /// Files are being dragged over the island.
    DragIn,
    /// Files to convert.
    Files(Vec<String>),
    /// Files dropped on a choice of the drag wheel, and as what it takes them.
    Convert { files: Vec<String>, kind: convert::Kind, to: convert::To },
    /// What a file is like that the island asks about, or why it can't be opened.
    Looked { file: String, to: convert::To, seen: Result<ask::Seen, String> },
    /// The last screenshots, the newest first.
    Shots(Vec<Thumb>),
    /// A screenshot was taken (or why it couldn't be).
    Shot(Result<Saved, String>),
    /// How far job number `job` is (0..=1).
    Progress { job: u64, part: f32 },
    Converted { job: u64, outcome: convert::Outcome },
}
