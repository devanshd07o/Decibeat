import { useEffect, useState } from "react";
import logo from "../assets/decibeat-logo.png";
import slogan from "../assets/slogan.png";

// The pen follows the lettering in the transparent wordmark.
export function Slogan() {
  const [reducedMotion, setReducedMotion] = useState(() =>
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  );

  useEffect(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onChange = (e: MediaQueryListEvent) => setReducedMotion(e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  return (
    <h1 className="greet-title" aria-label="Speak freely. Write clearly...">
      <svg viewBox="0 0 1430 202" aria-hidden="true">
        {reducedMotion ? (
          <image href={slogan} width="1350" height="202" />
        ) : (
          <>
            <mask id="pen">
              <path id="handwriting" stroke="white" strokeWidth="44" strokeLinecap="round" strokeLinejoin="round"
                fill="none" pathLength="1" d="M116 51 C176 -15 8 27 63 72 S103 149 46 139 Q10 138 44 106
                L145 71 L112 173 L155 86 C190 41 175 141 149 120
                L216 92 Q229 54 202 99 Q181 162 261 81 L245 123 L293 79
                L335 25 L294 128 L346 77 Q294 147 371 110
                L353 172 Q377 150 406 63 L438 24 L395 82 L449 79 L430 122 L518 76 L463 124 L554 75 L526 128
                L606 24 L562 122 L611 76 L596 121 L641 76 L611 173 L575 169 L628 106 L656 121
                L673 57 Q758 -20 710 90 Q683 181 779 55 Q741 192 817 40 L812 21
                L818 82 L854 80 L817 125 L880 84 L864 128 L887 50 L909 43 L886 130 L902 77 L971 77 L932 120 L980 106
                L1036 80 Q988 82 1011 124 L1082 28 L1044 124 L1128 77 L1097 121 L1178 78 L1152 122 L1220 71 L1190 121
                L1278 31 L1237 126 L1283 79 L1261 125 L1319 76 L1282 164 L1245 173 L1303 124 L1334 121">
                <animate attributeName="stroke-dashoffset" from="1" to="0" dur="3.2s" />
              </path>
            </mask>
            <image href={slogan} width="1350" height="202" mask="url(#pen)" />
            <g className="writing-pen">
              <animateMotion dur="3.2s" fill="freeze"><mpath href="#handwriting" /></animateMotion>
              <image href={logo} x="-124" y="-10" width="128" height="128" transform="rotate(180)" />
            </g>
          </>
        )}
        <circle cx="1367" cy="121" r="11" />
        <circle cx="1401" cy="121" r="11" />
      </svg>
    </h1>
  );
}
