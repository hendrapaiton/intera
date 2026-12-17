import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { recordPartViewed } from "./api";
import type { PartSelectedDetail, PublicPart, SvgExplorerProps } from "./types";

interface Props extends SvgExplorerProps {
  /** Fragment SVG hasil SSR yang sudah ada di dalam kontainer island. */
  children?: ReactNode;
}

/**
 * Island penjelajah SVG: delegasi klik pada kontainer ke elemen
 * `[data-part-id]` terdekat. Part yang dikenal di props menjadi aktif
 * (kelas `part-active`), panel menampilkan label+deskripsi, event
 * `intera:part-selected` terpancar (untuk QuizIsland), dan progres
 * dicatat ke server. Keyboard: elemen part diberi tabindex/role/aria
 * saat mount; Enter/Space memilih bagian yang sama.
 */
export function SvgExplorer({ lessonSlug, parts, children }: Props) {
  const rootRef = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState<PublicPart | null>(null);
  const partsById = useMemo(() => new Map(parts.map((p) => [p.id, p])), [parts]);

  useEffect(() => {
    const rootEl = rootRef.current;
    if (!rootEl) return;
    const container =
      (rootEl.closest('[data-island="svg-explorer"]') as HTMLElement | null) ?? rootEl;

    container.querySelectorAll("[data-part-id]").forEach((el) => {
      const part = partsById.get(el.getAttribute("data-part-id") ?? "");
      if (part) {
        el.setAttribute("tabindex", "0");
        el.setAttribute("role", "button");
        el.setAttribute("aria-label", part.label);
      }
    });

    const select = (partId: string) => {
      const part = partsById.get(partId);
      if (!part) return; // part tak dikenal di props: abaikan diam-diam
      setActive(part);
      container.querySelectorAll("[data-part-id]").forEach((el) => {
        el.classList.toggle("part-active", el.getAttribute("data-part-id") === partId);
      });
      const event = new CustomEvent<PartSelectedDetail>("intera:part-selected", {
        detail: { partId },
        bubbles: true,
      });
      window.dispatchEvent(event);
      void recordPartViewed(lessonSlug, partId);
    };

    const partIdFromEvent = (e: Event): string | null =>
      (e.target as Element | null)?.closest?.("[data-part-id]")?.getAttribute("data-part-id") ??
      null;

    const onClick = (e: Event) => {
      const partId = partIdFromEvent(e);
      if (partId) select(partId);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Enter" && e.key !== " " && e.key !== "Spacebar") return;
      const partId = partIdFromEvent(e);
      if (!partId) return;
      e.preventDefault();
      select(partId);
    };

    container.addEventListener("click", onClick);
    container.addEventListener("keydown", onKeyDown);
    return () => {
      container.removeEventListener("click", onClick);
      container.removeEventListener("keydown", onKeyDown);
    };
  }, [partsById, lessonSlug]);

  return (
    <div ref={rootRef} className="svg-explorer">
      {children}
      <div className="svg-explorer-panel" aria-live="polite">
        {active ? (
          <>
            <strong>{active.label}</strong>
            <p>{active.description}</p>
          </>
        ) : (
          <p>Pilih bagian pada diagram untuk melihat keterangan.</p>
        )}
      </div>
    </div>
  );
}
