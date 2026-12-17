// Cermin manual DTO Rust (src/web/dto.rs) — serialisasi camelCase.

export interface PublicPart {
  id: string;
  label: string;
  description: string;
}

export interface SvgExplorerProps {
  lessonSlug: string;
  version: number;
  parts: PublicPart[];
}

export interface PublicOption {
  id: string;
  text: string;
}

export interface PublicQuestion {
  id: string;
  kind: "multiple_choice" | "identify_part";
  prompt: string;
  options: PublicOption[];
}

export interface QuizIslandProps {
  lessonSlug: string;
  version: number;
  questions: PublicQuestion[];
}

export interface AttemptResponse {
  isCorrect: boolean;
  explanation: string;
  correctOptionId: string | null;
  correctPartId: string | null;
  lessonComplete: boolean;
}

export interface SubmitAttemptRequest {
  questionId: string;
  selectedOptionId?: string;
  selectedPartId?: string;
}

/** Detail event `intera:part-selected` yang dipancarkan SvgExplorer. */
export interface PartSelectedDetail {
  partId: string;
}
