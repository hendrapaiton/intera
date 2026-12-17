//! DTO publik untuk props island. Dibangun khusus dari `Manifest` —
//! tidak pernah serialisasi mentah `manifest_json`. Kunci jawaban
//! (`correct_option_id`, `correct_part_id`) dan `explanation` tidak ada
//! di tipe ini, sehingga tidak mungkin bocor ke DOM/props.
//! Serialisasi memakai camelCase (Ruling R3) agar cocok dengan tipe TS.

use serde::Serialize;

use crate::content::{Manifest, ManifestQuestion};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPart {
    pub id: String,
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SvgExplorerProps {
    pub lesson_slug: String,
    pub version: i32,
    pub parts: Vec<PublicPart>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicOption {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicQuestion {
    pub id: String,
    pub kind: String,
    pub prompt: String,
    pub options: Vec<PublicOption>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizIslandProps {
    pub lesson_slug: String,
    pub version: i32,
    pub questions: Vec<PublicQuestion>,
}

pub fn svg_explorer_props(m: &Manifest, version: i32) -> SvgExplorerProps {
    SvgExplorerProps {
        lesson_slug: m.slug.clone(),
        version,
        parts: m
            .parts
            .iter()
            .map(|p| PublicPart {
                id: p.id.clone(),
                label: p.label.clone(),
                description: p.description.clone(),
            })
            .collect(),
    }
}

pub fn quiz_props(m: &Manifest, version: i32) -> QuizIslandProps {
    QuizIslandProps {
        lesson_slug: m.slug.clone(),
        version,
        questions: m
            .quiz
            .iter()
            .map(|q| match q {
                ManifestQuestion::MultipleChoice {
                    id,
                    prompt,
                    options,
                    ..
                } => PublicQuestion {
                    id: id.clone(),
                    kind: "multiple_choice".to_string(),
                    prompt: prompt.clone(),
                    options: options
                        .iter()
                        .map(|o| PublicOption {
                            id: o.id.clone(),
                            text: o.text.clone(),
                        })
                        .collect(),
                },
                ManifestQuestion::IdentifyPart { id, prompt, .. } => PublicQuestion {
                    id: id.clone(),
                    kind: "identify_part".to_string(),
                    prompt: prompt.clone(),
                    options: Vec::new(),
                },
            })
            .collect(),
    }
}
