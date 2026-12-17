CREATE TABLE users (
    id UUID PRIMARY KEY,
    email TEXT UNIQUE NOT NULL,
    password_hash TEXT NOT NULL,
    display_name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    user_id UUID REFERENCES users ON DELETE CASCADE,
    csrf_token_hash TEXT NOT NULL DEFAULT '',
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE courses (
    id UUID PRIMARY KEY,
    slug TEXT UNIQUE NOT NULL,
    title TEXT NOT NULL
);

CREATE TABLE lessons (
    id UUID PRIMARY KEY,
    course_id UUID REFERENCES courses,
    slug TEXT UNIQUE NOT NULL,
    title TEXT NOT NULL,
    sort_order INT NOT NULL DEFAULT 0,
    current_version_id UUID NULL
);

CREATE TABLE content_versions (
    id UUID PRIMARY KEY,
    lesson_id UUID NOT NULL REFERENCES lessons,
    version INT NOT NULL,
    manifest_json JSONB NOT NULL,
    content_sha256 TEXT NOT NULL,
    file_rel_path TEXT NOT NULL,
    published_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (lesson_id, version)
);

ALTER TABLE lessons
    ADD CONSTRAINT lessons_current_version_id_fk
    FOREIGN KEY (current_version_id) REFERENCES content_versions (id);

CREATE TABLE parts (
    id UUID PRIMARY KEY,
    version_id UUID NOT NULL REFERENCES content_versions ON DELETE CASCADE,
    part_id TEXT NOT NULL,
    label TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    UNIQUE (version_id, part_id)
);

CREATE TABLE quiz_questions (
    id UUID PRIMARY KEY,
    version_id UUID NOT NULL REFERENCES content_versions ON DELETE CASCADE,
    qid TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('multiple_choice', 'identify_part')),
    prompt TEXT NOT NULL,
    correct_option_id TEXT NULL,
    correct_part_id TEXT NULL,
    explanation TEXT NOT NULL DEFAULT '',
    UNIQUE (version_id, qid)
);

CREATE TABLE quiz_options (
    id UUID PRIMARY KEY,
    question_id UUID NOT NULL REFERENCES quiz_questions ON DELETE CASCADE,
    option_id TEXT NOT NULL,
    text TEXT NOT NULL,
    sort_order INT NOT NULL DEFAULT 0,
    UNIQUE (question_id, option_id)
);

CREATE TABLE lesson_progress (
    user_id UUID NOT NULL REFERENCES users ON DELETE CASCADE,
    lesson_id UUID NOT NULL REFERENCES lessons ON DELETE CASCADE,
    part_id TEXT NOT NULL,
    viewed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, lesson_id, part_id)
);

CREATE TABLE quiz_attempts (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users,
    question_id UUID NOT NULL REFERENCES quiz_questions,
    selected_option_id TEXT NULL,
    selected_part_id TEXT NULL,
    is_correct BOOLEAN NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
