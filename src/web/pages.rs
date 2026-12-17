//! Halaman SSR (Maud): layout, login/register, katalog, dan halaman
//! lesson dengan fallback tanpa-JS + container island ber-DTO publik.

use maud::{DOCTYPE, Markup, PreEscaped, html};

use crate::content::ManifestPart;
use crate::db::CatalogLesson;

/// Tag aset island dari manifest Vite (None bila belum ada build).
#[derive(Debug, Default)]
pub struct AssetTags {
    pub script_src: Option<String>,
    pub style_href: Option<String>,
}

fn layout(title: &str, assets: &AssetTags, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="id" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) " — Intera" }
                @if let Some(src) = &assets.script_src {
                    script type="module" src=(src) {}
                }
                @if let Some(href) = &assets.style_href {
                    link rel="stylesheet" href=(href);
                }
            }
            body { (body) }
        }
    }
}

pub fn login_page(csrf_token: &str, assets: &AssetTags) -> String {
    layout(
        "Masuk",
        assets,
        html! {
            main {
                h1 { "Masuk" }
                form method="post" {
                    input type="hidden" name="csrf_token" value=(csrf_token);
                    label { "Email " input type="email" name="email" required; }
                    label { "Kata sandi " input type="password" name="password" required; }
                    button type="submit" { "Masuk" }
                }
                p { "Belum punya akun? " a href="/register" { "Daftar" } }
            }
        },
    )
    .into_string()
}

pub fn register_page(csrf_token: &str, assets: &AssetTags) -> String {
    layout(
        "Daftar",
        assets,
        html! {
            main {
                h1 { "Daftar" }
                form method="post" {
                    input type="hidden" name="csrf_token" value=(csrf_token);
                    label { "Nama tampilan " input type="text" name="display_name" required; }
                    label { "Email " input type="email" name="email" required; }
                    label { "Kata sandi (minimal 12 karakter) "
                        input type="password" name="password" required; }
                    button type="submit" { "Daftar" }
                }
                p { "Sudah punya akun? " a href="/login" { "Masuk" } }
            }
        },
    )
    .into_string()
}

pub fn catalog_page(q: &str, lessons: &[CatalogLesson], assets: &AssetTags) -> String {
    layout(
        "Katalog",
        assets,
        html! {
            main {
                h1 { "Katalog Lesson" }
                form method="get" action="/" {
                    input type="search" name="q" value=(q) placeholder="Cari lesson…";
                    button type="submit" { "Cari" }
                }
                @if lessons.is_empty() {
                    p { "Tidak ada lesson yang cocok." }
                } @else {
                    ul {
                        @for lesson in lessons {
                            li {
                                a href=(format!("/lessons/{}", lesson.slug)) { (lesson.title) }
                                " — "
                                span { (if lesson.complete { "Selesai" } else { "Belum selesai" }) }
                            }
                        }
                    }
                }
            }
        },
    )
    .into_string()
}

#[allow(clippy::too_many_arguments)]
pub fn lesson_page(
    title: &str,
    objectives: &[String],
    parts_viewed: i64,
    parts_total: i64,
    quiz_correct: i64,
    quiz_total: i64,
    logout_csrf_token: &str,
    fragment_sanitized: &str,
    svg_props_json: &str,
    quiz_props_json: &str,
    parts: &[ManifestPart],
    prompts: &[String],
    assets: &AssetTags,
) -> String {
    layout(
        title,
        assets,
        html! {
            header {
                h1 { (title) }
                p {
                    "Progres: " (parts_viewed) " dari " (parts_total)
                    " bagian dilihat · " (quiz_correct) " dari " (quiz_total) " soal benar"
                }
                @if !objectives.is_empty() {
                    h2 { "Tujuan Pembelajaran" }
                    ul {
                        @for objective in objectives {
                            li { (objective) }
                        }
                    }
                }
                form method="post" action="/logout" {
                    input type="hidden" name="csrf_token" value=(logout_csrf_token);
                    button type="submit" { "Keluar" }
                }
            }
            div data-island="svg-explorer" data-props=(svg_props_json) {
                (PreEscaped(fragment_sanitized.to_string()))
                ul {
                    @for part in parts {
                        li {
                            strong { (part.label.as_str()) }
                            " — " (part.description.as_str())
                        }
                    }
                }
            }
            div data-island="quiz-island" data-props=(quiz_props_json) {
                h2 { "Kuis" }
                ol {
                    @for prompt in prompts {
                        li { (prompt.as_str()) }
                    }
                }
            }
        },
    )
    .into_string()
}
