//! Sanitasi fragmen lesson dari skill anatomy (konten tidak tepercaya).
//!
//! Dua lapis: (1) allowlist `ammonia::Builder` (tag SVG + atribut presentasi
//! geometri; tanpa `script`, `foreignObject`, `animate`, `set`, `mpath`;
//! semua atribut di luar allowlist — termasuk semua `on*` — ter-strip),
//! (2) post-filter berbasis DOM atas output ammonia: atribut `href` /
//! `xlink:href` yang tidak berawalan `#` dihapus, dan atribut `style` yang
//! mengandung `url(`, `expression(`, atau `javascript:` dihapus.
//!
//! DOM ditangani dengan `html5ever::rcdom` langsung (crate yang sama di
//! balik ammonia): `scraper` tidak dapat di-resolve karena dependensinya
//! `selectors` membutuhkan `quickersort` yang semua versinya di-yank
//! di crates.io (dibuktikan saat Task 2 dijalankan pertama kali).

use html5ever::ParseOpts;
use html5ever::serialize::{SerializeOpts, serialize};
use html5ever::tendril::TendrilSink;
use markup5ever::Attribute;
use markup5ever_rcdom::{Handle, NodeData, RcDom, SerializableHandle};

/// Tag SVG/HTML tambahan di luar default ammonia (inventaris spike Task 0).
const SVG_TAGS: &[&str] = &[
    "svg", "g", "path", "circle", "ellipse", "rect", "line", "polyline", "polygon", "text",
    "tspan", "defs", "use", "title", "desc", "section",
];

const PRESENTATION_ATTRS: &[&str] = &[
    "fill",
    "fill-opacity",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "opacity",
    "transform",
];

fn builder() -> ammonia::Builder<'static> {
    let mut b = ammonia::Builder::default();
    b.add_tags(SVG_TAGS);
    // Atribut generik: kontrak part, hook styling, aksesibilitas, dan `style`
    // jinak (keputusan CSP spike Task 0: style-src 'unsafe-inline'); nilai
    // style berbahaya dihapus pada post-filter di bawah.
    b.add_generic_attributes(&["class", "id", "data-part-id", "style", "role", "aria-label"]);
    b.add_tag_attributes("svg", &["viewBox", "width", "height"]);
    b.add_tag_attributes("g", PRESENTATION_ATTRS);
    b.add_tag_attributes("path", &["d"])
        .add_tag_attributes("path", PRESENTATION_ATTRS);
    b.add_tag_attributes("circle", &["cx", "cy", "r"])
        .add_tag_attributes("circle", PRESENTATION_ATTRS);
    b.add_tag_attributes("ellipse", &["cx", "cy", "rx", "ry"])
        .add_tag_attributes("ellipse", PRESENTATION_ATTRS);
    b.add_tag_attributes("rect", &["x", "y", "width", "height", "rx", "ry"])
        .add_tag_attributes("rect", PRESENTATION_ATTRS);
    b.add_tag_attributes("line", &["x1", "y1", "x2", "y2"])
        .add_tag_attributes("line", PRESENTATION_ATTRS);
    b.add_tag_attributes("polyline", &["points"])
        .add_tag_attributes("polyline", PRESENTATION_ATTRS);
    b.add_tag_attributes("polygon", &["points"])
        .add_tag_attributes("polygon", PRESENTATION_ATTRS);
    b.add_tag_attributes(
        "text",
        &[
            "x",
            "y",
            "text-anchor",
            "font-size",
            "fill",
            "stroke",
            "stroke-width",
            "opacity",
            "transform",
        ],
    );
    b.add_tag_attributes(
        "tspan",
        &["x", "y", "dx", "dy", "text-anchor", "font-size", "fill"],
    );
    b.add_tag_attributes(
        "use",
        &[
            "href",
            "xlink:href",
            "x",
            "y",
            "width",
            "height",
            "opacity",
            "transform",
        ],
    );
    // URL berskema (http:, javascript:, ...) selalu ditolak; URL relatif
    // diteruskan ke post-filter, yang hanya menyisakan fragment lokal `#id`.
    b.url_schemes(std::collections::HashSet::new());
    b.url_relative(ammonia::UrlRelative::PassThrough);
    b
}

fn style_is_dangerous(value: &str) -> bool {
    let squashed: String = value
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    squashed.contains("url(")
        || squashed.contains("expression(")
        || squashed.contains("javascript:")
        || squashed.contains("-moz-binding")
}

fn local_name(attr: &Attribute) -> &str {
    &attr.name.local
}

/// Kunjungi atribut setiap elemen dalam urutan dokumen (depth-first pra-urutan).
fn walk(node: &Handle, f: &mut dyn FnMut(&std::cell::RefCell<Vec<Attribute>>)) {
    if let NodeData::Element { attrs, .. } = &node.data {
        f(attrs);
    }
    for child in node.children.borrow().clone() {
        walk(&child, f);
    }
}

fn find_body(node: &Handle) -> Option<Handle> {
    if let NodeData::Element { name, .. } = &node.data
        && &*name.local == "body"
    {
        return Some(node.clone());
    }
    for child in node.children.borrow().iter() {
        if let Some(found) = find_body(child) {
            return Some(found);
        }
    }
    None
}

/// Post-filter DOM atas output ammonia (defense in depth), lalu serialisasi
/// ulang isi `<body>` sebagai fragmen.
fn post_filter(cleaned: &str) -> String {
    let dom = html5ever::parse_document(RcDom::default(), ParseOpts::default()).one(cleaned);
    walk(&dom.document, &mut |attrs| {
        attrs.borrow_mut().retain(|attr| {
            let local = local_name(attr);
            let value: &str = &attr.value;
            !(local == "href" && !value.starts_with('#'))
                && !(local == "style" && style_is_dangerous(value))
                && !local.starts_with("on")
        });
    });

    let roots: Vec<Handle> = match find_body(&dom.document) {
        Some(body) => body.children.borrow().clone(),
        None => dom.document.children.borrow().clone(),
    };
    let mut out: Vec<u8> = Vec::new();
    for node in &roots {
        serialize(
            &mut out,
            &SerializableHandle::from(node.clone()),
            SerializeOpts::default(),
        )
        .expect("serialisasi fragmen tidak gagal");
    }
    String::from_utf8(out).expect("output serialisasi valid UTF-8")
}

/// Sanitasi satu fragmen HTML/SVG lesson.
pub fn sanitize_fragment(input: &str) -> String {
    let cleaned = builder().clean(input).to_string();
    post_filter(&cleaned)
}

/// Nilai-nilai `data-part-id` dalam urutan dokumen.
pub fn extract_part_ids(html: &str) -> Vec<String> {
    let dom = html5ever::parse_document(RcDom::default(), ParseOpts::default()).one(html);
    let mut ids = Vec::new();
    walk(&dom.document, &mut |attrs| {
        for attr in attrs.borrow().iter() {
            if local_name(attr) == "data-part-id" {
                ids.push(attr.value.to_string());
            }
        }
    });
    ids
}
