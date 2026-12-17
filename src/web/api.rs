//! API JSON: pencatatan progres part dan penilaian kuis oleh server.
//!
//! Semua rute `/api` wajib header kustom `intera-client: 1` (kecuali →
//! 403) dan sesi valid (tanpa → 401). Semua error memakai format
//! `{ "error": { "code": "...", "message": "..." } }`.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{AuthUser, authenticate};
use crate::db;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordPartRequest {
    pub lesson_slug: String,
    pub part_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitAttemptRequest {
    pub question_id: String,
    pub selected_option_id: Option<String>,
    pub selected_part_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptResponse {
    pub is_correct: bool,
    pub explanation: String,
    pub correct_option_id: Option<String>,
    pub correct_part_id: Option<String>,
    pub lesson_complete: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonProgressSummary {
    pub lesson_slug: String,
    pub title: String,
    pub parts_viewed: i64,
    pub parts_total: i64,
    pub quiz_correct: i64,
    pub quiz_total: i64,
    pub complete: bool,
}

fn api_error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({
            "error": { "code": code, "message": message }
        })),
    )
        .into_response()
}

/// Guard API: header kustom dulu (403), lalu sesi (401 JSON).
async fn guard(state: &AppState, headers: &HeaderMap) -> Result<AuthUser, Response> {
    let client_ok = headers.get("intera-client").and_then(|v| v.to_str().ok()) == Some("1");
    if !client_ok {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "Header intera-client diperlukan.",
        ));
    }
    let token = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|c| crate::auth::cookie_value(c, "intera_session"));
    let Some(token) = token else {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Sesi tidak valid.",
        ));
    };
    match authenticate(&state.pool, token).await {
        Some((user, _)) => Ok(user),
        None => Err(api_error(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "Sesi tidak valid.",
        )),
    }
}

/// `POST /api/progress/parts` — catat satu part versi aktif telah dilihat.
/// `Result<Json<..>>` dipakai agar guard (403/401) selalu dievaluasi
/// sebelum kegagalan parse JSON (400), bukan sebaliknya.
pub async fn record_part(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<RecordPartRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let user = match guard(&state, &headers).await {
        Ok(u) => u,
        Err(res) => return res,
    };
    let req = match body {
        Ok(Json(r)) => r,
        Err(e) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                &format!("Body JSON tidak valid: {e}"),
            );
        }
    };
    let Some(data) = (match db::get_lesson_page(&state.pool, &req.lesson_slug).await {
        Ok(d) => d,
        Err(e) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                &format!("error: {e}"),
            );
        }
    }) else {
        return api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            "Lesson tidak ditemukan.",
        );
    };
    if !data.manifest.parts.iter().any(|p| p.id == req.part_id) {
        return api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            &format!("Part {:?} tidak ditemukan pada versi aktif.", req.part_id),
        );
    }
    match sqlx::query(
        "INSERT INTO lesson_progress (user_id, lesson_id, part_id) VALUES ($1, $2, $3) \
         ON CONFLICT (user_id, lesson_id, part_id) DO UPDATE SET viewed_at = now()",
    )
    .bind(user.id)
    .bind(data.lesson_id)
    .bind(&req.part_id)
    .execute(&state.pool)
    .await
    {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            &format!("error: {e}"),
        ),
    }
}

type QuestionDbRow = (
    Uuid,
    Uuid,
    Uuid,
    String,
    Option<String>,
    Option<String>,
    String,
);

struct QuestionRow {
    question_uuid: Uuid,
    lesson_id: Uuid,
    version_id: Uuid,
    kind: String,
    correct_option_id: Option<String>,
    correct_part_id: Option<String>,
    explanation: String,
}

/// `POST /api/quiz/attempts` — nilai di server, simpan attempt, lalu
/// (dan hanya lalu) buka explanation + kunci jawaban.
pub async fn submit_attempt(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<SubmitAttemptRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let user = match guard(&state, &headers).await {
        Ok(u) => u,
        Err(res) => return res,
    };
    let req = match body {
        Ok(Json(r)) => r,
        Err(e) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                &format!("Body JSON tidak valid: {e}"),
            );
        }
    };

    // qid dicari pada versi aktif; konvensi fixture membuat qid unik global
    // (prefiks slug), bila ada >1 kandidat yang pertama (urut slug) dipakai.
    let row: Option<QuestionDbRow> = sqlx::query_as(
        "SELECT q.id, l.id, v.id, q.kind, q.correct_option_id, q.correct_part_id, q.explanation \
             FROM quiz_questions q \
             JOIN content_versions v ON v.id = q.version_id \
             JOIN lessons l ON l.id = v.lesson_id \
             WHERE q.qid = $1 AND l.current_version_id = v.id \
             ORDER BY l.slug LIMIT 1",
    )
    .bind(&req.question_id)
    .fetch_optional(&state.pool)
    .await
    .unwrap_or_else(|e| {
        eprintln!("cari soal gagal: {e}");
        None
    });
    let Some((
        question_uuid,
        lesson_id,
        version_id,
        kind,
        correct_option_id,
        correct_part_id,
        explanation,
    )) = row
    else {
        return api_error(StatusCode::NOT_FOUND, "not_found", "Soal tidak ditemukan.");
    };
    let question = QuestionRow {
        question_uuid,
        lesson_id,
        version_id,
        kind,
        correct_option_id,
        correct_part_id,
        explanation,
    };

    let invalid = |msg: &str| api_error(StatusCode::BAD_REQUEST, "INVALID_ATTEMPT", msg);

    let is_correct = match question.kind.as_str() {
        "multiple_choice" => {
            let Some(selected) = req.selected_option_id.as_deref() else {
                return invalid("Soal pilihan ganda membutuhkan selected_option_id.");
            };
            if req.selected_part_id.is_some() {
                return invalid("Soal pilihan ganda tidak menerima selected_part_id.");
            }
            let known: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM quiz_options WHERE question_id = $1 AND option_id = $2",
            )
            .bind(question.question_uuid)
            .bind(selected)
            .fetch_optional(&state.pool)
            .await
            .unwrap_or(None);
            if known.is_none() {
                return invalid("Opsi tidak dikenal untuk soal ini.");
            }
            question.correct_option_id.as_deref() == Some(selected)
        }
        "identify_part" => {
            let Some(selected) = req.selected_part_id.as_deref() else {
                return invalid("Soal identify_part membutuhkan selected_part_id.");
            };
            if req.selected_option_id.is_some() {
                return invalid("Soal identify_part tidak menerima selected_option_id.");
            }
            let known: Option<String> = sqlx::query_scalar(
                "SELECT part_id FROM parts WHERE version_id = $1 AND part_id = $2",
            )
            .bind(question.version_id)
            .bind(selected)
            .fetch_optional(&state.pool)
            .await
            .unwrap_or(None);
            if known.is_none() {
                return invalid("Part tidak dikenal pada versi aktif.");
            }
            question.correct_part_id.as_deref() == Some(selected)
        }
        _ => return invalid("Jenis soal tidak dikenal."),
    };

    if let Err(e) = sqlx::query(
        "INSERT INTO quiz_attempts \
         (id, user_id, question_id, selected_option_id, selected_part_id, is_correct) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(user.id)
    .bind(question.question_uuid)
    .bind(&req.selected_option_id)
    .bind(&req.selected_part_id)
    .bind(is_correct)
    .execute(&state.pool)
    .await
    {
        return api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            &format!("error: {e}"),
        );
    }

    let lesson_complete = db::is_lesson_complete(
        &state.pool,
        user.id,
        question.lesson_id,
        question.version_id,
    )
    .await
    .unwrap_or(false);

    Json(AttemptResponse {
        is_correct,
        explanation: question.explanation,
        correct_option_id: question.correct_option_id,
        correct_part_id: question.correct_part_id,
        lesson_complete,
    })
    .into_response()
}

/// `GET /api/me/progress` — ringkasan progres semua lesson berversi aktif.
pub async fn me_progress(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user = match guard(&state, &headers).await {
        Ok(u) => u,
        Err(res) => return res,
    };
    let rows: Vec<(Uuid, String, String, Uuid)> = match sqlx::query_as(
        "SELECT l.id, l.slug, l.title, l.current_version_id FROM lessons l \
         WHERE l.current_version_id IS NOT NULL ORDER BY l.sort_order, l.title",
    )
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                &format!("error: {e}"),
            );
        }
    };
    let mut summaries = Vec::with_capacity(rows.len());
    for (lesson_id, slug, title, version_id) in rows {
        let (viewed, total, correct, quiz_total) =
            db::lesson_progress_counts(&state.pool, user.id, lesson_id, version_id)
                .await
                .unwrap_or_default();
        summaries.push(LessonProgressSummary {
            complete: total > 0 && viewed == total && correct == quiz_total,
            lesson_slug: slug,
            title,
            parts_viewed: viewed,
            parts_total: total,
            quiz_correct: correct,
            quiz_total,
        });
    }
    Json(summaries).into_response()
}
