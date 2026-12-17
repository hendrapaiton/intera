use std::fs;
use std::path::PathBuf;

use intera::content::{
    Manifest, ManifestQuestion, content_sha256, extract_part_ids, sanitize_fragment,
    validate_manifest,
};

fn read_fixture(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read_to_string(path).unwrap_or_else(|e| panic!("baca {rel}: {e}"))
}

fn femur_manifest() -> Manifest {
    serde_json::from_str(&read_fixture("tests/fixtures/femur/manifest.json"))
        .expect("manifest femur valid")
}

fn femur_html() -> String {
    read_fixture("tests/fixtures/femur/lesson.html")
}

fn femur_ids() -> Vec<String> {
    extract_part_ids(&femur_html())
}

fn assert_invalid(m: &Manifest, ids: &[String], dir: &str, needle: &str) {
    let errs = validate_manifest(m, ids, dir).expect_err("harus ditolak");
    assert!(
        errs.iter().any(|e| e.contains(needle)),
        "pesan error harus memuat {needle:?}; dapat: {errs:?}"
    );
}

#[test]
fn golden_manifest_parses_and_matches_svg() {
    let m = femur_manifest();
    assert_eq!(m.slug, "femur");
    assert_eq!(m.schema_version, 1);
    assert_eq!(m.parts.len(), 5);
    assert_eq!(m.quiz.len(), 4);
    match &m.quiz[0] {
        ManifestQuestion::MultipleChoice {
            correct_option_id, ..
        } => {
            assert_eq!(correct_option_id, "b");
        }
        other => panic!("soal 0 harus multiple_choice, dapat {other:?}"),
    }
    match &m.quiz[2] {
        ManifestQuestion::IdentifyPart { part_id, .. } => {
            assert_eq!(part_id, "caput-femoris");
        }
        other => panic!("soal 2 harus identify_part, dapat {other:?}"),
    }

    let ids = femur_ids();
    let manifest_ids: Vec<&str> = m.parts.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids, manifest_ids,
        "urutan data-part-id di SVG = urutan parts"
    );
    assert!(validate_manifest(&m, &ids, "femur").is_ok());
}

#[test]
fn validation_rejects_slug_mismatch() {
    let mut m = femur_manifest();
    m.slug = "humerus".to_string();
    assert_invalid(&m, &femur_ids(), "femur", "slug");
}

#[test]
fn validation_rejects_duplicate_part_id() {
    let mut m = femur_manifest();
    m.parts[1].id = m.parts[0].id.clone();
    assert_invalid(&m, &femur_ids(), "femur", "ganda");
}

#[test]
fn validation_rejects_part_without_svg_element() {
    let m = femur_manifest();
    let mut ids = femur_ids();
    ids.pop();
    let errs = validate_manifest(&m, &ids, "femur").expect_err("part tanpa elemen harus ditolak");
    assert!(
        errs.iter()
            .any(|e| e.contains("condylus-lateralis") && e.contains("persis sekali")),
        "dapat: {errs:?}"
    );
}

#[test]
fn validation_rejects_unknown_svg_part_id() {
    let m = femur_manifest();
    let mut ids = femur_ids();
    ids.push("hantu".to_string());
    assert_invalid(&m, &ids, "femur", "hantu");
}

#[test]
fn validation_rejects_identify_unknown_part() {
    let mut m = femur_manifest();
    if let ManifestQuestion::IdentifyPart { part_id, .. } = &mut m.quiz[2] {
        *part_id = "tidak-ada".to_string();
    }
    assert_invalid(&m, &femur_ids(), "femur", "tidak dikenal");
}

#[test]
fn validation_rejects_correct_option_not_in_options() {
    let mut m = femur_manifest();
    if let ManifestQuestion::MultipleChoice {
        correct_option_id, ..
    } = &mut m.quiz[0]
    {
        *correct_option_id = "z".to_string();
    }
    assert_invalid(&m, &femur_ids(), "femur", "correct_option_id");
}

#[test]
fn validation_rejects_too_few_options() {
    let mut m = femur_manifest();
    if let ManifestQuestion::MultipleChoice { options, .. } = &mut m.quiz[0] {
        options.truncate(1);
    }
    assert_invalid(&m, &femur_ids(), "femur", "minimal 2 opsi");
}

#[test]
fn validation_rejects_duplicate_quiz_id() {
    let mut m = femur_manifest();
    let first = match &m.quiz[0] {
        ManifestQuestion::MultipleChoice { id, .. } => id.clone(),
        ManifestQuestion::IdentifyPart { id, .. } => id.clone(),
    };
    match &mut m.quiz[1] {
        ManifestQuestion::MultipleChoice { id, .. } => *id = first,
        ManifestQuestion::IdentifyPart { id, .. } => *id = first,
    }
    assert_invalid(&m, &femur_ids(), "femur", "ganda");
}

#[test]
fn sanitize_preserves_femur_fixture() {
    let out = sanitize_fragment(&femur_html());
    assert_eq!(extract_part_ids(&out), femur_ids());
    assert!(
        out.contains("viewBox=\"0 0 400 560\""),
        "viewBox utuh: {out}"
    );
    assert!(!out.to_lowercase().contains("<script"), "tanpa script");
}

#[test]
fn sanitize_keeps_local_use_reference() {
    let input =
        r##"<svg viewBox="0 0 10 10"><defs><path id="p" d="M0 0"/></defs><use href="#p"/></svg>"##;
    let out = sanitize_fragment(input);
    assert!(out.contains("href=\"#p\""), "use lokal selamat: {out}");
}

#[test]
fn sanitize_strips_all_malicious_fixtures() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/malicious");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("dir malicious")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "html"))
        .collect();
    files.sort();
    assert!(
        files.len() >= 6,
        "minimal 6 fixture vektor, dapat {}",
        files.len()
    );

    let forbidden = [
        "<script",
        "onload=",
        "onclick=",
        "javascript:",
        "<foreignobject",
        "<animate",
        "<set",
        "<mpath",
        "url(",
        "evil.example",
    ];
    for f in &files {
        let input = fs::read_to_string(f).unwrap();
        let out = sanitize_fragment(&input);
        let low = out.to_lowercase();
        for bad in forbidden {
            assert!(
                !low.contains(bad),
                "{}: output masih memuat {bad:?}\nOUTPUT: {out}",
                f.file_name().unwrap().to_string_lossy()
            );
        }
        assert_eq!(
            out.matches("data-part-id=\"femur\"").count(),
            1,
            "{}: part jinak femur harus selamat tepat 1x\nOUTPUT: {out}",
            f.file_name().unwrap().to_string_lossy()
        );
    }
}

#[test]
fn content_sha256_known_vector() {
    // SHA-256(b"abc" + b"\n" + b"def"), hex lowercase.
    assert_eq!(
        content_sha256(b"abc", b"def"),
        "d53d6b91af7caf8fe3d8021f116270137c0079d579a1e16965da80c2ed138ffb"
    );
    assert_ne!(
        content_sha256(b"abc", b"def"),
        content_sha256(b"abc", b"xyz")
    );
}
