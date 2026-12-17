import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent, screen, cleanup, act } from "@testing-library/react";
import { QuizIsland } from "./QuizIsland";
import type { PublicQuestion } from "./types";

const mc: PublicQuestion = {
  id: "femur-1",
  kind: "multiple_choice",
  prompt: "Tulang apa yang terpanjang?",
  options: [
    { id: "a", text: "Tibia" },
    { id: "b", text: "Femur" },
    { id: "c", text: "Humerus" },
  ],
};

const identify: PublicQuestion = {
  id: "femur-3",
  kind: "identify_part",
  prompt: "Klik caput femoris pada gambar.",
  options: [],
};

let fetchMock: ReturnType<typeof vi.fn>;

function mockAttempt(isCorrect: boolean, extra: Record<string, unknown> = {}) {
  fetchMock = vi.fn(async () => ({
    ok: true,
    status: 200,
    json: async () => ({
      isCorrect,
      explanation: "Penjelasan dari server.",
      correctOptionId: "b",
      correctPartId: null,
      lessonComplete: false,
      ...extra,
    }),
  }));
  vi.stubGlobal("fetch", fetchMock);
}

beforeEach(() => mockAttempt(true));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("QuizIsland multiple choice", () => {
  it("jawaban benar: pesan benar + explanation dari respons", async () => {
    render(<QuizIsland lessonSlug="femur" version={1} questions={[mc]} />);
    fireEvent.click(screen.getByLabelText("Femur"));
    fireEvent.click(screen.getByRole("button", { name: /Periksa/ }));

    expect(await screen.findByText(/Benar/)).not.toBeNull();
    expect(screen.getByText(/Penjelasan dari server/)).not.toBeNull();

    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toBe("/api/quiz/attempts");
    expect(JSON.parse(init.body)).toEqual({ questionId: "femur-1", selectedOptionId: "b" });
    expect(init.headers).toMatchObject({ "intera-client": "1" });
  });

  it("jawaban salah: jawaban benar ditandai", async () => {
    mockAttempt(false);
    render(<QuizIsland lessonSlug="femur" version={1} questions={[mc]} />);
    fireEvent.click(screen.getByLabelText("Tibia"));
    fireEvent.click(screen.getByRole("button", { name: /Periksa/ }));

    expect(await screen.findByText(/Belum tepat/)).not.toBeNull();
    const correctLabel = screen.getByLabelText(/Femur/);
    expect(correctLabel.closest("label")?.textContent).toContain("jawaban benar");
  });

  it("Coba lagi mengembalikan soal ke unanswered", async () => {
    render(<QuizIsland lessonSlug="femur" version={1} questions={[mc]} />);
    fireEvent.click(screen.getByLabelText("Femur"));
    fireEvent.click(screen.getByRole("button", { name: /Periksa/ }));
    await screen.findByText(/Benar/);

    fireEvent.click(screen.getByRole("button", { name: /Coba lagi/ }));
    expect(screen.queryByText(/Penjelasan dari server/)).toBeNull();
    expect(screen.getByRole("button", { name: /Periksa/ }).hasAttribute("disabled")).toBe(true);
    expect((screen.getByLabelText("Femur") as HTMLInputElement).checked).toBe(false);
  });
});

describe("QuizIsland identify_part", () => {
  it("event part-selected mengaktifkan Periksa dan mengirim selectedPartId", async () => {
    render(<QuizIsland lessonSlug="femur" version={1} questions={[identify]} />);
    const checkBtn = screen.getByRole("button", { name: /Periksa/ });
    expect(checkBtn.hasAttribute("disabled")).toBe(true);

    await act(async () => {
      window.dispatchEvent(
        new CustomEvent("intera:part-selected", { detail: { partId: "caput-femoris" } }),
      );
    });
    expect(checkBtn.hasAttribute("disabled")).toBe(false);
    expect(screen.getByText(/caput-femoris/)).not.toBeNull();

    fireEvent.click(checkBtn);
    expect(await screen.findByText(/Benar/)).not.toBeNull();
    const body = JSON.parse(fetchMock.mock.calls[0][1].body);
    expect(body).toEqual({ questionId: "femur-3", selectedPartId: "caput-femoris" });
  });

  it("menampilkan instruksi klik struktur pada soal identify", () => {
    render(<QuizIsland lessonSlug="femur" version={1} questions={[identify]} />);
    expect(screen.getByText(/Klik struktur tersebut pada diagram/)).not.toBeNull();
  });
});
