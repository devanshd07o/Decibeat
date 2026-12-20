import { useEffect, useRef } from "react";

// One overlay outside the scrolling and animated panels, including long capture lists.
export function Tooltip() {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const tip = ref.current!;
    const listeners = new AbortController();
    const options = { signal: listeners.signal };
    let anchor: HTMLElement | null = null;
    let timer = 0;
    let lastScroll = -Infinity;

    function hide() {
      if (!anchor) return;
      window.clearTimeout(timer);
      if (anchor?.getAttribute("aria-describedby") === tip.id) {
        anchor.removeAttribute("aria-describedby");
      }
      anchor = null;
      tip.hidden = true;
    }

    function show(target: HTMLElement) {
      const text = target.dataset.tip || target.getAttribute("aria-label");
      if (!text || !target.isConnected || target.matches(":disabled")) return hide();
      tip.textContent = text;
      tip.hidden = false;
      const box = target.getBoundingClientRect();
      const width = tip.offsetWidth;
      const height = tip.offsetHeight;
      const margin = 8;
      const fit = (n: number, max: number) => Math.max(margin, Math.min(n, max - margin));
      const side = target.matches(".side-btn") && box.right + width + 18 < innerWidth;
      const x = side ? box.right + 10 : box.left + (box.width - width) / 2;
      const y = side ? box.top + (box.height - height) / 2
        : box.bottom + height + 18 <= innerHeight ? box.bottom + 8 : box.top - height - 8;
      tip.style.left = fit(x, innerWidth - width) + "px";
      tip.style.top = fit(y, innerHeight - height) + "px";
      if (text !== target.getAttribute("aria-label") && !target.hasAttribute("aria-describedby")) {
        target.setAttribute("aria-describedby", tip.id);
      }
    }

    function enter(event: PointerEvent | FocusEvent) {
      const keyboard = event.type === "focusin";
      if (event instanceof PointerEvent && (event.pointerType === "touch" || performance.now() - lastScroll < 100)) return;
      const target = event.target instanceof Element
        ? event.target.closest<HTMLElement>("[data-tip], button[aria-label]:not([role=switch])")
        : null;
      if (!target || anchor === target || (keyboard && !target.matches(":focus-visible"))) return;
      hide();
      anchor = target;
      timer = window.setTimeout(() => show(target), keyboard ? 100 : 420);
    }

    function leave(event: PointerEvent | FocusEvent) {
      if (!anchor || !(event.target instanceof Node) || !anchor.contains(event.target)) return;
      if (event.relatedTarget instanceof Node && anchor.contains(event.relatedTarget)) return;
      hide();
    }

    document.addEventListener("pointerover", enter, options);
    document.addEventListener("pointerout", leave, options);
    document.addEventListener("focusin", enter, options);
    document.addEventListener("focusout", leave, options);
    document.addEventListener("pointerdown", hide, options);
    document.addEventListener("keydown", hide, options);
    document.addEventListener("scroll", () => {
      lastScroll = performance.now();
      hide();
    }, { ...options, capture: true, passive: true });
    window.addEventListener("blur", hide, options);
    window.addEventListener("resize", hide, options);
    return () => {
      listeners.abort();
      hide();
    };
  }, []);

  return <div id="app-tip" ref={ref} className="app-tip" role="tooltip" hidden />;
}
