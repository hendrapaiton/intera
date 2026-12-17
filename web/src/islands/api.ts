import type { AttemptResponse, SubmitAttemptRequest } from "./types";

const HEADERS: Record<string, string> = {
  "Content-Type": "application/json",
  "intera-client": "1",
};

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/**
 * Catat part telah dilihat. Fire-and-forget: satu retry setelah 500 ms
 * bila gagal (jaringan/status), kegagalan kedua ditelan diam-diam —
 * progres bukan jalur kritis render.
 */
export async function recordPartViewed(lessonSlug: string, partId: string): Promise<void> {
  const body = JSON.stringify({ lessonSlug, partId });
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      const res = await fetch("/api/progress/parts", {
        method: "POST",
        headers: HEADERS,
        body,
      });
      if (res.ok) return;
    } catch {
      // jatuh ke retry / diam
    }
    if (attempt === 0) await delay(500);
  }
}

/** Kirim attempt kuis; server menilai dan membuka explanation pada respons. */
export async function submitAttempt(req: SubmitAttemptRequest): Promise<AttemptResponse> {
  const res = await fetch("/api/quiz/attempts", {
    method: "POST",
    headers: HEADERS,
    body: JSON.stringify(req),
  });
  if (!res.ok) {
    throw new Error(`Pengiriman attempt gagal (HTTP ${res.status})`);
  }
  return (await res.json()) as AttemptResponse;
}
