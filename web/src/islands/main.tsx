import { createRoot } from "react-dom/client";
import { SvgExplorer } from "./SvgExplorer";
import type { SvgExplorerProps } from "./types";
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
    if (name !== "svg-explorer") return;

    let props: SvgExplorerProps;
    try {
      props = JSON.parse(container.dataset.props ?? "{}") as SvgExplorerProps;
    } catch (err) {
      console.error(`[intera] data-props tidak valid untuk ${name}:`, err);
      return;
    }
    container.dataset.islandMounted = "true";
    const mount = document.createElement("div");
    container.appendChild(mount);
    createRoot(mount).render(<SvgExplorer {...props} />);
  });
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", mountIslands, { once: true });
} else {
  mountIslands();
}
