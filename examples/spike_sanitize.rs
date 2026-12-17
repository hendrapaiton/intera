//! Throwaway spike (Task 0): run the femur fixture through ammonia defaults
//! and report what survives. Deleted before Task 2.

fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

fn main() {
    let html = std::fs::read_to_string("tests/fixtures/femur/lesson.html")
        .expect("read fixture lesson.html");
    let manifest = std::fs::read_to_string("tests/fixtures/femur/manifest.json")
        .expect("read fixture manifest.json");
    println!("manifest bytes: {}", manifest.len());
    println!("lesson.html bytes: {}", html.len());

    let parts = [
        "femur",
        "caput-femoris",
        "trochanter-major",
        "condylus-medialis",
        "condylus-lateralis",
    ];
    for p in parts {
        let needle = format!(r#"data-part-id="{p}""#);
        println!("before: {needle} x{}", count(&html, &needle));
    }

    let cleaned = ammonia::clean(&html);
    println!("\n--- ammonia::clean output ---\n{cleaned}\n--- end ---");

    for p in parts {
        let needle = format!(r#"data-part-id="{p}""#);
        println!("after : {needle} x{}", count(&cleaned, &needle));
    }
    for tag in [
        "<svg", "<path", "<circle", "<rect", "<text", "<title", "<desc",
        "<section", "<script", "<style", "style=",
    ] {
        println!("after : {tag} x{}", count(&cleaned, tag));
    }
    println!("identical_to_input: {}", cleaned == html);

    // Second pass: candidate Task 2 allowlist (SVG tags + needed attrs + style).
    let svg_tags = [
        "svg", "path", "circle", "rect", "text", "title", "desc", "g", "defs",
        "section",
    ];
    let mut builder = ammonia::Builder::default();
    builder.add_tags(&svg_tags);
    builder
        .add_generic_attributes(&["data-part-id", "class", "style"])
        .add_tag_attributes("svg", &["viewBox", "role", "aria-label"])
        .add_tag_attributes("path", &["d", "fill", "stroke", "stroke-width"])
        .add_tag_attributes("circle", &["cx", "cy", "r", "fill", "stroke", "stroke-width"])
        .add_tag_attributes("rect", &["x", "y", "width", "height", "rx", "fill", "stroke", "stroke-width"])
        .add_tag_attributes("text", &["x", "y", "text-anchor", "font-size"])
        .add_tag_attributes("section", &["class", "id"]);
    let cleaned2 = builder.clean(&html).to_string();
    println!("\n--- builder allowlist output ---\n{cleaned2}\n--- end ---");
    for p in parts {
        let needle = format!(r#"data-part-id="{p}""#);
        println!("builder: {needle} x{}", count(&cleaned2, &needle));
    }
    for tag in ["<svg", "<path", "<circle", "<rect", "<text", "style=", "viewBox"] {
        println!("builder: {tag} x{}", count(&cleaned2, tag));
    }
}
