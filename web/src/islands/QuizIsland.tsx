import { useEffect, useState } from "react";
import { submitAttempt } from "./api";
import type {
  AttemptResponse,
  PartSelectedDetail,
  PublicQuestion,
  QuizIslandProps,
} from "./types";

type Status = "unanswered" | "submitting" | "answered";

interface QuestionState {
  status: Status;
  selectedOptionId?: string;
  selectedPartId?: string;
  result?: AttemptResponse;
  error?: string;
}

const INITIAL: QuestionState = { status: "unanswered" };

/**
 * Island kuis. State per soal: unanswered -> submitting -> answered.
 * Soal `identify_part` menunggu event `intera:part-selected` dari
 * SvgExplorer (diterapkan ke soal identify yang sedang menjadi target:
 * yang terakhir diklik pengguna, default soal identify pertama).
 * Penilaian selalu di server; explanation dan kunci jawaban hanya
 * tampil dari respons attempt yang tersimpan.
 */
export function QuizIsland({ lessonSlug, questions }: QuizIslandProps) {
  const [states, setStates] = useState<Record<string, QuestionState>>({});
  const [targetIdentifyId, setTargetIdentifyId] = useState<string | undefined>(() =>
    questions.find((q) => q.kind === "identify_part")?.id,
  );

  useEffect(() => {
    const onPartSelected = (e: Event) => {
      const { partId } = (e as CustomEvent<PartSelectedDetail>).detail;
      if (!partId || !targetIdentifyId) return;
      setStates((prev) => {
        const cur = prev[targetIdentifyId] ?? INITIAL;
        if (cur.status === "answered") return prev;
        return {
          ...prev,
          [targetIdentifyId]: { ...cur, status: "unanswered", selectedPartId: partId },
        };
      });
    };
    window.addEventListener("intera:part-selected", onPartSelected);
    return () => window.removeEventListener("intera:part-selected", onPartSelected);
  }, [targetIdentifyId]);

  const stateOf = (qid: string): QuestionState => states[qid] ?? INITIAL;

  const patch = (qid: string, patchState: Partial<QuestionState>) =>
    setStates((prev) => ({ ...prev, [qid]: { ...(prev[qid] ?? INITIAL), ...patchState } }));

  const reset = (qid: string) =>
    setStates((prev) => ({ ...prev, [qid]: { status: "unanswered" } }));

  const submit = async (q: PublicQuestion) => {
    const cur = stateOf(q.id);
    const req =
      q.kind === "multiple_choice"
        ? { questionId: q.id, selectedOptionId: cur.selectedOptionId }
        : { questionId: q.id, selectedPartId: cur.selectedPartId };
    patch(q.id, { status: "submitting", error: undefined });
    try {
      const result = await submitAttempt(req);
      patch(q.id, { status: "answered", result });
    } catch (err) {
      patch(q.id, {
        status: "unanswered",
        error: err instanceof Error ? err.message : "Pengiriman attempt gagal.",
      });
    }
  };

  const lessonComplete = Object.values(states).some((s) => s.result?.lessonComplete);

  return (
    <div className="quiz-island">
      {lessonComplete && (
        <p className="quiz-island-complete" role="status">
          Lesson selesai!
        </p>
      )}
      {questions.map((q) => {
        const st = stateOf(q.id);
        const answered = st.status === "answered";
        const canSubmit =
          !answered &&
          st.status !== "submitting" &&
          (q.kind === "multiple_choice" ? !!st.selectedOptionId : !!st.selectedPartId);
        return (
          <fieldset
            key={q.id}
            className="quiz-question"
            onClick={() => {
              if (q.kind === "identify_part") setTargetIdentifyId(q.id);
            }}
          >
            <legend>{q.prompt}</legend>

            {q.kind === "multiple_choice" ? (
              <div>
                {q.options.map((opt) => {
                  const isCorrectAnswer =
                    answered && st.result?.correctOptionId === opt.id;
                  return (
                    <label key={opt.id} data-correct={isCorrectAnswer || undefined}>
                      <input
                        type="radio"
                        name={`q-${q.id}-option`}
                        value={opt.id}
                        disabled={answered || st.status === "submitting"}
                        checked={st.selectedOptionId === opt.id}
                        onChange={() => patch(q.id, { selectedOptionId: opt.id })}
                      />{" "}
                      {opt.text}
                      {isCorrectAnswer && !st.result?.isCorrect ? " (jawaban benar)" : null}
                    </label>
                  );
                })}
              </div>
            ) : (
              <div>
                <p>Klik struktur tersebut pada diagram.</p>
                {st.selectedPartId && (
                  <p>
                    Bagian terpilih: <span>{st.selectedPartId}</span>
                  </p>
                )}
              </div>
            )}

            {st.error && <p role="alert">{st.error}</p>}

            {answered && st.result ? (
              <div className="quiz-question-result" aria-live="polite">
                <p>{st.result.isCorrect ? "Benar!" : "Belum tepat."}</p>
                <p>{st.result.explanation}</p>
                {!st.result.isCorrect && q.kind === "identify_part" && st.result.correctPartId && (
                  <p>
                    Jawaban benar: <span>{st.result.correctPartId}</span>
                  </p>
                )}
                <button type="button" onClick={() => reset(q.id)}>
                  Coba lagi
                </button>
              </div>
            ) : (
              <button
                type="button"
                disabled={!canSubmit}
                onClick={() => void submit(q)}
              >
                {st.status === "submitting" ? "Memeriksa…" : "Periksa"}
              </button>
            )}
          </fieldset>
        );
      })}
      <span hidden data-lesson-slug={lessonSlug} />
    </div>
  );
}
