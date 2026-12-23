import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { TransitionStyle } from "../types";

export function ViewStage({
  transition,
  children,
}: {
  transition?: TransitionStyle;
  children: ReactNode;
}) {
  // The route key remounts this stage. Saving a preference must not replay it.
  const [entrance] = useState(transition);
  const stage = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const node = stage.current;
    node?.closest(".shell-scroll")?.scrollTo(0, 0);
    if (!node || entrance === "off" || (entrance !== "nib_flow" && entrance !== "edge_morph")) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;

    // Measure the stationary workspace once, before the first animated frame.
    const button = document.querySelector('.side-btn[aria-current="page"]');
    const bounds = node.parentElement?.getBoundingClientRect();
    if (!button || !bounds) return;
    const tab = button.getBoundingClientRect();
    const x = Math.max(0, Math.min(tab.left + tab.width / 2 - bounds.left, bounds.width));
    const y = Math.max(0, Math.min(tab.top + tab.height / 2 - bounds.top, node.offsetHeight));
    node.style.setProperty("--entry-x", `${x}px`);
    node.style.setProperty("--entry-y", `${y}px`);
  }, [entrance]);

  return (
    <div className="view-stage" ref={stage} data-transition={entrance}>
      {children}
    </div>
  );
}
