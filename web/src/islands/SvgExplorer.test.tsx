import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent, screen, cleanup } from "@testing-library/react";
import { SvgExplorer } from "./SvgExplorer";
import type { PublicPart } from "./types";

const parts: PublicPart[] = [
  { id: "femur", label: "Femur", description: "Tulang terpanjang tubuh manusia." },
  { id: "caput-femoris", label: "Caput femoris", description: "Kepala proksimal yang bulat." },
];

function Diagram() {
  return (
    <svg viewBox="0 0 100 100">
      <path data-part-id="femur" d="M0 0 L10 10 Z" />
      <circle data-part-id="caput-femoris" cx="5" cy="5" r="3" />
      <circle data-part-id="hantu" cx="9" cy="9" r="2" />
    </svg>
  );
}

let fetchMock: ReturnType<typeof vi.fn>;

beforeEach(() => {
  fetchMock = vi.fn(async () => ({ ok: true, status: 204, json: async () => ({}) }));
  vi.stubGlobal("fetch", fetchMock);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("SvgExplorer", () => {
  it("klik part -> panel, fetch progres, dan event part-selected", () => {
    const onPart = vi.fn();
    window.addEventListener("intera:part-selected", onPart);
    try {
      const { container } = render(
        <SvgExplorer lessonSlug="femur" version={1} parts={parts}>
          <Diagram />
        </SvgExplorer>,
      );
      fireEvent.click(container.querySelector('[data-part-id="femur"]')!);

      expect(screen.getByText("Femur", { selector: "strong" })).not.toBeNull();
      expect(container.textContent).toContain("Tulang terpanjang tubuh manusia.");

      expect(fetchMock).toHaveBeenCalledTimes(1);
      const [url, init] = fetchMock.mock.calls[0];
      expect(url).toBe("/api/progress/parts");
      expect(JSON.parse(init.body)).toEqual({ lessonSlug: "femur", partId: "femur" });
      expect(init.headers).toMatchObject({ "intera-client": "1" });

      expect(onPart).toHaveBeenCalledTimes(1);
      const event = onPart.mock.calls[0][0] as CustomEvent<{ partId: string }>;
      expect(event.detail).toEqual({ partId: "femur" });

      expect(
        container.querySelector('[data-part-id="femur"]')?.classList.contains("part-active"),
      ).toBe(true);
    } finally {
      window.removeEventListener("intera:part-selected", onPart);
    }
  });

  it("klik elemen tanpa data-part-id tidak memanggil fetch", () => {
    const { container } = render(
      <SvgExplorer lessonSlug="femur" version={1} parts={parts}>
        <Diagram />
      </SvgExplorer>,
    );
    fireEvent.click(container.querySelector("svg")!);
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("part tak dikenal di props diabaikan tanpa crash dan tanpa fetch", () => {
    const { container } = render(
      <SvgExplorer lessonSlug="femur" version={1} parts={parts}>
        <Diagram />
      </SvgExplorer>,
    );
    fireEvent.click(container.querySelector('[data-part-id="hantu"]')!);
    expect(fetchMock).not.toHaveBeenCalled();
    expect(container.textContent).toContain("Pilih bagian");
  });

  it("elemen part dapat difokuskan dan Enter memilihnya", () => {
    const { container } = render(
      <SvgExplorer lessonSlug="femur" version={1} parts={parts}>
        <Diagram />
      </SvgExplorer>,
    );
    const el = container.querySelector('[data-part-id="caput-femoris"]')!;
    expect(el.getAttribute("tabindex")).toBe("0");
    expect(el.getAttribute("role")).toBe("button");
    expect(el.getAttribute("aria-label")).toBe("Caput femoris");

    fireEvent.keyDown(el, { key: "Enter" });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(JSON.parse(fetchMock.mock.calls[0][1].body)).toEqual({
      lessonSlug: "femur",
      partId: "caput-femoris",
    });
    expect(container.textContent).toContain("Kepala proksimal yang bulat.");
  });

  it("props kosong tetap merender fallback", () => {
    render(
      <SvgExplorer lessonSlug="femur" version={1} parts={[]}>
        <Diagram />
      </SvgExplorer>,
    );
    expect(screen.getByText(/Pilih bagian/)).not.toBeNull();
  });
});
