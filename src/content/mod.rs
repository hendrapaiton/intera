//! Tipe domain konten: `Manifest` (artefak skill anatomy), validasi
//! terhadap fragmen tersanitasi, dan `content_sha256`.

pub mod ingest;
pub mod sanitize;

pub use ingest::{IngestError, IngestOutcome, publish, rollback};
pub use sanitize::{extract_part_ids, sanitize_fragment};

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Kontrak konten lesson (spec §6.2). Diterbitkan skill anatomy sebagai
/// artefak terpisah di samping HTML/SVG; ingest hanya memvalidasi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u8,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub objectives: Vec<String>,
    pub estimated_minutes: Option<u32>,
    pub parts: Vec<ManifestPart>,
    pub quiz: Vec<ManifestQuestion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifestPart {
    pub id: String,
    pub label: String,
    pub description: String,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ManifestQuestion {
    MultipleChoice {
        id: String,
        prompt: String,
        options: Vec<ManifestOption>,
        correct_option_id: String,
        explanation: String,
    },
    IdentifyPart {
        id: String,
        prompt: String,
        part_id: String,
        explanation: String,
    },
}

impl ManifestQuestion {
    pub fn id(&self) -> &str {
        match self {
            Self::MultipleChoice { id, .. } | Self::IdentifyPart { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifestOption {
    pub id: String,
    pub text: String,
}

/// Validasi manifest terhadap `data-part-id` yang benar-benar ada di SVG
/// (`svg_part_ids`, dari [`extract_part_ids`] atas fragmen tersanitasi) dan
/// nama direktori sumber. Mengembalikan **semua** pelanggaran sekaligus.
pub fn validate_manifest(
    m: &Manifest,
    svg_part_ids: &[String],
    source_dir_name: &str,
) -> Result<(), Vec<String>> {
    let mut errors: Vec<String> = Vec::new();

    if m.schema_version != 1 {
        errors.push(format!(
            "schema_version tidak didukung: {} (harus 1)",
            m.schema_version
        ));
    }
    if m.slug.is_empty() {
        errors.push("slug manifest kosong".to_string());
    } else if m.slug != source_dir_name {
        errors.push(format!(
            "slug manifest {:?} tidak sama dengan nama direktori sumber {:?}",
            m.slug, source_dir_name
        ));
    }

    // Parts: id tidak kosong & unik; masing-masing persis sekali di SVG.
    let mut part_counts: HashMap<&str, usize> = HashMap::new();
    for p in &m.parts {
        if p.id.is_empty() {
            errors.push("part id kosong".to_string());
        }
        *part_counts.entry(p.id.as_str()).or_default() += 1;
    }
    for (id, n) in &part_counts {
        if *n > 1 {
            errors.push(format!("part id ganda: {id}"));
        }
    }
    let svg_counts: HashMap<&str, usize> = {
        let mut c: HashMap<&str, usize> = HashMap::new();
        for id in svg_part_ids {
            *c.entry(id.as_str()).or_default() += 1;
        }
        c
    };
    for id in part_counts.keys() {
        let n = svg_counts.get(id).copied().unwrap_or(0);
        if n != 1 {
            errors.push(format!(
                "part {id} harus muncul persis sekali sebagai data-part-id di SVG, ditemukan {n} kali"
            ));
        }
    }
    let mut reported_unknown: HashSet<&str> = HashSet::new();
    for id in svg_part_ids {
        if !part_counts.contains_key(id.as_str()) && reported_unknown.insert(id.as_str()) {
            errors.push(format!(
                "data-part-id di SVG tidak ada di manifest parts: {id}"
            ));
        }
    }

    // Quiz: id unik, kunci jawaban valid, opsi memadai.
    let mut quiz_counts: HashMap<&str, usize> = HashMap::new();
    for q in &m.quiz {
        if q.id().is_empty() {
            errors.push("quiz id kosong".to_string());
        }
        *quiz_counts.entry(q.id()).or_default() += 1;
    }
    for (id, n) in &quiz_counts {
        if *n > 1 {
            errors.push(format!("quiz id ganda: {id}"));
        }
    }
    for q in &m.quiz {
        match q {
            ManifestQuestion::MultipleChoice {
                id,
                options,
                correct_option_id,
                ..
            } => {
                if options.len() < 2 {
                    errors.push(format!(
                        "soal {id}: minimal 2 opsi, ditemukan {}",
                        options.len()
                    ));
                }
                let mut opt_counts: HashMap<&str, usize> = HashMap::new();
                for o in options {
                    if o.id.is_empty() {
                        errors.push(format!("soal {id}: option id kosong"));
                    }
                    *opt_counts.entry(o.id.as_str()).or_default() += 1;
                }
                for (oid, n) in &opt_counts {
                    if *n > 1 {
                        errors.push(format!("soal {id}: option id ganda: {oid}"));
                    }
                }
                if !opt_counts.contains_key(correct_option_id.as_str()) {
                    errors.push(format!(
                        "soal {id}: correct_option_id {correct_option_id:?} tidak ada di options"
                    ));
                }
            }
            ManifestQuestion::IdentifyPart { id, part_id, .. } => {
                if !part_counts.contains_key(part_id.as_str()) {
                    errors.push(format!(
                        "soal {id}: part_id {part_id:?} tidak dikenal di parts manifest"
                    ));
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// `content_sha256` = SHA-256(byte `manifest.json` + byte `"\n"` + byte
/// fragmen tersanitasi), hex lowercase.
pub fn content_sha256(manifest_bytes: &[u8], fragment_bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(manifest_bytes);
    hasher.update(b"\n");
    hasher.update(fragment_bytes);
    format!("{:x}", hasher.finalize())
}
