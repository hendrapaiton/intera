import { createRoot } from "react-dom/client";
import { QuizIsland } from "./QuizIsland";
import { SvgExplorer } from "./SvgExplorer";
import type { QuizIslandProps, SvgExplorerProps } from "./types";
import "./islands.css";

/**
 * Registry island: pindai `[data-island]`, parse `data-props` JSON,
 * mount sesuai nama. Guard `data-island-mounted` membuat pemindaian
 * idempoten. Island dipasang pada div anak tambahan agar fragment SSR
 * (fallback tanpa-JS) tetap utuh di dalam kontainer.
 */
export function mountIslands(): void {
  document.querySelectorAll<HTMLElement>("[data-island]").forEach((container) => {
    if (container.dataset.islandMounted) return;
    const name = container.dataset.island;
    if (name !== "svg-explorer" && name !== "quiz-island") return;

    let props: SvgExplorerProps | QuizIslandProps;
    try {
      props = JSON.parse(container.dataset.props ?? "{}");
    } catch (err) {
      console.error(`[intera] data-props tidak valid untuk ${name}:`, err);
      return;
    }
    container.dataset.islandMounted = "true";
    const mount = document.createElement("div");
    container.appendChild(mount);
    if (name === "svg-explorer") {
      createRoot(mount).render(<SvgExplorer {...(props as SvgExplorerProps)} />);
    } else {
      createRoot(mount).render(<QuizIsland {...(props as QuizIslandProps)} />);
    }
  });
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", mountIslands, { once: true });
} else {
  mountIslands();
}
